//! Scroll select: share a window or monitor, mark the part that scrolls, and
//! join what passes by into one tall picture. The user scrolls. GladTerm never
//! sends input to another program.
use super::{Tabs, preferences::button, toolbar};
use crate::speech::Spoken;
use crate::{
    i18n::tr,
    platform::{
        files,
        screencast::{self, Cast, Frames, Helper},
        stitch::{self, Frame, Picture, Stitcher},
        window::TitleDrag,
    },
    theme::{Preferences, Theme},
};
use anyhow::{Context as _, Result};
use async_channel::{Receiver, Sender};
use futures_lite::future;
use gpui::accesskit::Live;
use gpui::{
    AnyWindowHandle, AsyncWindowContext, Bounds, Context, CursorStyle, FocusHandle, FontWeight,
    KeyDownEvent, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit,
    Pixels, Point, RenderImage, Role, Task, WeakEntity, Window, WindowBounds, WindowOptions, div,
    img, point, prelude::*, px, rgb, rgba, size,
};
use image::RgbImage;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// The system dialog fades out before the first picture is taken.
const SETTLE: Duration = Duration::from_millis(700);
const RETAKE: Duration = Duration::from_secs(3);
const PATIENCE: Duration = Duration::from_secs(10);
const FOOTER: f32 = 64.;
const MARGIN: f32 = 16.;

/// Left, top, width and height in picture pixels.
type Area = [u32; 4];

enum Choice {
    Area(Area),
    Again,
}

enum Event {
    /// Dropping the sender cancels the capture.
    Preview(Arc<RenderImage>, (u32, u32), Sender<Choice>),
    Done(Result<Option<Picture>>),
}

/// Dropping this ends the capture, the helper and the screen sharing.
pub(super) struct ScrollShot {
    helper: Arc<Helper>,
    window: Option<AnyWindowHandle>,
    /// Commands that wait for the picture. Dropping them means canceled.
    waiting: Vec<Sender<Result<PathBuf, String>>>,
    _task: Task<()>,
}

impl Drop for ScrollShot {
    fn drop(&mut self) {
        self.helper.stop();
    }
}

impl Tabs {
    pub(super) fn scroll_shot_active(&self) -> bool {
        self.scroll_shot.is_some()
    }

    /// Tell a command where the running one saves its picture.
    pub(super) fn await_scroll_shot(&mut self) -> Option<Receiver<Result<PathBuf, String>>> {
        let (saved, picture) = async_channel::bounded(1);
        self.scroll_shot.as_mut()?.waiting.push(saved);
        Some(picture)
    }

    pub(super) fn start_scroll_shot(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.scroll_shot_active() {
            return;
        }
        let helper = Arc::new(Helper::default());
        let task = cx.spawn_in(w, {
            let helper = helper.clone();
            async move |this, cx| {
                let result = run(&this, helper, cx).await;
                let _ = this.update(cx, |tabs, cx| tabs.finish_scroll_shot(result, cx));
            }
        });
        self.scroll_shot = Some(ScrollShot {
            helper,
            window: None,
            waiting: vec![],
            _task: task,
        });
        cx.notify();
    }

    /// Save what was joined so far. Before scrolling starts this cancels.
    pub(super) fn stop_scroll_shot(&mut self, cx: &mut Context<Self>) {
        let Some(shot) = &mut self.scroll_shot else {
            return;
        };
        if let Some(window) = shot.window.take() {
            // Closing the window without a choice cancels the capture.
            let _ = window.update(cx, |_, w, _| w.remove_window());
        } else if shot.helper.started() {
            shot.helper.stop();
            self.show_progress("Saving screenshot…", cx);
        } else {
            self.scroll_shot = None;
        }
        cx.notify();
    }

    fn finish_scroll_shot(&mut self, result: Result<Option<Picture>>, cx: &mut Context<Self>) {
        let waiting = self
            .scroll_shot
            .take()
            .map(|mut shot| std::mem::take(&mut shot.waiting));
        cx.notify();
        for command in waiting.into_iter().flatten() {
            let saved = match &result {
                Ok(Some(picture)) => Ok(picture.path.clone()),
                Ok(None) => continue,
                Err(e) => Err(e.to_string()),
            };
            let _ = command.try_send(saved);
        }
        let picture = match result {
            Ok(Some(picture)) => picture,
            Ok(None) => return self.clear_notice(cx),
            Err(e) => return self.finish_screenshot(Err(e), cx),
        };
        self.finish_screenshot(Ok(picture.path), cx);
        let warning = if picture.missing {
            "Some content may be missing because a part scrolled by too fast. Check the picture."
        } else if picture.full {
            "The picture reached the largest height, 30,000 pixels, and stops there."
        } else {
            return;
        };
        self.warn_notice(warning, cx);
    }

