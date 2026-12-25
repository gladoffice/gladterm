//! A vertical overlay that leaves the scrollable content's layout and wheel routing intact.
use crate::{
    Client,
    theme::{Preferences, Theme},
};
use gpui::{
    App, Bounds, DispatchPhase, ListState, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, ScrollHandle, UniformListScrollHandle, WeakEntity, canvas, fill, point,
    prelude::*, px, rgba, size,
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone)]
pub enum Area {
    Pixels(ScrollHandle),
    Transcript(ListState),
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
        Self::Transcript(list.clone())
    }
}

/// Between the thumb and the edge of its area.
const MARGIN: Pixels = px(2.);

#[derive(Clone, Copy)]
struct Track {
    rect: Bounds<Pixels>,
    thumb: Pixels,
    top: Pixels,
    position: f32,
    limit: f32,
}

impl Track {
    // All positions run from the top of the document down, in rows or pixels.
    fn new(bounds: Bounds<Pixels>, visible: f32, limit: f32, position: f32) -> Option<Self> {
        let height = bounds.size.height - px(6.);
        if limit <= 0. || visible <= 0. || height <= px(24.) || bounds.size.width < px(12.) {
            return None;
        }
        let rect = Bounds::new(
            point(bounds.right() - px(11.), bounds.top() + px(3.)),
            size(px(11.), height),
        );
        let thumb = (height * (visible / (visible + limit))).max(px(22.));
        let top = rect.top() + (height - thumb) * (position / limit).clamp(0., 1.);
        Some(Self {
            rect,
            thumb,
            top,
            position,
            limit,
        })
    }

    fn target(self, y: Pixels, grab: Pixels) -> f32 {
        ((y - self.rect.top() - grab) / (self.rect.size.height - self.thumb)).clamp(0., 1.)
            * self.limit
    }
}

impl Area {
    fn track(&self, bounds: Bounds<Pixels>) -> Option<Track> {
        match self {
            Self::Pixels(h) => Track::new(
                h.bounds(),
                h.bounds().size.height.into(),
                h.max_offset().y.into(),
                (-h.offset().y).into(),
            ),
            Self::Transcript(list) => {
                let b = list.viewport_bounds();
                Track::new(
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
                bounds,
                *rows as f32,
                *history as f32,
                history.saturating_sub(*offset) as f32,
            ),
        }
    }

    fn scroll(&self, target: f32, last: f32, cx: &mut App) {
        match self {
            Self::Pixels(h) => h.set_offset(point(h.offset().x, -px(target))),
            Self::Transcript(list) => {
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

/// Where the user must notice that there is more, whatever the settings say.
#[track_caller]
pub fn always(area: impl Into<Area>, cx: &App) -> gpui::AnyElement {
    // Two bars in one element must not share a drag.
    let caller = gpui::ElementId::CodeLocation(*std::panic::Location::caller());
    let area = area.into();
    let use_grid_bounds = matches!(area, Area::History { .. });
    let ink = Theme::get(cx).ui().muted;
    let previous_width = match &area {
        Area::Transcript(list) => list.viewport_bounds().size.width,
        _ => px(0.),
    };
    canvas(
        move |bounds, w, _| {
            // GPUI discards height estimates on the first layout and width changes.
            // Keep measured heights and seed the remaining rows without rendering them.
            if let Area::Transcript(list) = &area
                && list.viewport_bounds().size.width != previous_width
                && list.item_count() > 0
            {
                list.clone().with_uniform_item_height(CHAT_ROW_HEIGHT);
                w.request_animation_frame();
            }
            let mut track = area.track(bounds)?;
            // Keep the whole thumb beside the edge that resizes the window.
            let free = w.viewport_size().width - crate::tabs::edge_width(w);
            let over = track.rect.right() - MARGIN - free;
            track.rect.origin.x -= over.max(px(0.));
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
            let width = px(if active { 8. } else { 4. });
            let thumb = Bounds::new(
                point(track.rect.right() - width - MARGIN, track.top),
                size(width, track.thumb),
            );
            w.paint_quad(
                fill(thumb, rgba((ink << 8) | if active { 0xf0 } else { 0x99 }))
                    .corner_radii(width / 2.),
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
                let within = e.position.y - track.top;
                let mut d = Drag {
                    grab: within / track.thumb,
                    last: track.position,
                };
                if let Area::Transcript(list) = &source {
                    list.scrollbar_drag_started();
                }
                if within < px(0.) || within > track.thumb {
                    d.grab = 0.5;
                    d.last = track.target(e.position.y, track.thumb * d.grab);
                    source.scroll(d.last, track.position, cx);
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
                    let target = track.target(e.position.y, track.thumb * d.grab);
                    source.scroll(target, d.last, cx);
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
                    if let Area::Transcript(list) = &area {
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
        assert!(Track::new(b, 600., 0., 0.).is_none());
        let t = Track::new(b, 600., 5400., 2700.).unwrap();
        assert_eq!(t.thumb, px(60.));
        assert_eq!(t.target(t.top + px(5.), px(5.)), 2700.);
        assert_eq!(t.target(b.top(), px(5.)), 0.);
        assert_eq!(t.target(b.bottom(), px(5.)), 5400.);
    }
}
