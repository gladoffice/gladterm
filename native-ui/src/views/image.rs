//! Decode selected project images on the file loader's background task.
//! Keep pixels with the page so closing it also releases every animation frame.
mod drawing;
mod editor;
mod exif;
mod fonts;
mod glyphs;
pub(super) mod heif;
mod profile;
mod render;
pub(super) use editor::{ImageEditor, Opened};
#[cfg(test)]
pub(super) use exif::tests::sample as sample_exif;
pub(super) use exif::{photo, photographed};
pub(super) use profile::profile_name;
pub(super) use render::Typefaces;

use super::{
    UiColors, Views,
    animation::{self, Playback},
    browser::{tool, tool_icon},
    columns::dimensions,
};
use crate::{
    i18n::{msg, tr},
    platform::preview,
    video::Video,
};
use exif::Tiff;
use gpui::{
    AnyElement, App, Context, CursorStyle, DispatchPhase, Div, HitboxBehavior, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit, RenderImage, ScrollEvent,
    ScrollHandle, Size, Stateful, Task, Window, canvas, div, prelude::*, px,
};
use image::{
    AnimationDecoder, DynamicImage, ExtendedColorType, Frame, ImageDecoder, ImageError,
    ImageFormat, ImageReader, Limits, Rgba, RgbaImage,
    codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder},
    metadata::LoopCount,
};
use resvg::usvg;
use std::{
    cell::Cell,
    collections::VecDeque,
    fs::File,
    hash::{BuildHasher, RandomState},
    io::{BufRead, BufReader, Cursor, Read, Seek, Write},
    num::NonZeroU32,
    panic::resume_unwind,
    rc::Rc,
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

const MAX_FILE: u64 = 32 * 1024 * 1024;
pub(super) const MAX_DECODED: u64 = 128 * 1024 * 1024;
const MAX_SIDE: u32 = 8192;

#[derive(Debug)]
pub(crate) struct Picture(Result<Decoded, Failure>);

#[derive(Debug)]
struct Decoded {
    image: Arc<RenderImage>,
    /// See `edged`.
    edged: Option<Arc<RenderImage>>,
    /// If text follows the theme. Black pixels of `image` are text.
    tint: Option<Arc<Mutex<Tint>>>,
    /// How often an animation plays, unless it never ends.
    rounds: Option<NonZeroU32>,
    /// For people. A page or a sample that was drawn from a file has none.
    format: String,
    /// Before it was shrunk, if that is known.
    original: Option<(u32, u32)>,
    /// A still picture in a format that can be written.
    editable: bool,
}

#[derive(Debug)]
struct Tint {
    /// The last color of the text and the image with it.
    color: u32,
    image: Arc<RenderImage>,
    /// The color that a background task works on.
    next: Option<u32>,
}

impl Tint {
    /// Returns the old image, unless another color is wanted by now.
    fn finish(&mut self, color: u32, image: Arc<RenderImage>) -> Option<Arc<RenderImage>> {
        self.next.take_if(|next| *next == color)?;
        self.color = color;
        Some(std::mem::replace(&mut self.image, image))
    }
}

/// A copy with this color in place of black. A large one takes a while.
fn recolored(image: &RenderImage, color: u32) -> Option<Arc<RenderImage>> {
    let size = image.size(0).map(|side| side.0 as u32);
    let mut bytes = image.as_bytes(0)?.to_vec();
    for pixel in bytes.as_chunks_mut::<4>().0 {
        if pixel[..3] == [0; 3] {
            pixel[..3].copy_from_slice(&color.to_le_bytes()[..3]);
        }
    }
    let pixels = RgbaImage::from_raw(size.width, size.height, bytes)?;
    Some(Arc::new(RenderImage::new([Frame::new(pixels)])))
}

#[derive(Debug)]
pub(crate) enum Failure {
    TooLarge,
    Invalid,
}

impl Decoded {
    /// The image to draw now, and whether a task has to make the one with its
    /// text in this color. The last one stays until then.
    fn inked(&self, color: u32) -> (Arc<RenderImage>, bool) {
        let Some(tint) = &self.tint else {
            return (self.image.clone(), false);
        };
        let mut tint = tint.lock().unwrap();
        let next = (tint.color != color).then_some(color);
        let start = next.is_some() && tint.next != next;
        tint.next = next;
        (tint.image.clone(), start)
    }

    fn change_ink(&self, color: u32, cx: &Context<Views>) {
        let Some(tint) = self.tint.clone() else {
            return;
        };
        let image = self.image.clone();
        let job = cx.background_spawn(async move { recolored(&image, color) });
        cx.spawn(async move |this, cx| {
            let Some(image) = job.await else { return };
            let _ = this.update(cx, |_, cx| {
                let old = tint.lock().unwrap().finish(color, image);
                if let Some(old) = old {
                    cx.drop_image(old, None);
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

impl Failure {
    pub(super) fn message(&self) -> &'static str {
        match self {
            Self::TooLarge => tr("Image too large. Open a smaller image or inspect the source."),
            Self::Invalid => tr("Cannot decode this image. Check the source or open another file."),
        }
    }
}

impl From<ImageError> for Failure {
    fn from(error: ImageError) -> Self {
        match error {
            ImageError::Limits(_) => Self::TooLarge,
            _ => Self::Invalid,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Zoom {
    Width,
    Pane,
    /// Window pixels for each pixel of the picture.
    Scale(f32),
}

pub(super) struct Viewport {
    pub(super) scroll: ScrollHandle,
    pub(super) archive: gpui::UniformListScrollHandle,
    pub(super) page_field: Option<gpui::Entity<crate::chat_view::Draft>>,
    /// Where a Markdown preview was, as an offset in its source.
    pub(super) markdown: usize,
    zoom: Zoom,
    /// The part of a step that Ctrl and a touchpad have made. Files uses it too.
    pub(super) wheel: f32,
    /// The animation that was drawn last, by the number of its picture.
    playback: (usize, Playback),
    /// Waits for its next frame.
    alarm: Option<Task<()>>,
    /// The picture that the graphics chip did not take, by its number.
    refused: Option<usize>,
    pub(super) player: super::player::Player,
    /// The short video that the camera took around a Live Photo.
    pub(super) live: Option<Video>,
    /// Looks for that video. It stays here afterwards, so none looks twice.
    pub(super) search: Option<Task<()>>,
}

impl Viewport {
    /// The photo or its video has another name now.
    pub(super) fn forget_live(&mut self, cx: &mut gpui::App) {
        if self.search.take().is_none() {
            return;
        }
        self.live = None;
        std::mem::take(&mut self.player).drop_picture(cx);
    }
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            scroll: ScrollHandle::new(),
            zoom: Zoom::Pane,
            wheel: 0.,
            archive: Default::default(),
            page_field: None,
            markdown: 0,
            playback: Default::default(),
            alarm: None,
            refused: None,
            player: Default::default(),
            live: None,
            search: None,
        }
    }
}

impl Viewport {
    /// Read a long page of text from its top.
    pub(super) fn start(&mut self, picture: &Picture) {
        if let Ok(decoded) = &picture.0
            && decoded.tint.is_some()
            && picture.size().is_some_and(|size| size.height > size.width)
        {
            self.zoom = Zoom::Width;
        }
    }

    fn scale(&self, zoom: Zoom, picture: Size<f32>) -> f32 {
        let pane = self.scroll.bounds().size.map(f32::from);
        match zoom {
            Zoom::Width => pane.width / picture.width,
            Zoom::Pane => (pane.width / picture.width).min(pane.height / picture.height),
            Zoom::Scale(scale) => scale,
        }
    }

    /// One step larger or smaller. Stop at the original size on the way.
    fn step(&self, larger: bool, original: f32, picture: Size<f32>) -> Zoom {
        let now = self.scale(self.zoom, picture);
        let next = now * if larger { 1.25 } else { 0.8 };
        let passed =
            (now - original) * (next - original) < 0. && (now / original - 1.).abs() > 0.001;
        // Keep a large picture visible and let a small one fill the pane.
        let least = (16. / picture.width.max(picture.height)).min(original);
        let most = (self.scale(Zoom::Width, picture) * 4.).max(original * 8.);
        Zoom::Scale(if passed { original } else { next }.clamp(least, most))
    }

    /// `width`, `pane` or a percentage of the original size.
    pub(super) fn show(&mut self, zoom: &str, original: f32, picture: Size<f32>) -> bool {
        let zoom = match zoom {
            "width" => Zoom::Width,
            "pane" => Zoom::Pane,
            percent => match percent.trim_end_matches('%').parse::<f32>() {
                Ok(percent) if (1. ..=6400.).contains(&percent) => {
                    Zoom::Scale(original * percent / 100.)
                }
                _ => return false,
            },
        };
        self.zoom(zoom, picture);
        true
    }

    /// The frame of an animation to draw now.
    fn play(
        &mut self,
        image: &RenderImage,
        rounds: Option<NonZeroU32>,
        w: &Window,
        cx: &Context<impl Sized + 'static>,
    ) -> usize {
        if self.playback.0 != image.id.0 {
            self.playback = (image.id.0, Playback::default());
        }
        let plays = animation::plays(w, cx);
        let (index, next) = (self.playback.1).frame(image, rounds, Instant::now(), plays);
        self.alarm = next.map(|delay| animation::wake(delay, cx));
        index
    }

    fn zoom(&mut self, zoom: Zoom, picture: Size<f32>) {
        let (old, new) = (self.scale(self.zoom, picture), self.scale(zoom, picture));
        let offset = self.scroll.offset();
        let pane = self.scroll.bounds().size;
        // Before the first layout there is nothing to keep in place.
        if old > 0. {
            let keep = |offset, pane, side| px(centered(offset, pane, side, old, new));
            let x = keep(offset.x.into(), pane.width.into(), picture.width);
            let y = if self.zoom == Zoom::Pane && zoom == Zoom::Width {
                // Read a whole page from its top.
                px(0.)
            } else {
                keep(offset.y.into(), pane.height.into(), picture.height)
            };
            self.scroll.set_offset(gpui::point(x, y));
        }
        self.zoom = zoom;
    }
}

/// The offset that keeps what is in the middle of the pane there. A side that is
/// shorter than the pane is centered in it.
fn centered(offset: f32, pane: f32, side: f32, old: f32, new: f32) -> f32 {
    let start = |scale: f32| (pane - side * scale).max(0.) / 2.;
    let middle = (pane / 2. - offset - start(old)) / old;
    pane / 2. - start(new) - middle * new
}

/// Covers the area of a picture, so that the mouse moves one that is larger.
#[track_caller]
pub(super) fn hand(scroll: &ScrollHandle) -> impl IntoElement {
    let caller = gpui::ElementId::CodeLocation(*std::panic::Location::caller());
    let area = scroll.clone();
    let scroll = scroll.clone();
    canvas(
        move |_, w, _| w.insert_hitbox(area.bounds(), HitboxBehavior::Normal),
        move |_, hit, w, cx| {
            // Where the mouse was last while it holds the picture.
            let held = w
                .use_keyed_state(caller, cx, |_, _| Rc::new(Cell::new(None)))
                .read(cx)
                .clone();
            if held.get().is_some() {
                w.set_window_cursor_style(CursorStyle::ClosedHand);
            } else {
                w.set_cursor_style(CursorStyle::OpenHand, &hit);
            }
            let owner = w.current_view();
            let id = hit.id;
            let start = held.clone();
            let end = held.clone();
            w.on_mouse_event(move |e: &MouseDownEvent, phase, w, cx| {
                if phase == DispatchPhase::Bubble
                    && e.button == MouseButton::Left
                    && id.is_hovered(w)
                {
                    start.set(Some(e.position));
                    cx.notify(owner);
                }
            });
            w.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                let Some(last) = held.get() else {
                    return;
                };
                // The button can be released where the window does not see it.
                held.set(e.dragging().then_some(e.position));
                if e.dragging() {
                    let most = scroll.max_offset();
                    let to = scroll.offset() + e.position - last;
                    scroll.set_offset(gpui::point(
                        to.x.clamp(-most.x, px(0.)),
                        to.y.clamp(-most.y, px(0.)),
                    ));
                }
                cx.notify(owner);
            });
            w.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture
                    && e.button == MouseButton::Left
                    && end.take().is_some()
                {
                    cx.notify(owner);
                }
            });
        },
    )
    .absolute()
}

/// Everything that shows a picture has the same scrolling, zooming and footer,
/// where `start` comes first. `access` finds the viewport again after an event.
pub(super) fn frame<T: 'static>(
    viewport: &Viewport,
    access: fn(&mut T) -> &mut Viewport,
    size: Size<f32>,
    start: Div,
    picture: impl IntoElement,
    cx: &Context<T>,
) -> Div {
    let ui = crate::theme::Theme::get(cx).ui();
    let picture = div()
        .relative()
        .flex_none()
        .map(|d| match viewport.zoom {
            Zoom::Width => d.w_full().aspect_ratio(size.width / size.height),
            Zoom::Pane => d.size_full(),
            Zoom::Scale(scale) => d.w(px(size.width * scale)).h(px(size.height * scale)),
        })
        .child(picture);
    let content = div()
        .flex()
        .flex_col()
        .flex_none()
        .items_center()
        .justify_center()
        .map(|d| match viewport.zoom {
            Zoom::Scale(scale) => d.w(px(size.width * scale)).min_w_full(),
            _ => d.w_full(),
        })
        .min_h_full()
        .when(viewport.zoom == Zoom::Pane, |d| d.h_full())
        .child(picture)
        .on_scroll(cx.listener(move |owner: &mut T, e: &ScrollEvent, w, cx| {
            let delta = e.delta.pixel_delta(w.line_height());
            let view = access(owner);
            let offset = view.scroll.offset();
            if e.modifiers.secondary(cx) && delta.y != px(0.) {
                let steps = crate::scrollbar::wheel_steps(&mut view.wheel, e.delta);
                for _ in 0..steps.abs() {
                    let next = view.step(steps > 0, 1. / w.scale_factor(), size);
                    view.zoom(next, size);
                }
            } else if e.modifiers.shift && delta.x == px(0.) {
                (view.scroll).set_offset(gpui::point(offset.x + delta.y, offset.y));
            } else {
                return;
            }
            cx.stop_propagation();
            cx.notify();
        }));
    let zoom = |label, icon, target: fn(&Viewport, f32, Size<f32>) -> Zoom| {
        tool(label, icon, ui).on_click(cx.listener(move |owner: &mut T, _, w, cx| {
            let view = access(owner);
            view.zoom(target(view, 1. / w.scale_factor(), size), size);
            cx.notify();
        }))
    };
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .p_3()
        .gap_2()
        .child(
            div()
                .id("picture-scroll")
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .overflow_scroll()
                .track_scroll(&viewport.scroll)
                .child(content),
        )
        .children(crate::scrollbar::vertical(&viewport.scroll, cx))
        .children(crate::scrollbar::horizontal(&viewport.scroll, cx))
        .child(
            div()
                .flex()
                .flex_none()
                .flex_wrap()
                .items_center()
                .justify_end()
                .gap_1()
                .child(start.flex_1())
                .child(
                    // They stay together below other controls in a narrow pane.
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_end()
                        .gap_1()
                        .child(zoom(
                            "Zoom out",
                            crate::icon!("minus", 16.),
                            |view, original, size| view.step(false, original, size),
                        ))
                        .child(zoom(
                            "Zoom in",
                            crate::icon!("plus", 16.),
                            |view, original, size| view.step(true, original, size),
                        ))
                        .child(zoom(
                            "Original size",
                            div().text_size(px(12.)).child("1:1"),
                            |_, original, _| Zoom::Scale(original),
                        ))
                        .child(zoom(
                            "Fit width",
                            crate::icon!("move-horizontal", 16.),
                            |_, _, _| Zoom::Width,
                        ))
                        .child(zoom(
                            "Fit to pane",
                            crate::icon!("maximize", 16.),
                            |_, _, _| Zoom::Pane,
                        )),
                ),
        )
}

/// The start of the footer: what the picture is, and the button to edit it.
fn about(facts: Div, edit: Stateful<Div>, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        // Without this room, the zoom buttons go below.
        .min_w(px(100.))
        .text_size(crate::theme::pane_text(cx))
        .child(facts.flex_1().min_w_0())
        .child(edit)
}

const EDIT: &str = "Edit picture";

/// Why the edit button is off.
fn not_editable() -> &'static str {
    tr("Only still PNG, JPEG, WebP and BMP pictures can be edited.")
}

impl Picture {
    /// Black text on a clear ground, which gets the color of the theme.
    pub(super) fn text(pixels: RgbaImage) -> Self {
        let mut frames = [Frame::new(pixels)];
        swap_channels(&mut frames);
        let image = Arc::new(RenderImage::new(frames));
        Self(Ok(Decoded {
            tint: Some(Arc::new(Mutex::new(Tint {
                color: 0,
                image: image.clone(),
                next: None,
            }))),
            image,
            edged: None,
            rounds: None,
            format: String::new(),
            original: None,
            editable: false,
        }))
    }

    /// Color the text before it is shown. Not for the thread of the window.
    pub(super) fn ink(&self, color: u32) {
        if let Ok(Decoded {
            tint: Some(tint),
            image,
            ..
        }) = &self.0
            && let Some(image) = recolored(image, color)
        {
            let mut tint = tint.lock().unwrap();
            (tint.color, tint.image) = (color, image);
        }
    }

    /// A still picture that another program decoded.
    pub(super) fn decoded(image: RgbaImage, format: String, original: Option<(u32, u32)>) -> Self {
        let mut frames = vec![Frame::new(image)];
        swap_channels(&mut frames);
        Self(Ok(Decoded {
            edged: edged(&frames),
            image: Arc::new(RenderImage::new(frames)),
            tint: None,
            rounds: None,
            format,
            original,
            editable: false,
        }))
    }

    /// Whether an iPhone stores its Live Photos in this format.
    pub(super) fn can_be_live(&self) -> bool {
        let format = self.0.as_ref().map(|picture| picture.format.as_str());
        matches!(format, Ok("JPG" | "HEIC" | "HEIF"))
    }

    pub(super) fn size(&self) -> Option<Size<f32>> {
        let picture = self.0.as_ref().ok()?;
        Some(picture.image.size(0).map(|side| side.0 as f32))
    }

    /// Its dimensions and format, and the number of frames of an animation.
    pub(super) fn facts(&self) -> (Vec<String>, Option<String>) {
        let Ok(picture) = &self.0 else {
            return Default::default();
        };
        let size = picture.original.map(|(w, h)| dimensions(w, h));
        let frames = picture.image.frame_count();
        (
            size.into_iter().chain([picture.format.clone()]).collect(),
            (frames > 1).then(|| msg("{} frames", &[&frames])),
        )
    }

    /// The pixels, unless they could not be read.
    pub(super) fn still(&self) -> Option<Arc<RenderImage>> {
        Some(self.0.as_ref().ok()?.image.clone())
    }

    /// The pixels to edit.
    pub(super) fn editable(&self) -> Result<Arc<RenderImage>, &'static str> {
        match &self.0 {
            Ok(picture) if picture.editable => Ok(picture.image.clone()),
            Ok(_) => Err(not_editable()),
            Err(error) => Err(error.message()),
        }
    }

    /// `file` is false for a page or frame taken out of another kind of file.
    pub(super) fn render(
        &self,
        views: &Views,
        file: bool,
        ui: UiColors,
        cx: &Context<Views>,
    ) -> AnyElement {
        let viewport = &views.viewport;
        let live = viewport.live.as_ref().filter(|_| file);
        if let Some(video) = live
            && viewport.player.moving()
        {
            return views.live_photo(video, self, ui, cx);
        }
        let picture = match &self.0 {
            Ok(picture) => picture,
            Err(error) => return failed(error),
        };
        let (image, stale) = &picture.inked(ui.text);
        if viewport.refused == Some(image.id.0) {
            return failed(&Failure::TooLarge);
        }
        if *stale {
            picture.change_ink(ui.text, cx);
        }
        let icon = crate::icon!("pencil", 16.);
        let edit = if picture.editable && file {
            tool(EDIT, icon, ui).on_click(cx.listener(|v: &mut Views, _, _, cx| v.edit_picture(cx)))
        } else {
            crate::button::disabled(tool_icon(EDIT, icon, ui))
                .opacity(0.35)
                .tooltip(crate::tabs::tip(not_editable()))
        };
        let facts = div()
            .flex()
            .items_center()
            .children(live.map(|_| Views::live_button(ui, cx)))
            .child(views.facts_line(ui, cx).flex_1().min_w_0());
        frame(
            viewport,
            |views: &mut Views| &mut views.viewport,
            image.size(0).map(|side| side.0 as f32),
            about(facts, edit, cx),
            div()
                .absolute()
                .size_full()
                .child(shown(
                    image.clone(),
                    picture.edged.clone(),
                    picture.rounds,
                    |v| &mut v.viewport,
                    cx,
                ))
                .children(live.map(|video| viewport.player.place(video)))
                .child(hand(&viewport.scroll)),
            cx,
        )
        .into_any_element()
    }

    /// Only the picture, without anything that needs its file.
    pub(super) fn view<T: 'static>(
        &self,
        viewport: &Viewport,
        access: fn(&mut T) -> &mut Viewport,
        cx: &Context<T>,
    ) -> AnyElement {
        let picture = match &self.0 {
            Ok(picture) => picture,
            Err(error) => return failed(error),
        };
        let image = &picture.image;
        if viewport.refused == Some(image.id.0) {
            return failed(&Failure::TooLarge);
        }
        let (facts, frames) = self.facts();
        let facts: Vec<_> = facts.into_iter().chain(frames).collect();
        let start = div()
            .min_w(px(100.))
            .text_size(crate::theme::pane_text(cx))
            .child(crate::speech::text(facts.join("  ·  ")));
        frame(
            viewport,
            access,
            image.size(0).map(|side| side.0 as f32),
            start,
            div()
                .absolute()
                .size_full()
                .child(shown(
                    image.clone(),
                    picture.edged.clone(),
                    picture.rounds,
                    access,
                    cx,
                ))
                .child(hand(&viewport.scroll)),
            cx,
        )
        .into_any_element()
    }

    pub(super) fn too_large() -> Self {
        Self(Err(Failure::TooLarge))
    }
}

