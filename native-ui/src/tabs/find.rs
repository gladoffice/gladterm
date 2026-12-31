//! Search snapshots of panes and detached sessions without taking control.
mod panes;
mod picker;
use super::{
    Client, Mode, Tabs,
    search_window::{Request, SearchWindow, Section, memory, search_field},
    session_name,
    wire::{Entry, Frame, Response, SessionList, Transcript},
};
use crate::speech::Spoken;
use crate::{
    chat_view::Draft,
    i18n::{msg, shortcut, tr},
    platform::shortcuts::{alt_key, match_step},
};
use futures_util::{
    StreamExt,
    stream::{self, FuturesUnordered},
};
use gpui::{
    App, ClipboardItem, Context, Div, Entity, FontWeight, HighlightStyle, KeyDownEvent, Modifiers,
    MouseButton, Role, ScrollStrategy, StyledText, Subscription, Task, UniformListScrollHandle,
    Window, div, prelude::*, px, rgb, uniform_list,
};
use panes::Pane;
use picker::Picker;
use std::{collections::HashMap, ops::Range, rc::Rc, sync::Arc, time::Duration};

pub(super) const CHANGED: &str = "Output changed. Search again with Ctrl Shift F.";

#[derive(Clone, Copy, Default)]
struct Options {
    ignore_case: bool,
    regex: bool,
}

#[derive(Clone, Copy)]
enum Toggle {
    Case,
    Regex,
}

enum Notice {
    Shortcuts,
    Status(&'static str),
    Error(String),
}

// Keep byte ranges in the original logical line. A case fold can change the
// byte length of a character. Only repeated matches need a separate allocation.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Hit {
    pub(crate) line: usize,
    pub(super) first: Range<usize>,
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

    /// The matches that show a part of these bytes. A long line can have many.
    pub(crate) fn within(&self, bytes: Range<usize>) -> impl Iterator<Item = Range<usize>> {
        let first = Some(self.first.clone()).filter(|r| r.end > bytes.start);
        let from = self.more.partition_point(|r| r.end as usize <= bytes.start);
        let more = (from + 1..=self.more.len()).map(|n| self.span(n));
        first
            .into_iter()
            .chain(more)
            .take_while(move |r| r.start < bytes.end)
    }

    #[cfg(test)]
    pub(crate) fn of(line: usize, spans: &[Range<usize>]) -> Self {
        let mut hit = Self::new(line, spans.first().cloned().unwrap_or(0..0));
        let more = spans.iter().skip(1);
        hit.more.extend(more.map(|r| r.start as u32..r.end as u32));
        hit
    }
}

/// What a search found in one session, the last line first.
pub(crate) type Hits = Rc<[Rc<Hit>]>;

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

pub(super) fn invalid_pattern(error: regex::Error) -> String {
    match error {
        regex::Error::Syntax(error) => {
            let reason = error.lines().last().unwrap_or("Invalid pattern");
            msg(
                "Regex {}. Edit the pattern or press Alt+R for text.",
                &[&tr(reason)],
            )
        }
        _ => tr("Query too complex. Try a shorter search.").into(),
    }
}

/// The results found in one snapshot fit a newer one. Without results a search
/// of the old text can still be on its way, and its lines must not be mixed.
fn hits_fit(hits: &[(usize, Rc<Hit>)], index: usize, old: &Transcript, new: &Transcript) -> bool {
    let mut own = hits.iter().filter(|(s, _)| *s == index).peekable();
    own.peek().is_some()
        && own.all(|(_, hit)| {
            let line = new.lines.get(hit.line);
            line.is_some_and(|line| line.1 == old.lines[hit.line].1)
        })
}