    fn scroll_shot_hint(&mut self, cx: &mut Context<Self>) {
        if let Some(shot) = &mut self.scroll_shot {
            shot.window = None;
        }
        self.show_progress(
            "Scroll select is running. Scroll slowly down in the application, then come back and press Stop.",
            cx,
        );
    }
}

async fn run(
    tabs: &WeakEntity<Tabs>,
    helper: Arc<Helper>,
    cx: &mut AsyncWindowContext,
) -> Result<Option<Picture>> {
    let folder = cx.update(|_, cx| cx.global::<Preferences>().screenshot_folder.clone())?;
    let opened = cx.background_spawn(async move {
        screencast::check_tools()?;
        let dir = files::screenshot_dir(&folder)?;
        Ok::<_, anyhow::Error>(Cast::open().await?.map(|cast| (Arc::new(cast), dir)))
    });
    let Some((cast, dir)) = opened.await? else {
        return Ok(None);
    };
    // The desktop has its own control to end the sharing. Keep what is joined.
    let _closed = cx.background_spawn({
        let (cast, helper) = (cast.clone(), helper.clone());
        async move {
            if cast.closed().await.is_ok() {
                helper.stop();
            }
        }
    });
    let source_is_window = cast.window;
    let away = Arc::new(AtomicBool::new(false));
    let (events, inbox) = async_channel::unbounded();
    // This thread owns the helper process and reads from it.
    std::thread::Builder::new()
        .name("scroll-select".into())
        .spawn({
            let (helper, away) = (helper.clone(), away.clone());
            move || {
                let result = capture(&cast, &helper, dir, &events, &away);
                let _ = events.send_blocking(Event::Done(result));
            }
        })?;
    let started = Instant::now();
    let mut waiting = true;
    loop {
        let event = future::or(async { Some(inbox.recv().await) }, async {
            async_io::Timer::after(Duration::from_millis(100)).await;
            None
        });
        match event.await {
            Some(event) => match event.context("The capture has ended.")? {
                Event::Done(result) => return result,
                Event::Preview(picture, size, choose) => {
                    waiting = false;
                    open_area(tabs, picture, size, source_is_window, choose, cx).await?;
                }
            },
            None => {
                let active = cx.update(|_, cx| cx.active_window().is_some())?;
                away.store(!active, Ordering::Relaxed);
                if helper.stopped() {
                    // The desktop ended the sharing before an area was chosen.
                    tabs.update(cx, |tabs, cx| {
                        let shot = tabs.scroll_shot.as_mut();
                        if let Some(window) = shot.and_then(|shot| shot.window.take()) {
                            let _ = window.update(cx, |_, w, _| w.remove_window());
                        }
                    })?;
                }
                if waiting && started.elapsed() > PATIENCE {
                    anyhow::bail!(
                        "No picture arrived from the desktop. Check that PipeWire is running."
                    );
                }
            }
        }
    }
}

/// Read frames for some time and return the last one.
fn settle(frames: &mut Frames, time: Duration) -> Result<Option<RgbImage>> {
    let start = Instant::now();
    loop {
        let frame = frames.next()?;
        if frame.is_none() || start.elapsed() >= time {
            return Ok(frame);
        }
    }
}

/// None means that the user canceled.
fn capture(
    cast: &Cast,
    helper: &Helper,
    dir: PathBuf,
    events: &Sender<Event>,
    away: &AtomicBool,
) -> Result<Option<Picture>> {
    let mut frames = cast.frames(helper)?;
    let mut time = SETTLE;
    let (first, area) = loop {
        let Some(picture) = settle(&mut frames, time)? else {
            anyhow::ensure!(
                helper.stopped(),
                "The screen capture helper stopped. Check that PipeWire is running."
            );
            return Ok(None);
        };
        let [x, y, w, h] = if cast.window {
            content(&picture)
        } else {
            [0, 0, picture.width(), picture.height()]
        };
        let preview = image::imageops::crop_imm(&picture, x, y, w, h).to_image();
        // While the window is open the helper waits and drops old frames.
        let (choose, choices) = async_channel::bounded(1);
        events.send_blocking(Event::Preview(render(preview), (w, h), choose))?;
        match choices.recv_blocking() {
            Ok(Choice::Area([left, top, w, h])) => break (picture, [x + left, y + top, w, h]),
            Ok(Choice::Again) => time = RETAKE,
            Err(_) => return Ok(None),
        }
    };
    let mut stitcher = Stitcher::new(crop(&first, area), dir.clone());
    drop(first);
    while !stitcher.full()
        && let Some(frame) = frames.next()?
    {
        // A resized source can no longer contain the area.
        let [x, y, w, h] = area;
        if frame.width() >= x + w && frame.height() >= y + h {
            stitcher.push(crop(&frame, area), away.load(Ordering::Relaxed))?;
        }
    }
    // End the sharing before the picture is written.
    helper.stop();
    cast.close();
    stitcher.save(files::screenshot_path(&dir)?).map(Some)
}

