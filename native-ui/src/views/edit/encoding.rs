use super::{Buffer, Edit, UiColors, Views};
use crate::{
    context_menu,
    i18n::tr,
    views::{browser::tool, data::Encoding},
};
use gpui::{App, Context, Div, MouseButton, Stateful, div, prelude::*, px, relative, rgb};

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
        let open = self.encoding_open;
        let button = tool(
            "Change Encoding",
            div().child(self.document.encoding.get().label()),
            ui,
        )
        .w_auto()
        .px_1()
        .aria_expanded(open)
        .when(open, |button| button.bg(rgb(ui.selected)))
        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default());
        bar.child(crate::button::opener(
            button,
            open,
            Self::listener(cx, move |edit, _, _, cx| {
                if edit.composing(cx) {
                    return;
                }
                edit.language_filter = None;
                edit.encoding_open = !open;
                edit.reopen_encoding = !edit.protected(cx);
                cx.notify();
            }),
        ))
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
                    .aria_toggled((reopen == action).into())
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
            list = list.child(choice(encoding, active, active, cx).on_click(cx.listener(
                move |v, _, w, cx| {
                    w.focus(&v.editor_focus, cx);
                    let Some(edit) = v.editor_mut() else { return };
                    edit.encoding_open = false;
                    if reopen {
                        if v.guard_edit(cx).is_none() {
                            v.reload_document(crate::views::View::Encoded(encoding), cx);
                        }
                    } else {
                        let document = &edit.document;
                        document.rewrite.set(consents(
                            encoding,
                            document.encoding.replace(encoding),
                            document.rewrite.get(),
                            edit.error.as_deref(),
                        ));
                        edit.document.emit(super::shared::Update::Encoding, cx);
                        edit.error = None;
                    }
                    cx.notify();
                },
            )));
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

/// A row in a list of encodings.
pub(in crate::views) fn choice(
    encoding: Encoding,
    active: bool,
    marked: bool,
    cx: &App,
) -> Stateful<Div> {
    let label = encoding.label();
    crate::button::reach(context_menu::row(label, "", marked, true, None, cx))
        .role(gpui::Role::Button)
        .aria_label(label)
        .aria_toggled(active.into())
        .when(active, |row| row.child(crate::icon!("check", 15.)))
}

/// Whether choosing an encoding allows a save to change bytes that nobody
/// edited. Only a choice under the warning does, until another one is chosen.
fn consents(chosen: Encoding, current: Encoding, given: bool, shown: Option<&str>) -> bool {
    chosen == current && (given || shown == Some(&*super::data::rewrite_warning(chosen)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_choice_under_the_warning_allows_other_bytes_to_change() {
        let named = |label| *Encoding::ALL.iter().find(|e| e.label() == label).unwrap();
        let (gbk, utf8) = (named("GBK"), Encoding::UTF8);
        let warning = super::super::data::rewrite_warning(gbk);
        let warned = Some(warning.as_str());
        // There and back, or the same choice, without a warning.
        assert!(!consents(utf8, gbk, false, None));
        assert!(!consents(gbk, utf8, false, None));
        assert!(!consents(gbk, gbk, false, None));
        assert!(!consents(gbk, gbk, false, Some("Another error")));
        // Under the warning. A second click changes nothing.
        assert!(consents(gbk, gbk, false, warned));
        assert!(consents(gbk, gbk, true, None));
        // Another encoding ends it.
        assert!(!consents(utf8, gbk, true, None));
        assert!(!consents(utf8, gbk, false, warned));
    }
}