fn failed(error: &Failure) -> AnyElement {
    div()
        .p_3()
        .whitespace_normal()
        .child(crate::speech::text(error.message()))
        .into_any_element()
}

/// Small pictures share a texture, and an enlarged one would blend its border with
/// what lies beside it. This copy has its outermost pixels twice.
fn edged(frames: &[Frame]) -> Option<Arc<RenderImage>> {
    let [frame] = frames else { return None };
    let (width, height) = frame.buffer().dimensions();
    if width.max(height) > 512 {
        return None;
    }
    let inside = |at: u32, side: u32| at.saturating_sub(1).min(side - 1);
    let pixels = RgbaImage::from_fn(width + 2, height + 2, |x, y| {
        *frame
            .buffer()
            .get_pixel(inside(x, width), inside(y, height))
    });
    Some(Arc::new(RenderImage::new([Frame::new(pixels)])))
}

/// GPUI's own element draws the window at every refresh of the screen while an
/// animation plays, and it only logs that a picture cannot be drawn.
fn shown<T: 'static>(
    image: Arc<RenderImage>,
    edged: Option<Arc<RenderImage>>,
    rounds: Option<NonZeroU32>,
    access: fn(&mut T) -> &mut Viewport,
    cx: &Context<T>,
) -> impl IntoElement + use<T> {
    let (view, owner) = (cx.entity(), cx.entity());
    let playing = image.clone();
    canvas(
        move |_, w, cx| view.update(cx, |view, cx| access(view).play(&playing, rounds, w, cx)),
        move |bounds, index, w, cx| {
            let area = ObjectFit::Contain.get_bounds(bounds, image.size(index));
            let id = image.id.0;
            let (whole, image) = match edged {
                Some(edged) => {
                    let pixel = area.size.width / image.size(0).width.0 as f32;
                    (area.dilate(pixel), edged)
                }
                None => (area, image),
            };
            let clip = bounds.intersect(&area);
            let drawn = w.paint_image(clip, whole, Default::default(), image, index, false);
            if drawn.is_err() {
                // Some graphics chips take shorter sides than MAX_SIDE. A view
                // cannot ask for another drawing during this one.
                cx.defer(move |cx| {
                    owner.update(cx, |view, cx| {
                        access(view).refused = Some(id);
                        cx.notify();
                    });
                });
            }
        },
    )
    .absolute()
    .size_full()
}

