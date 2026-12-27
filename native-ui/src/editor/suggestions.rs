//! Local to one tab. No terminal input, clipboard monitoring or plugin callbacks.
use super::{Buffer, Draft};
use crate::i18n::tr;
use crate::speech::Spoken;
use gpui::{
    Context, Div, KeyDownEvent, MouseButton, ScrollDelta, ScrollEvent, Window, div, prelude::*, px,
    rgb,
};

#[derive(Default)]
pub(super) struct Suggestions {
    pub commands: &'static [(&'static str, &'static str)],
    items: Vec<(&'static str, &'static str)>,
    active: usize,
    wheel: f32,
}

impl Suggestions {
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

    pub fn refresh(&mut self, buffer: &Buffer) {
        self.dismiss();
        if buffer.mark.is_some() {
            return;
        }
        let text = buffer.text.input();
        if !buffer.selection().is_empty() || buffer.head != text.len() {
            return;
        }
        if !self.commands.is_empty() && crate::chat::slash_token(text) {
            self.items.extend(
                self.commands
                    .iter()
                    .filter(|(name, _)| name.len() > text.len() && name.starts_with(text))
                    .copied(),
            );
        }
    }

    fn apply(&mut self, buffer: &mut Buffer) {
        buffer.replace_all(self.items[self.active].0);
        self.dismiss();
    }
}

impl Draft {
    pub(crate) fn choosing_command(&self) -> bool {
        !self.suggestions.items.is_empty()
    }

    pub(crate) fn can_complete_at_end(&self) -> bool {
        !self.canceling_composition()
            && self.buffer.selection().is_empty()
            && self.buffer.head == self.buffer.text.len()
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
        let menu = &mut self.suggestions;
        let count = menu.items.len();
        if count == 0 {
            return false;
        }
        match stroke.key.as_str() {
            "escape" => {
                menu.dismiss();
                self.finish_choice(window, cx);
            }
            "up" | "down" => {
                let step = if stroke.key == "up" { count - 1 } else { 1 };
                menu.active = (menu.active + step) % count;
                cx.notify();
            }
            "tab" | "enter" => {
                if !event.is_held {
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
        if count == 0 {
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
        let first = (menu.active + 1).saturating_sub(rows);
        for (i, &choice) in menu.items.iter().enumerate().skip(first).take(rows) {
            let selected = i == menu.active;
            let (label, description) = choice;
            let detail = tr(description);
            let hint = if count > 1 {
                format!("{} / {count}    Tab", i + 1)
            } else {
                "Tab".into()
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
