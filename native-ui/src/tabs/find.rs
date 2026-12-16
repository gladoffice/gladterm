//! Search a single snapshot. Typing, selecting and copying never move the PTY.
use super::{Panel, Tabs, wire::Transcript};
use crate::{
    i18n::{msg, tr},
    reader::Draft,
};
use gpui::{
    ClipboardItem, Context, Div, Entity, FontWeight, HighlightStyle, KeyDownEvent, Modifiers,
    MouseButton, ScrollStrategy, StyledText, Subscription, Task, UniformListScrollHandle, Window,
    div, prelude::*, px, rgb, uniform_list,
};
use std::{
    collections::HashSet,
    ops::Range,
    sync::{Arc, LazyLock},
    time::Duration,
};

#[derive(Default, Clone, Copy)]
struct Options {
    ignore_case: bool,
    regex: bool,
    quick_select: bool,
}

#[derive(Clone, Copy)]
enum Toggle {
    Case,
    Regex,
    QuickSelect,
}

enum Notice {
    Shortcuts,
    Status(&'static str),
    Error(String),
}

// Keep byte ranges in the original line. A case fold can change the byte
// length of a character, and regex matches need not be as long as the query.
type Hit = (usize, Range<usize>);

fn matches(snapshot: &Transcript, find: impl Fn(&str) -> Option<Range<usize>>) -> Vec<Hit> {
    snapshot
        .lines
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, (_, line))| !line.is_empty())
        .filter_map(|(i, (_, line))| find(line).map(|range| (i, range)))
        .collect()
}

fn quick_hits(snapshot: &Transcript, filter: &regex::Regex) -> Vec<Hit> {
    // Match whole URLs before their path or a commit ID inside them. Only the
    // path alternative consumes a leading delimiter, outside capture 1.
    static ITEM: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r#"(?x)
                (?i:https?)://(?:[^\s<>"'`()，。]|\([^\s()]*\))+
                | (?:^|[\s<("'`=:\[：]) ([\w.~-]*/[^\s<>"'`():,\]，。]+)
                | \b(?:[[:xdigit:]]{7,40}|[[:xdigit:]]{64})\b
            "#,
        )
        .unwrap()
    });
    let mut hits = Vec::new();
    let mut seen = HashSet::new();
    for (i, (_, line)) in snapshot.lines.iter().enumerate().rev() {
        for item in ITEM.captures_iter(line) {
            let m = item.get(1).unwrap_or_else(|| item.get(0).unwrap());
            let text = m.as_str().trim_end_matches(['.', ',', ';', ':', '!', '?']);
            if filter.is_match(text) && seen.insert(text) {
                hits.push((i, m.start()..m.start() + text.len()));
            }
        }
    }
    hits
}

fn pattern_hits(
    snapshot: &Transcript,
    query: &str,
    options: Options,
) -> Result<Vec<Hit>, regex::Error> {
    let escaped;
    let pattern = if options.regex {
        query
    } else {
        escaped = regex::escape(query);
        &escaped
    };
    let regex = regex::RegexBuilder::new(pattern)
        .case_insensitive(options.ignore_case)
        .build()?;
    if options.quick_select {
        return Ok(quick_hits(snapshot, &regex));
    }
    Ok(matches(snapshot, |line| {
        regex.find(line).map(|m| m.range())
    }))
}

pub(super) struct Find {
    input: Entity<Draft>,
    _subscription: Subscription,
    _load: Task<()>,
    snapshot: Option<Arc<Transcript>>,
    options: Options,
    search: Option<Task<()>>,
    query: String,
    hits: Vec<Hit>,
    selected: usize,
    scroll: UniformListScrollHandle,
    notice: Notice,
}

impl Find {
    fn toggle(&mut self, toggle: Toggle, cx: &mut Context<Tabs>) {
        if self.input.read(cx).composing() {
            return;
        }
        match toggle {
            Toggle::Case => self.options.ignore_case ^= true,
            Toggle::Regex => self.options.regex ^= true,
            Toggle::QuickSelect => self.options.quick_select ^= true,
        }
        self.filter(cx);
        cx.notify();
    }