fn raster_format(bytes: &[u8]) -> Option<ImageFormat> {
    use ImageFormat::*;
    match image::guess_format(bytes).ok()? {
        format @ (Png | Jpeg | WebP | Gif | Tiff | Ico) => Some(format),
        // The two-letter BMP magic alone also matches ordinary text.
        Bmp if bytes.get(6..10) == Some(&[0; 4]) => Some(Bmp),
        _ => None,
    }
}

pub(super) fn is_raster(bytes: &[u8]) -> bool {
    raster_format(bytes).is_some()
}

/// Whether a text is a drawing, judged by its start. Everything that shows or
/// measures drawings goes by this.
pub(super) fn is_svg(text: &str) -> bool {
    let mut prefix = text.trim_start_matches('\u{feff}').trim_start();
    loop {
        let rest = if prefix.starts_with("<?") {
            prefix.split_once("?>").map(|(_, rest)| rest)
        } else if prefix.starts_with("<!--") {
            prefix.split_once("-->").map(|(_, rest)| rest)
        } else if let Some(doctype) = prefix.strip_prefix("<!DOCTYPE") {
            after_doctype(doctype)
        } else {
            let end = |c: char| c.is_whitespace() || matches!(c, '>' | '/');
            let root = prefix.strip_prefix('<').and_then(|tag| tag.split_once(end));
            // Some programs write a prefix, as in `<svg:svg>`.
            return root.is_some_and(|(name, _)| {
                let (space, name) = name.split_once(':').unwrap_or(("svg", name));
                name == "svg" && !space.is_empty() && !space.contains(['<', '"', '\''])
            });
        };
        let Some(rest) = rest else {
            return false;
        };
        prefix = rest.trim_start();
    }
}

