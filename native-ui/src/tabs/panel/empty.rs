//! A window without tabs owns no PTY. Opening a shell is an explicit action.
use super::{Tabs, tr};
use gladterm_control::Action as Cmd;
use gpui::{Context, Div, KeyDownEvent, MouseButton, Window, div, prelude::*, px, rgb};

impl Tabs {
    pub(super) fn empty_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !w.is_window_active() || event.is_held {
            return;
        }
        match self.keys.lookup(&event.keystroke) {
            Some(Cmd::NewTab) => self.open(None, w, cx),
            Some(Cmd::Sessions) => self.browse(w, cx),
            Some(Cmd::Settings) => self.preferences(w, cx),
            Some(Cmd::Hosts) => self.open_hosts(w, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    pub(super) fn empty_actions(&self, cx: &Context<Self>) -> Div {
        let ui = self.window_theme(cx).ui();
        let button = |cmd: Cmd| {
            div()
                .id(cmd.id())
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .px_4()
                .py_2()
                .rounded_lg()
                .bg(rgb(ui.control))
                .text_color(rgb(ui.text))
                .hover(|s| s.bg(rgb(ui.hover)))
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .child(tr(cmd.spec().title))
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(rgb(ui.muted))
                        .child(self.keys.label(cmd)),
                )
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .max_w_full()
            .child(
                button(Cmd::NewTab).on_click(cx.listener(|tabs, _, w, cx| tabs.open(None, w, cx))),
            )
            .child(button(Cmd::Sessions).on_click(cx.listener(|tabs, _, w, cx| tabs.browse(w, cx))))
    }
}