/// GNOME sends a window inside a black picture as large as the monitor.
fn content(picture: &RgbImage) -> Area {
    let whole = [0, 0, picture.width(), picture.height()];
    let [mut left, mut top, mut right, mut bottom] = [u32::MAX, u32::MAX, 0, 0];
    for (x, y, pixel) in picture.enumerate_pixels() {
        if pixel.0 != [0; 3] {
            (left, top) = (left.min(x), top.min(y));
            (right, bottom) = (right.max(x + 1), bottom.max(y + 1));
        }
    }
    let (w, h) = (right.saturating_sub(left), bottom.saturating_sub(top));
    if (w.min(h) as usize) < stitch::MIN_SIDE {
        whole
    } else {
        [left, top, w, h]
    }
}

fn crop(picture: &RgbImage, [x, y, w, h]: Area) -> Frame {
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    let stride = picture.width() as usize * 3;
    let rows = picture.as_raw().chunks_exact(stride);
    for row in rows.skip(y as usize).take(h as usize) {
        rgb.extend_from_slice(&row[x as usize * 3..(x + w) as usize * 3]);
    }
    Frame::new(w as usize, h as usize, rgb)
}

fn render(picture: RgbImage) -> Arc<RenderImage> {
    let pixels = image::DynamicImage::from(picture).into_rgba8();
    let mut frames = vec![image::Frame::new(pixels)];
    crate::views::swap_channels(&mut frames);
    Arc::new(RenderImage::new(frames))
}

async fn open_area(
    tabs: &WeakEntity<Tabs>,
    picture: Arc<RenderImage>,
    size: (u32, u32),
    source_is_window: bool,
    choose: Sender<Choice>,
    cx: &mut AsyncWindowContext,
) -> Result<()> {
    let bounds = cx.update(|w, cx| {
        let scale = w.scale_factor();
        let mut wanted = gpui::size(
            px(size.0 as f32 / scale + 2. * MARGIN).max(px(640.)),
            px(size.1 as f32 / scale + 2. * MARGIN + crate::BAR + FOOTER).max(px(400.)),
        );
        let Some(display) = w.display(cx) else {
            return Bounds::centered_at(w.bounds().center(), wanted);
        };
        let visible = display.visible_bounds();
        let most = visible.size.map(|v| v * 0.9);
        wanted = wanted.min(&most);
        Bounds::centered_at(visible.center(), wanted)
    })?;
    let owner = tabs.clone();
    let window = cx.open_window(
        crate::platform::window::with_own_title_bar(WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            app_id: gladterm_control::app_id().ok().map(Into::into),
            window_min_size: Some(gpui::size(px(560.), px(320.))),
            ..Default::default()
        }),
        move |w, cx| {
            w.set_window_title(tr("GladTerm · Scroll select"));
            cx.new(|cx| {
                let focus = cx.focus_handle();
                w.focus(&focus, cx);
                w.activate_window();
                cx.on_release(|page: &mut AreaWindow, cx| {
                    cx.drop_image(page.picture.clone(), None)
                })
                .detach();
                // The capture belongs to the window that started it.
                if let Some(tabs) = owner.upgrade() {
                    cx.observe_release_in(&tabs, w, |_, _, w, _| w.remove_window())
                        .detach();
                }
                AreaWindow {
                    tabs: owner,
                    picture,
                    size,
                    source_is_window,
                    choose,
                    region: None,
                    focus,
                    drag: TitleDrag::Idle,
                }
            })
        },
    );
    let window = window.await?;
    tabs.update(cx, |tabs, _| {
        if let Some(shot) = &mut tabs.scroll_shot {
            shot.window = Some(window.into());
        }
    })
}