/// `is_svg` for an open text. The start is enough, unless a long comment or document
/// type can hide the drawing. Only then copy the whole text.
pub(super) fn holds_svg(text: &crop::Rope) -> bool {
    let start: String = text.chunks().take(4).collect();
    let head = start.trim_start_matches('\u{feff}').trim_start();
    is_svg(head)
        || (head.starts_with("<?") || head.starts_with("<!"))
            && (start.len() + 1..=SVG_LIMIT).contains(&text.byte_len())
            && is_svg(&text.to_string())
}

/// What follows a document type. Illustrator defines entities inside its brackets.
fn after_doctype(mut rest: &str) -> Option<&str> {
    let mut inside = false;
    loop {
        rest = &rest[rest.find(['"', '\'', '<', '[', ']', '>'])?..];
        let (start, end) = match rest.as_bytes()[0] {
            b'"' => ("\"", "\""),
            b'\'' => ("'", "'"),
            b'<' if rest.starts_with("<!--") => ("<!--", "-->"),
            b'<' if rest.starts_with("<?") => ("<?", "?>"),
            b'>' if !inside => return Some(&rest[1..]),
            other => {
                inside = other == b'[' || inside && other != b']';
                rest = &rest[1..];
                continue;
            }
        };
        rest = rest[start.len()..].split_once(end)?.1;
    }
}

pub(super) fn load(file: File) -> Picture {
    match read(file) {
        Ok(bytes) => from_bytes(&bytes),
        Err(_) => Picture(Err(Failure::Invalid)),
    }
}

/// The bytes of a file, up to just past the size limit.
pub(super) fn read(file: impl Read) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.take(MAX_FILE + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The bytes of a file, unless it is over the size limit.
pub(super) fn read_small(file: &File) -> std::io::Result<Vec<u8>> {
    if file.metadata()?.len() > MAX_FILE {
        return Err(std::io::ErrorKind::FileTooLarge.into());
    }
    read(file)
}

pub(super) fn from_bytes(bytes: &[u8]) -> Picture {
    Picture(decode(bytes))
}

fn decode(bytes: &[u8]) -> Result<Decoded, Failure> {
    if bytes.len() as u64 > MAX_FILE {
        return Err(Failure::TooLarge);
    }

    let format = raster_format(bytes);
    let (mut frames, rounds, name, original) = if let Some(format) = format {
        let (frames, rounds) = raster(bytes, format, MAX_DECODED)?;
        let first = frames.first().ok_or(Failure::Invalid)?;
        let size = first.buffer().dimensions();
        let name = format.extensions_str()[0].to_uppercase();
        (frames, rounds, name, size)
    } else {
        let (frame, size) = svg(bytes, 1536)?;
        (vec![frame], None, "SVG".into(), whole(size))
    };
    // The layout divides by the height, and an empty image has nothing to show.
    if frames
        .iter()
        .any(|frame| matches!(frame.buffer().dimensions(), (0, _) | (_, 0)))
    {
        return Err(Failure::Invalid);
    }
    swap_channels(&mut frames);
    Ok(Decoded {
        editable: format
            .is_some_and(|format| render::writable(format) && !several_pictures(bytes, format))
            && frames.len() == 1,
        edged: edged(&frames),
        image: Arc::new(RenderImage::new(frames)),
        tint: None,
        rounds,
        format: name,
        original: Some(original),
    })
}

/// Decode a still picture or the first frame of an animation and shrink it to
/// fit a square. A drawing fills the square.
pub(super) fn small(bytes: &[u8], side: u32) -> Result<RgbaImage, Failure> {
    if bytes.len() as u64 > MAX_FILE {
        return Err(Failure::TooLarge);
    }
    let image = if let Some(format) = raster_format(bytes) {
        let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
        reader.limits(limits());
        pixels(reader.into_decoder()?, Some(side), MAX_DECODED)?.into_rgba8()
    } else {
        svg(bytes, side)?.0.into_buffer()
    };
    if matches!(image.dimensions(), (0, _) | (_, 0)) {
        return Err(Failure::Invalid);
    }
    Ok(image)
}

/// What the header of a picture says about it.
pub(super) struct Header {
    /// The size after turning the picture as its camera was held.
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) exif: Option<Vec<u8>>,
    pub(super) profile: Option<Vec<u8>>,
}

/// `profile` also reads the color profile, which lists of files do not need.
pub(super) fn header(mut file: &File, profile: bool) -> Option<Header> {
    if let Some(header) = heif::header(file, profile) {
        return Some(header);
    }
    // Few photos have more than this before their size.
    for limit in [128 * 1024, 1024 * 1024] {
        let mut start = Vec::new();
        file.rewind().ok()?;
        file.take(limit).read_to_end(&mut start).ok()?;
        let format = raster_format(&start)?;
        if format != ImageFormat::Jpeg {
            file.rewind().ok()?;
            return read_header(BufReader::new(file), format, profile);
        }
        // This decoder keeps all of its input, but the header comes first.
        if let Some(header) = read_header(Cursor::new(start), format, profile) {
            return Some(header);
        }
    }
    None
}

fn read_header(input: impl BufRead + Seek, format: ImageFormat, profile: bool) -> Option<Header> {
    let mut reader = ImageReader::with_format(input, format);
    // Report the size of a picture that is too large to show as well.
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_DECODED);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let (mut width, mut height) = decoder.dimensions();
    // The EXIF values 5 to 8 lay a picture on its side.
    if decoder.orientation().is_ok_and(|o| o.to_exif() > 4) {
        (width, height) = (height, width);
    }
    let exif = decoder.exif_metadata().ok().flatten();
    Some(Header {
        width,
        height,
        exif,
        profile: profile
            .then(|| decoder.icc_profile().ok().flatten())
            .flatten(),
    })
}

/// The colors in a file, which a decoder can turn into others.
#[derive(Debug, PartialEq)]
pub(super) struct Colors {
    /// A text of the interface.
    pub(super) name: &'static str,
    /// For each channel.
    pub(super) bits: u16,
    pub(super) alpha: bool,
}

