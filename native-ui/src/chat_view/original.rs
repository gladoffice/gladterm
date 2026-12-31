//! A clipped view of the existing PTY, never another terminal or another
//! writer. Previewing a blocked prompt must not forward a stray Enter.
use crate::{
    Client, Foreground, Frame, Handoff, Mode, Projection,
    chat::Chat,
    i18n::tr,
    theme::{Preferences, Theme},
    worker::profile::Detector,
};
use gpui::{
    Context, Div, MouseButton, MouseMoveEvent, Pixels, Point, Window, div, prelude::*, px, rgb,
};
use std::{cell::Cell, rc::Rc};

#[derive(Default)]
pub(crate) struct OriginalPrompt {
    active: bool,
    /// Opened to answer a dialog.
    reviewing: bool,
    rows: Option<usize>,
    drag: Option<(f32, usize)>,
    pub origin: Rc<Cell<Point<Pixels>>>,
}

impl Chat {
    pub(crate) fn reset_original(&mut self) {
        self.original.active = false;
        self.original.reviewing = false;
        self.original.drag = None;
    }

    fn open_original(&mut self, open: bool, frame: &Frame) {
        self.reset_original();
        self.original.active = open;
        self.original.reviewing = open && self.dialog_open(frame);
    }

    /// The user opened the original prompt for a dialog that is over now.
    fn reviewed(&self, frame: &Frame) -> bool {
        self.original.reviewing
            && !self.dialog_open(frame)
            && self.harness.prompt_blocker(frame).is_none()
    }
}

impl Client {
    pub(crate) fn native_target(&self) -> Option<&Foreground> {
        let Mode::Chat(Projection::Events {
            target: Some(target),
            ..
        }) = &self.mode
        else {
            return None;
        };
        let chat = self.chat.as_ref()?;
        // OpenCode asks through its service, so Chat needs no part of its screen.
        (matches!(chat.harness.detector, Detector::Native(_))
            && !chat.harness.is_opencode()
            && !chat.retrying
            && !self.view.watching()
            && self.frame.exit.is_none()
            && target.program == chat.harness.program)
            .then_some(target)
    }

    pub(crate) fn original_active(&self) -> bool {
        self.chat.as_ref().is_some_and(|c| c.original.active) && self.native_target().is_some()
    }

    pub(crate) fn original_visible(&self) -> bool {
        self.native_target().is_some()
            && self.chat.as_ref().is_some_and(|chat| {
                chat.original.active
                    || chat.dialog_open(&self.frame)
                    || (chat.state.idle
                        && !chat.sending
                        && chat.starting.is_none()
                        && chat.harness.prompt_blocker(&self.frame).is_some())
            })
    }

    /// A message is on its way, or its hook still checks it.
    pub(crate) fn submitting(&self) -> bool {
        self.chat.as_ref().is_some_and(|chat| chat.sending)
            || matches!(
                self.mode,
                Mode::Chat(Projection::Events {
                    checking: Some(_),
                    ..
                })
            )
    }

    pub(crate) fn set_original(&mut self, open: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.native_target().is_none() {
            return;
        }
        if open && self.submitting() {
            return self.status("Waiting for submission. Check F6 before retrying.", cx);
        }
        let chat = self.chat.as_mut().unwrap();
        chat.open_original(open, &self.frame);
        if !open {
            self.restore_form();
            self.feed.as_mut().unwrap().draft = true;
        }
        self.grid.reset();
        self.configure_draft(!open, w, cx);
        if self.can_focus_input(w, cx) {
            if open {
                w.focus(&self.focus, cx);
            } else {
                self.conversation.focus_input(w, cx);
            }
            w.invalidate_character_coordinates();
        }
        self.resize(w, cx);
        cx.notify();
    }

    /// After the answer neither the hint nor the original prompt is needed.
    pub(crate) fn settle_permission(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        const HINTS: [&str; 4] = [
            "Close the open dialog in Terminal first.",
            "Answer the question above first.",
            crate::chat::REVIEW,
            "Review the tool request above.",
        ];
        let Some(chat) = &self.chat else { return };
        let hinted = HINTS.contains(&self.notice.as_str());
        if !(hinted || chat.original.reviewing) || !self.in_chat() || chat.dialog_open(&self.frame)
        {
            return;
        }
        let back = chat.reviewed(&self.frame) && !self.composing(cx);
        if hinted {
            self.event_hint(cx);
        }
        if back {
            self.leave_original(w, cx);
        }
    }