/// Shows one picture of the source and lets the user mark the scrolling part.
struct AreaWindow {
    tabs: WeakEntity<Tabs>,
    picture: Arc<RenderImage>,
    size: (u32, u32),
    source_is_window: bool,
    choose: Sender<Choice>,
    region: Option<(Point<Pixels>, Point<Pixels>)>,
    focus: FocusHandle,
    drag: TitleDrag,
}

/// Convert two corners in the window to picture pixels.
fn area(
    (a, b): (Point<Pixels>, Point<Pixels>),
    shown: Bounds<Pixels>,
    (width, height): (u32, u32),
) -> Option<Area> {
    let scale = width as f32 / f32::from(shown.size.width);
    let at = |v: Pixels, max: u32| (f32::from(v) * scale).round().clamp(0., max as f32) as u32;
    let (from, to) = (a.min(&b) - shown.origin, a.max(&b) - shown.origin);
    let (x, y) = (at(from.x, width), at(from.y, height));
    let (w, h) = (at(to.x, width) - x, at(to.y, height) - y);
    (w.min(h) as usize >= stitch::MIN_SIDE).then_some([x, y, w, h])
}

impl AreaWindow {
    /// The picture between the title bar and the footer.
    fn shown(&self, w: &Window) -> Bounds<Pixels> {
        let room = w.viewport_size() - size(px(2. * MARGIN), px(crate::BAR + FOOTER + 2. * MARGIN));
        let (width, height) = (self.size.0 as f32, self.size.1 as f32);
        let scale = (f32::from(room.width) / width)
            .min(f32::from(room.height) / height)
            .min(1. / w.scale_factor())
            .max(0.01);
        let center = point(
            px(MARGIN) + room.width / 2.,
            px(crate::BAR + MARGIN) + room.height / 2.,
        );
        Bounds::centered_at(center, size(px(width * scale), px(height * scale)))
    }

    fn send(&mut self, choice: Choice, w: &mut Window, cx: &mut Context<Self>) {
        let start = matches!(choice, Choice::Area(_));
        let _ = self.choose.try_send(choice);
        w.remove_window();
        let _ = self.tabs.update(cx, |tabs, cx| {
            if start {
                tabs.scroll_shot_hint(cx);
            } else if let Some(shot) = &mut tabs.scroll_shot {
                shot.window = None;
            }
        });
    }

    fn start(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let whole = [0, 0, self.size.0, self.size.1];
        let area = (self.region)
            .and_then(|corners| area(corners, self.shown(w), self.size))
            .unwrap_or(whole);
        self.send(Choice::Area(area), w, cx);
    }

    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let modifiers = e.keystroke.modifiers;
        let plain = modifiers == Modifiers::default();
        if e.keystroke.key == "tab" && (plain || modifiers == Modifiers::shift()) {
            crate::button::step(modifiers.shift, w, cx);
            return cx.stop_propagation();
        }
        if !plain || e.is_held {
            return;
        }
        match e.keystroke.key.as_str() {
            "escape" => w.remove_window(),
            "enter" => self.start(w, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn press(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        w.prevent_default();
        self.region = Some((e.position, e.position));
        cx.notify();
    }

    fn release(&mut self, _: &MouseUpEvent, w: &mut Window, cx: &mut Context<Self>) {
        // A click or a tiny drag is not an area.
        let shown = self.shown(w);
        self.region = self.region.filter(|r| area(*r, shown, self.size).is_some());
        cx.notify();
    }
}

impl Render for AreaWindow {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.drag.resume(w, cx, |page| &mut page.drag);
        let theme = *Theme::get(cx);
        let ui = theme.ui();
        let shown = self.shown(w);
        let title = div()
            .h(px(crate::BAR))
            .flex_none()
            .flex()
            .items_center()
            .pl_4()
            .bg(rgb(theme.toolbar.0))
            .text_color(rgb(theme.toolbar.ink(0xd9e2ef)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|page, e, w, cx| page.drag.press(e, w, cx)),
            )
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("GladTerm · Scroll select")),
            );
        let title = toolbar::window_buttons(title, w, cx, |_, w, _| w.remove_window());

