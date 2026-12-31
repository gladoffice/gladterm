//! An overlay that leaves the scrollable content's layout and wheel routing intact.
use crate::{
    Client,
    theme::{Preferences, Theme},
};
use gpui::{
    Along, App, Axis, Bounds, DispatchPhase, ListState, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, ScrollDelta, ScrollHandle, UniformListScrollHandle,
    WeakEntity, canvas, fill, point, prelude::*, px, rgba, size,
};
use std::{cell::Cell, rc::Rc};

/// How many notches a wheel turned that reports lines. A notch has three. macOS
/// (`mac`) reports the speed instead, as little as a tenth of a line for a slow
/// notch, so each report counts as at least one.
pub fn notches(lines: f32, mac: bool) -> f32 {
    let notches = lines / 3.;
    if mac && lines != 0. {
        notches.signum() * notches.abs().max(1.)
    } else {
        notches
    }
}

/// Whole steps up, or down if negative, for a wheel that does not scroll. A notch
/// is one step. A touchpad and a finer wheel send many small movements, which add
/// up in `rest`.
pub fn wheel_steps(rest: &mut f32, delta: ScrollDelta) -> i32 {
    let moved = match delta {
        ScrollDelta::Pixels(p) => f32::from(p.y) / 32.,
        // A notch has as many lines as somebody chose on Windows, up to billions
        // for a whole screen.
        ScrollDelta::Lines(p) if cfg!(windows) && p.y.abs() >= 1. => p.y.signum(),
        // A fast turn on macOS is still one step.
        ScrollDelta::Lines(p) if cfg!(target_os = "macos") => notches(p.y, true).clamp(-1., 1.),
        // On Linux several notches can arrive as one.
        ScrollDelta::Lines(p) => notches(p.y, false),
    };
    if moved.abs() > 0.99 {
        // A full step ignores what a touchpad left. X11 can report a little less.
        *rest = 0.;
        return moved.clamp(-10., 10.).round() as i32;
    }
    *rest += moved;
    let steps = rest.trunc();
    *rest -= steps;
    steps as i32
}

#[test]
fn a_slow_notch_on_macos_counts_as_a_whole_one() {
    for (lines, mac, other) in [
        (0., 0., 0.),
        (0.1, 1., 0.1 / 3.),
        (-0.1, -1., -0.1 / 3.),
        (1., 1., 1. / 3.),
        (3., 1., 1.),
        (-12., -4., -4.),
    ] {
        assert_eq!(notches(lines, true), mac);
        assert_eq!(notches(lines, false), other);
    }
}

#[test]
fn small_movements_add_up_and_a_notch_is_one_step() {
    let pixels = |y| ScrollDelta::Pixels(point(px(0.), px(y)));
    let lines = |y| ScrollDelta::Lines(point(0., y));
    let mut rest = 0.;
    let taken: Vec<_> = (0..32)
        .map(|_| wheel_steps(&mut rest, pixels(2.)))
        .collect();
    assert_eq!(taken.iter().sum::<i32>(), 2);
    assert_eq!(taken[..15], [0; 15]);
    // Turning around does not step at once.
    assert_eq!(wheel_steps(&mut rest, pixels(30.)), 0);
    assert_eq!(wheel_steps(&mut rest, pixels(-31.)), 0);
    // What a touchpad left does not swallow or double a notch.
    for y in [3., -3., 2.9999] {
        rest = -0.9;
        assert_eq!(wheel_steps(&mut rest, lines(y)), y.signum() as i32);
    }
    let screen = wheel_steps(&mut rest, lines(-(u32::MAX as f32)));
    let ten = wheel_steps(&mut rest, lines(10.));
    if cfg!(target_os = "linux") {
        assert_eq!(wheel_steps(&mut rest, lines(-6.)), -2);
        assert_eq!((screen, ten), (-10, 3));
    } else {
        assert_eq!((screen, ten), (-1, 1));
    }
    if !cfg!(target_os = "macos") {
        // A finer wheel sends an eighth of a notch.
        let eighths = (0..8).map(|_| wheel_steps(&mut rest, lines(0.375)));
        assert_eq!(eighths.sum::<i32>(), 1);
    }
    assert_eq!(wheel_steps(&mut rest, lines(0.)), 0);
}