pub(super) fn pattern_hits(snapshot: &Transcript, regex: &regex::Regex) -> Vec<Hit> {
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

/// A service instance and a session number. Tabs come and go around it.
pub(super) type Id = (String, u64);

#[derive(Clone, PartialEq)]
pub(super) struct Source {
    pub(super) id: Id,
    /// The pane showing this session. Sessions outside this window have none.
    pub(super) key: Option<u64>,
    label: String,
    metadata: String,
    pub(super) host: Option<String>,
    pub(super) path: String,
    current: bool,
    checked: bool,
    watching: bool,
}

impl Source {
    fn label(id: u64, name: &str, folder: Option<&str>, host: Option<&str>) -> String {
        let mut label = session_name(id, Some(name), folder);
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
            id: (page.view.instance.clone(), page.view.id),
            key: Some(key),
            label: Self::label(page.view.id, name, None, host.as_deref()),
            metadata: String::new(),
            host,
            path: page.route.path().to_owned(),
            current,
            checked: false,
            watching: page.view.watching(),
        }
    }

    /// The pane is gone, but the service can still have the session.
    fn close(&mut self) {
        self.key = None;
        self.current = false;
        self.watching = true;
    }

    fn describe(&mut self, entry: &Entry) {
        self.metadata = [
            entry.name.as_deref(),
            entry.agent.as_deref(),
            entry
                .program
                .as_deref()
                .filter(|p| Some(*p) != entry.agent.as_deref()),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    }

    fn jump_error(&self, error: &str) -> Notice {
        Notice::Error(if error == CHANGED {
            msg("{} · Output changed. Press F5 to refresh.", &[&self.label])
        } else {
            format!("{} · {}", self.label, tr(error))
        })
    }
}

struct Snapshot {
    id: Id,
    transcript: Arc<Transcript>,
}

/// A snapshot with its place in the results. The offset and revision follow
/// jumps made from here, which move the viewport without changing any text.
struct Loaded {
    rank: usize,
    seq: u64,
    offset: i32,
    /// A jump put the viewport at this offset.
    moved: bool,
    /// The width of the terminal. Another one moves every row.
    cols: Option<usize>,
    /// The service had dropped at least this many rows before the first line.
    dropped: usize,
    /// How many exactly, once a frame proves it.
    evicted: Option<usize>,
    /// What the current search found, and the text that it read for that.
    hits: Option<(Arc<Transcript>, Hits)>,
    snapshot: Arc<Snapshot>,
}

impl Loaded {
    fn new(rank: usize, snapshot: Snapshot) -> Self {
        Self {
            rank,
            seq: snapshot.transcript.seq,
            offset: snapshot.transcript.offset,
            moved: false,
            cols: None,
            dropped: 0,
            evicted: None,
            hits: None,
            snapshot: Arc::new(snapshot),
        }
    }

    /// Learn where the first line is in the output. The transcript does not say
    /// it, and the last frame of a hidden terminal can be much older. Returns
    /// true once the place is known.
    fn place(&mut self, frame: &Frame) -> bool {
        if self.evicted.is_some() || *self.cols.get_or_insert(frame.cols) != frame.cols {
            return false;
        }
        if frame.seq <= self.seq {
            self.dropped = self.dropped.max(frame.evicted);
        }
        self.evicted = if frame.seq == self.seq
            || frame.seq > self.seq && frame.evicted == self.dropped
        {
            Some(frame.evicted)
        } else if frame.seq > self.seq && self.moved && (1..frame.history).contains(&frame.offset) {
            // New output leaves a scrolled viewport on the same rows until
            // the history drops them.
            let history = self.snapshot.transcript.lines.first().map_or(0, |l| l.0);
            usize::try_from(history - self.offset)
                .ok()
                .and_then(|above| frame.top().checked_sub(above))
        } else {
            None
        };
        self.evicted.is_some()
    }
}

enum Matches {
    Pattern(regex::Regex),
    Lines(usize, Vec<Hit>),
}

struct Search {
    input: async_channel::Sender<(usize, Arc<Snapshot>)>,
    _task: Task<()>,
}

/// What the user chose to show. The selection can move on before it happens.
enum Target {
    Pane(u64),
    Match(Match),
}

#[derive(Clone)]
struct Match {
    /// The pane that showed the session then.
    key: u64,
    id: Id,
    line: usize,
    /// The first byte in the line.
    at: usize,
}

impl Match {
    /// The revision to scroll and the rows to move.
    fn delta(&self, snapshots: &[Loaded]) -> Option<(u64, i32)> {
        let loaded = snapshots.iter().find(|s| s.snapshot.id == self.id)?;
        let transcript = &loaded.snapshot.transcript;
        // The offset may have moved since the transcript was read.
        let delta = transcript.jump_delta(self.line, self.at) + transcript.offset - loaded.offset;
        Some((loaded.seq, delta))
    }
}

struct Jump {
    target: Match,
    path: String,
    seq: u64,
    delta: i32,
    reply: crate::wire::Waiting,
}

impl Jump {
    async fn done(&self) -> Response {
        self.reply
            .recv()
            .await
            .unwrap_or_else(|_| Err("Disconnected. Reconnect before searching.".into()))
    }
}

pub(super) struct Find {
    pub(super) input: Entity<Draft>,
    sources: Vec<Source>,
    /// Every session was checked on purpose, so new ones join.
    every: bool,
    panes: Vec<Pane>,
    /// Matching panes by key, listed above the output.
    titles: Vec<u64>,
    pattern: Option<Rc<regex::Regex>>,
    picker: Option<Picker>,
    unavailable: Vec<(Id, String)>,
    _subscription: Subscription,
    load: Option<Task<()>>,
    listing: Option<Task<()>>,
    snapshots: Vec<Loaded>,
    loading: bool,
    searched: usize,
    options: Options,
    search: Option<Search>,
    query: String,
    hits: Vec<(usize, Rc<Hit>)>,
    selected: usize,
    occurrence: usize,
    navigated: bool,
    /// One jump at a time. A newer choice waits for the reply.
    jumping: Option<Task<()>>,
    next_jump: Option<Target>,
    scroll: UniformListScrollHandle,
    notice: Notice,
}

impl Find {
    pub(super) fn new(
        saved: &memory::Terminal,
        tabs: &Entity<Tabs>,
        cx: &mut Context<SearchWindow>,
    ) -> Self {
        let (mut sources, panes) = tabs.read(cx).find_sources(cx);
        for source in &mut sources {
            source.checked = source.current || saved.all;
        }
        let hint = "Search tabs and terminal output";
        let input = search_field("Find", hint, &saved.query, cx);
        let subscription = cx.observe(&input, |search, input, cx| {
            if let Section::Find(f) = &mut search.section
                && f.query != input.read(cx).text()
            {
                f.filter(cx);
                cx.notify();
            }
        });
        let mut find = Self {
            input,
            sources,
            every: saved.all,
            panes,
            titles: Vec::new(),
            pattern: None,
            picker: None,
            unavailable: Vec::new(),
            _subscription: subscription,
            load: None,
            listing: None,
            snapshots: Vec::new(),
            loading: false,
            searched: 0,
            options: Options {
                ignore_case: !saved.case,
                regex: saved.regex,
            },
            search: None,
            query: String::new(),
            hits: vec![],
            selected: 0,
            occurrence: 0,
            navigated: false,
            jumping: None,
            next_jump: None,
            scroll: Default::default(),
            notice: Notice::Shortcuts,
        };
        find.reload(cx);
        find
    }

    pub(super) fn saved(&self, cx: &App) -> memory::Terminal {
        memory::Terminal {
            query: memory::text(&self.input, cx),
            case: !self.options.ignore_case,
            regex: self.options.regex,
            all: self.every,
        }
    }

    fn source(&self, id: &Id) -> Option<&Source> {
        self.sources.iter().find(|s| s.id == *id)
    }

    fn all_checked(&self) -> bool {
        self.sources.iter().all(|s| s.checked)
    }

    fn none_checked(&self) -> bool {
        !self.sources.is_empty() && !self.sources.iter().any(|s| s.checked)
    }

    /// Put the foreground first, then keep the order of the tabs.
    fn rank(&self, id: &Id) -> usize {
        match self.sources.iter().position(|s| s.id == *id) {
            Some(i) if self.sources[i].current => 0,
            Some(i) => i + 1,
            None => usize::MAX,
        }
    }

    /// Follow tabs that open, close, move or gain a name. Checks stay with
    /// their sessions, so switching tabs never changes what is searched.
    pub(super) fn sync(
        &mut self,
        (mut sources, panes): (Vec<Source>, Vec<Pane>),
        cx: &mut Context<SearchWindow>,
    ) {
        let first = self.sources.is_empty();
        let mut known = self.sources.clone();
        let mut opened = false;
        for source in &mut sources {
            if let Some(i) = known.iter().position(|s| s.id == source.id) {
                let old = known.remove(i);
                source.checked = old.checked;
                source.metadata = old.metadata;
            } else {
                source.checked = self.every || first && source.current;
                opened = true;
            }
        }
        let closed = known.iter().any(|s| s.key.is_some());
        known.iter_mut().for_each(Source::close);
        sources.extend(known);
        if sources == self.sources && panes == self.panes {
            return;
        }
        let before = self.checked();
        self.sources = sources;
        self.panes = panes;
        if opened || closed {
            self.list(cx);
        }
        self.recheck(&before, cx);
    }

    /// Search again only if the set of checked sessions is a different one.
    fn recheck(&mut self, before: &[Id], cx: &mut Context<SearchWindow>) {
        let checked = self.checked();
        if checked.len() == before.len() && checked.iter().all(|id| before.contains(id)) {
            self.pane_hits();
        } else {
            self.sources_changed(cx);
        }
        cx.notify();
    }

    /// Ask each service for its sessions, names and foreground programs. A
    /// stopped service cannot hold back titles or the output of the others.
    fn list(&mut self, cx: &mut Context<SearchWindow>) {
        let mut services = HashMap::new();
        for s in &self.sources {
            services.entry(s.id.0.clone()).or_insert(s.path.clone());
        }
        let mut lists = services
            .into_iter()
            .map(|(instance, path)| {
                cx.background_spawn(async move {
                    let list = SessionList::shown(&path, true).await.ok();
                    // Another instance at this address replaced the sessions.
                    let entries = list.map(|list| match list.instance == instance {
                        true => list.entries,
                        false => Vec::new(),
                    });
                    (instance, entries)
                })
            })
            .collect::<FuturesUnordered<_>>();
        self.listing = Some(cx.spawn(async move |this, cx| {
            while let Some((instance, entries)) = lists.next().await {
                let Some(entries) = entries else {
                    continue; // The sessions can still be there.
                };
                let _ = this.update(cx, |search, cx| {
                    if let Section::Find(f) = &mut search.section {
                        f.listed(&instance, entries, cx);
                    }
                });
            }
        }));
    }

    fn listed(&mut self, instance: &str, entries: Vec<Entry>, cx: &mut Context<SearchWindow>) {
        let Some(owner) = self.sources.iter().find(|s| s.id.0 == instance).cloned() else {
            return;
        };
        let before = self.checked();
        self.sources.retain(|s| {
            s.key.is_some()
                || s.id.0 != instance
                || entries.binary_search_by_key(&s.id.1, |e| e.id).is_ok()
        });
        for entry in &entries {
            let id = (instance.to_owned(), entry.id);
            let at = self.sources.iter().position(|s| s.id == id);
            let at = at.unwrap_or_else(|| {
                let mut source = Source {
                    id,
                    checked: self.every,
                    ..owner.clone()
                };
                source.close();
                self.sources.push(source);
                self.sources.len() - 1
            });
            let source = &mut self.sources[at];
            source.describe(entry);
            if source.key.is_none() {
                let name = entry.name.as_deref().unwrap_or(tr("Terminal"));
                let folder = entry.folder().map(String::as_str);
                source.label = Source::label(entry.id, name, folder, source.host.as_deref());
            }
        }
        self.recheck(&before, cx);
    }

    fn checked(&self) -> Vec<Id> {
        self.sources
            .iter()
            .filter(|s| s.checked)
            .map(|s| s.id.clone())
            .collect()
    }

    fn reload(&mut self, cx: &mut Context<SearchWindow>) {
        self.snapshots.clear();
        self.unavailable.clear();
        self.list(cx);
        self.sources_changed(cx);
        cx.notify();
    }

    /// Keep what was read for sessions that stay checked and read the others.
    fn sources_changed(&mut self, cx: &mut Context<SearchWindow>) {
        let checked = self.checked();
        self.snapshots.retain(|s| checked.contains(&s.snapshot.id));
        self.unavailable.retain(|(id, _)| checked.contains(id));
        let mut missing: Vec<_> = self
            .sources
            .iter()
            .filter(|s| {
                s.checked
                    && !self.snapshots.iter().any(|l| l.snapshot.id == s.id)
                    && !self.unavailable.iter().any(|(id, _)| *id == s.id)
            })
            .collect();
        // Read the foreground and local sessions ahead of SSH.
        missing.sort_by_key(|s| (!s.current, s.host.is_some()));
        let missing: Vec<_> = missing
            .into_iter()
            .map(|s| (s.id.clone(), s.path.clone()))
            .collect();
        self.loading = !missing.is_empty();
        self.load = self.loading.then(|| {
            let executor = cx.background_executor().clone();
            let mut transcripts = stream::iter(missing)
                .map(move |(id, path)| {
                    executor.spawn(async move {
                        let transcript = Transcript::load(&path, &id.0, id.1).await;
                        (id, transcript)
                    })
                })
                .buffer_unordered(4);
            cx.spawn(async move |this, cx| {
                while let Some((id, transcript)) = transcripts.next().await {
                    let _ =
                        this.update(cx, |search, cx| search.transcript_read(id, transcript, cx));
                }
                let _ = this.update(cx, |search, cx| {
                    if let Section::Find(f) = &mut search.section {
                        f.loaded();
                        cx.notify();
                    }
                });
            })
        });
        self.filter(cx);
    }

    fn loaded(&mut self) {
        self.loading = false;
        if let Some(search) = &self.search {
            search.input.close();
        }
        if self.snapshots.is_empty()
            && let Some((_, error)) = self.unavailable.first()
        {
            self.notice = Notice::Error(msg("{}  ·  F5 to retry or Esc to go back.", &[error]));
        }
    }

    pub(super) fn count(&self, short: bool) -> String {
        let busy = self.loading || self.searched < self.snapshots.len();
        let mut count = if self.len() == 0
            && (busy || self.none_checked() || !matches!(self.notice, Notice::Shortcuts))
        {
            String::new()
        } else if self.len() == 0 {
            tr("No matches").to_owned()
        } else if short || !self.titles.is_empty() {
            format!("{} / {}", self.selected + 1, self.len())
        } else {
            msg("{} / {} lines", &[&(self.selected + 1), &self.hits.len()])
        };
        if let Some((_, hit)) = self.selected_hit()
            && !hit.more.is_empty()
        {
            count.push_str(&format!(
                "  ·  F3  {} / {}",
                self.occurrence + 1,
                hit.more.len() + 1
            ));
        }
        count
    }

    fn len(&self) -> usize {
        self.titles.len() + self.hits.len()
    }

    fn selected_hit(&self) -> Option<(&Loaded, &Hit)> {
        let (s, hit) = self
            .hits
            .get(self.selected.checked_sub(self.titles.len())?)?;
        Some((&self.snapshots[*s], hit))
    }

    fn target(&self) -> Option<Target> {
        if let Some(pane) = self.selected_pane() {
            return Some(Target::Pane(pane.key));
        }
        let (loaded, hit) = self.selected_hit()?;
        // Only a session that this window controls can scroll.
        let source = self.source(&loaded.snapshot.id)?;
        Some(Target::Match(Match {
            key: source.key.filter(|_| !source.watching)?,
            id: loaded.snapshot.id.clone(),
            line: hit.line,
            at: hit.span(self.occurrence).start,
        }))
    }

    /// Compare the text read from this terminal with its newest frame.
    pub(super) fn place(&mut self, page: &Client) -> bool {
        self.snapshots
            .iter_mut()
            .find(|s| s.snapshot.id.1 == page.view.id && s.snapshot.id.0 == page.view.instance)
            .is_some_and(|loaded| loaded.place(&page.frame))
    }

    /// The session of the selected line while its row is not known.
    pub(super) fn unplaced(&self) -> Option<&Id> {
        let (loaded, _) = self.selected_hit()?;
        loaded.evicted.is_none().then_some(&loaded.snapshot.id)
    }

    /// Every checked session with the index of its text, once that is read. There
    /// can be hundreds of sessions, and each change marks all of them.
    pub(super) fn texts(&self) -> HashMap<Id, Option<usize>> {
        let checked = self.sources.iter().filter(|s| s.checked);
        let mut texts: HashMap<_, _> = checked.map(|s| (s.id.clone(), None)).collect();
        for (index, loaded) in self.snapshots.iter().enumerate() {
            if let Some(text) = texts.get_mut(&loaded.snapshot.id) {
                *text = Some(index);
            }
        }
        texts
    }

    /// What the grid of this terminal should mark.
    pub(super) fn highlight(
        &mut self,
        page: &Client,
        texts: &HashMap<Id, Option<usize>>,
    ) -> Option<crate::grid::Search> {
        let id = (page.view.instance.clone(), page.view.id);
        let text = *texts.get(&id)?;
        if let Some(index) = text {
            self.snapshots[index].place(&page.frame);
        }
        if self.query.is_empty() {
            return None;
        }
        let selected = self
            .selected_hit()
            .filter(|(loaded, _)| loaded.snapshot.id == id && loaded.cols == Some(page.frame.cols))
            .and_then(|(loaded, hit)| {
                let transcript = &loaded.snapshot.transcript;
                let (row, byte) = transcript.row(hit.line, hit.span(self.occurrence).start);
                Some((loaded.evicted? + row, byte))
            });
        let text = text.and_then(|index| {
            let loaded = &self.snapshots[index];
            let (transcript, hits) = loaded.hits.clone()?;
            Some(crate::grid::SearchText {
                transcript,
                hits,
                evicted: loaded.evicted?,
                cols: loaded.cols?,
            })
        });
        let pattern = self.pattern.clone()?;
        Some(crate::grid::Search::new(pattern, selected, text))
    }

    /// Fill in a search from the command line.
    pub(super) fn preset(
        &mut self,
        query: Option<String>,
        case: bool,
        regex: bool,
        all: bool,
        cx: &mut Context<SearchWindow>,
    ) {
        self.options = Options {
            ignore_case: !case,
            regex,
        };
        if let Some(query) = query {
            self.input.update(cx, |field, cx| field.set_text(query, cx));
        }
        // The caller brings its own scope, also if other sessions are checked.
        let before = self.checked();
        if all || self.sources.iter().any(|s| s.current) {
            for source in &mut self.sources {
                source.checked = all || source.current;
            }
        }
        self.every = all;
        if self.checked() != before {
            self.recheck(&before, cx);
        }
        self.filter(cx);
        cx.notify();
    }

    fn toggle(&mut self, toggle: Toggle, cx: &mut Context<SearchWindow>) {
        if self.input.read(cx).composing() {
            return;
        }
        match toggle {
            Toggle::Case => self.options.ignore_case ^= true,
            Toggle::Regex => self.options.regex ^= true,
        }
        self.filter(cx);
        cx.notify();
    }

    fn invalid(&mut self, error: regex::Error) {
        self.pattern = None;
        self.pane_hits();
        self.notice = Notice::Error(invalid_pattern(error));
    }

    fn filter(&mut self, cx: &mut Context<SearchWindow>) {
        // Dropping the previous GPUI task cancels delivery of stale hits.
        self.search = None;
        // The reply to a jump of the last search shows nothing any more.
        self.jumping = None;
        self.next_jump = None;
        self.query = self.input.read(cx).text().to_owned();
        self.selected = 0;
        self.occurrence = 0;
        self.navigated = false;
        self.hits.clear();
        self.searched = 0;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        let options = self.options;
        let query = self.query.clone();
        // Keep the reason why nothing could be read.
        let empty = self.snapshots.is_empty() && !self.loading;
        if !empty || options.regex || self.unavailable.is_empty() {
            self.notice = Notice::Shortcuts;
        }
        if !options.regex {
            match compile_query(&query, options) {
                Ok(pattern) => self.pattern = Some(Rc::new(pattern)),
                Err(error) => return self.invalid(error),
            }
        }
        self.pane_hits();
        if empty && !options.regex {
            return;
        }
        let ranks: Vec<_> = self
            .snapshots
            .iter()
            .map(|s| self.rank(&s.snapshot.id))
            .collect();
        for (loaded, rank) in self.snapshots.iter_mut().zip(ranks) {
            loaded.rank = rank;
            loaded.hits = None;
        }
        let (input, pending) = async_channel::unbounded::<(usize, Arc<Snapshot>)>();
        let mut order = self.snapshots.iter().enumerate().collect::<Vec<_>>();
        order.sort_unstable_by_key(|(_, s)| s.rank);
        for (index, loaded) in order {
            input.try_send((index, loaded.snapshot.clone())).unwrap();
        }
        if !self.loading {
            input.close();
        }
        let (tx, rx) = async_channel::bounded(4);
        // The terminals keep the marks of the last expression until then.
        let ready = (!options.regex)
            .then(|| self.pattern.as_deref().cloned())
            .flatten();
        let job = cx.background_spawn(async move {
            if !query.is_empty() && (options.regex || pending.len() > 1) {
                async_io::Timer::after(Duration::from_millis(40)).await;
            }
            let regex = match ready {
                Some(regex) => regex,
                None => {
                    let regex = compile_query(&query, options)?;
                    let _ = tx.send(Matches::Pattern(regex.clone())).await;
                    regex
                }
            };
            while let Ok((index, snapshot)) = pending.recv().await {
                let hits = pattern_hits(&snapshot.transcript, &regex);
                if tx.send(Matches::Lines(index, hits)).await.is_err() {
                    break;
                }
            }
            Ok::<_, regex::Error>(())
        });
        let task = cx.spawn(async move |this, cx| {
            while let Ok(result) = rx.recv().await {
                let _ = this.update(cx, |search, cx| {
                    if let Section::Find(f) = &mut search.section {
                        match result {
                            Matches::Pattern(regex) => {
                                f.pattern = Some(Rc::new(regex));
                                f.pane_hits();
                            }
                            Matches::Lines(index, hits) => f.add_hits(index, hits),
                        }
                        cx.notify();
                    }
                });
            }
            if let Err(error) = job.await {
                let _ = this.update(cx, |search, cx| {
                    if let Section::Find(f) = &mut search.section {
                        f.invalid(error);
                        cx.notify();
                    }
                });
            }
        });
        self.search = Some(Search { input, _task: task });
    }

    fn add_hits(&mut self, index: usize, hits: Vec<Hit>) {
        self.searched += 1;
        let hits: Hits = hits.into_iter().map(Rc::new).collect();
        let loaded = &mut self.snapshots[index];
        loaded.hits = Some((loaded.snapshot.transcript.clone(), hits.clone()));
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
            .splice(at..at, hits.iter().map(|h| (index, h.clone())));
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
        let last = self.selected_hit().map_or(0, |(_, hit)| hit.more.len());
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
                self.selected_hit().map_or(0, |(_, hit)| hit.more.len())
            } else {
                0
            };
        }
        self.navigated = true;
        self.scroll
            .scroll_to_item(self.selected, ScrollStrategy::Center);
        self.notice = Notice::Shortcuts;
    }

    fn copy(&mut self, cx: &mut Context<SearchWindow>) {
        let (text, notice) = if let Some(pane) = self.selected_pane() {
            (pane.title.as_str(), "Copied selected text.")
        } else if let Some((loaded, hit)) = self.selected_hit() {
            let lines = &loaded.snapshot.transcript.lines;
            (lines[hit.line].1.as_str(), "Copied full line")
        } else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
        self.notice = Notice::Status(tr(notice));
        self.navigated = true;
        cx.notify();
    }

    /// The ID belongs to the result. Others can take its place during a click.
    fn row(
        &self,
        index: usize,
        id: impl Into<gpui::ElementId>,
        cx: &Context<SearchWindow>,
    ) -> gpui::Stateful<Div> {
        let ui = crate::theme::Theme::get(cx).ui();
        div()
            .id(id)
            .role(Role::ListBoxOption)
            .aria_selected(index == self.selected)
            .aria_position_in_set(index)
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
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|search, _, w, _| {
                    w.prevent_default();
                    search.on_results = true;
                }),
            )
    }

    fn render_rows(
        &self,
        range: Range<usize>,
        cx: &Context<SearchWindow>,
    ) -> Vec<gpui::Stateful<Div>> {
        let ui = crate::theme::Theme::get(cx).ui();
        let named = self.sources.iter().filter(|s| s.checked).count() > 1;
        range
            .map(|index| {
                if index < self.titles.len() {
                    return self.pane_row(index, cx);
                }
                let (s, ref hit) = self.hits[index - self.titles.len()];
                let i = hit.line;
                let active = if index == self.selected {
                    self.occurrence
                } else {
                    0
                };
                let at = hit.span(active).start;
                let snap = &self.snapshots[s].snapshot;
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
                    let (bg, fg) = crate::theme::Color(ui.panel).search_match(accent);
                    highlights.push((
                        span.start.max(start) - start..span.end.min(end) - start,
                        HighlightStyle {
                            background_color: Some(rgb(bg).into()),
                            color: Some(rgb(fg).into()),
                            ..Default::default()
                        },
                    ));
                }
                let text = StyledText::new(shown.clone()).with_highlights(highlights);
                let id = snap.id.clone();
                let name = format!("match-{}-{}", id.0, id.1);
                self.row(index, gpui::ElementId::named_usize(name, i), cx)
                    .aria_label(shown.clone())
                    // The first result would interrupt typing.
                    .said_when(self.navigated && index == self.selected, shown)
                    .when_some(self.source(&snap.id).filter(|_| named), |row, source| {
                        let label = &source.label;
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
                    .on_click(cx.listener(move |search, _, _, cx| {
                        if let Section::Find(f) = &mut search.section {
                            let Some(at) = f.hits.iter().position(|(s, hit)| {
                                hit.line == i && f.snapshots[*s].snapshot.id == id
                            }) else {
                                return;
                            };
                            f.selected = f.titles.len() + at;
                            f.occurrence = 0;
                            f.navigated = true;
                            f.notice = Notice::Shortcuts;
                            cx.notify();
                        }
                        search.jump(cx);
                    }))
            })
            .collect()
    }

    pub(super) fn render(&self, card: Div, cx: &Context<SearchWindow>) -> Div {
        let ui = crate::theme::Theme::get(cx).ui();
        let watching = self.selected_pane().is_none()
            && match self.selected_hit() {
                Some((loaded, _)) => self.source(&loaded.snapshot.id),
                None => self.sources.iter().find(|s| s.current),
            }
            .is_some_and(|s| s.watching);
        let busy = self.loading || self.searched < self.snapshots.len();
        let footer = cx
            .global::<crate::theme::Preferences>()
            .status_bar(div())
            .text_color(rgb(ui.muted));
        let footer = match &self.notice {
            Notice::Error(error) => footer.rounded_md().px_2().py_1()
                .bg(rgb(0x482d34)).text_color(rgb(0xffb7a3)).child(crate::speech::news(error.clone())),
            Notice::Status(text) => footer.child(crate::speech::news(*text)),
            Notice::Shortcuts if self.none_checked() => footer
                .text_color(rgb(ui.warning))
                .child(crate::speech::news(tr("Select at least one terminal."))),
            Notice::Shortcuts if busy => footer.child(crate::speech::text(tr(if self.loading {
                "Reading terminal history…"
            } else {
                "Searching…"
            }))),
            Notice::Shortcuts => footer.child(crate::speech::text(tr(if watching {
                "Read only   ·   Up/Down   Select     Ctrl C   Copy     F5   Refresh     Esc   Back"
            } else {
                "Up/Down   Select     Enter   Jump     Ctrl C   Copy     F5   Refresh     Esc   Back"
            }))),
        };
        let copy = if self.selected_pane().is_some() {
            "Copy title"
        } else {
            "Copy line"
        };
        let copy_button = crate::button::button(copy, tr(copy))
            .px_3()
            .py_1()
            .rounded_md()
            .bg(rgb(ui.control))
            .text_color(rgb(ui.text))
            .hover(|s| s.bg(rgb(ui.hover)))
            .child(tr(copy))
            .tooltip(super::tip(shortcut("Ctrl+C")))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(|search, _, _, cx| {
                if let Section::Find(f) = &mut search.section {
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
                            .child(shortcut(binding)),
                    )
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(cx.listener(move |search, _, _, cx| {
                        if let Section::Find(f) = &mut search.section {
                            f.toggle(setting, cx);
                        }
                    }))
            };
        let card = card.child(self.input.clone());
        card.when(
            !self.unavailable.is_empty() && !self.snapshots.is_empty(),
            |s| {
                s.child(
                    div()
                        .id("unavailable-sources")
                        .text_color(rgb(ui.warning))
                        .text_size(crate::theme::ui_text(cx))
                        .child(crate::speech::news(msg(
                            "{} unavailable · F5 to retry",
                            &[&self.unavailable.len()],
                        )))
                        .tooltip(super::tip(
                            self.unavailable
                                .iter()
                                .map(|(_, error)| error.as_str())
                                .collect::<Vec<_>>()
                                .join("\n"),
                        )),
                )
            },
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .items_center()
                .when(!self.sources.is_empty(), |row| {
                    row.child(self.source_picker(cx))
                })
                .child(toggle(
                    "Match case",
                    "Alt+C",
                    Toggle::Case,
                    !self.options.ignore_case,
                ))
                .child(toggle("Regex", "Alt+R", Toggle::Regex, self.options.regex))
                .child(div().flex_1())
                .when(watching, |row| {
                    row.child(
                        div()
                            .text_size(crate::theme::ui_text(cx))
                            .child(crate::speech::text(tr("Watching"))),
                    )
                })
                .child(copy_button),
        )
        .child(crate::speech::list(
            tr("Find"),
            self.len(),
            uniform_list(
                "results",
                self.len(),
                cx.processor(|search, range, _, cx| match &search.section {
                    Section::Find(f) => f.render_rows(range, cx),
                    _ => Vec::new(),
                }),
            )
            .track_scroll(&self.scroll)
            .flex_1(),
        ))
        .children(crate::scrollbar::vertical(&self.scroll, cx))
        .child(footer)
        .children(self.picker_backdrop(cx))
    }
}

impl Tabs {
    pub(super) fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let request = if self.active_chat(cx).is_some() {
            Request::Conversation
        } else {
            Request::Terminal
        };
        self.open_search(request, window, cx);
    }

    pub(super) fn page_of(&self, id: &Id, cx: &App) -> Option<&Entity<Client>> {
        self.pages.iter().map(|(_, page)| page).find(|page| {
            let view = &page.read(cx).view;
            view.id == id.1 && view.instance == id.0
        })
    }

    /// Bring a view forward without taking the keyboard from Search.
    pub(super) fn reveal(&mut self, key: u64, w: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, page)) = self.pages.iter().find(|(k, _)| *k == key) {
            page.update(cx, |page, cx| {
                if matches!(page.mode, Mode::Sleeping | Mode::Chat(_)) {
                    page.terminal(w, cx);
                }
            });
        }
        self.show_view(key, w, cx);
    }

    fn show_view(&mut self, key: u64, w: &mut Window, cx: &mut Context<Self>) {
        if self.groups.iter().any(|g| g.tree.contains(key)) {
            self.select_view(key, w, cx);
        }
    }

    /// Switching must not drop a paste under review or a composition.
    pub(super) fn cannot_show(&self, cx: &App) -> Option<&'static str> {
        self.blocked(cx).or_else(|| {
            (!self.can_move_view(cx))
                .then_some("Finish the current operation in the main window first.")
        })
    }
}