    /// Close the original prompt without an action of the user. The composer
    /// returns without the keys: those still on their way were meant for the
    /// original prompt and must not change or send a draft.
    pub(crate) fn leave_original(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let focus = if self.focus.is_focused(w) {
            self.conversation.forget_cursor();
            Some(self.conversation.focus().clone())
        } else {
            w.focused(cx)
        };
        self.set_original(false, w, cx);
        match focus {
            Some(focus) => w.focus(&focus, cx),
            None => w.blur(cx),
        }
    }

    pub(super) fn original_panel(&self, cx: &mut Context<Self>) -> Div {
        let theme = Theme::get(cx);
        let chat = self.chat.as_ref().unwrap();
        let active = chat.original.active;
        let ch = self.grid.metrics.ch;
        let pane = self.area.unwrap();
        let max_height = if active {
            pane.h * 0.68
        } else {
            (pane.h - 345.).min(pane.h * 0.45)
        };
        let max_rows = ((max_height / ch) as usize).max(1).min(self.frame.rows);
        let rows = prompt_rows(chat.original.rows, active, chat.state.permission, max_rows);
        let edge = if active {
            theme.accent.0
        } else {
            theme.chat.ink(0xa6b9cf)
        };
        let background = theme.tab.0;
        let grid = self.grid(cx);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .overflow_hidden()
            .h(px(rows as f32 * ch + 34.))
            .bg(rgb(cx.global::<Preferences>().terminal().background.0))
            .child(
                div()
                    .id("original-height")
                    .cursor_row_resize()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .bg(rgb(background))
                    .min_h(px(26.))
                    .flex_none()
                    .text_color(rgb(edge))
                    .child(crate::icon!("terminal", 14.))
                    .child(
                        div()
                            .truncate()
                            .child(crate::speech::text(tr("Original prompt"))),
                    )
                    .when(!active, |bar| {
                        bar.child(
                            div()
                                .truncate()
                                .child(crate::speech::text(tr("Click terminal to resume"))),
                        )
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |client, e: &gpui::MouseDownEvent, w, cx| {
                            w.prevent_default();
                            cx.stop_propagation();
                            if let Some(chat) = client.chat.as_mut() {
                                if e.click_count == 2 {
                                    chat.original.rows = None;
                                } else {
                                    chat.original.drag = Some((f32::from(e.position.y), rows));
                                }
                                cx.notify();
                            }
                        }),
                    ),
            )
            .child(grid)
    }

    pub(super) fn track_original(&self, root: Div, cx: &mut Context<Self>) -> Div {
        root.on_mouse_move(cx.listener(|client, e: &MouseMoveEvent, _, cx| {
            let Some(chat) = client.chat.as_mut() else {
                return;
            };
            let Some((y, initial)) = chat.original.drag else {
                return;
            };
            if !e.dragging() {
                chat.original.drag = None;
                return;
            }
            let rows = (initial as f32 + (y - f32::from(e.position.y)) / client.grid.metrics.ch)
                .round() as usize;
            if chat.original.rows != Some(rows) {
                chat.original.rows = Some(rows);
                cx.notify();
            }
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|client, _, _, _| {
                if let Some(chat) = client.chat.as_mut() {
                    chat.original.drag = None;
                }
            }),
        )
    }

    pub(crate) fn focus_original(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.original_active() {
            self.request(Handoff::OriginalPrompt(true), w, cx);
        } else {
            w.focus(&self.focus, cx);
        }
    }
}

fn prompt_rows(rows: Option<usize>, active: bool, permission: bool, max_rows: usize) -> usize {
    let desired = if permission {
        rows.unwrap_or(0).max(16)
    } else {
        rows.unwrap_or(if active { 8 } else { 5 })
    };
    desired.max(3).min(max_rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_original_prompt_closes_after_any_dialog_but_not_before() {
        let prompt = crate::chat::tests::idle();
        let mut dialog = prompt.clone();
        dialog.lines[1] = vec![].into();
        for logged in [false, true] {
            let mut chat = Chat::new("claude", None).unwrap();
            chat.state.permission = logged;
            chat.other_dialog = !logged;
            chat.open_original(true, &dialog);
            assert!(!chat.reviewed(&dialog));
            assert!(chat.reviewed(&prompt), "{logged}");
            // Without a dialog only the user closes it.
            chat.open_original(true, &prompt);
            assert!(!chat.reviewed(&prompt));
        }
    }

    #[test]
    fn permission_preview_expands_and_restores_the_selected_height() {
        assert_eq!(prompt_rows(Some(4), true, true, 27), 16);
        assert_eq!(prompt_rows(Some(4), true, false, 27), 4);
        assert_eq!(prompt_rows(None, false, true, 2), 2);
    }
}
