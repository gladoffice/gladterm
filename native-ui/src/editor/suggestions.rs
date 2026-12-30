//! Local to one tab. No terminal input, clipboard monitoring or plugin callbacks.
use super::{Buffer, Draft};
use crate::chat::{CLAUDE_COMMANDS, CLAUDE_OTHERS, Harness};
use crate::feed::CommandSource;
use crate::i18n::tr;
use crate::speech::Spoken;
use gpui::{
    Context, Div, KeyDownEvent, MouseButton, ScrollDelta, ScrollEvent, Window, div, prelude::*, px,
    rgb,
};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Suggestions {
    source: Option<(Harness, CommandSource)>,
    custom: Vec<(gpui::SharedString, gpui::SharedString)>,
    items: Vec<(gpui::SharedString, gpui::SharedString)>,
    open: bool,
    loaded: Option<Instant>,
    task: Option<gpui::Task<()>>,
    active: usize,
    wheel: f32,
}

impl Suggestions {
    pub fn dismiss(&mut self) {
        self.open = false;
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

    fn install(&mut self, commands: Vec<(String, String)>) {
        let codex = matches!(self.source, Some((Harness::Codex, _)));
        self.custom = commands
            .into_iter()
            .take(crate::chat_commands::LIMIT)
            .filter(|(name, detail)| crate::chat_commands::valid(name, detail, codex))
            .filter(|(name, _)| !CLAUDE_COMMANDS.iter().any(|(builtin, _)| name == builtin))
            .map(|(name, detail)| (name.into(), detail.into()))
            .collect();
        self.loaded = Some(Instant::now());
    }

    fn refresh(&mut self, buffer: &Buffer) -> bool {
        let was_open = self.open;
        self.dismiss();
        let Some((harness, _)) = self.source.as_ref() else {
            return false;
        };
        let text = buffer.text.input();
        if buffer.mark.is_some() || !buffer.selection().is_empty() || buffer.head != text.len() {
            return false;
        }
        let codex = *harness == Harness::Codex;
        let mention = text.starts_with('$') && !text.contains(char::is_whitespace);
        if !(if codex {
            mention
        } else {
            crate::chat::slash_token(text)
        }) {
            return false;
        }
        self.open = true;
        let complete = self.custom.iter().any(|(name, _)| name == text)
            || !codex
                && (CLAUDE_COMMANDS.iter().any(|(name, _)| *name == text)
                    || CLAUDE_OTHERS.split(' ').any(|name| name == text));
        if !complete {
            let matches = |name: &str| name.len() > text.len() && name.starts_with(text);
            if !codex {
                for &(name, detail) in CLAUDE_COMMANDS {
                    if matches(name) {
                        self.items.push((name.into(), tr(detail).to_owned().into()));
                    }
                }
            }
            let custom = self.custom.iter().filter(|(name, _)| matches(name));
            self.items.extend(custom.cloned());
        }
        !was_open
            && self.task.is_none()
            && self
                .loaded
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(10))
    }

    fn apply(&mut self, buffer: &mut Buffer) {
        buffer.replace_all(&self.items[self.active].0);
        self.dismiss();
    }
}

impl Draft {
    pub(crate) fn set_commands(
        &mut self,
        source: Option<(Harness, CommandSource)>,
        cx: &mut Context<Self>,
    ) {
        if self.suggestions.source != source {
            self.suggestions = Suggestions {
                source,
                ..Default::default()
            };
        }
        self.refresh_commands(cx);
    }

