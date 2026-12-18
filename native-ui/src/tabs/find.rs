//! Search snapshots of open panes. Typing, selecting and copying never move a PTY.
mod scope;
use super::{Client, Panel, Tabs, wire::Transcript};
use crate::{
    chat_view::Draft,
    i18n::{msg, tr},
};
use futures_util::{StreamExt, stream};
use gpui::{
    ClipboardItem, Context, Div, Entity, FontWeight, HighlightStyle, KeyDownEvent, Modifiers,
    MouseButton, Role, ScrollStrategy, StyledText, Subscription, Task, UniformListScrollHandle,
    Window, div, prelude::*, px, rgb, uniform_list,
};
use scope::Picker;
pub(super) use scope::Scope;
use std::{
    collections::{HashMap, HashSet},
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
type Replies = Result<async_channel::Receiver<Vec<String>>, &'static str>;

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

fn compile_query(query: &str, options: Options) -> Result<regex::Regex, regex::Error> {
    let escaped;
    let pattern = if options.regex {
        query
    } else {
        escaped = regex::escape(query);
        &escaped
    };
    regex::RegexBuilder::new(pattern)
        .case_insensitive(options.ignore_case)
        .build()
}

fn pattern_hits(snapshot: &Transcript, regex: &regex::Regex, options: Options) -> Vec<Hit> {
    if options.quick_select {
        return quick_hits(snapshot, regex);
    }
    matches(snapshot, |line| regex.find(line).map(|m| m.range()))
}

#[derive(Clone)]
struct Source {
    key: u64,
    label: String,
    current: bool,
    selected: bool,
    watching: bool,
    path: String,
    instance: String,
    id: u64,
}

impl Source {
    fn new(key: u64, page: &Client, current: bool, name: Option<&str>) -> Self {
        let name = match name {
            Some(name) => name,
            None => page
                .chat
                .as_ref()
                .map_or(tr("Terminal"), |c| c.harness.title.as_str()),
        };
        let mut label = format!("{} · {name}", page.view.id);
        if let Some(host) = page.route.host() {
            label.push_str(&format!(" · {}", host.target));
        }
        Self {
            key,
            label,
            current,
            selected: current,
            watching: page.view.watching(),
            path: page.route.path().to_owned(),
            instance: page.view.instance.clone(),
            id: page.view.id,
        }
    }

    fn jump_error(&self, error: &str) -> Notice {
        Notice::Error(
            if error == "Output changed. Search again with Ctrl Shift F." {
                msg("{} · Output changed. Press F5 to refresh.", &[&self.label])
            } else {
                format!("{} · {}", self.label, tr(error))
            },
        )
    }
}

struct Snapshot {
    source: usize,
    transcript: Transcript,
}

pub(super) struct Find {
    pub(super) chat: bool,
    pub(super) input: Entity<Draft>,
    sources: Vec<Source>,
    scope: Scope,
    picker: Option<Picker>,
    unavailable: Vec<String>,
    _subscription: Subscription,
    load: Option<Task<()>>,
    snapshots: Arc<Vec<Snapshot>>,
    options: Options,
    search: Option<Task<()>>,
    query: String,
    hits: Vec<(usize, Hit)>,
    selected: usize,
    scroll: UniformListScrollHandle,
    notice: Notice,
}

impl Find {
    fn load_replies(&mut self, replies: Replies, cx: &mut Context<Tabs>) {
        self.notice = Notice::Status(tr("Loading…"));
        self.load = Some(cx.spawn(async move |this, cx| {
            let result = match replies {
                Ok(rx) => rx
                    .recv()
                    .await
                    .map_err(|_| "Chat busy. Check the latest message and try again."),
                Err(e) => Err(e),
            };
            let _ = this.update(cx, |tabs, cx| {
                let Some(Panel::Find(f)) = &mut tabs.panel else {
                    return;
                };
                match result {
                    Ok(lines) => {
                        f.snapshots = Arc::new(vec![Snapshot {
                            source: 0,
                            transcript: Transcript {
                                seq: 0,
                                offset: 0,
                                lines: lines.into_iter().map(|s| (0, s)).collect(),
                            },
                        }]);
                        f.filter(cx);
                    }
                    Err(e) => f.notice = Notice::Error(tr(e).to_owned()),
                }
                cx.notify();
            });
        }));
    }

    fn reload(&mut self, cx: &mut Context<Tabs>) {
        self.search = None;
        self.snapshots = Arc::default();
        self.unavailable.clear();
        self.hits.clear();
        self.selected = 0;
        self.notice = Notice::Status(tr("Reading terminal history…"));
        let selected = self
            .sources
            .iter()
            .enumerate()
            .filter(|(_, s)| match self.scope {
                Scope::Current => s.current,
                Scope::All => true,
                Scope::Selected => s.selected,
            })
            .map(|(i, s)| (i, s.clone()))
            .collect::<Vec<_>>();
        let job = cx.background_spawn(async move {
            // A slow SSH connection should occupy only its own slot.
            let mut results = stream::iter(selected)
                .map(
                    |(i, s)| async move { (i, Transcript::load(&s.path, &s.instance, s.id).await) },
                )
                .buffer_unordered(4)
                .collect::<Vec<_>>()
                .await;
            results.sort_unstable_by_key(|(source, _)| *source);
            results
        });
        self.load = Some(cx.spawn(async move |this, cx| {
            let results = job.await;
            let _ = this.update(cx, |tabs, cx| {
                let Some(Panel::Find(f)) = &mut tabs.panel else {
                    return;
                };
                let mut snapshots = Vec::new();
                for (source, result) in results {
                    match result {
                        Ok(transcript) => snapshots.push(Snapshot { source, transcript }),
                        Err(e) => f.unavailable.push(format!(
                            "{} · {}",
                            f.sources[source].label,
                            tr(&e.to_string())
                        )),
                    }
                }
                if snapshots.is_empty() {
                    f.notice = Notice::Error(msg(
                        "{}  ·  F5 to retry or Esc to go back.",
                        &[&f.unavailable[0]],
                    ));
                } else {
                    f.snapshots = Arc::new(snapshots);
                    f.filter(cx);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn selected_row(&self) -> Option<(&Source, &Transcript, &Hit)> {
        let (s, hit) = self.hits.get(self.selected)?;
        let snap = &self.snapshots[*s];
        Some((&self.sources[snap.source], &snap.transcript, hit))
    }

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
        if self.snapshots.is_empty() {
            return;
        }
        let options = self.options;
        if self.snapshots.len() == 1
            && !options.quick_select
            && (self.query.is_empty() || !(options.regex || options.ignore_case))
        {
            let query = self.query.as_str();
            let hits = matches(&self.snapshots[0].transcript, |line| {
                line.find(query).map(|at| at..at + query.len())
            });
            return self.show_hits(hits.into_iter().map(|hit| (0, hit)).collect());
        }
        self.notice = Notice::Status(tr("Searching…"));
        let query = self.query.clone();
        let snapshots = self.snapshots.clone();
        let job = cx.background_spawn(async move {
            async_io::Timer::after(Duration::from_millis(40)).await;
            let regex = compile_query(&query, options)?;
            let mut rows = Vec::new();
            for (i, s) in snapshots.iter().enumerate() {
                rows.extend(
                    pattern_hits(&s.transcript, &regex, options)
                        .into_iter()
                        .map(|hit| (i, hit)),
                );
            }
            Ok(rows)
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

    fn show_hits(&mut self, hits: Vec<(usize, Hit)>) {
        self.notice = Notice::Shortcuts;
        self.hits = hits;
        if !self.hits.is_empty() {
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
    }

    fn copy(&mut self, cx: &mut Context<Tabs>) {
        if let Some((_, snapshot, (i, span))) = self.selected_row() {
            let line = &snapshot.lines[*i].1;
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
                let (s, (i, ref span)) = self.hits[index];
                let at = span.start;
                let snap = &self.snapshots[s];
                let line = &snap.transcript.lines[i].1;
                // Keep the first match visible even on a very long wrapped line.
                let start = line.ceil_char_boundary(at.saturating_sub(24));
                let end = line.floor_char_boundary(line.len().min(at + 240));
                let len = span.end.min(end) - at;
                let shown = line[start..end].to_owned();
                let text = StyledText::new(shown.clone()).with_highlights((len > 0).then_some((
                    at - start..at - start + len,
                    HighlightStyle {
                        background_color: Some(rgb(0x65502b).into()),
                        color: Some(rgb(0xffdf8c).into()),
                        ..Default::default()
                    },
                )));
                div()
                    .id(("match", index))
                    .role(Role::ListBoxOption)
                    .aria_label(shown)
                    .aria_selected(index == self.selected)
                    .aria_position_in_set(index)
                    .aria_size_of_set(self.hits.len())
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
                    .when(self.scope != Scope::Current, |row| {
                        let label = &self.sources[snap.source].label;
                        row.aria_description(label.clone()).child(
                            div()
                                .w(px(154.))
                                .truncate()
                                .text_size(crate::theme::ui_text(cx, 13.))
                                .text_color(rgb(ui.link))
                                .child(label.clone()),
                        )
                    })
                    .child(
                        div()
                            .w(px(42.))
                            .flex_none()
                            .text_size(crate::theme::ui_text(cx, 12.))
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
        let watching = self.selected_row().map_or(watching, |(s, _, _)| s.watching);
        let count = if self.hits.is_empty() && !matches!(self.notice, Notice::Shortcuts) {
            String::new()
        } else if self.hits.is_empty() {
            tr("No matches").to_owned()
        } else if self.options.quick_select {
            format!("{} / {}", self.selected + 1, self.hits.len())
        } else {
            msg("{} / {} lines", &[&(self.selected + 1), &self.hits.len()])
        };
        let footer = cx
            .global::<crate::theme::Preferences>()
            .status_bar(div())
            .text_color(rgb(ui.muted));
        let footer = match &self.notice {
            Notice::Error(error) => footer.rounded_md().px_2().py_1()
                .bg(rgb(0x482d34)).text_color(rgb(0xffb7a3)).child(error.clone()),
            Notice::Status(text) => footer.child(*text),
            Notice::Shortcuts => footer.child(tr(if self.options.quick_select && self.chat {
                "URLs, paths and commit IDs   ·   Up/Down   Select     Enter   Copy     Esc   Return to Chat"
            } else if self.options.quick_select {
                "URLs, paths and commit IDs   ·   Up/Down   Select     Enter   Copy     F5   Refresh     Esc   Back"
            } else if self.chat {
                "Recent replies   ·   Up/Down   Select     Enter   Copy line     Esc   Return to Chat"
            } else if watching {
                "Read only   ·   Up/Down   Select     Ctrl Shift C   Copy     F5   Refresh     Esc   Back"
            } else {
                "Up/Down   Select     Enter   Jump     Ctrl Shift C   Copy     F5   Refresh     Esc   Back"
            })),
        };
        let copy = if self.options.quick_select {
            "Copy match"
        } else {
            "Copy line"
        };
        let copy_button = div()
            .id(copy)
            .role(Role::Button)
            .aria_label(tr(copy))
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
                    .role(Role::CheckBox)
                    .aria_label(tr(label))
                    .aria_toggled(enabled.into())
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .text_size(crate::theme::ui_text(cx, 13.))
                    .when(enabled, |s| s.bg(rgb(ui.selected)).text_color(rgb(ui.text)))
                    .when(!enabled, |s| {
                        s.bg(rgb(ui.control)).text_color(rgb(ui.muted))
                    })
                    .hover(|s| s.bg(rgb(ui.hover)))
                    .child(crate::icons::checkbox(enabled, ui))
                    .child(tr(label))
                    .child(
                        div()
                            .text_size(crate::theme::ui_text(cx, 11.))
                            .opacity(0.8)
                            .child(binding),
                    )
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(cx.listener(move |tabs, _, _, cx| {
                        if let Some(Panel::Find(f)) = &mut tabs.panel {
                            f.toggle(setting, cx);
                        }
                    }))
            };
        let header = if self.chat {
            div()
                .flex()
                .gap_3()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .text_size(crate::theme::ui_text(cx, 20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tr("Find in Chat replies")),
                )
                .child(
                    div()
                        .text_size(crate::theme::ui_text(cx, 13.))
                        .text_color(rgb(ui.link))
                        .child(count),
                )
                .child(Tabs::panel_close(cx))
        } else {
            Tabs::search_header(Some(true), count, cx)
        };
        let card = card
            .max_w(px(840.))
            .h_full()
            .child(header)
            .child(self.input.clone())
            .when(!self.chat, |card| card.child(self.scope_bar(cx)));
        if self.picker.is_some() {
            return card.child(self.render_picker(cx));
        }
        card.when(
            !self.unavailable.is_empty() && !self.snapshots.is_empty(),
            |s| {
                s.child(
                    div()
                        .id("unavailable-sources")
                        .text_color(rgb(ui.warning))
                        .text_size(crate::theme::ui_text(cx, 13.))
                        .child(msg(
                            "{} unavailable · F5 to retry",
                            &[&self.unavailable.len()],
                        ))
                        .tooltip(super::tip(self.unavailable.join("\n"))),
                )
            },
        )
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
                ))
                .child(div().flex_1())
                .when(watching, |row| {
                    row.child(
                        div()
                            .text_size(crate::theme::ui_text(cx, 13.))
                            .child(tr("Watching")),
                    )
                })
                .child(copy_button),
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
        .children(crate::scrollbar::vertical(&self.scroll, cx))
        .child(footer)
    }
}

impl Tabs {
    pub(super) fn find(&mut self, quick_select: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, client)) = self.active_page() else {
            return;
        };
        let client = client.read(cx);
        let replies = match &client.mode {
            crate::Mode::Chat(crate::Projection::Events { channel, .. }) if client.in_chat() => {
                Some(
                    channel
                        .as_ref()
                        .ok_or("Wait for Chat to finish loading.")
                        .and_then(|c| c.replies()),
                )
            }
            _ => None,
        };
        self.open_find(quick_select, replies, Scope::Current, window, cx);
    }

    fn find_sources(&self, current: u64, cx: &Context<Self>) -> Vec<Source> {
        // Walk tabs and splits in display order, independent of creation order.
        let pages: HashMap<_, _> = self
            .pages
            .iter()
            .map(|(key, page)| (*key, page.read(cx)))
            .collect();
        let mut sources = Vec::with_capacity(pages.len());
        for group in &self.groups {
            group.tree.for_each_pane(&mut |key| {
                if let Some(page) = pages.get(&key) {
                    sources.push(Source::new(
                        key,
                        page,
                        key == current,
                        group.name.as_deref(),
                    ));
                }
            });
        }
        sources
    }

    fn present_find(&mut self, find: Box<Find>, window: &mut Window, cx: &mut Context<Self>) {
        let focus = find.input.read(cx).focus.clone();
        self.present(Panel::Find(find), window, cx);
        window.focus(&focus, cx);
    }

    pub(super) fn open_find(
        &mut self,
        quick_select: bool,
        replies: Option<Replies>,
        scope: Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((key, page)) = self.active_page().or_else(|| self.pages.first()) else {
            return;
        };
        let chat = replies.is_some();
        let sources = if chat {
            vec![Source::new(*key, page.read(cx), true, None)]
        } else {
            self.find_sources(*key, cx)
        };
        let input = cx.new(|cx| {
            let placeholder = tr(if chat {
                "Search recent replies"
            } else {
                "Search recent output"
            });
            Draft::field(tr("Find"), placeholder, cx)
        });
        let subscription = cx.observe(&input, |tabs, input, cx| {
            if let Some(Panel::Find(f)) = &mut tabs.panel
                && f.query != input.read(cx).text()
            {
                f.filter(cx);
                cx.notify();
            }
        });
        let mut find = Find {
            chat,
            input,
            sources,
            scope,
            picker: None,
            unavailable: Vec::new(),
            _subscription: subscription,
            load: None,
            snapshots: Arc::default(),
            options: Options {
                quick_select,
                ..Default::default()
            },
            search: None,
            query: String::new(),
            hits: vec![],
            selected: 0,
            scroll: Default::default(),
            notice: Notice::Shortcuts,
        };
        if let Some(replies) = replies {
            find.load_replies(replies, cx);
        } else {
            find.reload(cx);
        }
        self.present_find(Box::new(find), window, cx);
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
            || (!f.chat && f.scope_key(event, cx))
            || f.picker.is_some()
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
            "f5" if !f.chat && !event.is_held => f.reload(cx),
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
                if f.options.quick_select || f.chat {
                    return f.copy(cx);
                }
                let Some((source, snapshot, (i, _))) = f.selected_row() else {
                    return;
                };
                let key = source.key;
                let Some((_, page)) = self.pages.iter().find(|(k, _)| *k == key) else {
                    return;
                };
                let page = page.read(cx);
                if page.view.watching() {
                    return;
                }
                let i = *i;
                let delta = snapshot.lines[i].0.saturating_sub(snapshot.offset);
                let result = page.view.jump(delta, snapshot.seq);
                let rx = match result {
                    Ok(rx) => rx,
                    Err(error) => {
                        f.notice = source.jump_error(&error);
                        cx.notify();
                        return;
                    }
                };
                let Some(Panel::Find(mut find)) = self.panel.take() else {
                    unreachable!()
                };
                self.present(Panel::Busy, window, cx);
                cx.spawn_in(window, async move |this, cx| {
                    let reply = rx.recv().await.unwrap_or_else(|_| {
                        Err("Disconnected. Reconnect before searching.".into())
                    });
                    let _ = this.update_in(cx, |tabs, w, cx| {
                        if let Err(error) = reply {
                            if !matches!(tabs.panel, Some(Panel::Closing)) {
                                let (source, _, _) = find.selected_row().unwrap();
                                find.notice = source.jump_error(&error);
                                return tabs.present_find(find, w, cx);
                            }
                        } else if !matches!(tabs.panel, Some(Panel::Closing))
                            && let Some((_, client)) = tabs.pages.iter().find(|(k, _)| *k == key)
                        {
                            client.update(cx, |page, cx| {
                                if matches!(page.mode, crate::Mode::Sleeping | crate::Mode::Chat(_))
                                {
                                    page.terminal(w, cx);
                                }
                            });
                            tabs.panel = None;
                            return tabs.select_view(key, w, cx);
                        }
                        tabs.finish_pending(None, w, cx);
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

    fn pattern_hits(
        snapshot: &Transcript,
        query: &str,
        options: Options,
    ) -> Result<Vec<Hit>, regex::Error> {
        Ok(super::pattern_hits(
            snapshot,
            &compile_query(query, options)?,
            options,
        ))
    }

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
