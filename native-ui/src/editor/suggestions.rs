//! Local to one tab. No terminal input, clipboard monitoring or plugin callbacks.
use super::{Buffer, Draft};
use crate::i18n::tr;
use crate::speech::Spoken;
use gpui::{
    Context, Div, KeyDownEvent, MouseButton, ScrollDelta, ScrollEvent, Window, div, prelude::*, px,
    rgb,
};
use std::sync::Arc;

#[derive(Clone, PartialEq)]
enum Choice {
    Command(&'static str, &'static str),
    Recall(Arc<str>),
}

#[derive(Default)]
pub(super) struct Suggestions {
    pub commands: &'static [(&'static str, &'static str)],
    history: Vec<Arc<str>>,
    // Search borrows the editor's IME and selection implementation. Preserve
    // the entire unfinished draft, including a backwards selection, on Esc.
    pub original: Option<Buffer>,
    items: Vec<Choice>,
    active: usize,
    wheel: f32,
}

impl Suggestions {
    pub fn remember(&mut self, text: &str) -> Result<(), &'static str> {
        if text.len() > 8192 {
            return Err("Shorten the draft to 8 KiB to save it in history.");
        }
        if text.trim().is_empty() {
            return Err("Type a draft before saving it.");
        }
        self.history.retain(|entry| **entry != *text);
        self.history.insert(0, text.into());
        self.history.truncate(32);
        Ok(())
    }

    pub fn dismiss(&mut self) {
        self.items.clear();
        self.active = 0;
        self.wheel = 0.;
    }

    pub fn visible_rows(&self, height: gpui::Pixels) -> usize {
        // Keep at least one editable line below the picker and its toolbar.
        let space = height - px(280.);
        self.items
            .len()
            .min(((space / px(32.)) as usize).clamp(1, 4))
    }

    pub fn cancel(&mut self, buffer: &mut Buffer) {
        if let Some(original) = self.original.take() {
            *buffer = original;
        }
        self.dismiss();
    }

    pub fn refresh(&mut self, buffer: &Buffer) {
        self.dismiss();
        if buffer.mark.is_some() {
            return;
        }
        let text = buffer.text.input();
        if self.original.is_some() {
            let query = text.to_lowercase();
            self.items.extend(
                self.history
                    .iter()
                    .filter(|s| query.is_empty() || s.to_lowercase().contains(&query))
                    .cloned()
                    .map(Choice::Recall),
            );
            return;
        }
        if !buffer.selection().is_empty() || buffer.head != text.len() {
            return;
        }
        if !self.commands.is_empty() && crate::chat::slash_token(text) {
            self.items.extend(
                self.commands
                    .iter()
                    .filter(|(name, _)| name.len() > text.len() && name.starts_with(text))
                    .map(|&(name, description)| Choice::Command(name, description)),
            );
        } else if !self.history.is_empty()
            && text.chars().nth(2).is_some()
            && let Some(entry) = self
                .history
                .iter()
                .find(|s| s.len() > text.len() && s.starts_with(text))
        {
            self.items.push(Choice::Recall(entry.clone()));
        }
    }

    fn apply(&mut self, buffer: &mut Buffer) {
        match &self.items[self.active] {
            Choice::Command(name, _) => buffer.replace_all(name),
            Choice::Recall(text) => {
                if let Some(original) = self.original.take() {
                    *buffer = original;
                }
                buffer.replace(Some(0..buffer.text.len()), text);
            }
        }
        self.dismiss();
    }
}

fn preview(text: &str) -> String {
    text.chars()
        .take(120)
        .collect::<String>()
        .replace('\n', r"\n")
}

impl Draft {
    pub(crate) fn choosing_command(&self) -> bool {
        matches!(self.suggestions.items.first(), Some(Choice::Command(..)))
    }

    /// Whether Tab would accept something here.
    pub(crate) fn completing(&self) -> bool {
        self.searching() || !self.suggestions.items.is_empty()
    }

    pub(crate) fn can_complete_at_end(&self) -> bool {
        (self.suggestions.items.is_empty() || self.choosing_command())
            && !self.searching()
            && !self.canceling_composition()
            && self.buffer.selection().is_empty()
            && self.buffer.head == self.buffer.text.len()
    }