    pub(super) fn refresh_commands(&mut self, cx: &mut Context<Self>) {
        if !self.suggestions.refresh(&self.buffer) {
            return;
        }
        let (harness, source) = self.suggestions.source.clone().unwrap();
        let job = cx.background_spawn(source.load(harness.program()));
        self.suggestions.task = Some(cx.spawn(async move |this, cx| {
            let commands = job.await;
            let _ = this.update(cx, |draft, cx| {
                let menu = &mut draft.suggestions;
                menu.task = None;
                menu.install(commands);
                if menu.open {
                    let selected = menu.items.get(menu.active).map(|item| item.0.clone());
                    menu.refresh(&draft.buffer);
                    if let Some(name) = selected {
                        menu.active = menu
                            .items
                            .iter()
                            .position(|item| item.0 == name)
                            .unwrap_or(0);
                    }
                    cx.notify();
                }
            });
        }));
    }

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

    pub(super) fn suggestion_panel(
        &self,
        rows: usize,
        cx: &Context<Self>,
    ) -> Option<gpui::Stateful<Div>> {
        let menu = &self.suggestions;
        let count = menu.items.len();
        if count == 0 {
            return None;
        }
        let mut panel = div()
            .id("suggestions")
            .role(gpui::Role::ListBox)
            .aria_label(crate::i18n::tr("Commands"))
            .aria_size_of_set(count)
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
        for (i, choice) in menu.items.iter().enumerate().skip(first).take(rows) {
            let selected = i == menu.active;
            let choice = choice.clone();
            let (label, detail) = choice.clone();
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
                    .flex()
                    .items_center()
                    .gap_3()
                    .rounded_md()
                    .px_2()
                    .py_1()
                    .cursor_pointer()
                    .when(selected, |s| s.bg(rgb(0x184362)))
                    .hover(|s| s.bg(rgb(0x293d54)))
                    .child(
                        div()
                            .flex_shrink(1.)
                            .min_w_0()
                            .truncate()
                            .text_color(rgb(0x9fe5d6))
                            .child(label),
                    )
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
            source: Some((Harness::Claude, CommandSource::Direct(None))),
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

    #[test]
    fn opening_loads_once_and_filtering_then_choosing_only_edits_the_draft() {
        let mut menu = Suggestions {
            source: Some((Harness::Claude, CommandSource::Direct(None))),
            ..Default::default()
        };
        assert!(menu.refresh(&buffer("/")));
        assert!(!menu.refresh(&buffer("/t")));
        menu.install(vec![
            ("/tools:check".into(), "Review".into()),
            ("/model".into(), "Shadow".into()),
        ]);
        assert_eq!(menu.custom.len(), 1);
        let mut draft = buffer("/tools:c");
        assert!(!menu.refresh(&draft));
        menu.apply(&mut draft);
        assert_eq!(draft.text.input(), "/tools:check");
        assert!(draft.undo());
        assert_eq!(draft.text.input(), "/tools:c");
        assert!(!menu.refresh(&buffer("/")));
        menu.dismiss();
        menu.loaded = Some(Instant::now() - Duration::from_secs(11));
        assert!(menu.refresh(&buffer("/")));
    }

    #[test]
    fn a_complete_command_offers_no_longer_one() {
        let mut menu = Suggestions {
            source: Some((Harness::Claude, CommandSource::Direct(None))),
            ..Default::default()
        };
        menu.install(
            ["/review-all", "/model-reset", "/check", "/check-all"]
                .map(|n| (n.into(), String::new()))
                .into(),
        );
        for (text, count) in [
            ("/revie", 1),
            ("/review", 0),
            ("/model", 0),
            ("/chec", 2),
            ("/check", 0),
        ] {
            menu.refresh(&buffer(text));
            assert_eq!(menu.items.len(), count, "{text}");
        }
    }

    #[test]
    fn codex_skills_need_a_dollar_sign() {
        let mut menu = Suggestions {
            source: Some((Harness::Codex, CommandSource::Direct(None))),
            ..Default::default()
        };
        menu.install(vec![("$review".into(), "Check".into())]);
        assert!(!menu.refresh(&buffer("/re")) && menu.items.is_empty());
        let mut draft = buffer("$re");
        menu.refresh(&draft);
        menu.apply(&mut draft);
        assert_eq!(draft.text.input(), "$review");
    }
}