/// None if the header is damaged or does not tell it in a simple way.
pub(super) fn colors(mut file: &File) -> Option<Colors> {
    let mut start = Vec::new();
    file.rewind().ok()?;
    file.take(1024 * 1024).read_to_end(&mut start).ok()?;
    let (name, bits, alpha) = match raster_format(&start)? {
        // The first chunk: its length and name, the size, the depth and the colors.
        ImageFormat::Png => {
            let (name, alpha) = match start.get(25)? {
                0 => ("Grayscale", false),
                2 => ("RGB", false),
                3 => ("Palette", false),
                4 => ("Grayscale", true),
                6 => ("RGB", true),
                _ => return None,
            };
            (name, u16::from(*start.get(24)?), alpha)
        }
        // The frame: the depth, the size and the number of channels.
        ImageFormat::Jpeg => {
            let is_frame =
                |marker| matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc);
            let (_, frame) = segments(&start).find(|(marker, _)| is_frame(*marker))?;
            let name = match frame.get(5)? {
                1 => "Grayscale",
                3 => "RGB",
                4 => "CMYK",
                _ => return None,
            };
            (name, u16::from(frame[0]), false)
        }
        format @ (ImageFormat::Tiff | ImageFormat::WebP) => {
            file.rewind().ok()?;
            let mut reader = ImageReader::with_format(BufReader::new(file), format);
            reader.limits(limits());
            let color = reader.into_decoder().ok()?.original_color_type();
            let channels = u16::from(color.channel_count());
            let (name, plain) = match color {
                ExtendedColorType::Unknown(_) | ExtendedColorType::A8 => return None,
                ExtendedColorType::Cmyk8 | ExtendedColorType::Cmyk16 => ("CMYK", 4),
                _ if channels < 3 => ("Grayscale", 1),
                _ => ("RGB", 3),
            };
            (name, color.bits_per_pixel() / channels, channels > plain)
        }
        _ => return None,
    };
    Some(Colors { name, bits, alpha })
}

/// The parts of a JPEG file before its pixels, each with its marker.
fn segments(bytes: &[u8]) -> impl Iterator<Item = (u8, &[u8])> {
    let mut rest = bytes.get(2..).unwrap_or_default();
    std::iter::from_fn(move || {
        let [0xff, marker, high, low, ..] = *rest else {
            return None;
        };
        // The compressed pixels start here.
        if marker == 0xda {
            return None;
        }
        let length = 2 + usize::from(u16::from_be_bytes([high, low]));
        let (segment, next) = rest.split_at_checked(length)?;
        rest = next;
        Some((marker, segment.get(4..)?))
    })
}

/// The size that a drawing gives itself.
pub(super) fn svg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let text = std::str::from_utf8(bytes).ok()?;
    check(text, false).ok()?;
    let size = with_stack(STACK, || parse(text, None).map(|tree| tree.size())).ok()?;
    Some(whole(size))
}

fn whole(size: usvg::Size) -> (u32, u32) {
    (size.width().round() as u32, size.height().round() as u32)
}

/// Whether the viewer can show this picture, judged by its header.
pub(crate) fn fits(path: &std::path::Path) -> bool {
    path.metadata().is_ok_and(|info| info.len() <= MAX_FILE)
        && image::image_dimensions(path).is_ok_and(|(width, height)| within_limits(width, height))
}

fn within_limits(width: u32, height: u32) -> bool {
    width.max(height) <= MAX_SIDE && u64::from(width) * u64::from(height) * 4 <= MAX_DECODED
}

/// The size of a photo after shrinking it to fit a square, or to the limits.
fn fitted(width: u32, height: u32, side: Option<u32>) -> (u32, u32) {
    let (w, h) = (f64::from(width), f64::from(height));
    let side = f64::from(side.unwrap_or(MAX_SIDE)) / w.max(h);
    let memory = (MAX_DECODED as f64 / (w * h * 4.)).sqrt();
    let scale = side.min(memory).min(1.);
    let shrunk = |length: f64| ((length * scale).round() as u32).max(1);
    (shrunk(w), shrunk(h))
}

/// RenderImage expects straight-alpha BGRA, including SVG output.
pub(crate) fn swap_channels(frames: &mut [Frame]) {
    for frame in frames {
        for pixel in frame.buffer_mut().pixels_mut() {
            pixel.0.swap(0, 2);
        }
    }
}

/// The frames of a picture, and how often they play unless they never end.
pub(crate) type Frames = (Vec<Frame>, Option<NonZeroU32>);

/// Decode a raster image into at most this many bytes, or nothing if it is not
/// one.
pub(crate) fn frames(bytes: &[u8], most: u64) -> Option<Result<Frames, Failure>> {
    raster_format(bytes).map(|format| raster(bytes, format, most))
}

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_DECODED);
    limits
}

fn raster(bytes: &[u8], format: ImageFormat, most: u64) -> Result<Frames, Failure> {
    let input = Cursor::new(bytes);
    match format {
        ImageFormat::Gif => {
            let mut decoder = GifDecoder::new(input)?;
            decoder.set_limits(limits())?;
            // This format counts the repetitions after the first round.
            let (frames, repeats) = animation(decoder, most)?;
            Ok((frames, repeats.map(|n| n.saturating_add(1))))
        }
        ImageFormat::WebP => {
            let mut decoder = WebPDecoder::new(input)?;
            decoder.set_limits(limits())?;
            if decoder.has_animation() {
                decoder.set_background_color(Rgba([0; 4]))?;
                animation(decoder, most)
            } else {
                still(decoder, most)
            }
        }
        _ => {
            let mut reader = ImageReader::with_format(input, format);
            reader.limits(limits());
            still(reader.into_decoder()?, most)
        }
    }
}

/// Whether a file has more pictures than the one its decoder returns. Saving
/// would drop them.
fn several_pictures(bytes: &[u8], format: ImageFormat) -> bool {
    match format {
        ImageFormat::Png => PngDecoder::new(Cursor::new(bytes))
            .and_then(|decoder| decoder.is_apng())
            .unwrap_or(false),
        ImageFormat::Jpeg => multi_frame_jpeg(bytes).unwrap_or(false),
        _ => false,
    }
}

/// Look for a stereo pair, panorama or multi-angle picture in the index of the
/// Multi-Picture Format. Previews and gain maps only accompany a single picture.
fn multi_frame_jpeg(bytes: &[u8]) -> Option<bool> {
    let index = segments(bytes).find_map(|(marker, data)| {
        let index = data.strip_prefix(b"MPF\0");
        index.filter(|_| marker == 0xe2)
    })?;
    let index = Tiff::new(index);
    let entry = index.entry(index.long(4)? as usize, 0xb002)?;
    let (size, start) = (index.long(entry + 4)?, index.long(entry + 8)? as usize);
    let mut kinds = (0..size as usize / 16).map_while(|i| index.long(start + 16 * i));
    Some(kinds.any(|kind| (kind >> 16) & 0xff == 2))
}

fn still(decoder: impl ImageDecoder, most: u64) -> Result<Frames, Failure> {
    let image = pixels(decoder, None, most)?;
    Ok((vec![Frame::new(image.into_rgba8())], None))
}

/// Decode one picture the right way up, no larger than a square if given.
fn pixels(
    mut decoder: impl ImageDecoder,
    side: Option<u32>,
    most: u64,
) -> Result<DynamicImage, Failure> {
    let (width, height) = decoder.dimensions();
    if decoder
        .total_bytes()
        .max(u64::from(width) * u64::from(height) * 4)
        > most
    {
        return Err(Failure::TooLarge);
    }
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    if let Some(side) = side
        && width.max(height) > side
    {
        image = image.thumbnail(side, side);
    }
    image.apply_orientation(orientation);
    Ok(image)
}

fn animation<'a>(
    decoder: impl AnimationDecoder<'a> + ImageDecoder,
    most: u64,
) -> Result<Frames, Failure> {
    // Composited frames each occupy the entire canvas, even for small GIF deltas.
    let (width, height) = decoder.dimensions();
    let size = u64::from(width) * u64::from(height) * 4;
    if size > most {
        return Err(Failure::TooLarge);
    }
    let rounds = match decoder.loop_count() {
        LoopCount::Infinite => None,
        LoopCount::Finite(rounds) => Some(rounds),
    };
    let mut frames = Vec::new();
    for frame in decoder.into_frames() {
        if frames.len() == 2048 || (frames.len() as u64 + 1) * size > most {
            return Err(Failure::TooLarge);
        }
        frames.push(frame?);
    }
    Ok((frames, rounds))
}

