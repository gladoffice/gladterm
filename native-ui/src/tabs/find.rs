//! Search snapshots of panes and detached sessions without taking control.
mod panes;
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
use panes::Pane;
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

type Replies = Result<async_channel::Receiver<Vec<String>>, &'static str>;

// Keep byte ranges in the original logical line. A case fold can change the
// byte length of a character. Only repeated matches need a separate allocation.
#[derive(Debug, PartialEq, Eq)]
struct Hit {
    line: usize,
    first: Range<usize>,
    more: Vec<Range<u32>>,
}

impl Hit {
    fn new(line: usize, first: Range<usize>) -> Self {
        Self {
            line,
            first,
            more: Vec::new(),
        }
    }

    fn span(&self, n: usize) -> Range<usize> {
        if n == 0 {
            self.first.clone()
        } else {
            let r = &self.more[n - 1];
            r.start as usize..r.end as usize
        }
    }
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
                hits.push(Hit::new(i, m.start()..m.start() + text.len()));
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
    let mut hits = Vec::new();
    for (i, (_, line)) in snapshot.lines.iter().enumerate().rev() {
        if line.is_empty() {
            continue;
        }
        // An empty search lists lines, not every possible insertion point.
        if regex.as_str().is_empty() {
            hits.push(Hit::new(i, 0..0));
            continue;
        }
        let mut spans = regex.find_iter(line);
        if let Some(first) = spans.next() {
            let mut hit = Hit::new(i, first.range());
            hit.more
                .extend(spans.map(|m| m.start() as u32..m.end() as u32));
            hits.push(hit);
        }
    }
    hits
}

#[derive(Clone)]
struct Source {
    key: Option<u64>,
    label: String,
    metadata: String,
    host: Option<String>,
    current: bool,
    selected: bool,
    watching: bool,
    path: String,
    instance: String,
    id: u64,
}

impl Source {
    fn label(id: u64, name: &str, host: Option<&str>) -> String {
        let mut label = format!("{id} · {name}");
        if let Some(host) = host {
            label.push_str(&format!(" · {host}"));
        }
        label
    }