    pub(crate) fn toggle_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.searching() {
            self.suggestions.cancel(&mut self.buffer);
        } else {
            self.buffer.history.typing = None;
            self.suggestions.original = Some(std::mem::take(&mut self.buffer));
            self.suggestions.refresh(&self.buffer);
        }
        self.finish_choice(window, cx);
    }

    fn finish_choice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.layout = None;
        self.reveal = true;
        window.focus(&self.focus, cx);
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    pub(super) fn suggestion_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let stroke = &event.keystroke;
        if stroke.modifiers != gpui::Modifiers::default() || event.prefer_character_input {
            return false;
        }
        let command = self.choosing_command();
        let search = self.searching();
        let menu = &mut self.suggestions;
        let count = menu.items.len();
        match stroke.key.as_str() {
            "escape" if search || count != 0 => {
                menu.cancel(&mut self.buffer);
                self.finish_choice(window, cx);
            }
            "up" | "down" if search || command || count > 1 => {
                if count != 0 {
                    let step = if stroke.key == "up" { count - 1 } else { 1 };
                    menu.active = (menu.active + step) % count;
                    cx.notify();
                }
            }
            "tab" | "enter" if command || search || (stroke.key == "tab" && count != 0) => {
                if !event.is_held && count != 0 {
                    menu.apply(&mut self.buffer);
                    self.finish_choice(window, cx);
                }
            }
            _ => return false,
        }
        true
    }

    fn scroll_choices(&mut self, e: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let menu = &mut self.suggestions;
        if menu.items.is_empty() {
            return;
        }
        menu.wheel -= match e.delta {
            ScrollDelta::Pixels(p) => f32::from(p.y) / 32.,
            ScrollDelta::Lines(p) => p.y / 3.,
        };
        let steps = menu.wheel.trunc() as isize;
        menu.wheel -= steps as f32;
        if steps != 0 {
            menu.active = menu
                .active
                .saturating_add_signed(steps)
                .min(menu.items.len() - 1);
            cx.notify();
        }
        cx.stop_propagation();
    }

    pub(super) fn suggestion_panel(&self, rows: usize, cx: &Context<Self>) -> Option<Div> {
        let menu = &self.suggestions;
        let count = menu.items.len();
        if !self.searching() && count == 0 {
            return None;
        }
        let mut panel = div()
            .flex()
            .flex_col()
            .flex_none()
            .mb_2()
            .bg(rgb(0x101925))
            .rounded_md()
            .p_1()
            .text_size(crate::theme::ui_text(cx))
            .text_color(rgb(0xc8d7e8))
            .line_height(px(24.))
            .on_scroll(cx.listener(Self::scroll_choices));
        if self.searching() {
            let button = |name: &'static str| {
                div()
                    .id(name)
                    .cursor_pointer()
                    .px_2()
                    .rounded_md()
                    .text_color(rgb(0xc2d6ee))
                    .hover(|s| s.bg(rgb(0x28394d)))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .child(tr(name))
            };
            panel = panel.child(
                div()
                    .flex()
                    .px_2()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .text_color(rgb(crate::SKY))
                            .child(tr("Draft history   ·   This tab")),
                    )
                    .when(!menu.history.is_empty(), |s| {
                        s.child(button("Clear all").on_click(cx.listener(|this, _, _, cx| {
                            this.suggestions.history.clear();
                            this.suggestions.dismiss();
                            cx.notify();
                        })))
                    })
                    .child(
                        button("Cancel   Esc")
                            .flex()
                            .items_center()
                            .gap_1()
                            .px_1()
                            .child(crate::icon!("x", 15.))
                            .on_click(cx.listener(|this, _, w, cx| {
                                if this.searching() && !this.composing() {
                                    this.toggle_history(w, cx);
                                }
                            })),
                    ),
            );
            if count == 0 && !self.composing() {
                let tip = if menu.history.is_empty() {
                    "No drafts yet. Use Ctrl+S in the editor to save one."
                } else {
                    "No match. Try a shorter search."
                };
                panel = panel.child(div().px_2().text_color(rgb(0x96aabe)).child(tr(tip)));
            }
        }
        let first = (menu.active + 1).saturating_sub(rows);
        for (i, item) in menu.items.iter().enumerate().skip(first).take(rows) {
            let selected = i == menu.active;
            let (label, detail) = match item {
                Choice::Command(name, description) => {
                    ((*name).to_owned(), tr(description).to_owned())
                }
                Choice::Recall(text) => (tr("History").to_owned(), preview(text)),
            };
            let choice = item.clone();
            let hint = if self.searching() { tr("Enter") } else { "Tab" };
            let hint = if count > 1 {
                format!("{} / {count}    {hint}", i + 1)
            } else {
                hint.into()
            };
            panel = panel.child(
                div()
                    .id(("suggestion", i))
                    .role(gpui::Role::ListBoxOption)
                    .aria_label(format!("{label} {detail}"))
                    .aria_selected(selected)
                    .said_when(selected, format!("{label} {detail}"))
                    .aria_position_in_set(i)
                    .aria_size_of_set(count)
                    .flex()
                    .items_center()
                    .gap_3()
                    .rounded_md()
                    .px_2()
                    .py_1()
                    .cursor_pointer()
                    .when(selected, |s| s.bg(rgb(0x184362)))
                    .hover(|s| s.bg(rgb(0x293d54)))
                    .child(div().flex_none().text_color(rgb(0x9fe5d6)).child(label))
                    .child(div().flex_1().min_w_0().truncate().child(detail))
                    .when(selected, |s| {
                        s.child(
                            div()
                                .flex_none()
                                .text_size(crate::theme::ui_text(cx))
                                .text_color(rgb(0xb7cfe0))
                                .when(count > 1, |s| {
                                    s.flex()
                                        .items_center()
                                        .gap_1()
                                        .child(crate::icon!("arrow-up-down", 14.))
                                })
                                .child(hint),
                        )
                    })
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(cx.listener(move |this, _, w, cx| {
                        if this.suggestions.items.get(i) == Some(&choice) {
                            this.suggestions.active = i;
                            this.suggestions.apply(&mut this.buffer);
                            this.finish_choice(w, cx);
                        }
                    })),
            );
        }
        Some(panel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buffer(text: &str) -> Buffer {
        let mut b = Buffer::default();
        b.replace(None, text);
        b
    }

    #[test]
    fn recall_deduplicates_and_evicts_the_oldest_draft() {
        let mut s = Suggestions::default();
        assert!(s.remember("  \n").is_err());
        assert!(s.remember(&"a".repeat(8193)).is_err());
        for i in 0..32 {
            s.remember(&format!("Draft {i}")).unwrap();
        }
        s.remember("Draft 0").unwrap();
        s.remember("中文\nDraft last").unwrap();
        assert_eq!(s.history.len(), 32);
        assert_eq!(&*s.history[1], "Draft 0");
        assert!(!s.history.iter().any(|entry| &**entry == "Draft 1"));
        s.original = Some(buffer("unsaved"));
        let mut query = buffer("dRAft L");
        s.refresh(&query);
        assert_eq!(s.items.len(), 1);
        s.apply(&mut query);
        assert_eq!(query.text.input(), "中文\nDraft last");
        assert!(s.original.is_none());
        assert!(query.undo());
        assert_eq!(query.text.input(), "unsaved");
    }

    #[test]
    fn search_cancel_restores_the_original_selection_and_never_completes_preedit() {
        let mut s = Suggestions::default();
        let mut original = buffer("中a🙂");
        original.head = 3;
        s.original = Some(original);
        s.remember("历史").unwrap();
        let mut b = Buffer::default();
        b.preedit(None, "历", None);
        s.refresh(&b);
        assert!(s.items.is_empty());
        s.cancel(&mut b);
        assert_eq!(b.text.input(), "中a🙂");
        assert_eq!((b.anchor, b.head), (8, 3));
    }

    #[test]
    fn claude_completes_only_a_partial_command_at_the_end_of_an_unmarked_draft() {
        let mut s = Suggestions {
            commands: crate::chat::CLAUDE_COMMANDS,
            ..Default::default()
        };
        for text in [
            "see /h",
            "/help a",
            "/home/user",
            "x/h",
            "/help\n",
            "🙂\n/mo",
            "/model",
        ] {
            s.refresh(&buffer(text));
            assert!(s.items.is_empty(), "{text}");
        }
        let mut b = buffer("/mo");
        b.anchor -= 1;
        s.refresh(&b);
        assert!(s.items.is_empty());
        b.anchor = b.head;
        s.refresh(&b);
        s.apply(&mut b);
        assert_eq!(b.text.input(), "/model");
        assert!(s.items.is_empty());
        assert!(b.undo());
        assert_eq!(b.text.input(), "/mo");
        b.preedit(None, "中", None);
        s.refresh(&b);
        assert!(s.items.is_empty());
    }
}