/// Make the desktop only read an SVG from its standard input.
pub(crate) const CHECK_SVG: &str = "--check-svg";

/// Comes before a drawing whose text matters. No SVG starts with it.
const WITH_FONTS: &str = "fonts\n";

pub(crate) fn check_svg() -> anyhow::Result<()> {
    // Report only that reading ends. The window explains what is wrong.
    let input = std::io::read_to_string(std::io::stdin())?;
    let (fonts, text) = match input.strip_prefix(WITH_FONTS) {
        Some(text) => (fonts_for(text), text),
        None => (None, &*input),
    };
    // The window has more, so it can read and draw whatever passes here.
    let _ = with_stack(STACK / 8, || parse(text, fonts).map(drop));
    Ok(())
}

/// Definitions that refer to each other can keep the parser busy for minutes,
/// and nothing can interrupt it. Read such a drawing in a helper process first,
/// which ends after a few seconds. Long style sheets and texts are slow as well.
pub(super) fn check(text: &str, with_fonts: bool) -> Result<(), Failure> {
    let has = |parts: &[&str]| parts.iter().any(|part| text.contains(part));
    let parts = [
        "pattern", "mask", "marker", "clipPath", "filter", "<!ENTITY", "href",
    ];
    // Style sheets can take much memory or time, whatever their length.
    let styled = || {
        let options = roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        };
        has(&["style"])
            && roxmltree::Document::parse_with_options(text, options)
                .is_ok_and(|document| crate::svg::styles(&document).is_none())
    };
    if !has(&parts) && !(text.len() > 64 * 1024 && has(&["style", "<text"])) && !styled() {
        return Ok(());
    }
    let with_fonts = with_fonts && fonts_for(text).is_some();

    // A thumbnail, the size and the page need the same answer. A busy computer
    // can be the reason for a refusal, so forget that one soon.
    type Known = VecDeque<(u64, bool, Instant, bool)>;
    static KNOWN: Mutex<Known> = Mutex::new(VecDeque::new());
    static KEYS: LazyLock<RandomState> = LazyLock::new(RandomState::new);
    let key = KEYS.hash_one(text);
    let known = (KNOWN.lock().unwrap().iter().rev())
        .find(|(other, fonts, at, passed)| {
            *other == key
                && (*fonts || !with_fonts)
                && (*passed || at.elapsed() < Duration::from_secs(60))
        })
        .map(|(.., passed)| *passed);
    if let Some(passed) = known {
        return if passed {
            Ok(())
        } else {
            Err(Failure::TooLarge)
        };
    }

    let run = || {
        let mut file = tempfile::NamedTempFile::new()?;
        if with_fonts {
            // `fonts_for` loaded the fonts here, so the helper finds them in the
            // cache of the system and spends its time on the drawing.
            file.write_all(WITH_FONTS.as_bytes())?;
        }
        file.write_all(text.as_bytes())?;
        let args: &[&str] = if cfg!(test) {
            &["views::image::tests::svg_helper", "--exact", "--ignored"]
        } else {
            &[CHECK_SVG]
        };
        preview::run(file.as_file(), preview::itself()?, args, 4096)
    };
    use std::io::ErrorKind::{Interrupted, InvalidData, OutOfMemory, TimedOut};
    let result = match run() {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == Interrupted => return Err(Failure::TooLarge),
        Err(e) if matches!(e.kind(), InvalidData | OutOfMemory | TimedOut) => {
            Err(Failure::TooLarge)
        }
        // Without the helper, open it as before.
        Err(_) => return Ok(()),
    };
    let mut known = KNOWN.lock().unwrap();
    known.push_back((key, with_fonts, Instant::now(), result.is_ok()));
    if known.len() > 256 {
        known.pop_front();
    }
    result
}

/// Enough for all levels that a drawing can have. Threads in the background
/// have 2 MiB, or 512 KiB on macOS, and an overflow would end the program.
const STACK: usize = 64 * 1024 * 1024;

fn with_stack<T: Send>(
    size: usize,
    job: impl FnOnce() -> Result<T, Failure> + Send,
) -> Result<T, Failure> {
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().stack_size(size);
        let thread = thread
            .spawn_scoped(scope, job)
            .map_err(|_| Failure::TooLarge)?;
        thread.join().unwrap_or_else(|e| resume_unwind(e))
    })
}

pub(super) const SVG_LIMIT: usize = 4 * 1024 * 1024;

pub(super) fn from_svg(text: &crop::Rope) -> Picture {
    if text.byte_len() > SVG_LIMIT {
        return Picture(Err(Failure::TooLarge));
    }
    from_bytes(text.to_string().as_bytes())
}

fn svg(bytes: &[u8], side: u32) -> Result<(Frame, usvg::Size), Failure> {
    if bytes.len() > SVG_LIMIT {
        return Err(Failure::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| Failure::Invalid)?;
    if !is_svg(text) {
        return Err(Failure::Invalid);
    }
    check(text, true)?;
    draw(text, fonts_for(text), |size| {
        side as f32 / size.width().max(size.height())
    })
}

pub(super) fn fonts_for(text: &str) -> Option<Arc<usvg::fontdb::Database>> {
    text.contains("<text").then(fonts)
}

pub(crate) fn fonts() -> Arc<usvg::fontdb::Database> {
    static FONTS: LazyLock<Arc<usvg::fontdb::Database>> = LazyLock::new(|| {
        let mut db = usvg::fontdb::Database::new();
        db.load_system_fonts();
        Arc::new(db)
    });
    FONTS.clone()
}

fn parse(text: &str, fonts: Option<Arc<usvg::fontdb::Database>>) -> Result<usvg::Tree, Failure> {
    let mut options = usvg::Options {
        // Never resolve paths supplied by a project or run a second, unbounded
        // decoder for images embedded in a data URI.
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _| None),
            resolve_data: Box::new(|_, _, _| None),
        },
        ..Default::default()
    };
    if let Some(fonts) = fonts {
        options.fontdb = fonts;
    }
    let xml = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let document =
        roxmltree::Document::parse_with_options(text, xml).map_err(|_| Failure::Invalid)?;
    let extent = crate::svg::Extent {
        levels: 100,
        elements: u64::MAX,
        // `check` reads these with a smaller stack first.
        strict: false,
    };
    if !extent.holds(&document) {
        return Err(Failure::TooLarge);
    }
    usvg::Tree::from_xmltree(&document, &options).map_err(|_| Failure::Invalid)
}

/// Draw an SVG at the scale chosen for its own size, or at half of it if that
/// takes too much. A large shadow on a sharp screen needs hundreds of MB.
pub(super) fn draw(
    text: &str,
    fonts: Option<Arc<usvg::fontdb::Database>>,
    scale: impl FnOnce(usvg::Size) -> f32 + Send,
) -> Result<(Frame, usvg::Size), Failure> {
    with_stack(STACK, || draw_here(text, fonts, scale))
}

