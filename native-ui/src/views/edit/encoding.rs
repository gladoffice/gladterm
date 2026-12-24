use super::{Buffer, Edit, UiColors, Views};
use crate::{
    context_menu,
    i18n::tr,
    views::{browser::tool, data::Encoding},
};
use gpui::{Context, Div, MouseButton, div, prelude::*, px, relative, rgb};

impl Edit {
    pub(super) fn encoding_button(&self, bar: Div, ui: UiColors, cx: &Context<Views>) -> Div {
        if !matches!(self.buffer, Buffer::Code(_)) {
            return bar;
        }
        if self.document.original.borrow().page.is_some() {
            return bar.child(
                div()
                    .px_1()
                    .text_color(rgb(ui.muted))
                    .child(self.document.encoding.get().label()),
            );
        }
        let open = !self.encoding_open;
        bar.child(
            tool(
                "Change Encoding",
                div().child(self.document.encoding.get().label()),
                ui,
            )
            .w_auto()
            .px_1()
            .when(self.encoding_open, |button| button.bg(rgb(ui.selected)))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(Self::listener(cx, move |edit, _, _, cx| {
                if edit.composing(cx) {
                    return;
                }
                edit.language_filter = None;
                edit.encoding_open = open;
                edit.reopen_encoding = !edit.protected(cx);
                cx.notify();
            })),
        )
    }

    pub(super) fn encoding_picker(&self, pane: Div, ui: UiColors, cx: &Context<Views>) -> Div {
        if !self.encoding_open {
            return pane;
        }
        let reopen = self.reopen_encoding;
        let mut tabs = div().flex_none().flex().gap_1().p_1();
        for (label, action, hint) in [
            ("Reopen", true, "Reopen with Encoding"),
            ("Convert", false, "Save with Encoding"),
        ] {
            tabs = tabs.child(
                tool(hint, div().child(tr(label)), ui)
                    .flex_1()
                    .when(reopen == action, |tab| tab.bg(rgb(ui.selected)))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(Self::listener(cx, move |edit, _, _, cx| {
                        edit.reopen_encoding = action;
                        cx.notify();
                    })),
            );
        }
        let mut list = div().id("encoding-list").min_h_0().overflow_y_scroll();
        for &encoding in Encoding::ALL {
            if reopen && encoding.without_bom() != encoding {
                continue;
            }
            let active = if reopen {
                self.document.original.borrow().encoding.without_bom() == encoding
            } else {
                self.document.encoding.get() == encoding
            };
            list = list.child(
                context_menu::row(encoding.label(), "", active, true, None, cx)
                    .role(gpui::Role::Button)
                    .aria_label(encoding.label())
                    .when(active, |row| row.child(crate::icon!("check", 15.)))
                    .on_click(cx.listener(move |v, _, w, cx| {
                        w.focus(&v.editor_focus, cx);
                        let Some(edit) = v.editor_mut() else { return };
                        edit.encoding_open = false;
                        if reopen {
                            if v.guard_edit(cx).is_none() {
                                v.reload_document(crate::views::View::Encoded(encoding), cx);
                            }
                        } else {
                            edit.document.encoding.set(encoding);
                            edit.document.rewrite.set(true);
                            edit.document.emit(super::shared::Update::Encoding, cx);
                            edit.error = None;
                        }
                        cx.notify();
                    })),
            );
        }
        pane.child(
            context_menu::popup(cx)
                .id("editor-encoding")
                .occlude()
                .absolute()
                .bottom(px(cx.global::<crate::theme::Preferences>().bar_height()))
                .right_1()
                .max_h(relative(0.75))
                .w(px(224.))
                .max_w_full()
                .on_mouse_down_out(Self::listener(cx, |edit, _, _, cx| {
                    edit.encoding_open = false;
                    cx.notify();
                }))
                .child(tabs)
                .child(crate::scrollbar::Panel(list)),
        )
    }
}
