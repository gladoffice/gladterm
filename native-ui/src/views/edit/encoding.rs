use super::{Buffer, Edit, UiColors, Views};
use crate::{
    context_menu,
    i18n::tr,
    speech::Spoken,
    views::{browser::tool, data::Encoding},
};
use gpui::{
    App, Context, Div, KeyDownEvent, Modifiers, MouseButton, ScrollHandle, Stateful, Window, div,
    prelude::*, px, relative, rgb,
};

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
        let open = self.encodings.is_some();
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
            Self::listener(cx, move |edit, _, w, cx| {
                if edit.composing(cx) {
                    return;
                }
                edit.language_filter = None;
                if open {
                    edit.encodings = None;
                } else {
                    edit.list_encodings(!edit.protected(cx));
                    // The list gets its keys from here.
                    if let Buffer::Code(code) = &edit.buffer {
                        w.focus(&code.read(cx).focus.clone(), cx);
                    }
                }
                cx.notify();
            }),
        ))
    }

    fn list_encodings(&mut self, reopen: bool) {
        self.reopen_encoding = reopen;
        let now = self.listed_encoding();
        self.encodings = Some(if reopen {
            Encodings::plain(now)
        } else {
            Encodings::new(Encoding::ALL.to_vec(), now)
        });
    }

    /// The encoding with the check mark.
    fn listed_encoding(&self) -> Encoding {
        if self.reopen_encoding {
            self.document.original.borrow().encoding.without_bom()
        } else {
            self.document.encoding.get()
        }
    }

    pub(super) fn encoding_picker(&self, pane: Div, ui: UiColors, cx: &Context<Views>) -> Div {
        let Some(encodings) = &self.encodings else {
            return pane;
        };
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
                        edit.list_encodings(action);
                        cx.notify();
                    })),
            );
        }
        let now = self.listed_encoding();
        let list = encodings.list("encoding-list", now, cx, Views::choose_encoding);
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
                    edit.encodings = None;
                    cx.notify();
                }))
                .child(tabs)
                .child(list),
        )
    }
}

impl Views {
    fn choose_encoding(&mut self, encoding: Encoding, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.editor_focus, cx);
        let Some(edit) = self.editor_mut() else {
            return;
        };
        edit.encodings = None;
        if edit.reopen_encoding {
            if self.guard_edit(cx).is_none() {
                self.reload_document(crate::views::View::Encoded(encoding), cx);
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
    }

    /// Returns whether the open list used this key.
    pub(super) fn encoding_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(edit) = self.editor_mut().filter(|edit| !edit.composing(cx)) else {
            return false;
        };
        match edit.encodings.as_mut().and_then(|list| list.key(e, w, cx)) {
            None => return false,
            Some(Pressed::Moved) => {}
            Some(Pressed::Closed) => {
                edit.encodings = None;
                w.focus(&self.editor_focus, cx);
            }
            Some(Pressed::Chosen(encoding)) => self.choose_encoding(encoding, w, cx),
        }
        true
    }
}

/// An open list of encodings, and the row that Return takes.
pub(in crate::views) struct Encodings {
    choices: Vec<Encoding>,
    cursor: usize,
    scroll: ScrollHandle,
}

/// What a key did in the list.
#[derive(Debug, PartialEq)]
pub(in crate::views) enum Pressed {
    Moved,
    Closed,
    Chosen(Encoding),
}

impl Encodings {
    fn new(choices: Vec<Encoding>, now: Encoding) -> Self {
        let cursor = choices.iter().position(|&choice| choice == now);
        let cursor = cursor.unwrap_or(0);
        let scroll = ScrollHandle::new();
        scroll.scroll_to_item(cursor);
        Self {
            choices,
            cursor,
            scroll,
        }
    }

    /// To read text again. A byte order mark makes no difference for that.
    pub(in crate::views) fn plain(now: Encoding) -> Self {
        let plain = |encoding: &Encoding| encoding.without_bom() == *encoding;
        let choices = Encoding::ALL.iter().copied().filter(plain).collect();
        Self::new(choices, now.without_bom())
    }

    /// Nothing for a key that the list does not use. The repeats of one that
    /// closes it are not for the text, which has the keyboard then.
    pub(in crate::views) fn key(
        &mut self,
        e: &KeyDownEvent,
        w: &Window,
        cx: &mut App,
    ) -> Option<Pressed> {
        let pressed = self.press(e);
        if matches!(pressed, Some(Pressed::Chosen(_) | Pressed::Closed)) {
            crate::tabs::swallow_held(w, cx);
        }
        pressed
    }

    fn press(&mut self, e: &KeyDownEvent) -> Option<Pressed> {
        let key = e.keystroke.key.as_str();
        if e.prefer_character_input {
            return None;
        }
        if key == "escape" {
            return Some(Pressed::Closed);
        }
        if e.keystroke.modifiers != Modifiers::default() {
            return None;
        }
        let count = self.choices.len();
        match key {
            "up" => self.cursor = (self.cursor + count - 1) % count,
            "down" => self.cursor = (self.cursor + 1) % count,
            // The key that opened the list can still be down.
            "enter" if e.is_held => {}
            "enter" => return Some(Pressed::Chosen(self.choices[self.cursor])),
            _ => return None,
        }
        self.scroll.scroll_to_item(self.cursor);
        Some(Pressed::Moved)
    }

    /// The rows, with a check mark at `now`.
    pub(in crate::views) fn list<V: 'static>(
        &self,
        id: &'static str,
        now: Encoding,
        cx: &Context<V>,
        choose: fn(&mut V, Encoding, &mut Window, &mut Context<V>),
    ) -> Stateful<Div> {
        let rows = self.choices.iter().enumerate().map(|(at, &encoding)| {
            let (label, active, marked) = (encoding.label(), encoding == now, at == self.cursor);
            crate::button::reach(context_menu::row(label, "", marked, true, None, cx))
                .role(gpui::Role::Button)
                .aria_label(label)
                .aria_toggled(active.into())
                .said_when(marked, label)
                .when(active, |row| row.child(crate::icon!("check", 15.)))
                .on_click(cx.listener(move |view, _, w, cx| choose(view, encoding, w, cx)))
        });
        div()
            .id(id)
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(rows)
            .children(crate::scrollbar::vertical(&self.scroll, cx))
    }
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
    fn the_keys_of_the_list_go_round_choose_and_close() {
        let press = |list: &mut Encodings, key: &'static str, is_held| {
            list.press(&KeyDownEvent {
                keystroke: gpui::Keystroke::parse(key).unwrap(),
                is_held,
                prefer_character_input: false,
            })
        };
        let bom = Encoding::ALL[1];
        let mut list = Encodings::plain(bom);
        assert!(!list.choices.contains(&bom));
        // It starts at the encoding in use. Before the first row comes the last.
        assert_eq!(press(&mut list, "up", false), Some(Pressed::Moved));
        let last = *list.choices.last().unwrap();
        assert_eq!(press(&mut list, "enter", true), Some(Pressed::Moved));
        assert_eq!(
            press(&mut list, "enter", false),
            Some(Pressed::Chosen(last))
        );
        press(&mut list, "down", true);
        assert_eq!(
            press(&mut list, "enter", false),
            Some(Pressed::Chosen(Encoding::UTF8))
        );
        assert_eq!(press(&mut list, "escape", false), Some(Pressed::Closed));
        for key in ["a", "ctrl-down", "tab"] {
            assert_eq!(press(&mut list, key, false), None, "{key}");
        }
        assert!(Encodings::new(Encoding::ALL.to_vec(), bom).cursor == 1);
    }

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