fn draw_here(
    text: &str,
    fonts: Option<Arc<usvg::fontdb::Database>>,
    scale: impl FnOnce(usvg::Size) -> f32,
) -> Result<(Frame, usvg::Size), Failure> {
    let tree = parse(text, fonts)?;
    let size = tree.size();
    let scale = scale(size);
    size.scale_by(scale).ok_or(Failure::Invalid)?;
    let pixmap = [scale, scale / 2.]
        .into_iter()
        .find_map(|scale| {
            let output = size.scale_by(scale)?.to_int_size();
            let transform = usvg::Transform::from_scale(scale, scale);
            crate::svg::draw(&tree, transform, (output.width(), output.height()))
        })
        .ok_or(Failure::TooLarge)?;
    let (w, h) = (pixmap.width(), pixmap.height());
    let pixels = RgbaImage::from_raw(w, h, pixmap.take_demultiplied()).ok_or(Failure::Invalid)?;
    Ok((Frame::new(pixels), size))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::data::{View, load_view};
    use image::RgbImage;
    use std::{fs, path::Path};

    fn open(path: &Path) -> Picture {
        let doc = load_view(path.parent().unwrap(), Some(path), View::Code).unwrap();
        let Some(super::super::inspection::Inspection::Image(pic)) = doc.inspection else {
            panic!("missing image")
        };
        pic
    }

    #[test]
    fn colors_are_those_of_the_file_and_not_of_the_decoder() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("picture");
        let of = |bytes: &[u8]| {
            fs::write(&path, bytes).unwrap();
            colors(&File::open(&path).unwrap())
        };
        let expect = |name, bits, alpha| Some(Colors { name, bits, alpha });
        for (color, depth, expected) in [
            (
                png::ColorType::Grayscale,
                png::BitDepth::One,
                expect("Grayscale", 1, false),
            ),
            (
                png::ColorType::Indexed,
                png::BitDepth::Four,
                expect("Palette", 4, false),
            ),
            (
                png::ColorType::Rgba,
                png::BitDepth::Sixteen,
                expect("RGB", 16, true),
            ),
        ] {
            let mut bytes = Vec::new();
            let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
            encoder.set_color(color);
            encoder.set_depth(depth);
            encoder.set_palette(&[0; 3][..]);
            let mut writer = encoder.write_header().unwrap();
            let row = if color == png::ColorType::Rgba { 8 } else { 1 };
            writer.write_image_data(&vec![0; row]).unwrap();
            writer.finish().unwrap();
            assert_eq!(of(&bytes), expected);
            assert_eq!(of(&bytes[..20]), None);
        }
        // Only the start of a frame with four channels.
        let frame = b"\xff\xd8\xff\xe0\0\x04ab\xff\xc0\0\x08\x08\0\x01\0\x01\x04";
        assert_eq!(of(frame), expect("CMYK", 8, false));
        for length in 0..frame.len() {
            assert_eq!(of(&frame[..length]), None);
        }
        assert_eq!(of(b"\xff\xd8\xff\xc0\0\0"), None);
    }

    #[test]
    fn opening_images_by_content_preserves_color_and_dimensions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photo");
        for format in [
            ImageFormat::Png,
            ImageFormat::WebP,
            ImageFormat::Jpeg,
            ImageFormat::Bmp,
            ImageFormat::Tiff,
            ImageFormat::Ico,
        ] {
            DynamicImage::from(RgbaImage::from_pixel(8, 4, Rgba([240, 40, 100, 255])))
                .save_with_format(&path, format)
                .unwrap();
            let picture = open(&path);
            let name = format.extensions_str()[0].to_uppercase();
            assert_eq!(picture.facts(), (vec!["8 × 4".into(), name], None));
            let Decoded { image, .. } = picture.0.unwrap();
            let bgra = image.as_bytes(0).unwrap();
            assert!(
                bgra[0].abs_diff(100) < 4 && bgra[2].abs_diff(240) < 4,
                "{format:?}"
            );
        }
        assert!(!is_raster(b"BMP format"));
    }

    #[test]
    fn files_with_several_pictures_open_but_cannot_be_edited() {
        let file = |format| {
            let mut out = Cursor::new(Vec::new());
            DynamicImage::from(RgbImage::new(8, 4))
                .write_to(&mut out, format)
                .unwrap();
            out.into_inner()
        };
        let editable = |bytes: &[u8]| from_bytes(bytes).0.unwrap().editable;
        let png = file(ImageFormat::Png);
        assert!(editable(&png));
        // An animation of two frames, announced after the header.
        let control = b"acTL\0\0\0\x02\0\0\0\0";
        let crc = !control.iter().fold(!0u32, |crc, byte| {
            (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
                (crc >> 1) ^ (0xedb8_8320 * (crc & 1))
            })
        });
        let animated = [
            &png[..33],
            &8u32.to_be_bytes()[..],
            &control[..],
            &crc.to_be_bytes()[..],
            &png[33..],
        ]
        .concat();
        assert!(!editable(&animated));

        let jpeg = file(ImageFormat::Jpeg);
        let pictures = |kinds: [u32; 2]| {
            let mut index = b"MPF\0II\x2a\0\x08\0\0\0\x01\0".to_vec();
            index.extend(b"\x02\xb0\x07\0\x20\0\0\0\x1a\0\0\0\0\0\0\0");
            for kind in kinds {
                index.extend(kind.to_le_bytes());
                index.extend([0; 12]);
            }
            let length = (index.len() as u16 + 2).to_be_bytes();
            [
                &jpeg[..2],
                &[0xff, 0xe2],
                &length[..],
                &index[..],
                &jpeg[2..],
            ]
            .concat()
        };
        // A stereo pair, then a photo with its gain map.
        assert!(!editable(&pictures([0x2002_0002, 0x0002_0002])));
        assert!(editable(&pictures([0x2003_0000, 0])));
        let mut cut = pictures([0x2002_0002, 0x0002_0002]);
        cut.truncate(40);
        assert_eq!(multi_frame_jpeg(&cut), None);
    }

    #[test]
    fn a_gif_plays_once_more_than_it_repeats() {
        use image::codecs::gif::{GifEncoder, Repeat};
        for (repeat, rounds) in [
            (Repeat::Infinite, None),
            (Repeat::Finite(2), NonZeroU32::new(3)),
        ] {
            let mut bytes = Vec::new();
            let mut encoder = GifEncoder::new(&mut bytes);
            encoder.set_repeat(repeat).unwrap();
            for _ in 0..2 {
                encoder
                    .encode_frame(Frame::new(RgbaImage::new(2, 2)))
                    .unwrap();
            }
            drop(encoder);
            let picture = from_bytes(&bytes).0.unwrap();
            assert_eq!((picture.image.frame_count(), picture.rounds), (2, rounds));
        }
    }

    #[test]
    fn text_follows_the_theme_and_color_glyphs_do_not() {
        let mut pixels = RgbaImage::new(3, 1);
        pixels.put_pixel(1, 0, Rgba([0, 0, 0, 90]));
        pixels.put_pixel(2, 0, Rgba([250, 200, 1, 255]));
        let picture = Picture::text(pixels);
        let decoded = picture.0.as_ref().unwrap();
        // The first color is the one of the glyph.
        for [r, g, b] in [[250, 200, 1], [0xf0, 0xf1, 0xf2]] {
            let color = u32::from_be_bytes([0, r, g, b]);
            // Drawing starts one task and keeps the last image meanwhile.
            let (last, start) = decoded.inked(color);
            assert!(start && !decoded.inked(color).1);
            let tint = || decoded.tint.as_ref().unwrap().lock().unwrap();
            assert!(Arc::ptr_eq(&last, &tint().image));
            let image = recolored(&decoded.image, color).unwrap();
            // The result for a color that nobody wants any more is dropped.
            assert!(tint().finish(color + 1, last.clone()).is_none());
            assert!(Arc::ptr_eq(&tint().finish(color, image).unwrap(), &last));
            let (image, start) = decoded.inked(color);
            assert!(!start);
            let expected = [b, g, r, 0, b, g, r, 90, 1, 200, 250, 255];
            assert_eq!(image.as_bytes(0).unwrap(), expected);
        }
        // Loading brings the color along.
        picture.ink(0x0a_0b_0c);
        let (image, start) = decoded.inked(0x0a_0b_0c);
        assert!(!start && image.as_bytes(0).unwrap()[..3] == [0x0c, 0x0b, 0x0a]);
    }

    #[test]
    fn opening_svg_preserves_transparency_and_ignores_linked_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("drawing.svg");
        let linked = dir.path().join("linked.png");
        RgbaImage::from_pixel(2, 2, Rgba([0, 0, 255, 255]))
            .save(&linked)
            .unwrap();
        fs::write(
            &path,
            format!(
                r#"<?xml version="1.0"?>
            <!-- vector -->
            <svg width="2" height="2" xmlns="http://www.w3.org/2000/svg">
              <rect width="1" height="2" fill="red" opacity=".5"/>
              <image width="2" height="2" href="{}"/>
            </svg>"#,
                linked.display()
            ),
        )
        .unwrap();
        let picture = open(&path);
        assert_eq!(picture.facts().0, ["2 × 2", "SVG"]);
        let Decoded { image, .. } = picture.0.unwrap();
        let pixels = image.as_bytes(0).unwrap();
        assert_eq!(&pixels[..3], &[0, 0, 255]);
        assert!(matches!(pixels[3], 127 | 128));
        assert_eq!(pixels.last(), Some(&0));
        assert!(!is_svg("<html><svg></svg></html>"));
    }

    #[test]
    fn a_drawing_can_define_entities_in_its_head() {
        let head = r#"<?xml version="1.0" encoding="utf-8"?>
            <!-- Generator: Adobe Illustrator -->
            <!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd" [
                <!-- It's > or ] -->
                <!ENTITY ns_svg "http://www.w3.org/2000/svg">
                <!ENTITY other "]><html>">
            ]>"#;
        let drawing = format!(r#"{head}<svg xmlns="&ns_svg;" width="2" height="3"/>"#);
        let prefixed = r#"<!DOCTYPE svg><svg:svg xmlns:svg="http://www.w3.org/2000/svg" width="2" height="3"/>"#;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("drawing.svg");
        let comment = format!("<!--{}-->{prefixed}", " long".repeat(4000));
        let entities = "<!ENTITY a 'b'>".repeat(1500);
        let long = drawing.replacen("<!ENTITY", &format!("{entities}<!ENTITY"), 1);
        for text in [&*drawing, prefixed, &comment, &long] {
            assert!(is_svg(text), "{text}");
            fs::write(&path, text).unwrap();
            // Editor, the thumbnail and Properties agree.
            let doc = load_view(dir.path(), Some(&path), View::Code).unwrap();
            let Some(crate::views::inspection::Inspection::Image(picture)) = doc.inspection else {
                panic!("only text: {text}");
            };
            assert_eq!(picture.facts().0, ["2 × 3", "SVG"]);
            assert!(small(text.as_bytes(), 64).is_ok());
            assert_eq!(svg_size(text.as_bytes()), Some((2, 3)));
        }
        for text in [
            &*format!("{head}<html><svg/></html>"),
            "<!DOCTYPE html [ <!ENTITY a '<svg>'> ]><html>",
            "<!DOCTYPE svg [ <!ENTITY a '<svg>'>",
            "<svgs>",
            "<:svg>",
        ] {
            assert!(!is_svg(text), "{text}");
            assert!(small(text.as_bytes(), 64).is_err());
        }
    }

    /// `check` runs this in its helper process, because the test program does
    /// not know the option of the desktop.
    #[test]
    #[ignore = "reads its standard input"]
    fn svg_helper() {
        check_svg().unwrap();
    }

    #[test]
    fn style_sheets_that_grow_end_in_the_helper() {
        let drawing = |sheet: &str| {
            let text = format!(
                "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'>\
                 <style>{sheet}</style><rect class='a' width='8' height='8'/></svg>"
            );
            assert!(text.len() < 64 * 1024);
            from_bytes(text.as_bytes()).0
        };
        assert!(drawing(".a{fill:red}").is_ok());
        // This takes gigabytes, which the helper may not have.
        let list = "a,".repeat(15_000) + "a{" + &"b:c;".repeat(8_000) + "}";
        assert!(matches!(drawing(&list), Err(Failure::TooLarge)));
    }

    #[test]
    fn a_drawing_that_takes_too_long_to_read_ends_and_the_next_one_opens() {
        let head = "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'>";
        let rect = |id| format!("<rect width='8' height='8' fill='url(#p{id})'/>");
        let drawing = |count: usize| {
            let patterns: String = (1..=count)
                .map(|id| {
                    let inside = rect(id + 1).repeat(2);
                    format!("<pattern id='p{id}' width='1' height='1'>{inside}</pattern>")
                })
                .collect();
            let last = count + 1;
            let end =
                format!("<linearGradient id='p{last}'><stop/><stop offset='1'/></linearGradient>");
            from_bytes(format!("{head}{patterns}{end}{}</svg>", rect(1)).as_bytes())
        };
        let start = std::time::Instant::now();
        assert!(matches!(drawing(45).0, Err(Failure::TooLarge)));
        // Far from the hours it would take, also on a busy computer.
        assert!(start.elapsed().as_secs() < 90);
        assert!(drawing(1).0.is_ok());
    }

    #[test]
    fn chains_in_style_sheets_end_in_the_helper_or_fit_the_window() {
        // The depth limit does not see these names.
        let drawing = |count: usize| {
            let rules: String = (0..count)
                .map(|i| format!(".c{i}{{fill:url(#p{})}}", i + 1))
                .collect();
            let patterns: String = (1..=count)
                .map(|i| {
                    format!(
                        "<pattern id='p{i}' width='1' height='1'>\
                         <rect class='c{i}' width='8' height='8'/></pattern>"
                    )
                })
                .collect();
            let text = format!(
                "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'>\
                 <style>{rules}</style>{patterns}<rect class='c0' width='8' height='8'/></svg>"
            );
            from_bytes(text.as_bytes()).0
        };
        let small = std::thread::Builder::new().stack_size(512 * 1024);
        let test = move || {
            assert!(drawing(3).is_ok());
            // Any result is fine as long as this process survives.
            for count in [100, 300, 1000, 3000] {
                let _ = drawing(count);
            }
        };
        small.spawn(test).unwrap().join().unwrap();
    }

    #[test]
    fn a_deep_drawing_is_refused_on_a_small_stack() {
        let drawing = |open: &str, close: &str, count| {
            let (open, close) = (open.repeat(count), close.repeat(count));
            format!(
                "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'>\
                 {open}<rect width='8' height='8'/>{close}</svg>"
            )
        };
        let small = std::thread::Builder::new().stack_size(512 * 1024);
        let test = move || {
            for (open, close) in [("<g opacity='.9'>", "</g>"), ("<text>", "</text>")] {
                for count in [500, 100_000] {
                    let text = drawing(open, close, count);
                    let picture = from_bytes(text.as_bytes()).0;
                    assert!(matches!(picture, Err(Failure::TooLarge)));
                    assert_eq!(svg_size(text.as_bytes()), None);
                }
            }
            let text = drawing("<g opacity='.99'>", "</g>", 90);
            assert!(from_bytes(text.as_bytes()).0.is_ok());
        };
        small.spawn(test).unwrap().join().unwrap();
    }

    #[test]
    fn corrupt_empty_or_oversized_images_remain_available_as_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.gif");
        for header in [
            b"GIF89a".as_slice(),
            b"GIF89a\xff\xff\xff\xff\0\0\0",
            // A complete GIF with one 0 × 0 frame.
            b"GIF89a\0\0\0\0\x80\0\0\0\0\0\xff\xff\xff\x2c\0\0\0\0\0\0\0\0\0\x02\x02\x4c\x01\0\x3b",
        ] {
            fs::write(&path, header).unwrap();
            let doc = load_view(dir.path(), Some(&path), View::Code).unwrap();
            assert!(matches!(
                doc.inspection,
                Some(super::super::inspection::Inspection::Image(Picture(Err(_))))
            ));
            assert_eq!(doc.source.unwrap().bytes, header);
        }
    }
}