        // Positions below are relative to the body, under the title bar.
        let top = shown.top() - px(crate::BAR);
        let mut body = div()
            .id("scroll-area")
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .bg(rgb(ui.field))
            .cursor(CursorStyle::Crosshair)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_move(cx.listener(|page, e: &MouseMoveEvent, _, cx| {
                if e.dragging()
                    && let Some((_, end)) = &mut page.region
                {
                    *end = e.position;
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release))
            .child(
                img(self.picture.clone())
                    .absolute()
                    .left(shown.left())
                    .top(top)
                    .w(shown.size.width)
                    .h(shown.size.height)
                    .object_fit(ObjectFit::Fill),
            );
        if let Some((a, b)) = self.region {
            let marked = Bounds::from_corners(a.min(&b), a.max(&b)).intersect(&shown);
            let shade = |bounds: Bounds<Pixels>| {
                div()
                    .absolute()
                    .left(bounds.left())
                    .top(bounds.top() - px(crate::BAR))
                    .w(bounds.size.width)
                    .h(bounds.size.height)
            };
            let dark = |a, b| shade(Bounds::from_corners(a, b)).bg(rgba(0x0000_0080));
            body = body
                .child(dark(shown.origin, point(shown.right(), marked.top())))
                .child(dark(
                    point(shown.left(), marked.bottom()),
                    shown.bottom_right(),
                ))
                .child(dark(
                    point(shown.left(), marked.top()),
                    marked.bottom_left(),
                ))
                .child(dark(
                    marked.top_right(),
                    point(shown.right(), marked.bottom()),
                ))
                .child(shade(marked).border_1().border_color(rgb(ui.accent)));
        }

        let marked = self.region.is_some();
        let hint = if marked {
            "Start, scroll slowly down in the application, then come back and press Stop."
        } else {
            "Drag over the part that scrolls. Leave out side bars and fixed toolbars."
        };
        let action = |label| crate::button::in_reach(cx, || button(cx, ui, tr(label)).py(px(6.)));
        let footer = div()
            .h(px(FOOTER))
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .px(px(MARGIN))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .id("hint")
                    .text_color(rgb(ui.muted))
                    .role(Role::Status)
                    .announced(Live::Polite)
                    .child(crate::speech::text(tr(hint))),
            )
            .child(action("Cancel").on_click(|_, w, _| w.remove_window()))
            .when(!self.source_is_window, |footer| {
                footer.child(
                    action("Retake in 3 seconds")
                        .tooltip(toolbar::tip(tr(
                            "Closes this window so that you can bring the application to the front.",
                        )))
                        .on_click(cx.listener(|page, _, w, cx| page.send(Choice::Again, w, cx))),
                )
            })
            .child(
                action(match (marked, self.source_is_window) {
                    (true, _) => "Start",
                    (false, true) => "Use whole window",
                    (false, false) => "Use whole screen",
                })
                .bg(rgb(ui.selected))
                .text_color(rgb(ui.link))
                .on_click(cx.listener(|page, _, w, cx| page.start(w, cx))),
            );
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .overflow_hidden()
            .font(crate::fonts::Face::Interface.font(cx.global::<Preferences>()))
            .text_size(crate::theme::ui_text(cx))
            .bg(rgb(ui.panel))
            .text_color(rgb(ui.text))
            .id("scroll-shot")
            .role(Role::Dialog)
            .aria_label(tr("GladTerm · Scroll select"))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(|page, e, w, _| page.drag.motion(e, w)))
            .capture_any_mouse_up(cx.listener(|page, _, _, _| page.drag = TitleDrag::Idle))
            .child(title)
            .child(body)
            .child(footer)
            .children(toolbar::window_edges(w, cx))
    }
}

#[test]
fn a_marked_area_is_converted_to_picture_pixels() {
    let shown = Bounds::new(point(px(20.), px(60.)), size(px(500.), px(250.)));
    let at = |x: f32, y: f32| point(px(x), px(y));
    let area = |a, b| area((a, b), shown, (1000, 500));
    assert_eq!(
        area(at(70., 80.), at(270., 180.)),
        Some([100, 40, 400, 200])
    );
    assert_eq!(
        area(at(270., 180.), at(70., 80.)),
        Some([100, 40, 400, 200])
    );
    assert_eq!(area(at(0., 0.), at(999., 999.)), Some([0, 0, 1000, 500]));
    assert_eq!(area(at(70., 80.), at(90., 280.)), None);
}

#[test]
fn black_margins_around_a_shared_window_are_left_out() {
    let mut picture = RgbImage::new(300, 200);
    assert_eq!(content(&picture), [0, 0, 300, 200]);
    for (x, y, pixel) in picture.enumerate_pixels_mut() {
        if (14..180).contains(&x) && (12..120).contains(&y) {
            pixel.0 = [200, 10, 10];
        }
    }
    assert_eq!(content(&picture), [14, 12, 166, 108]);
}