impl SearchWindow {
    fn transcript_read(
        &mut self,
        id: Id,
        result: std::io::Result<Transcript>,
        cx: &mut Context<Self>,
    ) {
        let Section::Find(f) = &mut self.section else {
            return;
        };
        match result {
            Ok(transcript) => {
                let transcript = Arc::new(transcript);
                let loaded = Loaded::new(f.rank(&id), Snapshot { id, transcript });
                if let Some(search) = &f.search {
                    let _ = search
                        .input
                        .try_send((f.snapshots.len(), loaded.snapshot.clone()));
                }
                f.snapshots.push(loaded);
            }
            Err(e) => {
                let label = f.source(&id).map_or("", |s| s.label.as_str());
                let error = format!("{label} · {}", tr(&e.to_string()));
                f.unavailable.push((id, error));
            }
        }
        cx.notify();
    }

    /// Show the selected result in the main window and keep the keyboard here.
    fn jump(&mut self, cx: &mut Context<Self>) {
        let Section::Find(f) = &mut self.section else {
            return;
        };
        f.next_jump = f.target();
        if f.jumping.is_some() {
            return;
        }
        f.jumping = Some(cx.spawn(async move |this, cx| {
            while let Ok(Some(jump)) = this.update(cx, |search, cx| search.next_jump(cx)) {
                let mut reply = jump.done().await;
                let mut jump = jump;
                if reply.as_ref().is_err_and(|e| e == CHANGED) {
                    // Scrolling alone counts as a change. Read the text again
                    // and go on only if every result is still where it was.
                    let (path, id) = (jump.path.clone(), jump.target.id.clone());
                    let fresh = cx
                        .background_executor()
                        .spawn(async move { Transcript::load(&path, &id.0, id.1).await })
                        .await;
                    if let Ok(transcript) = fresh
                        && let Ok(Some(again)) =
                            this.update(cx, |search, cx| search.retry(&jump.target, transcript, cx))
                    {
                        reply = again.done().await;
                        jump = again;
                    }
                }
                let _ = this.update(cx, |search, cx| search.jumped(&jump, reply, cx));
            }
        }));
    }