#[derive(Clone)]
pub enum Area {
    Pixels(ScrollHandle),
    /// The second one shows the part of a list that is wider than its pane.
    Transcript(ListState, Option<ScrollHandle>),
    History {
        client: WeakEntity<Client>,
        history: usize,
        rows: usize,
        offset: usize,
    },
}

impl From<&ScrollHandle> for Area {
    fn from(handle: &ScrollHandle) -> Self {
        Self::Pixels(handle.clone())
    }
}
impl From<&UniformListScrollHandle> for Area {
    fn from(handle: &UniformListScrollHandle) -> Self {
        Self::Pixels(handle.0.borrow().base_handle.clone())
    }
}
pub const CHAT_ROW_HEIGHT: Pixels = px(64.);

impl From<&ListState> for Area {
    fn from(list: &ListState) -> Self {
        Self::Transcript(list.clone(), None)
    }
}
impl From<(&ListState, &ScrollHandle)> for Area {
    fn from((list, pane): (&ListState, &ScrollHandle)) -> Self {
        Self::Transcript(list.clone(), Some(pane.clone()))
    }
}

/// Between the thumb and the edge of its area.
const MARGIN: Pixels = px(2.);
/// The part of the area that takes the mouse.
const BREADTH: Pixels = px(11.);

#[derive(Clone, Copy)]
struct Track {
    axis: Axis,
    rect: Bounds<Pixels>,
    /// Length and start of the thumb along the axis.
    thumb: Pixels,
    start: Pixels,
    position: f32,
    limit: f32,
}

impl Track {
    // All positions run from the start of the document, in rows or pixels.
    fn new(
        axis: Axis,
        bounds: Bounds<Pixels>,
        visible: f32,
        limit: f32,
        position: f32,
    ) -> Option<Self> {
        let length = bounds.size.along(axis) - px(6.);
        // Rounding can leave a part of a pixel to scroll.
        if limit < 1.
            || visible <= 0.
            || length <= px(24.)
            || bounds.size.along(axis.invert()) < px(12.)
        {
            return None;
        }
        let rect = match axis {
            Axis::Vertical => Bounds::new(
                point(bounds.right() - BREADTH, bounds.top() + px(3.)),
                size(BREADTH, length),
            ),
            Axis::Horizontal => Bounds::new(
                point(bounds.left() + px(3.), bounds.bottom() - BREADTH),
                size(length, BREADTH),
            ),
        };
        let thumb = (length * (visible / (visible + limit))).max(px(22.));
        let start = rect.origin.along(axis) + (length - thumb) * (position / limit).clamp(0., 1.);
        Some(Self {
            axis,
            rect,
            thumb,
            start,
            position,
            limit,
        })
    }

    fn target(self, mouse: Pixels, grab: Pixels) -> f32 {
        let room = self.rect.size.along(self.axis) - self.thumb;
        ((mouse - self.rect.origin.along(self.axis) - grab) / room).clamp(0., 1.) * self.limit
    }

    fn drawn(self, breadth: Pixels) -> Bounds<Pixels> {
        let edge = self.rect.bottom_right() - point(breadth + MARGIN, breadth + MARGIN);
        match self.axis {
            Axis::Vertical => Bounds::new(point(edge.x, self.start), size(breadth, self.thumb)),
            Axis::Horizontal => Bounds::new(point(self.start, edge.y), size(self.thumb, breadth)),
        }
    }
}

impl Area {
    /// Only `Pixels` scrolls to the side.
    fn track(&self, axis: Axis, bounds: Bounds<Pixels>) -> Option<Track> {
        match self {
            Self::Pixels(h) => {
                let mut area = h.bounds();
                let visible = area.size.along(axis).into();
                if axis == Axis::Horizontal {
                    // The corner belongs to the vertical bar, if there is one.
                    area.size.width -= BREADTH;
                }
                Track::new(
                    axis,
                    area,
                    visible,
                    h.max_offset().along(axis).into(),
                    (-h.offset().along(axis)).into(),
                )
            }
            Self::Transcript(list, pane) => {
                let b = match pane {
                    Some(pane) => pane.bounds(),
                    None => list.viewport_bounds(),
                };
                Track::new(
                    axis,
                    b,
                    b.size.height.into(),
                    list.max_offset_for_scrollbar().y.into(),
                    (-list.scroll_px_offset_for_scrollbar().y).into(),
                )
            }
            Self::History {
                history,
                rows,
                offset,
                ..
            } => Track::new(
                axis,
                bounds,
                *rows as f32,
                *history as f32,
                history.saturating_sub(*offset) as f32,
            ),
        }
    }

