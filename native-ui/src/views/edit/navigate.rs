use super::{
    Buffer, Draft, Edit, UiColors, Views,
    find_replace::{Action, Hit, MAX_CURSORS, Options, Refused, Search},
};
use crate::{
    chat_view::{Found, TextEdit},
    context_menu::matches_shortcut,
    i18n::{msg, shortcut, tr},
    platform::{
        process::CancelOnDrop,
        shortcuts::{alt_key, match_step},
    },
    project_search::pattern,
    views::{
        browser::{tool, tool_icon},
        strip,
        summary::properties_button,
        tip,
    },
};
use gpui::{
    Context, Div, Entity, KeyDownEvent, Modifiers, MouseButton, Subscription, Task, Window, div,
    prelude::*, px, rgb,
};
use std::ops::Range;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Mode {
    Find,
    Replace,
    Line,
}

struct Prompt {
    mode: Mode,
    input: Entity<Draft>,
    replacement: Option<Entity<Draft>>,
    error: Option<String>,
    selected: Range<usize>,
    revision: u64,
    in_selection: bool,
    empty_at: Option<usize>,
    // The caret follows replaced text. An empty match there belongs to it.
    replaced: bool,
    pending: Option<(Task<()>, CancelOnDrop)>,
    /// Marks the matches while the user types.
    _typing: Subscription,
}

impl Prompt {
    fn composing(&self, cx: &gpui::App) -> bool {
        self.input.read(cx).canceling_composition()
            || self
                .replacement
                .as_ref()
                .is_some_and(|field| field.read(cx).canceling_composition())
    }
}

#[derive(Default)]
pub(super) struct Navigation {
    prompt: Option<Prompt>,
    last_find: String,
    replace: String,
    options: Options,
}

#[derive(Clone, Copy)]
enum Toggle {
    Case,
    Word,
    Regex,
    Selection,
}

impl Edit {
    pub(super) fn navigation_buttons(&self, bar: Div, ui: UiColors, cx: &Context<Views>) -> Div {
        let Buffer::Code(code) = &self.buffer else {
            return bar;
        };
        let (line, column) = code.read(cx).line_column();
        let position = div().child(msg("Ln {}, Col {}", &[&line, &column]));
        let search = div().child(
            crate::icons::search()
                .size(px(15.))
                .text_color(rgb(ui.text)),
        );
        bar.child(
            tool("Go to line", position, ui)
                .w_auto()
                .px_1()
                .on_click(Self::listener(cx, |edit, _, w, cx| {
                    edit.open_prompt(Mode::Line, w, cx)
                })),
        )
        .when(!self.document.original.borrow().is_new(), |bar| {
            bar.child(properties_button(ui, cx))
        })
        .child(
            tool("Find", search, ui).on_click(Self::listener(cx, |edit, _, w, cx| {
                edit.open_prompt(Mode::Find, w, cx)
            })),
        )
    }