    fn next_jump(&mut self, cx: &mut Context<Self>) -> Option<Jump> {
        let Section::Find(f) = &mut self.section else {
            return None;
        };
        if let Some(target) = f.next_jump.take()
            && let Some(jump) = self.send_jump(target, cx)
        {
            return Some(jump);
        }
        if let Section::Find(f) = &mut self.section {
            f.jumping = None;
        }
        None
    }

    fn send_jump(&mut self, target: Target, cx: &mut Context<Self>) -> Option<Jump> {
        let Section::Find(f) = &mut self.section else {
            return None;
        };
        let sent = self
            .main
            .update(cx, |tabs, w, cx| {
                if let Some(reason) = tabs.cannot_show(cx) {
                    return Err(reason.to_owned());
                }
                let target = match target {
                    Target::Pane(key) => {
                        tabs.show_view(key, w, cx);
                        return Ok(None);
                    }
                    Target::Match(target) => target,
                };
                let Some((seq, delta)) = target.delta(&f.snapshots) else {
                    return Ok(None);
                };
                let page = tabs.pages.iter().find(|(k, _)| *k == target.key);
                let Some(page) = page.map(|(_, page)| page.read(cx)) else {
                    return Ok(None);
                };
                let view = &page.view;
                if view.watching() || (&view.instance, view.id) != (&target.id.0, target.id.1) {
                    return Ok(None);
                }
                let reply = page.view.jump(delta, seq)?;
                Ok(Some(Jump {
                    target,
                    path: page.route.path().to_owned(),
                    seq,
                    delta,
                    reply,
                }))
            })
            .ok()?;
        match sent {
            Ok(jump) => jump,
            Err(error) => {
                f.notice = Notice::Error(tr(&error).to_owned());
                cx.notify();
                None
            }
        }
    }

