//! Edit text where something else draws it, such as on a picture. The owner of
//! the glyphs tells where they are. The rest works as in every other field.
use super::Draft;
use gpui::{
    AnyElement, App, Bounds, Context, CursorStyle, ElementInputHandler, FocusHandle,
    HitboxBehavior, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, ScrollHandle,
    canvas, div, fill, point, prelude::*, px, rgb, rgba,
};
use std::{ops::Range, rc::Rc};

/// Places in the window for the bytes of the text.
pub(crate) trait Stage {
    /// The caret in front of a character.
    fn caret(&self, index: usize) -> Bounds<Pixels>;
    /// The closest place between two characters.
    fn hit(&self, p: Point<Pixels>) -> usize;
    /// The caret one line up or down.
    fn step(&self, index: usize, up: bool) -> usize;
    fn areas(&self, range: Range<usize>) -> Vec<Bounds<Pixels>>;
    fn underlines(&self, range: Range<usize>) -> Vec<Bounds<Pixels>>;
}

pub(super) struct Staged {
    label: &'static str,
    /// Nothing until the last change was laid out.
    pub(super) glyphs: Option<Rc<dyn Stage>>,
    color: u32,
    /// A press on the text started to select.
    held: bool,
}

/// How far to scroll until `area` is inside `view`.
pub(super) fn nudge(view: Bounds<Pixels>, area: Bounds<Pixels>) -> Point<Pixels> {
    let zero = px(0.);
    point(
        (view.left() - area.left()).max(zero) + (view.right() - area.right()).min(zero),
        (view.top() - area.top()).max(zero) + (view.bottom() - area.bottom()).min(zero),
    )
}

impl Draft {
    /// `scroll` moves the surface with the text.
    pub(crate) fn on_stage(
        label: &'static str,
        focus: FocusHandle,
        scroll: ScrollHandle,
        cx: &App,
    ) -> Self {
        Self {
            focus,
            scroll,
            stage: Some(Staged {
                label,
                glyphs: None,
                color: 0,
                held: false,
            }),
            ..Self::new(cx)
        }
    }

    /// Set the places and the color of the text as it is drawn now.
    pub(crate) fn staged(&mut self, glyphs: Rc<dyn Stage>, color: u32) {
        if let Some(stage) = &mut self.stage {
            stage.glyphs = Some(glyphs);
            stage.color = color;
        }
    }

    /// Put the caret at a point of the window.
    pub(crate) fn point_at(&mut self, p: Point<Pixels>) {
        if let Some(index) = self.hit(p) {
            self.buffer.set_selection(index..index);
        }
    }

    pub(super) fn render_stage(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let accent = crate::theme::Theme::get(cx).accent.0;
        let reveal = std::mem::take(&mut self.reveal);
        let stage = self.stage.as_ref().expect("the text has a stage");
        let (glyphs, color) = (stage.glyphs.clone(), rgb(stage.color));
        let turned = (glyphs.as_ref()).is_some_and(|glyphs| {
            let caret = glyphs.caret(0).size;
            caret.width > caret.height
        });
        let head = self.buffer.head;
        let selection = self.buffer.selection();
        let mark = self.buffer.mark.as_ref().map(|mark| mark.range.clone());
        let (focus, scroll) = (self.focus.clone(), self.scroll.clone());
        let last_caret = self.last_caret.clone();
        let draft = cx.entity();
        let marks = canvas(
            |bounds, w, _| w.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, w, cx| {
                w.handle_input(&focus, ElementInputHandler::new(bounds, draft.clone()), cx);
                if let Some(glyphs) = &glyphs {
                    if let Some(range) = mark {
                        for line in glyphs.underlines(range) {
                            w.paint_quad(fill(line, color));
                        }
                    } else {
                        for area in glyphs.areas(selection) {
                            w.paint_quad(fill(area, rgba(accent << 8 | 0x66)));
                        }
                    }
                }
                let caret = (glyphs.filter(|_| focus.is_focused(w))).map(|g| g.caret(head));
                if let Some(caret) = caret {
                    w.paint_quad(fill(caret, color));
                }
                if last_caret.replace(caret) != caret && caret.is_some() {
                    w.invalidate_character_coordinates();
                }
                if reveal && let Some(caret) = caret {
                    let by = nudge(scroll.bounds(), caret.dilate(px(8.)));
                    if by != Point::default() {
                        scroll.set_offset(scroll.offset() + by);
                        w.request_animation_frame();
                    }
                }
                let id = hitbox.id;
                let press = draft.clone();
                w.on_mouse_event(move |e: &MouseDownEvent, phase, w, cx| {
                    if phase.capture() && e.button == MouseButton::Left {
                        let held = id.is_hovered(w);
                        press.update(cx, |draft, _| draft.hold(held));
                    }
                });
                // The pointer often leaves the text while it selects.
                w.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                    if phase.capture() && !id.is_hovered(w) {
                        draft.update(cx, |draft, cx| {
                            let held = draft.stage.as_ref().is_some_and(|stage| stage.held);
                            if held && e.dragging() {
                                draft.select_to(e.position, w, cx);
                            } else {
                                draft.hold(false);
                            }
                        });
                    }
                });
            },
        );
        let text = div()
            .id("draft")
            .role(gpui::Role::MultilineTextInput)
            .aria_label(stage.label)
            .track_focus(&self.focus)
            .size_full()
            // The surface around the text still scrolls and zooms.
            .block_mouse_except_scroll()
            .cursor(if turned {
                CursorStyle::IBeamCursorForVerticalLayout
            } else {
                CursorStyle::IBeam
            });
        Self::input_events(text, cx)
            .child(marks.size_full())
            .into_any_element()
    }

    fn hold(&mut self, held: bool) {
        if let Some(stage) = &mut self.stage {
            stage.held = held;
        }
    }
}