    pub(super) fn navigation_body(&self, pane: Div, ui: UiColors, cx: &Context<Views>) -> Div {
        let pane = pane.capture_key_down(Self::listener(cx, Self::navigation_key));
        let Some(prompt) = &self.navigation.prompt else {
            return pane;
        };
        let submit = |label, icon, action| {
            let key = match action {
                Action::Next | Action::Replace => shortcut("Enter"),
                Action::Previous => shortcut("Shift+Enter"),
                Action::ReplaceAll => shortcut("Ctrl+Alt+Enter"),
                Action::SelectAll => shortcut("Alt+Enter"),
            };
            tool_icon(label, icon, ui)
                .tooltip(tip(format!("{}    {key}", tr(label))))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .on_click(Self::listener(cx, move |edit, _, w, cx| {
                    edit.submit_prompt(action, w, cx)
                }))
        };
        let toggle = |label, icon, key, kind, active| {
            tool_icon(label, icon, ui)
                .aria_selected(active)
                .when(active, |s| s.bg(rgb(ui.selected)).text_color(rgb(ui.link)))
                .tooltip(tip(format!("{}    {}", tr(label), shortcut(key))))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .on_click(Self::listener(cx, move |edit, _, _, cx| {
                    edit.toggle_find(kind, cx)
                }))
        };
        let options = self.navigation.options;
        let replacing = prompt.mode == Mode::Replace;
        let bar = strip(ui, cx).min_h(px(40.)).py_1().flex_wrap();
        let bar = if prompt.mode == Mode::Line {
            bar.child(crate::speech::text(tr("Go to line")))
                .child(div().min_w_0().flex_1().child(prompt.input.clone()))
                .child(submit(
                    "Go to line",
                    crate::icon!("corner-down-left", 15.),
                    Action::Next,
                ))
        } else {
            let arrow = if replacing {
                crate::icon!("chevron-down", 15.)
            } else {
                crate::icon!("chevron-right", 15.)
            };
            bar.child(
                tool_icon("Replace", arrow, ui)
                    .id("show-replace")
                    .tooltip(tip(format!("{}    {}", tr("Replace"), shortcut("Ctrl+H"))))
                    .on_click(Self::listener(cx, move |edit, _, w, cx| {
                        edit.open_prompt(if replacing { Mode::Find } else { Mode::Replace }, w, cx)
                    })),
            )
            .child(div().min_w(px(70.)).flex_1().child(prompt.input.clone()))
            .child(toggle(
                "Match case",
                crate::icon!("case-sensitive", 16.),
                "Alt+C",
                Toggle::Case,
                !options.ignore_case,
            ))
            .child(toggle(
                "Whole word",
                crate::icon!("whole-word", 16.),
                "Alt+W",
                Toggle::Word,
                options.word,
            ))
            .child(toggle(
                "Regex",
                crate::icon!("regex", 16.),
                "Alt+R",
                Toggle::Regex,
                options.regex,
            ))
            .when(prompt.in_selection || !prompt.selected.is_empty(), |bar| {
                bar.child(toggle(
                    "Find in selection",
                    crate::icon!("scan-text", 16.),
                    "Alt+L",
                    Toggle::Selection,
                    prompt.in_selection,
                ))
            })
            .child(submit(
                "Find previous",
                crate::icon!("arrow-up", 15.),
                Action::Previous,
            ))
            .child(submit(
                "Find next",
                crate::icon!("arrow-down", 15.),
                Action::Next,
            ))
        };
        let card = div()
            .id("editor-query")
            .flex_none()
            .border_b_1()
            .border_color(rgb(ui.border))
            .child(
                bar.child(
                    tool("Close", crate::icon!("x", 15.), ui)
                        .on_click(Self::listener(cx, |edit, _, w, cx| {
                            edit.close_prompt(w, cx)
                        })),
                ),
            )
            .when_some(prompt.replacement.as_ref(), |p, input| {
                p.child(
                    strip(ui, cx)
                        .pb_1()
                        .pl(px(36.))
                        .child(div().min_w_0().flex_1().child(input.clone()))
                        .child(submit(
                            "Replace",
                            crate::icon!("replace", 16.),
                            Action::Replace,
                        ))
                        .child(submit(
                            "Replace all",
                            crate::icon!("replace-all", 16.),
                            Action::ReplaceAll,
                        )),
                )
            })
            .when_some(prompt.error.as_ref(), |p, error| {
                p.child(
                    div()
                        .px_2()
                        .text_color(rgb(ui.error))
                        .child(crate::speech::news(error.clone())),
                )
            })
            .when(prompt.pending.is_some(), |p| {
                p.child(
                    div()
                        .px_2()
                        .text_color(rgb(ui.muted))
                        .child(crate::speech::news(tr("Searching…"))),
                )
            });
        pane.child(card)
    }

    fn toggle_find(&mut self, kind: Toggle, cx: &mut Context<Views>) {
        let Some(p) = self.navigation.prompt.as_mut() else {
            return;
        };
        let options = &mut self.navigation.options;
        let value = match kind {
            Toggle::Case => &mut options.ignore_case,
            Toggle::Word => &mut options.word,
            Toggle::Regex => &mut options.regex,
            Toggle::Selection => {
                if p.selected.is_empty() && !p.in_selection {
                    return;
                }
                &mut p.in_selection
            }
        };
        *value = !*value;
        p.pending = None;
        p.empty_at = None;
        p.error = None;
        self.mark_found(cx);
        cx.notify();
    }