    fn retry(
        &mut self,
        target: &Match,
        transcript: Transcript,
        cx: &mut Context<Self>,
    ) -> Option<Jump> {
        let Section::Find(f) = &mut self.section else {
            return None;
        };
        let id = &target.id;
        let index = f.snapshots.iter().position(|s| s.snapshot.id == *id)?;
        let old = &f.snapshots[index].snapshot.transcript;
        if !hits_fit(&f.hits, index, old, &transcript) {
            return None;
        }
        let snapshot = Snapshot {
            id: id.clone(),
            transcript: Arc::new(transcript),
        };
        let old = &mut f.snapshots[index];
        let hits = old.hits.take();
        *old = Loaded {
            hits,
            ..Loaded::new(old.rank, snapshot)
        };
        self.send_jump(Target::Match(target.clone()), cx)
    }

    fn jumped(&mut self, jump: &Jump, reply: Response, cx: &mut Context<Self>) {
        let Section::Find(f) = &mut self.section else {
            return;
        };
        cx.notify();
        if let Err(error) = reply {
            if let Some(source) = f.source(&jump.target.id) {
                f.notice = source.jump_error(&error);
            }
            return;
        }
        if let Some(loaded) = f
            .snapshots
            .iter_mut()
            .find(|s| s.snapshot.id == jump.target.id)
            && loaded.seq == jump.seq
        {
            // Our own scroll is one revision and leaves the text alone.
            loaded.seq += 1;
            loaded.offset += jump.delta;
            loaded.moved = true;
        }
        f.notice = Notice::Shortcuts; // An earlier failure is over.
        let key = jump.target.key;
        let blocked = self.main.update(cx, |tabs, w, cx| {
            let reason = tabs.cannot_show(cx);
            if reason.is_none() {
                tabs.reveal(key, w, cx);
            }
            reason
        });
        if let Ok(Some(reason)) = blocked {
            f.notice = Notice::Error(tr(reason).to_owned());
        }
    }