    fn scroll(&self, axis: Axis, target: f32, last: f32, cx: &mut App) {
        match self {
            Self::Pixels(h) => h.set_offset(h.offset().apply_along(axis, |_| -px(target))),
            Self::Transcript(list, _) => {
                // The GPUI pixel range excludes padding. Resume following even if the
                // last message grew or rewrapped while the thumb was being dragged.
                if px(target) >= list.max_offset_for_scrollbar().y {
                    list.set_follow_mode(gpui::FollowMode::Tail);
                } else {
                    list.set_offset_from_scrollbar(point(px(0.), -px(target)));
                }
            }
            Self::History { client, .. } => {
                // A new PTY frame may not yet reflect the previous drag event.
                let delta = last.round() as i32 - target.round() as i32;
                if delta != 0 {
                    let _ = client.update(cx, |c, cx| {
                        if let Err(e) = c.view.scroll(delta) {
                            c.status(e, cx);
                        }
                    });
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Drag {
    grab: f32,
    last: f32,
}

#[track_caller]
pub fn vertical(area: impl Into<Area>, cx: &App) -> Option<gpui::AnyElement> {
    if !cx.global::<Preferences>().vertical_scrollbars {
        return None;
    }
    Some(always(area, cx))
}

/// For content that is wider than its area.
#[track_caller]
pub fn horizontal(handle: &ScrollHandle, cx: &App) -> Option<gpui::AnyElement> {
    if !cx.global::<Preferences>().vertical_scrollbars {
        return None;
    }
    Some(bar(handle.into(), Axis::Horizontal, cx))
}

/// Where the user must notice that there is more, whatever the settings say.
#[track_caller]
pub fn always(area: impl Into<Area>, cx: &App) -> gpui::AnyElement {
    bar(area.into(), Axis::Vertical, cx)
}

#[track_caller]
fn bar(area: Area, axis: Axis, cx: &App) -> gpui::AnyElement {
    // Two bars in one element must not share a drag.
    let caller = gpui::ElementId::CodeLocation(*std::panic::Location::caller());
    let use_grid_bounds = matches!(area, Area::History { .. });
    let ink = Theme::get(cx).ui().muted;
    let previous_width = match &area {
        Area::Transcript(list, _) => list.viewport_bounds().size.width,
        _ => px(0.),
    };
    canvas(
        move |bounds, w, _| {
            // GPUI discards height estimates on the first layout and width changes.
            // Keep measured heights and seed the remaining rows without rendering them.
            if let Area::Transcript(list, _) = &area
                && list.viewport_bounds().size.width != previous_width
                && list.item_count() > 0
            {
                list.clone().with_uniform_item_height(CHAT_ROW_HEIGHT);
                w.request_animation_frame();
            }
            let mut track = area.track(axis, bounds)?;
            // Keep the whole thumb beside the edge that resizes the window.
            let across = axis.invert();
            let free = w.viewport_size().along(across) - crate::tabs::edge_width(w);
            let over = track.rect.bottom_right().along(across) - MARGIN - free;
            track.rect.origin = (track.rect.origin).apply_along(across, |at| at - over.max(px(0.)));
            let hit = w.insert_hitbox(track.rect, gpui::HitboxBehavior::BlockMouseExceptScroll);
            Some((area, track, hit))
        },
        move |_, state, w, cx| {
            let Some((area, track, hit)) = state else {
                return;
            };
            let drag = w
                .use_keyed_state(caller, cx, |_, _| Rc::new(Cell::new(None::<Drag>)))
                .read(cx)
                .clone();
            let id = hit.id;
            let owner = w.current_view();
            let hover = hit.is_hovered(w);
            let active = hover || drag.get().is_some();
            let breadth = px(if active { 8. } else { 4. });
            let thumb = track.drawn(breadth);
            w.paint_quad(
                fill(thumb, rgba((ink << 8) | if active { 0xf0 } else { 0x99 }))
                    .corner_radii(breadth / 2.),
            );
            w.set_cursor_style(gpui::CursorStyle::Arrow, &hit);
            let start = drag.clone();
            let source = area.clone();
            w.on_mouse_event(move |e: &MouseDownEvent, phase, w, cx| {
                if phase != DispatchPhase::Bubble
                    || !id.is_hovered(w)
                    || e.button != MouseButton::Left
                {
                    return;
                }
                w.prevent_default();
                cx.stop_propagation();
                let within = e.position.along(axis) - track.start;
                let mut d = Drag {
                    grab: within / track.thumb,
                    last: track.position,
                };
                if let Area::Transcript(list, _) = &source {
                    list.scrollbar_drag_started();
                }
                if within < px(0.) || within > track.thumb {
                    d.grab = 0.5;
                    d.last = track.target(e.position.along(axis), track.thumb * d.grab);
                    source.scroll(axis, d.last, track.position, cx);
                }
                start.set(Some(d));
                cx.notify(owner);
            });
            let motion = drag.clone();
            let source = area.clone();
            w.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                if let Some(mut d) = motion.get()
                    && e.dragging()
                {
                    let target = track.target(e.position.along(axis), track.thumb * d.grab);
                    source.scroll(axis, target, d.last, cx);
                    d.last = target;
                    motion.set(Some(d));
                    cx.notify(owner);
                    cx.stop_propagation();
                } else if hover != id.is_hovered(w) {
                    cx.notify(owner);
                }
            });
            w.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture
                    && e.button == MouseButton::Left
                    && drag.take().is_some()
                {
                    if let Area::Transcript(list, _) = &area {
                        list.scrollbar_drag_ended();
                    }
                    cx.notify(owner);
                    cx.stop_propagation();
                }
            });
        },
    )
    // GPUI measures absolute children too. A full-size overlay includes
    // the padding, which the scroll container then adds a second time.
    // Only the terminal grid needs the canvas itself to supply bounds.
    .absolute()
    .when(use_grid_bounds, |s| s.inset_0())
    .into_any_element()
}

/// For panels that do not already keep a handle for keyboard navigation.
#[derive(IntoElement)]
pub struct Panel(pub gpui::Stateful<gpui::Div>);

impl RenderOnce for Panel {
    fn render(self, w: &mut gpui::Window, cx: &mut App) -> impl IntoElement {
        let id = gpui::Element::id(&self.0).unwrap();
        let scroll = w.use_keyed_state(id, cx, |_, _| ScrollHandle::new());
        let handle = scroll.read(cx);
        self.0.track_scroll(handle).children(vertical(handle, cx))
    }
}

/// A panel with text that the user must read whole before an answer.
#[derive(IntoElement)]
pub struct Reading(pub gpui::Stateful<gpui::Div>);

impl RenderOnce for Reading {
    fn render(self, w: &mut gpui::Window, cx: &mut App) -> impl IntoElement {
        let id = gpui::Element::id(&self.0).unwrap();
        let scroll = w.use_keyed_state(id, cx, |_, _| ScrollHandle::new());
        let handle = scroll.read(cx);
        self.0.track_scroll(handle).child(always(handle, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_preserves_grab_point_and_reaches_both_ends() {
        let b = Bounds::new(point(px(40.), px(20.)), size(px(300.), px(606.)));
        assert!(Track::new(Axis::Vertical, b, 600., 0., 0.).is_none());
        let t = Track::new(Axis::Vertical, b, 600., 5400., 2700.).unwrap();
        assert_eq!(t.thumb, px(60.));
        assert_eq!(t.target(t.start + px(5.), px(5.)), 2700.);
        assert_eq!(t.target(b.top(), px(5.)), 0.);
        assert_eq!(t.target(b.bottom(), px(5.)), 5400.);
        let t = Track::new(Axis::Horizontal, b, 300., 1200., 1200.).unwrap();
        assert_eq!(
            t.drawn(px(4.)).bottom_right(),
            b.bottom_right() - point(px(3.), MARGIN)
        );
        assert_eq!(t.target(t.start, px(0.)), 1200.);
    }
}