#[test]
#[ignore = "run by reader_mutations"]
fn mutate_reader_picture_headers() {
    use crate::platform::mutations::bytes;
    let heic = include_bytes!("../../tests/data/photo.heic");
    bytes(heic, |data| {
        let header = heif::header(Cursor::new(data), true);
        if data == heic {
            let photo = header.as_ref().unwrap();
            assert_eq!((photo.width, photo.height), (100, 120));
        }
        if let Some(header) = header {
            assert!(header.width > 0 && header.height > 0);
            assert!(header.exif.is_none_or(|exif| exif.len() <= 1024 * 1024));
        }
    });
    bytes(&sample_exif(true), |data| {
        let _ = photographed(data);
        assert!(photo(data).len() < 32);
    });
    for format in [
        ImageFormat::Png,
        ImageFormat::Jpeg,
        ImageFormat::WebP,
        ImageFormat::Bmp,
    ] {
        let mut file = Cursor::new(Vec::new());
        DynamicImage::new_rgba8(8, 4)
            .write_to(&mut file, format)
            .unwrap();
        let seed = file.into_inner();
        bytes(&seed, |data| {
            let found =
                raster_format(data).and_then(|kind| read_header(Cursor::new(data), kind, true));
            if data == seed {
                let header = found.unwrap();
                assert_eq!((header.width, header.height), (8, 4));
            }
        });
    }
}