    pub(super) fn find_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let copies = self.copies(event, window, cx);
        let Section::Find(f) = &mut self.section else {
            return;
        };
        if crate::platform::input::types_character(event, cx) || f.input.read(cx).composing() {
            return;
        }
        if f.picker_key(event, cx) {
            cx.stop_propagation();
            return;
        }
        let k = &event.keystroke;
        if let Some(key) = alt_key(event) {
            let toggle = match key {
                "c" => Toggle::Case,
                "r" => Toggle::Regex,
                _ => return,
            };
            if !event.is_held {
                f.toggle(toggle, cx);
            }
            cx.stop_propagation();
            return;
        }
        if copies {
            f.copy(cx);
            cx.stop_propagation();
            return;
        }
        if let Some(back) = match_step(k) {
            f.step(back, true);
            cx.notify();
            cx.stop_propagation();
            self.jump(cx);
            return;
        }
        if k.modifiers != Modifiers::default() {
            return;
        }
        match k.key.as_str() {
            "escape" => self.close(window, cx),
            "f5" if !event.is_held => f.reload(cx),
            "up" | "down" if f.len() > 0 => {
                f.step(k.key == "up", false);
                cx.notify();
            }
            "enter" if event.is_held => {}
            "enter" => self.jump(cx),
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
        ))
    }

    fn loaded(seq: u64, offset: i32) -> Loaded {
        let transcript = Transcript {
            seq,
            offset,
            wraps: vec![],
            lines: vec![(4000, "match".into()), (0, String::new())],
        };
        let id = ("test".into(), 1);
        let transcript = Arc::new(transcript);
        Loaded::new(0, Snapshot { id, transcript })
    }

    fn frame(seq: u64, evicted: usize, offset: usize) -> Frame {
        Frame {
            seq,
            evicted,
            offset,
            history: 4000,
            ..crate::grid::tests::frame()
        }
    }

    #[test]
    fn old_frames_never_place_the_text_of_a_full_history() {
        let mut text = loaded(20, 0);
        assert!(!text.place(&frame(10, 5, 0)));
        assert!(!text.place(&frame(30, 90, 0)));
        assert!(text.place(&frame(20, 60, 0)));
        assert_eq!(text.evicted, Some(60));
        // Nothing left the history between these two frames.
        let mut text = loaded(20, 0);
        assert!(!text.place(&frame(10, 60, 0)));
        assert!(text.place(&frame(30, 60, 0)));
        assert_eq!(text.evicted, Some(60));
    }

    #[test]
    fn a_jump_places_the_text_while_output_continues() {
        // The jump to 3000 rows above the end is revision 21.
        let mut text = loaded(20, 0);
        text.place(&frame(10, 5, 0));
        (text.seq, text.offset, text.moved) = (21, 3000, true);
        // Seven more rows arrived before the first frame.
        assert!(text.place(&frame(25, 67, 3007)));
        assert_eq!(text.evicted, Some(60));
        // The end of the history can have dropped the rows.
        let mut text = loaded(20, 0);
        (text.seq, text.offset, text.moved) = (21, 4000, true);
        assert!(!text.place(&frame(25, 67, 4000)));
        // Another width wraps the text in other places.
        let mut text = loaded(20, 0);
        text.place(&frame(10, 5, 0));
        let wide = Frame {
            cols: frame(20, 60, 0).cols + 1,
            ..frame(20, 60, 0)
        };
        assert!(!text.place(&wide));
    }

    #[test]
    fn a_newer_text_never_replaces_one_still_being_searched() {
        let text = |lines: &[&str]| Transcript {
            seq: 1,
            offset: 0,
            wraps: vec![],
            lines: lines.iter().map(|&line| (0, line.into())).collect(),
        };
        let old = text(&["one", "match"]);
        let hits = [(0, Rc::new(Hit::new(1, 0..5)))];
        assert!(hits_fit(&hits, 0, &old, &text(&["1", "match", "more"])));
        assert!(!hits_fit(&hits, 0, &old, &text(&["match"])));
        // The query changed, and the lines for the new one are not here yet.
        assert!(!hits_fit(&[], 0, &old, &text(&["match"])));
        assert!(!hits_fit(&hits, 1, &old, &old));
    }

    #[test]
    fn a_part_of_a_line_takes_only_its_own_matches() {
        let hit = Hit::of(0, &[0..2, 2..4, 6..9, 12..13]);
        let within = |bytes| hit.within(bytes).collect::<Vec<_>>();
        assert_eq!(within(1..3), [0..2, 2..4]);
        assert_eq!(within(3..7), [2..4, 6..9]);
        assert!(within(4..6).is_empty());
        assert_eq!(within(8..99), [6..9, 12..13]);
    }

    #[test]
    fn a_jump_keeps_the_match_that_the_user_chose() {
        let session = |id, seq, offset, lines: &[(i32, &str)]| {
            let transcript = Arc::new(Transcript {
                seq,
                offset,
                wraps: vec![],
                lines: lines.iter().map(|&(at, l)| (at, l.into())).collect(),
            });
            let id = ("test".into(), id);
            Loaded::new(0, Snapshot { id, transcript })
        };
        let mut snapshots = [
            session(1, 20, 0, &[(9, "a match"), (0, "")]),
            session(2, 30, 0, &[(5, "match match")]),
        ];
        // An earlier jump has scrolled the first one by three rows.
        snapshots[0].offset = 3;
        let chosen = |id, at| Match {
            key: 7,
            id: ("test".into(), id),
            line: 0,
            at,
        };
        assert_eq!(chosen(1, 2).delta(&snapshots), Some((20, 6)));
        assert_eq!(chosen(2, 6).delta(&snapshots), Some((30, 5)));
        assert_eq!(chosen(3, 0).delta(&snapshots), None);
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
        let starts = [(0, 0), (0, 4), (1, 0), (1, 5), (1, 13), (2, 0), (2, 5)];
        for (row, start) in starts.into_iter().enumerate() {
            assert_eq!(snapshot.line_at(row), start);
            assert_eq!(snapshot.row(start.0, start.1), (row, 0));
        }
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
