//! A small player for one sound file or video. Nothing runs before the user
//! presses play, and only drawing keeps the clock going.
use super::{
    Views,
    browser::tool,
    columns::show_duration,
    control::failed,
    image::{self, Picture},
    inspection::Inspection,
};
use crate::{
    i18n::tr,
    platform::process::CancelOnDrop,
    sound::{clock::Clock, player::Sound},
    tabs::tip,
    theme::UiColors,
    video::{Event, Stage, Video},
};
use anyhow::Result;
use gladterm_control::commands::{Code, Failure, editor::DocumentInfo};
use gpui::{
    AnyElement, App, AsyncWindowContext, Bounds, ClickEvent, Context, DevicePixels, DispatchPhase,
    Div, Entity, FocusHandle, KeyDownEvent, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ObjectFit, Pixels, RenderImage, Role, Size, Stateful, Task, WeakEntity, Window,
    accesskit::Action, accesskit::ActionData, canvas, div, prelude::*, px, relative, rgb,
};
use std::{
    cell::Cell,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

/// The arrow keys move this far.
const STEP: Duration = Duration::from_secs(5);
/// The same for a Live Photo, which has only a few seconds.
const LIVE_STEP: Duration = Duration::from_millis(500);
const TICK: Duration = Duration::from_millis(250);
/// Pictures that are not drawn for so long are out of sight.
const UNSEEN: Duration = Duration::from_secs(1);
/// The mouse moves this little during a click.
const CLICK: Pixels = px(4.);

/// A video that was pressed in Chat plays only if it is ready this soon.
pub(crate) const SOON: Duration = Duration::from_secs(2);

/// When the user pressed a video in Chat, unless they opened, played, paused or
/// hid something since.
struct Wish(Option<Instant>);
impl gpui::Global for Wish {}

pub(crate) fn wish(click: Option<Instant>, cx: &mut App) {
    cx.set_global(Wish(click));
}

pub(crate) fn wished(cx: &App) -> Option<Instant> {
    cx.try_global::<Wish>()?.0
}

/// Whether the video of this click plays now that it is ready. `there` is
/// whether the user still is where it opened.
pub(crate) fn plays(wish: Option<Instant>, click: Instant, now: Instant, there: bool) -> bool {
    there && wish == Some(click) && now.duration_since(click) <= SOON
}

/// Wait until something is heard, or fail like the player. A hidden view draws
/// nothing, so this has to look at the position itself.
pub(crate) async fn started(
    view: &Entity<Views>,
    document: &FocusHandle,
    from: Duration,
    cx: &mut AsyncWindowContext,
) -> Result<()> {
    let late = Instant::now() + Duration::from_secs(10);
    let clock = view.read_with(cx, |views, _| views.viewport.player.clock.clone());
    loop {
        let done = view.read_with(cx, |views, _| {
            let shown = views.check_shown(document);
            views.viewport.player.answer(&clock, from, shown)
        })?;
        if done {
            return Ok(());
        }
        if Instant::now() > late {
            // It must not start after this answer.
            view.update(cx, |views, cx| {
                views.viewport.player.give_up(&clock);
                cx.notify();
            });
            let text = "It did not start in time. Check the file and the sound system.";
            return Err(Failure::new(Code::Timeout, text).into());
        }
        cx.background_executor()
            .timer(Duration::from_millis(50))
            .await;
    }
}

/// Where the user is in one file.
#[derive(Default)]
pub(super) struct Player {
    /// The sound moves it on while it plays.
    clock: Arc<Clock>,
    /// The sound and the pictures end with this task.
    playing: Option<Task<()>>,
    /// Where a video stands, unless that is at its start.
    picture: Option<Arc<RenderImage>>,
    /// Looks for that picture.
    search: Option<Task<()>>,
    stage: Arc<Stage>,
    /// When the pictures were last drawn, and how many came since then.
    seen: Rc<Cell<Option<(Instant, u32)>>>,
    /// Draws the next position.
    tick: Option<Task<()>>,
    /// Where the user holds the slider.
    held: Option<Duration>,
    slider: Rc<Cell<Bounds<Pixels>>>,
    error: Option<String>,
}

/// The Editor with the only sound of the program.
struct Playing(WeakEntity<Views>);
impl gpui::Global for Playing {}

impl Player {
    pub(super) fn pause(&mut self) {
        let position = self.position();
        self.playing = None;
        self.tick = None;
        self.held = None;
        self.search = None;
        // The task that just ended can still write to the old one.
        self.move_to(position);
    }

    /// The end of the sound does not take the slider from the user.
    fn end(&mut self) {
        let held = self.held;
        self.pause();
        self.held = held;
    }

    /// Its picture leaves the graphics card.
    pub(super) fn drop_picture(self, cx: &mut App) {
        if let Some(picture) = self.picture {
            cx.drop_image(picture, None);
        }
    }

    /// Whether nothing is left to wait for after a start at `from` with this
    /// clock. It keeps the time that it reached, also if this is the player of
    /// another document by now.
    fn answer(&self, clock: &Arc<Clock>, from: Duration, shown: Result<()>) -> Result<bool> {
        if clock.now() > from {
            return Ok(true);
        }
        shown?;
        match &self.error {
            // A video goes on without its sound.
            Some(error) if self.playing.is_none() => Err(failed(error.clone())),
            _ => Ok(self.playing.is_none() || !Arc::ptr_eq(&self.clock, clock)),
        }
    }

    /// Stop what plays with this clock, and nothing newer.
    fn give_up(&mut self, clock: &Arc<Clock>) {
        if self.playing.is_some() && Arc::ptr_eq(&self.clock, clock) {
            self.pause();
        }
    }

    /// Whether a Live Photo shows its video. At the start it is a photo again.
    pub(super) fn moving(&self) -> bool {
        self.playing.is_some()
            || self.picture.is_some()
            || self.error.is_some()
            || self.held.is_some()
            || !self.position().is_zero()
    }

    /// Tells how large the video will be, while the photo is still in its place.
    pub(super) fn place(&self, video: &Video) -> impl IntoElement + use<> {
        let (stage, shape) = (self.stage.clone(), video.shown());
        canvas(
            move |bounds, w, _| stage.show(drawn(fit(shape, bounds), w)),
            |_, (), _, _| {},
        )
        .absolute()
        .size_full()
    }

    fn position(&self) -> Duration {
        self.clock.now()
    }

    fn move_to(&mut self, to: Duration) {
        self.clock = Arc::new(Clock::new(to));
    }

    /// The time below the pointer.
    fn time_at(&self, x: Pixels, length: Duration) -> Duration {
        let slider = self.slider.get();
        let part = (x - slider.left()) / slider.size.width.max(px(1.));
        length.mul_f32(part.clamp(0., 1.))
    }
}

/// What the player can play.
#[derive(Clone, Copy)]
enum Track<'a> {
    Sound(&'a Sound),
    Video(&'a Video),
}

impl Track<'_> {
    fn length(self) -> Option<Duration> {
        match self {
            Self::Sound(sound) => sound.facts.length,
            Self::Video(video) => video.length,
        }
    }
}

/// Where a picture of this shape goes.
fn fit(shape: Size<f32>, bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    ObjectFit::Contain.get_bounds(bounds, shape.map(|side| DevicePixels(side as i32)))
}

/// The pixels of the screen in this area.
fn drawn(area: Bounds<Pixels>, w: &Window) -> (u32, u32) {
    let side = |side: Pixels| (f32::from(side) * w.scale_factor()).round() as u32;
    (side(area.size.width), side(area.size.height))
}

/// Rounding would show a second before it was heard.
fn clock_face(time: Duration) -> String {
    show_duration(Duration::from_secs(time.as_secs()))
}

impl Views {
    fn track(&self) -> Option<Track<'_>> {
        match self.page.as_ref()? {
            super::Load::Ready(page) => match page.inspection()? {
                Inspection::Sound(sound) => Some(Track::Sound(sound)),
                Inspection::Video(video, _) => Some(Track::Video(video)),
                Inspection::Image(_) => self.viewport.live.as_ref().map(Track::Video),
                _ => None,
            },
            _ => None,
        }
    }

    /// Exchange the picture of a video. The old one leaves the graphics card.
    fn show_picture(&mut self, picture: Option<Arc<RenderImage>>, cx: &mut Context<Self>) {
        let old = std::mem::replace(&mut self.viewport.player.picture, picture);
        if let Some(old) = old {
            cx.drop_image(old, None);
        }
        cx.notify();
    }

    /// The next picture of a video that plays.
    fn next_picture(&mut self, picture: Arc<RenderImage>, cx: &mut Context<Self>) {
        let player = &mut self.viewport.player;
        // This drawing also moves the slider.
        player.tick = None;
        let (since, count) = player.seen.get().unwrap_or((Instant::now(), 0));
        player.seen.set(Some((since, count + 1)));
        if count > 1 && since.elapsed() > UNSEEN {
            player.stage.hide();
        }
        self.show_picture(Some(picture), cx);
    }

    /// The document is gone.
    pub(super) fn close_player(&mut self, cx: &mut Context<Self>) {
        std::mem::take(&mut self.viewport.player).drop_picture(cx);
        cx.notify();
    }

    /// Before each frame: end a sound whose file is gone from the Editor, and
    /// draw again soon while one plays.
    pub(super) fn follow_sound(&mut self, cx: &mut Context<Self>) {
        if self.viewport.player.playing.is_none() {
            return;
        }
        if self.track().is_none() {
            self.viewport.player.pause();
        } else if self.show_preview && self.viewport.player.tick.is_none() {
            self.viewport.player.tick = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(TICK).await;
                let _ = this.update(cx, |views, cx| {
                    views.viewport.player.tick = None;
                    cx.notify();
                });
            }));
        }
    }

    fn toggle_sound(&mut self, cx: &mut Context<Self>) {
        wish(None, cx);
        if self.viewport.player.playing.is_some() {
            self.pause_sound(cx);
        } else {
            self.start_sound(cx);
        }
    }

    pub(crate) fn pause_sound(&mut self, cx: &mut Context<Self>) {
        let player = &mut self.viewport.player;
        let hidden = player.playing.is_some() && player.stage.hidden();
        player.pause();
        if hidden {
            // The last picture is from the moment when the pane was hidden.
            let at = player.position();
            self.find_picture(at, cx);
        }
        cx.notify();
    }

    fn start_sound(&mut self, cx: &mut Context<Self>) {
        let length = self.track().and_then(Track::length);
        let player = &mut self.viewport.player;
        if length.is_some_and(|end| player.position() >= end) {
            player.move_to(Duration::ZERO);
        }
        self.play_sound(false, cx);
    }

    /// Show a video in Player, also in place of its bytes, and play it.
    pub(crate) fn play_opened(&mut self, cx: &mut Context<Self>) {
        if self.track().is_some()
            && self.set_preview(true, cx).is_ok()
            && self.viewport.player.playing.is_none()
        {
            self.start_sound(cx);
        }
    }

    /// The length can be unknown. Fails if this Editor shows no sound file.
    pub(crate) fn sound_length(&self) -> Result<Option<Duration>> {
        let track = self.track().ok_or_else(|| {
            failed("This Editor shows no sound or video. Use editor show with such a file first.")
        })?;
        Ok(track.length())
    }

    /// For `editor play`. Returns where the sound starts.
    pub(crate) fn play_from(
        &mut self,
        at: Option<f64>,
        cx: &mut Context<Self>,
    ) -> Result<Duration> {
        let length = self.sound_length()?;
        if let Some(at) = at {
            let at = Duration::try_from_secs_f64(at).ok();
            let at = at.filter(|at| length.is_none_or(|end| *at < end));
            let at = at.ok_or_else(|| {
                Failure::usage(match length {
                    Some(end) => format!(
                        "Use a time from 0 to less than {:.1} seconds.",
                        end.as_secs_f64()
                    ),
                    None => "Use a time of zero or more seconds.".into(),
                })
            })?;
            self.viewport.player.pause();
            self.viewport.player.move_to(at);
        }
        if self.viewport.player.playing.is_none() {
            self.start_sound(cx);
        }
        Ok(self.viewport.player.position())
    }

    pub(super) fn describe_sound(&self, info: &mut DocumentInfo) {
        let Some(track) = self.track() else { return };
        let player = &self.viewport.player;
        let playing = player.playing.is_some();
        info.sound = Some(if playing { "playing" } else { "paused" }.into());
        let length = track.length();
        let at = player.position().min(length.unwrap_or(Duration::MAX));
        info.position = Some(at.as_secs_f64());
        info.length = length.map(|length| length.as_secs_f64());
        info.error.clone_from(&player.error);
    }

    fn play_sound(&mut self, settle: bool, cx: &mut Context<Self>) {
        wish(None, cx);
        let this = cx.weak_entity();
        let last = cx.try_global::<Playing>().map(|last| last.0.clone());
        if let Some(last) = last.filter(|last| *last != this) {
            let _ = last.update(cx, |views, cx| views.pause_sound(cx));
        }
        cx.set_global(Playing(this));
        self.viewport.player.pause();
        let Some(track) = self.track() else { return };
        let player = &self.viewport.player;
        let cancel = CancelOnDrop::default();
        let (from, clock) = (player.position(), player.clock.clone());
        let (send, events) = async_channel::bounded(1);
        let sound = match track {
            Track::Sound(sound) => sound.play(from, settle, clock, cancel.flag(), cx),
            Track::Video(video) => video.play(from, settle, clock, player.stage.clone(), send, cx),
        };
        player.seen.set(None);
        self.viewport.player.error = None;
        self.viewport.player.playing = Some(cx.spawn(async move |this, cx| {
            let _cancel = cancel;
            // The pictures end with the video, and a sound has none.
            while let Ok(event) = events.recv().await {
                let hidden = matches!(event, Event::Hidden);
                let _ = this.update(cx, |views, cx| match event {
                    Event::Picture(picture) => views.next_picture(picture, cx),
                    Event::Silent(why) => {
                        views.viewport.player.error = Some(why);
                        cx.notify();
                    }
                    Event::Hidden => views.pause_sound(cx),
                });
                if hidden {
                    return;
                }
            }
            let result = sound.await;
            let _ = this.update(cx, |views, cx| {
                let player = &mut views.viewport.player;
                player.end();
                match result {
                    Ok(()) => {
                        player.move_to(Duration::ZERO);
                        views.show_picture(None, cx);
                        views.show_photo();
                    }
                    Err(e) => player.error = Some(e.to_string()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn seek_sound(&mut self, to: Duration, cx: &mut Context<Self>) {
        let Some(track) = self.track() else { return };
        let to = to.min(track.length().unwrap_or(Duration::MAX));
        let playing = self.viewport.player.playing.is_some();
        self.viewport.player.pause();
        self.viewport.player.move_to(to);
        if playing {
            self.play_sound(true, cx);
        } else {
            self.find_picture(to, cx);
        }
        cx.notify();
    }

    /// A Live Photo at its start is a photo again, also after a message.
    fn show_photo(&mut self) {
        if self.is_live() {
            self.viewport.player.error = None;
        }
    }

    fn is_live(&self) -> bool {
        matches!(&self.page, Some(super::Load::Ready(page))
            if matches!(page.inspection(), Some(Inspection::Image(_))))
    }

    /// Show where a video that does not play stands.
    fn find_picture(&mut self, at: Duration, cx: &mut Context<Self>) {
        let Some(Track::Video(video)) = self.track() else {
            return;
        };
        if at.is_zero() {
            self.show_picture(None, cx);
            self.show_photo();
            return;
        }
        let picture = video.picture(at, &self.viewport.player.stage, cx);
        self.viewport.player.search = Some(cx.spawn(async move |this, cx| {
            if let Ok(Some(picture)) = picture.await {
                let _ = this.update(cx, |views, cx| views.show_picture(Some(picture), cx));
            }
        }));
    }

    fn sound_step(&self) -> Duration {
        if self.is_live() { LIVE_STEP } else { STEP }
    }

    fn step_sound(&mut self, back: bool, cx: &mut Context<Self>) {
        if self.track().and_then(Track::length).is_none() {
            return;
        }
        let at = self.viewport.player.position();
        let step = self.sound_step();
        let to = if back {
            at.saturating_sub(step)
        } else {
            at + step
        };
        self.seek_sound(to, cx);
    }

    fn player_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers != Modifiers::default() {
            return;
        }
        match event.keystroke.key.as_str() {
            "space" if event.is_held => {}
            "space" => self.toggle_sound(cx),
            "left" => self.step_sound(true, cx),
            "right" => self.step_sound(false, cx),
            "home" => self.seek_sound(Duration::ZERO, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Space plays a Live Photo.
    pub(super) fn photo_key(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let stroke = &event.keystroke;
        if stroke.key == "space"
            && stroke.modifiers == Modifiers::default()
            && !event.is_held
            && self.track().is_some()
        {
            self.toggle_sound(cx);
            cx.stop_propagation();
        }
    }

    pub(super) fn live_button(ui: UiColors, cx: &Context<Self>) -> Stateful<Div> {
        crate::button::button("live-photo", tr("Live Photo"))
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .h(px(24.))
            .px_2()
            .rounded_md()
            .hover(move |s| s.bg(rgb(ui.hover)))
            .aria_keyshortcuts("Space")
            .child(crate::icon!("play", 14.))
            .child(tr("Live Photo"))
            .on_click(cx.listener(|views, _, w, cx| {
                // The controls of the player take the place of this button.
                w.focus(&views.editor_focus, cx);
                views.start_sound(cx);
            }))
    }

    /// The button, the slider and the times.
    fn controls(&self, length: Option<Duration>, ui: UiColors, cx: &Context<Self>) -> Div {
        let player = &self.viewport.player;
        let at = player.held.unwrap_or_else(|| player.position());
        let at = at.min(length.unwrap_or(Duration::MAX));
        let mut times = clock_face(at);
        if let Some(length) = length {
            times.push_str(" / ");
            times.push_str(&clock_face(length));
        }
        let (label, icon) = if player.playing.is_some() {
            ("Pause", crate::icon!("pause", 18.))
        } else {
            ("Play", crate::icon!("play", 18.))
        };
        // The label changes, but the button keeps the keyboard.
        let button = crate::button::button("play-sound", tr(label))
            .size(px(36.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(rgb(ui.accent))
            .text_color(rgb(ui.on_accent))
            .hover(move |s| s.bg(rgb(ui.accent_hover)))
            .tooltip(tip(tr(label)))
            .aria_keyshortcuts("Space")
            .child(icon)
            .on_click(cx.listener(|views, event: &ClickEvent, _, cx| {
                // The first press of a double-click was on the button of the photo.
                if !views.is_live() || event.click_count() < 2 {
                    views.toggle_sound(cx);
                }
            }));
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(button)
            .child(self.slider(at, length, &times, ui, cx))
            .child(div().flex_none().child(times))
    }

    /// The pane around a player, with its keys.
    fn player_pane(cx: &Context<Self>) -> Div {
        div()
            .size_full()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|views, _, w, cx| w.focus(&views.editor_focus, cx)),
            )
            .on_key_down(cx.listener(Self::player_key))
            .flex()
    }

    pub(super) fn player(&self, sound: &Sound, ui: UiColors, cx: &Context<Self>) -> AnyElement {
        Self::player_pane(cx)
            .p_4()
            .items_center()
            .justify_center()
            .child(
                div()
                    .relative()
                    .w_full()
                    .max_w(px(440.))
                    .child(self.controls(sound.facts.length, ui, cx))
                    .children(self.viewport.player.error.clone().map(|error| {
                        // The button stays under the mouse.
                        div()
                            .absolute()
                            .top_full()
                            .left_0()
                            .right_0()
                            .pt_2()
                            .whitespace_normal()
                            .text_color(rgb(ui.error))
                            .child(crate::speech::news(error))
                    })),
            )
            .into_any_element()
    }

    pub(super) fn video(
        &self,
        video: &Video,
        first: &Picture,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> AnyElement {
        let controls = self.controls(video.length, ui, cx);
        self.pictures(video, first, video.shown(), controls, ui, cx)
    }

    /// The video of a Live Photo in the place of the photo.
    pub(super) fn live_photo(
        &self,
        video: &Video,
        photo: &Picture,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> AnyElement {
        let back = tool("Image", crate::icon!("image", 16.), ui).on_click(cx.listener(
            |views, _, w, cx| {
                w.focus(&views.editor_focus, cx);
                views.close_player(cx);
                cx.notify();
            },
        ));
        // The toolbar has a button of this name too, and each needs its own ID.
        let back = div().id("back-to-photo").child(back);
        let controls = self.controls(video.length, ui, cx).child(back);
        let size = photo.size().unwrap_or(video.shown());
        self.pictures(video, photo, size, controls, ui, cx)
    }

    /// `size` is what the zoom buttons work with.
    fn pictures(
        &self,
        video: &Video,
        first: &Picture,
        size: Size<f32>,
        controls: Div,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> AnyElement {
        let player = &self.viewport.player;
        // The button below stays under the mouse.
        let error = player.error.clone().map(|error| {
            div()
                .flex_none()
                .px_3()
                .pt_1()
                .text_center()
                .whitespace_normal()
                .text_color(rgb(ui.error))
                .child(crate::speech::news(error))
        });
        // The first one can be a photo with another shape.
        let picture = match player.picture.clone() {
            Some(picture) => Some((picture, video.shown())),
            None => first.still().map(|picture| (picture, size)),
        };
        let screen = div()
            .id("video")
            .absolute()
            .size_full()
            .children(picture.map(|(picture, shape)| self.screen(video, shape, picture)))
            .child(image::hand(&self.viewport.scroll))
            .on_click(cx.listener(|views, event: &ClickEvent, _, cx| {
                let ClickEvent::Mouse(mouse) = event else {
                    return;
                };
                // The hand moved an enlarged picture.
                let moved = mouse.up.position - mouse.down.position;
                if moved.x.abs().max(moved.y.abs()) < CLICK {
                    views.toggle_sound(cx);
                }
            }));
        Self::player_pane(cx)
            .flex_col()
            .children(error)
            .child(image::frame(
                &self.viewport,
                |views: &mut Views| &mut views.viewport,
                size,
                controls.min_w(px(230.)),
                screen,
                cx,
            ))
            .into_any_element()
    }

    /// Paints one picture and tells the player that somebody sees it.
    fn screen(
        &self,
        video: &Video,
        shape: Size<f32>,
        picture: Arc<RenderImage>,
    ) -> impl IntoElement + use<> {
        let (stage, seen) = (
            self.viewport.player.stage.clone(),
            self.viewport.player.seen.clone(),
        );
        let shown = video.shown();
        canvas(
            move |bounds, w, _| {
                stage.show(drawn(fit(shown, bounds), w));
                seen.set(Some((Instant::now(), 0)));
                fit(shape, bounds)
            },
            move |bounds, area, w, _| {
                let _ = w.paint_image(bounds, area, Default::default(), picture, 0, false);
            },
        )
        .absolute()
        .size_full()
    }

    fn slider(
        &self,
        at: Duration,
        length: Option<Duration>,
        times: &str,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let part = length.map_or(0., |end| at.as_secs_f32() / end.as_secs_f32().max(0.001));
        let bounds = self.viewport.player.slider.clone();
        let views = cx.weak_entity();
        let step = |back| {
            let step = cx.listener(move |views: &mut Self, (): &(), _, cx| {
                views.step_sound(back, cx);
            });
            move |_: Option<&ActionData>, w: &mut Window, cx: &mut App| step(&(), w, cx)
        };
        let set = cx.listener(|views, to: &f64, _, cx| {
            if let Ok(to) = Duration::try_from_secs_f64(*to) {
                views.seek_sound(to, cx);
            }
        });
        div()
            .id("sound-position")
            // Readers announce it, and the keys of the pane work from here.
            .track_focus(&self.editor_focus)
            .role(Role::Slider)
            .aria_label(tr("Position"))
            .aria_value(times.to_owned())
            .aria_numeric_value(at.as_secs_f64())
            .aria_min_numeric_value(0.)
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(24.))
            .flex()
            .items_center()
            .map(|slider| match length {
                // It cannot show where the sound is, but it keeps the keyboard.
                None => crate::button::disabled(slider).opacity(0.35),
                Some(length) => slider
                    .aria_max_numeric_value(length.as_secs_f64())
                    .aria_numeric_value_step(self.sound_step().as_secs_f64())
                    .on_a11y_action(Action::Decrement, step(true))
                    .on_a11y_action(Action::Increment, step(false))
                    .on_a11y_action(Action::SetValue, move |data, w, cx| {
                        if let Some(ActionData::NumericValue(to)) = data {
                            set(to, w, cx);
                        }
                    })
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|views, e: &MouseDownEvent, _, cx| {
                            views.hold_sound(e.position.x, cx);
                        }),
                    ),
            })
            .child(
                div()
                    .w_full()
                    .h(px(6.))
                    .rounded_full()
                    .bg(rgb(ui.border))
                    .child(
                        div()
                            .h_full()
                            .w(relative(part))
                            .rounded_full()
                            .bg(rgb(ui.accent)),
                    ),
            )
            .child(
                canvas(
                    move |new, _, _| bounds.set(new),
                    move |_, (), w, _| follow_pointer(&views, w),
                )
                .absolute()
                .inset_0(),
            )
    }

    fn hold_sound(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let Some(length) = self.track().and_then(Track::length) else {
            return;
        };
        let to = self.viewport.player.time_at(x, length);
        self.viewport.player.held = Some(to);
        cx.notify();
    }

    fn release_sound(&mut self, cx: &mut Context<Self>) {
        if let Some(to) = self.viewport.player.held.take() {
            self.seek_sound(to, cx);
        }
    }
}

/// The pointer may leave the slider while the user holds it. Waiting for the
/// press would lose moves that come before the next frame.
fn follow_pointer(views: &WeakEntity<Views>, w: &mut Window) {
    let held = views.clone();
    w.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
        if phase == DispatchPhase::Bubble {
            let _ = held.update(cx, |views, cx| {
                if views.viewport.player.held.is_none() {
                    return;
                }
                if e.pressed_button == Some(MouseButton::Left) {
                    views.hold_sound(e.position.x, cx);
                } else {
                    // The button went up outside the window.
                    views.release_sound(cx);
                }
            });
        }
    });
    let views = views.clone();
    w.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Bubble && e.button == MouseButton::Left {
            let _ = views.update(cx, |views, cx| views.release_sound(cx));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing() -> Player {
        Player {
            playing: Some(Task::ready(())),
            ..Default::default()
        }
    }

    #[test]
    fn a_video_of_chat_plays_only_soon_and_while_the_user_is_there() {
        let click = Instant::now();
        let after = |ms| click + Duration::from_millis(ms);
        assert!(plays(Some(click), click, click, true));
        assert!(plays(Some(click), click, after(2000), true));
        assert!(!plays(Some(click), click, after(2001), true));
        // Another window, pane or document.
        assert!(!plays(Some(click), click, after(9), false));
        // The user pressed another video or did something else.
        assert!(!plays(Some(after(5)), click, after(9), true));
        assert!(!plays(None, click, after(9), true));
    }

    #[test]
    fn a_late_answer_stops_only_the_playback_it_waited_for() {
        let mut player = playing();
        let clock = player.clock.clone();
        player.give_up(&clock);
        assert!(player.playing.is_none());
        player.move_to(Duration::from_secs(2));
        player.playing = Some(Task::ready(()));
        player.give_up(&clock);
        assert!(player.playing.is_some());
    }

    #[test]
    fn a_start_is_answered_by_its_own_playback_only() {
        let from = Duration::from_secs(1);
        let mut player = playing();
        player.move_to(from);
        let clock = player.clock.clone();
        let answer = |player: &Player, shown| player.answer(&clock, from, shown);
        assert!(!answer(&player, Ok(())).unwrap());
        // The Editor shows another document, idle or with an error of its own.
        let mut other = Player::default();
        let away = || Err(failed("away"));
        assert_eq!(answer(&other, away()).unwrap_err().to_string(), "away");
        other.error = Some("its own".into());
        assert_eq!(answer(&other, away()).unwrap_err().to_string(), "away");
        // Somebody paused it, or it failed.
        player.pause();
        assert!(answer(&player, Ok(())).unwrap());
        player.error = Some("no sound".into());
        assert!(answer(&player, Ok(())).is_err());
        // It played before the switch.
        let heard = Arc::new(Clock::new(from + STEP));
        assert!(other.answer(&heard, from, away()).unwrap());
    }

    #[test]
    fn the_end_leaves_the_slider_in_the_hand() {
        let mut player = playing();
        player.held = Some(Duration::from_secs(3));
        player.end();
        player.move_to(Duration::ZERO);
        assert_eq!(player.held, Some(Duration::from_secs(3)));
        // The slider of a Live Photo stays until it is let go.
        assert!(player.playing.is_none() && player.moving());
        player.pause();
        assert!(!player.moving());
    }
}