    /// Color every match of the open Find bar in the text.
    pub(super) fn mark_found(&self, cx: &mut Context<Views>) {
        let Buffer::Code(code) = &self.buffer else {
            return;
        };
        let options = self.navigation.options;
        let prompt = self.navigation.prompt.as_ref();
        let found = prompt.filter(|p| p.mode != Mode::Line).and_then(|p| {
            let query = p.input.read(cx).text();
            if query.is_empty() {
                return None;
            }
            // Enter reports a pattern that is wrong. It may still be incomplete.
            let pattern = pattern(query, !options.ignore_case, options.word, options.regex);
            Some(Found {
                pattern: pattern.ok()?,
                scope: p.in_selection.then(|| p.selected.clone()),
                revision: p.revision,
            })
        });
        code.update(cx, |draft, cx| draft.show_found(found, cx));
    }

    /// Whether the search, the line number or the language is being composed.
    pub(in crate::views) fn field_composing(&self, cx: &gpui::App) -> bool {
        let prompt = self.navigation.prompt.as_ref();
        let language = self.language_filter.as_ref();
        prompt.is_some_and(|prompt| prompt.composing(cx))
            || language.is_some_and(|filter| filter.draft.read(cx).canceling_composition())
    }

    fn navigation_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Views>) {
        let k = &e.keystroke;
        let mods = k.modifiers;
        let prompt = self.navigation.prompt.as_ref();
        if self.composing(cx) || prompt.is_some_and(|p| p.composing(cx)) {
            return;
        }
        let plain = mods == Modifiers::default();
        let query = prompt.is_some_and(|p| p.input.read(cx).focus.is_focused(w));
        let replacement = prompt.and_then(|p| p.replacement.as_ref());
        let target = replacement.is_some_and(|f| f.read(cx).focus.is_focused(w));
        match k.key.as_str() {
            _ if matches_shortcut(e, "Ctrl+G") => self.open_prompt(Mode::Line, w, cx),
            _ if matches_shortcut(e, "Ctrl+F") => self.open_prompt(Mode::Find, w, cx),
            _ if matches_shortcut(e, "Ctrl+H") => self.open_prompt(Mode::Replace, w, cx),
            "escape" if plain && prompt.is_some() => self.close_prompt(w, cx),
            "enter" | "l"
                if (query || target)
                    && prompt.is_some_and(|p| p.mode != Mode::Line)
                    && (matches_shortcut(e, "Alt+Enter")
                        || matches_shortcut(e, "Ctrl+Shift+L")) =>
            {
                self.submit_prompt(Action::SelectAll, w, cx);
            }
            "tab" if (plain || mods == Modifiers::shift()) && (query || target) => {
                let Some(p) = prompt else { return };
                let Some(field) = &p.replacement else { return };
                Self::focus_query(if query { field } else { &p.input }, w, cx);
            }
            "enter"
                if (query || target)
                    && replacement.is_some()
                    && matches_shortcut(e, "Ctrl+Alt+Enter") =>
            {
                if !e.is_held {
                    self.submit_prompt(Action::ReplaceAll, w, cx);
                }
            }
            "enter" if target && plain => {
                if !e.is_held {
                    self.submit_prompt(Action::Replace, w, cx);
                }
            }
            "enter" if query && (plain || mods == Modifiers::shift()) => self.submit_prompt(
                if mods.shift {
                    Action::Previous
                } else {
                    Action::Next
                },
                w,
                cx,
            ),
            _ if let Some(back) = match_step(k) => {
                if prompt.is_none_or(|p| p.mode == Mode::Line) {
                    self.open_prompt(Mode::Find, w, cx);
                }
                self.submit_prompt(if back { Action::Previous } else { Action::Next }, w, cx);
            }
            _ if let Some(key) = alt_key(e)
                && prompt.is_some_and(|p| p.mode != Mode::Line)
                && !crate::platform::input::types_character(e, cx) =>
            {
                let kind = match key {
                    "c" => Toggle::Case,
                    "w" => Toggle::Word,
                    "r" => Toggle::Regex,
                    "l" => Toggle::Selection,
                    _ => return,
                };
                if !e.is_held {
                    self.toggle_find(kind, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        w.prevent_default();
    }

    fn focus_query(input: &Entity<Draft>, w: &mut Window, cx: &mut Context<Views>) {
        w.focus(&input.read(cx).focus.clone(), cx);
        input.update(cx, |field, cx| field.edit(TextEdit::SelectAll, w, cx));
    }

    pub(super) fn open_prompt(&mut self, mode: Mode, w: &mut Window, cx: &mut Context<Views>) {
        let Buffer::Code(code) = &self.buffer else {
            return;
        };
        let code = code.read(cx);
        if code.canceling_composition() {
            return;
        }
        let revision = code.revision();
        let mut selected = code.file_selection();
        let mut in_selection = false;
        let mut initial = if mode == Mode::Line {
            code.line_column().0.to_string()
        } else {
            code.find_selection()
                .unwrap_or_else(|| self.navigation.last_find.clone())
        };
        if let Some(old) = self.navigation.prompt.as_ref() {
            if old.composing(cx) {
                return;
            }
            if let Some(value) = &old.replacement {
                self.navigation.replace = value.read(cx).text().into();
            }
            if old.mode != Mode::Line && mode != Mode::Line && old.revision == revision {
                initial = old.input.read(cx).text().into();
                selected = old.selected.clone();
                in_selection = old.in_selection;
            }
        }
        let input = cx.new(|cx| {
            let hint = if mode == Mode::Line { "" } else { "Find" };
            let mut field = Draft::pane_field(hint, cx).localized();
            field.set_text(initial, cx);
            field
        });
        let replacement = (mode == Mode::Replace).then(|| {
            cx.new(|cx| {
                let mut field = Draft::pane_field("Replace", cx).localized();
                field.keep_breaks = true;
                field.set_text(self.navigation.replace.clone(), cx);
                field
            })
        });
        Self::focus_query(&input, w, cx);
        let typing = cx.observe(&input, |views, _, cx| {
            if let Some(edit) = views.editor_mut() {
                edit.mark_found(cx);
            }
        });
        self.navigation.prompt = Some(Prompt {
            mode,
            input,
            replacement,
            error: None,
            selected,
            revision,
            in_selection,
            empty_at: None,
            replaced: false,
            pending: None,
            _typing: typing,
        });
        self.mark_found(cx);
        cx.notify();
    }

    fn close_prompt(&mut self, w: &mut Window, cx: &mut Context<Views>) {
        if let Some(p) = self.navigation.prompt.take() {
            if p.mode != Mode::Line {
                self.navigation.last_find = p.input.read(cx).text().to_owned();
            }
            if let Some(value) = p.replacement {
                self.navigation.replace = value.read(cx).text().to_owned();
            }
        }
        self.mark_found(cx);
        if let Buffer::Code(code) = &self.buffer {
            w.focus(&code.read(cx).focus.clone(), cx);
        }
        cx.notify();
    }

    pub(super) fn occurrence(&mut self, all: bool, w: &mut Window, cx: &mut Context<Views>) {
        let Buffer::Code(code) = &self.buffer else {
            return;
        };
        code.update(cx, |draft, cx| draft.select_occurrence(all, w, cx));
        if !all || code.read(cx).find_selection().is_none() {
            return;
        }
        // Use the cancellable search job, without interpreting a selected
        // identifier or punctuation as the user's previous regular expression.
        self.close_prompt(w, cx);
        self.open_prompt(Mode::Find, w, cx);
        let options = std::mem::take(&mut self.navigation.options);
        self.submit_prompt(Action::SelectAll, w, cx);
        self.navigation.options = options;
    }

    fn submit_prompt(&mut self, action: Action, w: &mut Window, cx: &mut Context<Views>) {
        let Buffer::Code(code) = &self.buffer else {
            return;
        };
        let Some(p) = &mut self.navigation.prompt else {
            return;
        };
        if p.composing(cx) || code.read(cx).canceling_composition() {
            return;
        }
        let query = p.input.read(cx).text().to_owned();
        if p.mode == Mode::Line {
            if let Ok(line) = query.trim().parse()
                && code.update(cx, |draft, cx| draft.go_to_line(line, w, cx))
            {
                return self.close_prompt(w, cx);
            }
            p.error = Some(msg(
                "Enter a line number from 1 to {}.",
                &[&code.read(cx).line_count()],
            ));
            cx.notify();
            return;
        }
        p.pending = None;
        p.error = None;
        cx.notify();
        if query.is_empty() {
            return;
        }
        let draft = code.read(cx);
        let revision = draft.revision();
        if revision != p.revision {
            p.selected = draft.file_selection();
            p.revision = revision;
            p.empty_at = None;
            if p.in_selection {
                p.selected = 0..0;
            }
        }
        if p.in_selection && p.selected.is_empty() {
            p.error = Some(tr("No matches").to_string());
            return;
        }
        let options = self.navigation.options;
        let selection = draft.file_selection();
        let skip_empty = selection.is_empty()
            && p.empty_at == Some(selection.start)
            && self.navigation.last_find == query
            && (action != Action::Replace || p.replaced);
        self.navigation.last_find = query.clone();
        let replacement = p
            .replacement
            .as_ref()
            .map(|field| field.read(cx).text().to_owned())
            .unwrap_or_default();
        let file = draft.file().clone();
        let scope = if p.in_selection {
            p.selected.clone()
        } else {
            0..file.byte_len()
        };
        let search = Search {
            query,
            options,
            selection,
            scope,
            action,
            replacement,
            skip_empty,
        };
        // Keep simple searches responsive to repeated F3. Long scans use an
        // immutable snapshot and are discarded if the document changes.
        if file.byte_len() <= 128 * 1024
            && options.literal()
            && !p.in_selection
            && matches!(action, Action::Next | Action::Previous)
        {
            let found = code.update(cx, |draft, cx| {
                draft.find_text(&search.query, action == Action::Previous, w, cx)
            });
            p.error = (!found).then(|| tr("No matches. Try a shorter search.").into());
            return;
        }
        let cancel = CancelOnDrop::default();
        let flag = cancel.flag();
        if file.byte_len() <= 16 * 1024 {
            let result = search.scan(&file, &flag);
            self.finish_search(action, result, w, cx);
        } else {
            let code = code.clone();
            let job = cx.background_spawn(async move {
                let result = search.scan(&file, &flag);
                (search, result)
            });
            let task = cx.spawn_in(w, async move |this, cx| {
                let (search, result) = job.await;
                let _ = this.update_in(cx, |v, w, cx| {
                    let Some(edit) = v.editor_mut() else { return };
                    if !matches!(&edit.buffer, Buffer::Code(active) if active == &code) {
                        return;
                    }
                    let Some(p) = edit.navigation.prompt.as_mut() else {
                        return;
                    };
                    p.pending = None;
                    cx.notify();
                    let draft = code.read(cx);
                    if !p.composing(cx)
                        && !draft.canceling_composition()
                        && draft.revision() == revision
                        && draft.file_selection() == search.selection
                        && p.input.read(cx).text() == search.query
                        && p.replacement
                            .as_ref()
                            .is_none_or(|field| field.read(cx).text() == search.replacement)
                    {
                        edit.finish_search(action, result, w, cx);
                    }
                });
            });
            p.pending = Some((task, cancel));
        }
    }

    fn finish_search(
        &mut self,
        action: Action,
        result: Result<Option<Hit>, Refused>,
        w: &mut Window,
        cx: &mut Context<Views>,
    ) {
        let Buffer::Code(code) = &self.buffer else {
            return;
        };
        let Some(p) = &mut self.navigation.prompt else {
            return;
        };
        match result {
            Err(Refused::Pattern(_)) => p.error = Some(tr("Invalid pattern").into()),
            Err(Refused::Group(reason)) => p.error = Some(reason),
            Ok(None) => p.error = Some(tr("No matches. Try a shorter search.").into()),
            Ok(Some(hit)) => {
                p.empty_at = hit.selection.is_empty().then_some(hit.selection.start);
                p.replaced = action == Action::Replace;
                if let Some((tree, _, _)) = &hit.change {
                    if p.in_selection {
                        p.selected.end =
                            tree.byte_len() - (code.read(cx).file().byte_len() - p.selected.end);
                    } else {
                        p.selected = 0..0;
                    }
                }
                let all = hit.extra.is_some();
                let limited = hit.limited;
                code.update(cx, |draft, cx| {
                    draft.apply_search(
                        hit.selection,
                        hit.change,
                        hit.extra.unwrap_or_default(),
                        w,
                        cx,
                    )
                });
                if all && !limited {
                    return self.close_prompt(w, cx);
                }
                if limited {
                    p.error = Some(msg(
                        "Selected the first {} matches. Use Replace all to change every match.",
                        &[&MAX_CURSORS],
                    ));
                    w.focus(&code.read(cx).focus.clone(), cx);
                }
                p.revision = code.read(cx).revision();
                // Replacing moves the end of the searched selection.
                self.mark_found(cx);
            }
        }
        cx.notify();
    }
}