    fn filter(&mut self, cx: &mut Context<Tabs>) {
        // Dropping the previous GPUI task cancels delivery of stale hits.
        self.search = None;
        self.query = self.input.read(cx).text().to_owned();
        self.selected = 0;
        self.hits.clear();
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        let options = self.options;
        if !options.quick_select
            && (self.query.is_empty() || !(options.regex || options.ignore_case))
        {
            let query = self.query.as_str();
            return self.show_hits(matches(snapshot, |line| {
                line.find(query).map(|at| at..at + query.len())
            }));
        }
        self.notice = Notice::Status(tr("Searching…"));
        let query = self.query.clone();
        let snapshot = snapshot.clone();
        let job = cx.background_spawn(async move {
            async_io::Timer::after(Duration::from_millis(40)).await;
            pattern_hits(&snapshot, &query, options)
        });
        self.search = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |tabs, cx| {
                if let Some(Panel::Find(f)) = &mut tabs.panel {
                    match result {
                        Ok(hits) => f.show_hits(hits),
                        Err(regex::Error::Syntax(error)) => {
                            let reason = error.lines().last().unwrap_or("Invalid pattern");
                            f.notice = Notice::Error(msg(
                                "Regex {}. Edit the pattern or press Alt+R for text.",
                                &[&tr(reason)],
                            ));
                        }
                        Err(_) => {
                            f.notice =
                                Notice::Error(tr("Query too complex. Try a shorter search.").into())
                        }
                    }
                    cx.notify();
                }
            });
        }));
    }

    fn show_hits(&mut self, hits: Vec<Hit>) {
        self.notice = Notice::Shortcuts;
        self.hits = hits;
        if !self.hits.is_empty() {
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
    }

    fn copy(&mut self, cx: &mut Context<Tabs>) {
        if let Some((i, span)) = self.hits.get(self.selected) {
            let line = &self.snapshot.as_ref().unwrap().lines[*i].1;
            let (text, notice) = if self.options.quick_select {
                (&line[span.clone()], "Copied selected text.")
            } else {
                (line.as_str(), "Copied full line")
            };
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
            self.notice = Notice::Status(tr(notice));
            cx.notify();
        }
    }

    fn render_rows(&self, range: Range<usize>, cx: &Context<Tabs>) -> Vec<gpui::Stateful<Div>> {
        let ui = crate::theme::Theme::get(cx).ui();
        range
            .map(|index| {
                let (i, ref span) = self.hits[index];
                let at = span.start;
                let line = &self.snapshot.as_ref().unwrap().lines[i].1;
                // Keep the first match visible even on a very long wrapped line.
                let start = line.ceil_char_boundary(at.saturating_sub(24));
                let end = line.floor_char_boundary(line.len().min(at + 240));
                let len = span.end.min(end) - at;
                let text = StyledText::new(line[start..end].to_owned()).with_highlights(
                    (len > 0).then_some((
                        at - start..at - start + len,
                        HighlightStyle {
                            background_color: Some(rgb(0x65502b).into()),
                            color: Some(rgb(0xffdf8c).into()),
                            ..Default::default()
                        },
                    )),
                );
                div()
                    .id(("match", index))
                    .h(px(36.))
                    .w_full()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(ui.hover)))
                    .when(index == self.selected, |s| s.bg(rgb(ui.selected)))
                    .child(
                        div()
                            .w(px(42.))
                            .flex_none()
                            .text_size(px(12.))
                            .text_color(rgb(ui.link))
                            .child(format!("{}", i + 1)),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(text))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(cx.listener(move |tabs, _, _, cx| {
                        if let Some(Panel::Find(f)) = &mut tabs.panel {
                            f.selected = index;
                            f.notice = Notice::Shortcuts;
                            cx.notify();
                        }
                    }))
            })
            .collect()
    }

    pub(super) fn render(&self, card: Div, watching: bool, cx: &Context<Tabs>) -> Div {
        let ui = crate::theme::Theme::get(cx).ui();
        let count = if self.hits.is_empty() && !matches!(self.notice, Notice::Shortcuts) {
            String::new()
        } else if self.hits.is_empty() {
            tr("No matches").to_owned()
        } else if self.options.quick_select {
            format!("{} / {}", self.selected + 1, self.hits.len())
        } else {
            msg("{} / {} lines", &[&(self.selected + 1), &self.hits.len()])
        };
        let footer = div().text_color(rgb(ui.muted)).text_size(px(13.));
        let footer = match &self.notice {
            Notice::Error(error) => footer.rounded_md().px_2().py_1()
                .bg(rgb(0x482d34)).text_color(rgb(0xffb7a3)).child(error.clone()),
            Notice::Status(text) => footer.child(*text),
            Notice::Shortcuts => footer.child(tr(if self.options.quick_select {
                "URLs, paths and commit IDs   ·   ↑ ↓   Select     Enter   Copy     F5   Refresh     Esc   Back"
            } else if watching {
                "Read only   ·   ↑ ↓   Select     Ctrl Shift C   Copy     F5   Refresh     Esc   Back"
            } else {
                "↑ ↓   Select     Enter   Jump     Ctrl Shift C   Copy     F5   Refresh     Esc   Back"
            })),
        };
        let copy = if self.options.quick_select {
            "Copy match"
        } else {
            "Copy line"
        };
        let copy_button = div()
            .id(copy)
            .px_3()
            .py_1()
            .rounded_md()
            .bg(rgb(ui.control))
            .text_color(rgb(ui.text))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(ui.hover)))
            .child(tr(copy))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(|tabs, _, _, cx| {
                if let Some(Panel::Find(f)) = &mut tabs.panel {
                    f.copy(cx)
                }
            }));
        let toggle =
            |label: &'static str, binding: &'static str, setting: Toggle, enabled: bool| {
                div()
                    .id(label)
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .text_size(px(13.))
                    .when(enabled, |s| s.bg(rgb(ui.selected)).text_color(rgb(ui.text)))
                    .when(!enabled, |s| {
                        s.bg(rgb(ui.control)).text_color(rgb(ui.muted))
                    })
                    .hover(|s| s.bg(rgb(ui.hover)))
                    .child(if enabled { "✓" } else { "○" })
                    .child(tr(label))
                    .child(div().text_size(px(11.)).opacity(0.8).child(binding))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(cx.listener(move |tabs, _, _, cx| {
                        if let Some(Panel::Find(f)) = &mut tabs.panel {
                            f.toggle(setting, cx);
                        }
                    }))
            };
        card.max_w(px(840.))
            .h_full()
            .child(
                div()
                    .flex()
                    .gap_3()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tr("Find in terminal")),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(rgb(ui.link))
                            .child(count),
                    )
                    .when(watching, |row| {
                        row.child(div().text_size(px(13.)).child(tr("Watching")))
                    })
                    .child(copy_button)
                    .child(Tabs::panel_close(cx)),
            )
            .child(self.input.clone())
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(toggle(
                        "Match case",
                        "Alt+C",
                        Toggle::Case,
                        !self.options.ignore_case,
                    ))
                    .child(toggle("Regex", "Alt+R", Toggle::Regex, self.options.regex))
                    .child(toggle(
                        "Quick Select",
                        "Alt+Q",
                        Toggle::QuickSelect,
                        self.options.quick_select,
                    )),
            )
            .child(
                uniform_list(
                    "results",
                    self.hits.len(),
                    cx.processor(|tabs, range, _, cx| {
                        let Some(Panel::Find(f)) = &tabs.panel else {
                            return vec![];
                        };
                        f.render_rows(range, cx)
                    }),
                )
                .track_scroll(&self.scroll)
                .flex_1(),
            )
            .child(footer)
    }
}