    fn new(key: u64, page: &Client, current: bool, name: Option<&str>) -> Self {
        let name = match name {
            Some(name) => name,
            None => page
                .chat
                .as_ref()
                .map_or(tr("Terminal"), |c| c.harness.title.as_str()),
        };
        let host = page.route.host().map(|h| h.target.clone());
        Self {
            key: Some(key),
            metadata: String::new(),
            label: Self::label(page.view.id, name, host.as_deref()),
            host,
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
    source: Source,
    rank: usize,
    transcript: Transcript,
}

enum Loaded {
    Transcript(usize, Source, std::io::Result<Transcript>),
    Metadata(String, Vec<super::wire::Entry>),
}

enum Matches {
    Pattern(regex::Regex),
    Lines(usize, Vec<Hit>),
}

struct Search {
    input: async_channel::Sender<(usize, Arc<Snapshot>)>,
    _task: Task<()>,
}

pub(super) struct Find {
    pub(super) chat: bool,
    pub(super) input: Entity<Draft>,
    sources: Vec<Source>,
    panes: Vec<Pane>,
    titles: Vec<usize>,
    pattern: Option<regex::Regex>,
    scope: Scope,
    picker: Option<Picker>,
    unavailable: Vec<String>,
    _subscription: Subscription,
    load: Option<Task<()>>,
    snapshots: Vec<Arc<Snapshot>>,
    loading: bool,
    searched: usize,
    options: Options,
    search: Option<Search>,
    query: String,
    hits: Vec<(usize, Hit)>,
    selected: usize,
    occurrence: usize,
    navigated: bool,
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
                        f.snapshots.push(Arc::new(Snapshot {
                            source: f.sources[0].clone(),
                            rank: 0,
                            transcript: Transcript {
                                seq: 0,
                                offset: 0,
                                wraps: vec![],
                                lines: lines.into_iter().map(|s| (0, s)).collect(),
                            },
                        }));
                        f.filter(cx);
                    }
                    Err(e) => f.notice = Notice::Error(tr(e).to_owned()),
                }
                cx.notify();
            });
        }));
    }

    fn reload(&mut self, cx: &mut Context<Tabs>) {
        self.snapshots.clear();
        self.unavailable.clear();
        let scope = self.scope;
        let mut selected = self
            .sources
            .iter()
            .filter(|s| match scope {
                Scope::Current => s.current,
                Scope::All | Scope::Sessions => true,
                Scope::Selected => s.selected,
            })
            .cloned()
            .collect::<Vec<_>>();
        self.loading = !selected.is_empty();
        self.filter(cx);
        if selected.is_empty() {
            cx.notify();
            return;
        }
        // Keep the picker in display order, but search the foreground first.
        selected.sort_by_key(|s| !s.current);
        let mut seen = HashSet::new();
        selected.retain(|s| seen.insert((s.instance.clone(), s.id)));
        let (tx, rx) = async_channel::bounded(4);
        let job = cx.background_spawn(async move {
            if scope == Scope::Sessions {
                let current = &selected[0];
                let path = current.path.clone();
                let instance = current.instance.clone();
                let host = current.host.clone();
                let list = super::wire::SessionList::load(&path).await?;
                if list.instance != instance {
                    return Err(std::io::Error::other(
                        "Service changed. Reconnect this tab before opening a session.",
                    ));
                }
                selected.retain(|s| s.instance == instance);
                for entry in &list.entries {
                    if seen.insert((instance.clone(), entry.id)) {
                        selected.push(Source {
                            key: None,
                            metadata: String::new(),
                            label: Source::label(
                                entry.id,
                                entry.name.as_deref().unwrap_or(tr("Terminal")),
                                host.as_deref(),
                            ),
                            host: host.clone(),
                            current: false,
                            selected: false,
                            watching: true,
                            path: path.clone(),
                            instance: instance.clone(),
                            id: entry.id,
                        });
                    }
                }
                let _ = tx.send(Loaded::Metadata(instance, list.entries)).await;
            }
            // Fetch names and foreground programs once per host in parallel
            // with transcripts. A stopped service cannot block local titles.
            let mut hosts = HashMap::new();
            if scope == Scope::All {
                for s in &selected {
                    hosts
                        .entry(s.instance.clone())
                        .or_insert_with(|| s.path.clone());
                }
            }
            let metadata = stream::iter(hosts)
                .map(|(instance, path)| async move {
                    let list = super::wire::SessionList::load(&path).await.ok()?;
                    (list.instance == instance).then_some(Loaded::Metadata(instance, list.entries))
                })
                .buffer_unordered(4)
                .filter_map(std::future::ready);
            // Schedule local snapshots ahead of SSH without changing result order.
            let mut ranked = selected.into_iter().enumerate().collect::<Vec<_>>();
            ranked.sort_by_key(|(_, source)| !source.current && source.host.is_some());
            let transcripts = stream::iter(ranked)
                .map(|(rank, source)| async move {
                    let result = Transcript::load(&source.path, &source.instance, source.id).await;
                    Loaded::Transcript(rank, source, result)
                })
                .buffer_unordered(4);
            let mut responses = stream::select(transcripts, metadata);
            while let Some(result) = responses.next().await {
                if tx.send(result).await.is_err() {
                    break;
                }
            }
            Ok(())
        });
        self.load = Some(cx.spawn(async move |this, cx| {
            while let Ok(result) = rx.recv().await {
                let _ = this.update(cx, |tabs, cx| {
                    let Some(Panel::Find(f)) = &mut tabs.panel else {
                        return;
                    };
                    match result {
                        Loaded::Metadata(instance, entries) => {
                            for source in &mut f.sources {
                                if source.instance == instance
                                    && let Ok(i) =
                                        entries.binary_search_by_key(&source.id, |e| e.id)
                                {
                                    let e = &entries[i];
                                    source.metadata = [
                                        e.name.as_deref(),
                                        e.agent.as_deref(),
                                        e.program
                                            .as_deref()
                                            .filter(|p| Some(*p) != e.agent.as_deref()),
                                    ]
                                    .into_iter()
                                    .flatten()
                                    .collect::<Vec<_>>()
                                    .join(" · ");
                                }
                            }
                            f.pane_hits();
                        }
                        Loaded::Transcript(rank, source, Ok(transcript)) => {
                            let snap = Arc::new(Snapshot {
                                source,
                                rank,
                                transcript,
                            });
                            if let Some(search) = &f.search {
                                let _ = search.input.try_send((f.snapshots.len(), snap.clone()));
                            }
                            f.snapshots.push(snap);
                        }
                        Loaded::Transcript(_, source, Err(e)) => {
                            f.unavailable
                                .push(format!("{} · {}", source.label, tr(&e.to_string())))
                        }
                    }
                    cx.notify();
                });
            }
            let result = job.await;
            let _ = this.update(cx, |tabs, cx| {
                let Some(Panel::Find(f)) = &mut tabs.panel else {
                    return;
                };
                f.loading = false;
                if let Some(search) = &f.search {
                    search.input.close();
                }
                if let Err(error) = result {
                    f.unavailable.push(tr(&error.to_string()).to_owned());
                }
                if f.snapshots.is_empty() {
                    f.notice = Notice::Error(msg(
                        "{}  ·  F5 to retry or Esc to go back.",
                        &[&f.unavailable[0]],
                    ));
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn len(&self) -> usize {
        self.titles.len() + self.hits.len()
    }

    fn selected_row(&self) -> Option<(&Source, &Transcript, &Hit)> {
        let (s, hit) = self
            .hits
            .get(self.selected.checked_sub(self.titles.len())?)?;
        let snap = &self.snapshots[*s];
        Some((&snap.source, &snap.transcript, hit))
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
        self.occurrence = 0;
        self.navigated = false;
        self.hits.clear();
        self.searched = 0;
        self.pattern = None;
        self.pane_hits();
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        let options = self.options;
        if self.snapshots.is_empty()
            && !self.loading
            && (self.chat || !self.unavailable.is_empty())
            && !options.regex
        {
            return;
        }
        self.notice = Notice::Shortcuts;
        if self.sources.is_empty() && !options.regex {
            return;
        }
        let query = self.query.clone();
        let (input, pending) = async_channel::unbounded::<(usize, Arc<Snapshot>)>();
        let mut order = self.snapshots.iter().enumerate().collect::<Vec<_>>();
        order.sort_unstable_by_key(|(_, s)| s.rank);
        for (index, snapshot) in order {
            input.try_send((index, snapshot.clone())).unwrap();
        }
        if !self.loading {
            input.close();
        }
        let (tx, rx) = async_channel::bounded(4);
        let job = cx.background_spawn(async move {
            if !query.is_empty() && (options.regex || pending.len() > 1) {
                async_io::Timer::after(Duration::from_millis(40)).await;
            }
            let regex = compile_query(&query, options)?;
            if options.regex && !options.quick_select {
                let _ = tx.send(Matches::Pattern(regex.clone())).await;
            }
            while let Ok((index, snapshot)) = pending.recv().await {
                let hits = pattern_hits(&snapshot.transcript, &regex, options);
                if tx.send(Matches::Lines(index, hits)).await.is_err() {
                    break;
                }
            }
            Ok::<_, regex::Error>(())
        });
        let task = cx.spawn(async move |this, cx| {
            while let Ok(result) = rx.recv().await {
                let _ = this.update(cx, |tabs, cx| {
                    if let Some(Panel::Find(f)) = &mut tabs.panel {
                        match result {
                            Matches::Pattern(regex) => {
                                f.pattern = Some(regex);
                                f.pane_hits();
                            }
                            Matches::Lines(index, hits) => f.add_hits(index, hits),
                        }
                        cx.notify();
                    }
                });
            }
            if let Err(error) = job.await {
                let _ = this.update(cx, |tabs, cx| {
                    if let Some(Panel::Find(f)) = &mut tabs.panel {
                        f.notice = Notice::Error(match error {
                            regex::Error::Syntax(error) => {
                                let reason = error.lines().last().unwrap_or("Invalid pattern");
                                msg(
                                    "Regex {}. Edit the pattern or press Alt+R for text.",
                                    &[&tr(reason)],
                                )
                            }
                            _ => tr("Query too complex. Try a shorter search.").into(),
                        });
                        cx.notify();
                    }
                });
            }
        });
        self.search = Some(Search { input, _task: task });
    }

    fn add_hits(&mut self, index: usize, hits: Vec<Hit>) {
        self.searched += 1;
        if hits.is_empty() {
            return;
        }
        let rank = self.snapshots[index].rank;
        let at = self
            .hits
            .partition_point(|(s, _)| self.snapshots[*s].rank < rank);
        let moved = self.navigated && self.titles.len() + at <= self.selected;
        if moved {
            self.selected += hits.len();
        }
        self.hits
            .splice(at..at, hits.into_iter().map(|h| (index, h)));
        if moved {
            self.scroll
                .scroll_to_item(self.selected, ScrollStrategy::Center);
        } else if at == 0 && !self.navigated {
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
    }

    fn step(&mut self, reverse: bool, by_match: bool) {
        let n = self.len();
        if n == 0 {
            return;
        }
        let last = self.selected_row().map_or(0, |(_, _, hit)| hit.more.len());
        if by_match && reverse && self.occurrence > 0 {
            self.occurrence -= 1;
        } else if by_match && !reverse && self.occurrence < last {
            self.occurrence += 1;
        } else {
            // F3 walks output occurrences. Arrows also visit title rows.
            let first = if by_match && !self.hits.is_empty() {
                self.titles.len()
            } else {
                0
            };
            self.selected = if reverse {
                if self.selected <= first {
                    n - 1
                } else {
                    self.selected - 1
                }
            } else if self.selected < first || self.selected + 1 == n {
                first
            } else {
                self.selected + 1
            };
            self.occurrence = if reverse && by_match {
                self.selected_row().map_or(0, |(_, _, hit)| hit.more.len())
            } else {
                0
            };
        }
        self.navigated = true;
        self.scroll
            .scroll_to_item(self.selected, ScrollStrategy::Center);
        self.notice = Notice::Shortcuts;
    }

    fn copy(&mut self, cx: &mut Context<Tabs>) {
        let (text, notice) = if let Some(pane) = self.selected_pane() {
            (pane.title.as_str(), "Copied selected text.")
        } else if let Some((_, snapshot, hit)) = self.selected_row() {
            let line = &snapshot.lines[hit.line].1;
            if self.options.quick_select {
                (&line[hit.first.clone()], "Copied selected text.")
            } else {
                (line.as_str(), "Copied full line")
            }
        } else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
        self.notice = Notice::Status(tr(notice));
        self.navigated = true;
        cx.notify();
    }

    fn row(&self, index: usize, cx: &Context<Tabs>) -> gpui::Stateful<Div> {
        let ui = crate::theme::Theme::get(cx).ui();
        div()
            .id(("match", index))
            .role(Role::ListBoxOption)
            .aria_selected(index == self.selected)
            .aria_position_in_set(index)
            .aria_size_of_set(self.len())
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
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
    }

    fn render_rows(
        &self,
        tabs: &Tabs,
        range: Range<usize>,
        cx: &Context<Tabs>,
    ) -> Vec<gpui::Stateful<Div>> {
        let ui = crate::theme::Theme::get(cx).ui();
        range
            .map(|index| {
                if index < self.titles.len() {
                    return self.pane_row(index, tabs, cx);
                }
                let (s, ref hit) = self.hits[index - self.titles.len()];
                let i = hit.line;
                let active = if index == self.selected {
                    self.occurrence
                } else {
                    0
                };
                let at = hit.span(active).start;
                let snap = &self.snapshots[s];
                let line = &snap.transcript.lines[i].1;
                // Keep the active occurrence visible even on a long wrapped line.
                let start = line.ceil_char_boundary(at.saturating_sub(24));
                let end = line.floor_char_boundary(line.len().min(at + 240));
                let shown = line[start..end].to_owned();
                let mut highlights = Vec::new();
                let from = if hit.first.end > start {
                    0
                } else {
                    1 + hit.more.partition_point(|m| m.end as usize <= start)
                };
                for n in from..=hit.more.len() {
                    let span = hit.span(n);
                    if span.start >= end {
                        break;
                    }
                    if span.is_empty() {
                        continue;
                    }
                    let accent = index == self.selected && n == active && !hit.more.is_empty();
                    highlights.push((
                        span.start.max(start) - start..span.end.min(end) - start,
                        HighlightStyle {
                            background_color: Some(
                                rgb(if accent { 0xffdf8c } else { 0x65502b }).into(),
                            ),
                            color: Some(rgb(if accent { 0x241900 } else { 0xffdf8c }).into()),
                            ..Default::default()
                        },
                    ));
                }
                let text = StyledText::new(shown.clone()).with_highlights(highlights);
                self.row(index, cx)
                    .aria_label(shown)
                    .when(self.scope != Scope::Current, |row| {
                        let label = &snap.source.label;
                        row.aria_description(label.clone()).child(
                            div()
                                .w(px(154.))
                                .truncate()
                                .text_size(crate::theme::ui_text(cx))
                                .text_color(rgb(ui.link))
                                .child(label.clone()),
                        )
                    })
                    .child(
                        div()
                            .w(px(42.))
                            .flex_none()
                            .text_size(crate::theme::ui_text(cx))
                            .text_color(rgb(ui.link))
                            .child(format!("{}", i + 1)),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(text))
                    .on_click(cx.listener(move |tabs, _, _, cx| {
                        if let Some(Panel::Find(f)) = &mut tabs.panel {
                            f.selected = index;
                            f.occurrence = 0;
                            f.navigated = true;
                            f.notice = Notice::Shortcuts;
                            cx.notify();
                        }
                    }))
            })
            .collect()
    }

    pub(super) fn render(&self, tabs: &Tabs, card: Div, watching: bool, cx: &Context<Tabs>) -> Div {
        let ui = crate::theme::Theme::get(cx).ui();
        let watching = self.selected_pane().is_none()
            && self.selected_row().map_or(watching, |(s, _, _)| s.watching);
        let busy = self.loading || self.searched < self.snapshots.len();
        let mut count = if self.len() == 0 && (busy || !matches!(self.notice, Notice::Shortcuts)) {
            String::new()
        } else if self.len() == 0 {
            tr("No matches").to_owned()
        } else if self.options.quick_select || !self.titles.is_empty() {
            format!("{} / {}", self.selected + 1, self.len())
        } else {
            msg("{} / {} lines", &[&(self.selected + 1), &self.hits.len()])
        };
        if let Some((_, _, hit)) = self.selected_row()
            && !hit.more.is_empty()
        {
            count.push_str(&format!(
                "  ·  F3  {} / {}",
                self.occurrence + 1,
                hit.more.len() + 1
            ));
        }
        let footer = cx
            .global::<crate::theme::Preferences>()
            .status_bar(div())
            .text_color(rgb(ui.muted));
        let footer = match &self.notice {
            Notice::Error(error) => footer.rounded_md().px_2().py_1()
                .bg(rgb(0x482d34)).text_color(rgb(0xffb7a3)).child(error.clone()),
            Notice::Status(text) => footer.child(*text),
            Notice::Shortcuts if busy => footer.child(tr(if self.loading {
                "Reading terminal history…"
            } else {
                "Searching…"
            })),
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
        let copy = if self.selected_pane().is_some() {
            "Copy title"
        } else if self.options.quick_select {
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
                    .text_size(crate::theme::ui_text(cx))
                    .when(enabled, |s| s.bg(rgb(ui.selected)).text_color(rgb(ui.text)))
                    .when(!enabled, |s| {
                        s.bg(rgb(ui.control)).text_color(rgb(ui.muted))
                    })
                    .hover(|s| s.bg(rgb(ui.hover)))
                    .child(crate::icons::checkbox(enabled, ui))
                    .child(tr(label))
                    .child(
                        div()
                            .text_size(crate::theme::ui_text(cx))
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
                        .text_size(crate::theme::ui_text(cx))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tr("Find in Chat replies")),
                )
                .child(
                    div()
                        .text_size(crate::theme::ui_text(cx))
                        .text_color(rgb(ui.link))
                        .child(count),
                )
                .child(Tabs::panel_close(cx))
        } else {
            tabs.search_header(gladterm_control::Action::Search, count, cx)
        };
        let card = card
            .max_w(px(840.))
            .h_full()
            .child(header)
            .child(self.input.clone())
            .when(!self.chat && !self.sources.is_empty(), |card| {
                card.child(self.scope_bar(cx))
            });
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
                        .text_size(crate::theme::ui_text(cx))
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
                            .text_size(crate::theme::ui_text(cx))
                            .child(tr("Watching")),
                    )
                })
                .child(copy_button),
        )
        .child(
            uniform_list(
                "results",
                self.len(),
                cx.processor(|tabs, range, _, cx| {
                    let Some(Panel::Find(f)) = &tabs.panel else {
                        return vec![];
                    };
                    f.render_rows(tabs, range, cx)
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
            return self.open_find(quick_select, None, Scope::All, window, cx);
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
        let chat = replies.is_some();
        let (sources, panes) = if chat {
            let Some((key, page)) = self.active_page() else {
                return;
            };
            (
                vec![Source::new(*key, page.read(cx), true, None)],
                Vec::new(),
            )
        } else {
            self.find_sources(cx)
        };
        let scope = if sources.is_empty() {
            Scope::All
        } else {
            scope
        };
        let input = cx.new(|cx| {
            let placeholder = tr(if chat {
                "Search recent replies"
            } else {
                "Search tabs and terminal output"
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
            panes,
            titles: Vec::new(),
            pattern: None,
            scope,
            picker: None,
            unavailable: Vec::new(),
            _subscription: subscription,
            load: None,
            snapshots: Vec::new(),
            loading: false,
            searched: 0,
            options: Options {
                ignore_case: scope == Scope::All,
                quick_select,
                ..Default::default()
            },
            search: None,
            query: String::new(),
            hits: vec![],
            selected: 0,
            occurrence: 0,
            navigated: false,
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
            || (!f.chat && !f.sources.is_empty() && f.scope_key(event, cx))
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
        if k.key == "f3"
            && (k.modifiers == Modifiers::default() || k.modifiers == Modifiers::shift())
        {
            f.step(k.modifiers.shift, true);
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if k.modifiers != Modifiers::default() {
            return;
        }
        match k.key.as_str() {
            "escape" => self.show(window, cx),
            "f5" if !f.chat && !event.is_held => f.reload(cx),
            "up" | "down" if f.len() > 0 => {
                f.step(k.key == "up", false);
                cx.notify();
            }
            "enter" => {
                cx.stop_propagation();
                if event.is_held {
                    return;
                }
                if let Some(pane) = f.selected_pane() {
                    let key = pane.key;
                    return self.open_pane_hit(key, window, cx);
                }
                if f.options.quick_select || f.chat {
                    return f.copy(cx);
                }
                let Some((source, snapshot, hit)) = f.selected_row() else {
                    return;
                };
                let Some(key) = source.key else {
                    return;
                };
                let Some((_, page)) = self.pages.iter().find(|(k, _)| *k == key) else {
                    return;
                };
                let page = page.read(cx);
                if page.view.watching() {
                    return;
                }
                let delta = snapshot.jump_delta(hit.line, hit.span(f.occurrence).start);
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
                // No further stream updates can be delivered while the panel
                // is off screen. Keep the snapshot for a failed jump and F5.
                find.load = None;
                find.search = None;
                find.loading = false;
                find.searched = find.snapshots.len();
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
            wraps: vec![],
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
            .map(|hit| (hit.line, &snapshot.lines[hit.line].1[hit.first]))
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
        let hit = &filtered[0];
        assert_eq!(
            &snapshot.lines[hit.line].1[hit.first.clone()],
            "src/main.rs"
        );
    }

    #[test]
    fn case_insensitive_text_keeps_literal_punctuation_and_original_utf8_spans() {
        let snapshot = Transcript {
            seq: 1,
            offset: 0,
            wraps: vec![],
            lines: vec![(1, "中文K.42".into()), (0, "Ka".into())],
        };
        let options = Options {
            ignore_case: true,
            ..Options::default()
        };
        let hits = pattern_hits(&snapshot, "k.", options).unwrap();
        assert_eq!(hits, [Hit::new(0, 6..10)]);
    }

    #[test]
    fn jump_uses_actual_wrap_boundaries_after_wide_and_combining_glyphs() {
        let snapshot = Transcript {
            seq: 1,
            offset: 1,
            wraps: vec![(0, 4), (1, 5), (1, 13), (2, 5)],
            lines: vec![
                (6, "abcdxx".into()),
                (4, "abcde中e\u{301}xx中".into()),
                (1, "abcde中".into()),
            ],
        };
        let hits = pattern_hits(&snapshot, "中", Options::default()).unwrap();
        assert_eq!(snapshot.jump_delta(hits[0].line, hits[0].first.start), -1);
        assert_eq!(snapshot.jump_delta(hits[1].line, hits[1].first.start), 2);
        assert_eq!(snapshot.jump_delta(hits[1].line, hits[1].span(1).start), 1);
    }

    #[test]
    fn regex_groups_all_occurrences_by_nonempty_line_newest_first() {
        let snapshot = Transcript {
            seq: 1,
            offset: 0,
            wraps: vec![],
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
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0], Hit::new(2, 6..9));
        assert_eq!(hits[1].line, 0);
        assert_eq!(hits[1].span(0), 6..7);
        assert_eq!(hits[1].span(1), 10..11);
        let ends = pattern_hits(&snapshot, "$", options).unwrap();
        assert_eq!(ends, [Hit::new(2, 9..9), Hit::new(0, 11..11)]);
        assert!(pattern_hits(&snapshot, "[", options).is_err());
    }
}