impl Tabs {
    pub(super) fn find(&mut self, quick_select: bool, window: &mut Window, cx: &mut Context<Self>) {
        let page = self.pages[self.current].1.read(cx);
        let path = page.route.path().to_owned();
        let instance = page.view.instance.clone();
        let id = page.view.id;
        let (input, options) = if let Some(Panel::Find(f)) = &self.panel {
            (f.input.clone(), f.options)
        } else {
            let input = cx.new(|cx| {
                let mut draft = Draft::new(cx);
                draft.composer = Some(gladterm_plugin::Composer {
                    label: tr("Find").into(),
                    placeholder: tr("Search recent output").into(),
                    rows: 1,
                    monospace: false,
                    side: false,
                });
                draft
            });
            (
                input,
                Options {
                    quick_select,
                    ..Default::default()
                },
            )
        };
        let subscription = cx.observe(&input, |tabs, input, cx| {
            if let Some(Panel::Find(f)) = &mut tabs.panel
                && f.query != input.read(cx).text()
            {
                f.filter(cx);
                cx.notify();
            }
        });
        let job = cx.background_spawn(async move { Transcript::load(&path, &instance, id).await });
        let load = cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |tabs, cx| {
                if let Some(Panel::Find(f)) = &mut tabs.panel {
                    match result {
                        Ok(snapshot) => {
                            f.snapshot = Some(Arc::new(snapshot));
                            f.filter(cx);
                        }
                        Err(e) => {
                            f.notice =
                                Notice::Error(msg("{}  ·  F5 to retry or Esc to go back.", &[&e]))
                        }
                    }
                    cx.notify();
                }
            });
        });
        let focus = input.read(cx).focus.clone();
        self.present(
            Panel::Find(Box::new(Find {
                input,
                _subscription: subscription,
                _load: load,
                snapshot: None,
                options,
                search: None,
                query: String::new(),
                hits: vec![],
                selected: 0,
                scroll: Default::default(),
                notice: Notice::Status(tr("Reading terminal history…")),
            })),
            window,
            cx,
        );
        window.focus(&focus, cx);
    }

    pub(super) fn find_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Panel::Find(f)) = &mut self.panel else {
            return;
        };
        if !window.is_window_active()
            || f.input.read(cx).composing()
            || event.prefer_character_input
        {
            return;
        }
        let k = &event.keystroke;
        if k.modifiers == Modifiers::alt() {
            let toggle = match k.key.as_str() {
                "c" => Toggle::Case,
                "r" => Toggle::Regex,
                "q" => Toggle::QuickSelect,
                _ => return,
            };
            if !event.is_held {
                f.toggle(toggle, cx);
            }
            cx.stop_propagation();
            return;
        }
        if k.modifiers == (Modifiers::secondary_key(cx) | Modifiers::shift()) && k.key == "c" {
            f.copy(cx);
            cx.stop_propagation();
            return;
        }
        if k.modifiers != Modifiers::default() {
            return;
        }
        match k.key.as_str() {
            "escape" => self.show(window, cx),
            "f5" if !event.is_held => {
                let quick = f.options.quick_select;
                self.find(quick, window, cx)
            }
            "up" | "down" if !f.hits.is_empty() => {
                let n = f.hits.len();
                f.selected = if k.key == "up" {
                    (f.selected + n - 1) % n
                } else {
                    (f.selected + 1) % n
                };
                f.scroll.scroll_to_item(f.selected, ScrollStrategy::Center);
                f.notice = Notice::Shortcuts;
                cx.notify();
            }
            "enter" => {
                cx.stop_propagation();
                if event.is_held {
                    return;
                }
                if f.options.quick_select {
                    return f.copy(cx);
                }
                let page = self.pages[self.current].1.read(cx);
                if page.view.watching() {
                    return;
                }
                let Some(&(i, _)) = f.hits.get(f.selected) else {
                    return;
                };
                let snapshot = f.snapshot.as_ref().unwrap();
                let delta = snapshot.lines[i].0.saturating_sub(snapshot.offset);
                let result = page.view.jump(delta, snapshot.seq);
                let rx = match result {
                    Ok(rx) => rx,
                    Err(error) => {
                        f.notice = Notice::Error(tr(&error).to_owned());
                        cx.notify();
                        return;
                    }
                };
                self.present(Panel::Busy, window, cx);
                cx.spawn_in(window, async move |this, cx| {
                    let reply = rx.recv().await.unwrap_or_else(|_| {
                        Err("Disconnected. Reconnect before searching.".into())
                    });
                    let _ = this.update_in(cx, |tabs, w, cx| {
                        tabs.finish_pending(None, w, cx);
                        if let Err(e) = reply {
                            tabs.pages[tabs.current]
                                .1
                                .update(cx, |page, cx| page.status(e, cx));
                        }
                    });
                })
                .detach();
                return;
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_select_keeps_distinct_items_with_original_spelling_and_newest_context() {
        let snapshot = Transcript {
            seq: 1,
            offset: 0,
            lines: vec![
                (1, "abc1234 /tmp/file.txt:23:5 src/main.rs".into()),
                (
                    0,
                    "中文(https://example.org/a_(b)?id=abc1234), abc1234 ~/文档/log.txt。".into(),
                ),
            ],
        };
        let options = Options {
            quick_select: true,
            ..Options::default()
        };
        let hits = pattern_hits(&snapshot, "", options).unwrap();
        let items: Vec<_> = hits
            .into_iter()
            .map(|(i, span)| (i, &snapshot.lines[i].1[span]))
            .collect();
        assert_eq!(
            items,
            [
                (1, "https://example.org/a_(b)?id=abc1234"),
                (1, "abc1234"),
                (1, "~/文档/log.txt"),
                (0, "/tmp/file.txt"),
                (0, "src/main.rs"),
            ]
        );
        let filtered = pattern_hits(
            &snapshot,
            r"^SRC/.*\.rs$",
            Options {
                regex: true,
                ignore_case: true,
                ..options
            },
        )
        .unwrap();
        assert_eq!(filtered.len(), 1);
        let (i, span) = &filtered[0];
        assert_eq!(&snapshot.lines[*i].1[span.clone()], "src/main.rs");
    }

    #[test]
    fn case_insensitive_text_keeps_literal_punctuation_and_original_utf8_spans() {
        let snapshot = Transcript {
            seq: 1,
            offset: 0,
            lines: vec![(1, "中文K.42".into()), (0, "Ka".into())],
        };
        let options = Options {
            ignore_case: true,
            ..Options::default()
        };
        let hits = pattern_hits(&snapshot, "k.", options).unwrap();
        assert_eq!(hits, [(0, 6..10)]);
    }

    #[test]
    fn regex_returns_first_span_per_nonempty_line_newest_first() {
        let snapshot = Transcript {
            seq: 1,
            offset: 0,
            lines: vec![
                (2, "日志1和2".into()),
                (1, String::new()),
                (0, "中文123".into()),
            ],
        };
        let options = Options {
            regex: true,
            ..Options::default()
        };
        let hits = pattern_hits(&snapshot, r"\d+", options).unwrap();
        assert_eq!(hits, [(2, 6..9), (0, 6..7)]);
        let ends = pattern_hits(&snapshot, "$", options).unwrap();
        assert_eq!(ends, [(2, 9..9), (0, 11..11)]);
        assert!(pattern_hits(&snapshot, "[", options).is_err());
    }
}
