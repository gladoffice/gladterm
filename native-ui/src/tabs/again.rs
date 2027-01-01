//! Open a tab again: a copy beside it, or the last tab, pane or view that was
//! closed. Sessions that still run are attached. Everything else is a new process.
//! Never keep or repeat a command that somebody typed.
use super::{
    Access, Mode, Panel, Route, Settings, Start, Tabs,
    docks::{Dock, Item, SavedPane, Side},
    grid, launcher,
    layout::Group,
    remote::Host,
    resume::{Sleeping, within},
    wire,
};
use crate::{feed::Location, i18n::tr, views::Kind};
use anyhow::{Result, anyhow};
use futures_lite::future;
use gladterm_control::Conversation;
use gpui::{App, Context, Task, Window, prelude::*};
use std::{
    collections::{HashMap, HashSet},
    io::ErrorKind,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

const LIMIT: usize = 10;
pub(super) const NO_COPY: &str = "This tab has no panes to duplicate.";

#[derive(Clone)]
enum Service {
    /// The window can belong to another host.
    Local(Route),
    /// A route would keep SSH connected.
    Remote(Host),
}

/// A terminal as it was in its tab.
#[derive(Clone)]
struct Terminal {
    service: Service,
    instance: String,
    id: u64,
    access: Access,
    font: u8,
    chat: bool,
    /// The launcher that started it, such as `claude`, `tui:amp` or `acp:opencode`.
    launcher: Option<String>,
    /// The entry of the New menu that started it. Only this one may give its
    /// arguments to the conversation.
    launched: Option<crate::agents::Launch>,
    /// Both are shared with the search for them, which can still go on.
    conversation: Arc<Mutex<Option<Conversation>>>,
    folder: wire::LastFolder,
}

#[derive(Clone)]
enum Part {
    Terminal(Terminal),
    View(Item, Option<SavedPane>),
}

/// Where it was.
#[derive(Clone)]
enum Place {
    /// A tab of its own.
    Tab,
    /// In a tab that stayed, as the group shows.
    Pane,
    /// In this dock, which had this size without it.
    Dock(Box<Dock>, f32),
}

/// What closed, with all that is needed to open it again. Only in memory.
#[derive(Clone)]
pub(super) struct Closed {
    /// Unique in this process, also after its window closed.
    id: u64,
    index: usize,
    group: Group,
    parts: Vec<(u64, Part)>,
    place: Place,
    /// It comes from another window, where the keys meant other panes.
    moved: bool,
    /// It could not open, so it stays behind the others.
    postponed: bool,
    /// Closes once it is known what the agents showed at the end.
    looked: Option<async_channel::Receiver<()>>,
}

impl Closed {
    fn new(index: usize, group: Group, parts: Vec<(u64, Part)>, place: Place) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            index,
            group,
            parts,
            place,
            moved: false,
            postponed: false,
            looked: None,
        }
    }

    fn is_tab(&self) -> bool {
        matches!(self.place, Place::Tab)
    }

    /// Wait for the last look at the agents. It has a time limit of its own.
    pub fn settled(&self) -> impl Future<Output = ()> + use<> {
        let looked = self.looked.clone();
        async move {
            if let Some(looked) = looked {
                let _ = looked.recv().await;
            }
        }
    }

    /// Whether everything is on this computer, and whether agents or plugins start.
    pub fn traits(&self, copy: bool) -> (bool, bool) {
        let mut local = true;
        let mut agent = false;
        for (_, part) in &self.parts {
            match part {
                Part::Terminal(terminal) => {
                    local &= matches!(terminal.service, Service::Local(_));
                    agent |= if copy {
                        terminal.launcher.is_some()
                    } else {
                        terminal.conversation.lock().unwrap().is_some()
                    };
                }
                // Showing a plugin can start it.
                Part::View(item, _) => {
                    agent |= matches!(item, Item::Agent(..) | Item::Plugin(_));
                }
            }
        }
        (local, agent)
    }
}

/// What closed last in a window, the newest at the end. Never saved.
#[derive(Default)]
pub(super) struct ClosedTabs(Vec<Closed>);

impl ClosedTabs {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn has_tabs(&self) -> bool {
        self.0.iter().any(Closed::is_tab)
    }

    /// What closed last with everything on this computer. Commands reopen only
    /// that, and `tab reopen` only `tabs`.
    pub fn local(&self, tabs: bool) -> Option<u64> {
        let mut found = self.0.iter().rev();
        let found = found.find(|tab| (!tabs || tab.is_tab()) && tab.traits(false).0);
        found.map(|tab| tab.id)
    }

    pub fn get(&self, id: u64) -> Option<&Closed> {
        self.0.iter().find(|tab| tab.id == id)
    }

    fn remove(&mut self, id: u64) -> Option<Closed> {
        let index = self.0.iter().position(|tab| tab.id == id)?;
        Some(self.0.remove(index))
    }

    /// The tabs, for another window. The rest had its place in this one.
    pub fn take(&mut self) -> Vec<Closed> {
        let mut closed = std::mem::take(&mut self.0);
        closed.retain(Closed::is_tab);
        closed.iter_mut().for_each(|tab| tab.moved = true);
        closed
    }

    pub fn add(&mut self, closed: Vec<Closed>) {
        self.0.extend(closed);
        let extra = self.0.len().saturating_sub(LIMIT);
        self.0.drain(..extra);
    }

    /// Add those of another window by the time they closed. The ones that could
    /// not open stay behind the others.
    pub fn merge(&mut self, closed: Vec<Closed>, open: &HashSet<Item>) {
        self.0.extend(closed);
        self.0
            .sort_by_key(|tab| if tab.postponed { 0 } else { tab.id });
        self.shown(open);
        self.add(vec![]);
    }

    /// A new view goes on where the last one of its kind closed.
    pub fn opened(&mut self, kind: Kind, folder: &Path) {
        let same = |tab: &Closed| {
            matches!(&tab.parts[..], [(_, Part::View(Item::Builtin(k, _), Some(saved)))]
                if *k == kind && saved.root == folder && saved.files.is_empty())
        };
        if let Some(i) = self.0.iter().rposition(|tab| !tab.is_tab() && same(tab)) {
            self.0.remove(i);
        }
    }

    /// A tab that could not open must not stand in front of the others.
    fn postpone(&mut self, mut tab: Closed) {
        tab.postponed = true;
        if self.0.len() < LIMIT {
            self.0.insert(0, tab);
        }
    }

    /// These views are open. What was known about them is out of date.
    pub fn shown(&mut self, open: &HashSet<Item>) {
        self.0.retain_mut(|tab| {
            // A tab gets a new view, except of a plugin, which has only one.
            let whole = tab.is_tab();
            tab.parts.retain(|(_, part)| {
                let Part::View(item, _) = part else {
                    return true;
                };
                whole && !matches!(item, Item::Plugin(_)) || !open.contains(item)
            });
            !tab.parts.is_empty()
        });
    }

    /// Somebody attached this session. What was known about it is out of date.
    fn attached(&mut self, instance: &str, id: u64) {
        self.0.retain_mut(|tab| {
            let before = tab.parts.len();
            tab.parts.retain(|(_, part)| {
                !matches!(part, Part::Terminal(t) if t.id == id && t.instance == instance)
            });
            // Do not bring back only the tools that stood beside it.
            let runs = |(_, part): &(u64, Part)| matches!(part, Part::Terminal(_));
            tab.parts.len() == before || tab.parts.iter().any(runs)
        });
    }
}

/// How a pane opens.
enum Job {
    View(Item, Option<SavedPane>),
    /// A new process, with the size of the text.
    Start(Box<Start>, u8),
    /// Attach the session or replace it.
    Return(Route, Terminal),
}

enum Ready {
    View(Item, Option<SavedPane>),
    Terminal {
        route: Route,
        session: Box<wire::Session>,
        font: u8,
        chat: bool,
        conversation: Option<Conversation>,
    },
}

#[derive(Debug, PartialEq)]
enum Fate {
    Attach(Access),
    Resume(Conversation),
    /// A new shell, in this folder if it is known.
    Shell(Option<String>),
}

/// The instance of a service and its sessions.
type Sessions = (String, Vec<wire::Entry>);

async fn sessions(route: Route) -> std::io::Result<Sessions> {
    route.ensure().await?;
    let list = wire::SessionList::load(route.path()).await?;
    Ok((list.instance, list.entries))
}

/// The folder if it is there. A network drive that does not answer must not hold
/// up the tab.
pub(super) async fn existing(folder: Option<String>, cx: &gpui::AsyncApp) -> Option<String> {
    let there = cx.background_spawn(async move { folder.filter(|path| Path::new(path).is_dir()) });
    within(Duration::from_secs(2), there).await.flatten()
}

fn home() -> Option<String> {
    std::env::home_dir()?.into_os_string().into_string().ok()
}

impl Terminal {
    /// Its session, if that still runs.
    fn live<'a>(&self, (instance, entries): &'a Sessions) -> Option<&'a wire::Entry> {
        // A replacement service gives the same numbers to other sessions.
        entries
            .iter()
            .find(|entry| entry.id == self.id && *instance == self.instance && entry.exit.is_none())
    }

    fn fate(&self, sessions: &Sessions, resume: bool) -> Fate {
        if let Some(entry) = self.live(sessions) {
            // Never take control away from another window.
            return Fate::Attach(if entry.controlled {
                Access::Watch
            } else {
                self.access
            });
        }
        let conversation = self.conversation.lock().unwrap().clone();
        if let Some(conversation) = conversation.filter(|_| resume) {
            return Fate::Resume(conversation);
        }
        Fate::Shell(self.folder.lock().unwrap().clone())
    }
}

/// End new sessions whose tab could not open.
async fn discard(started: Vec<(Route, String, u64)>) {
    for (route, instance, id) in started {
        let _ = wire::Session::end_detached(route.path(), &instance, id, wire::End::Explicit).await;
    }
}

impl Tabs {
    pub(super) fn on_this_computer(&self, route: &Route) -> bool {
        self.launchers.is_some() && route.host().is_none()
    }

    /// Whether `describe_tab` finds anything that can open again.
    pub(super) fn can_duplicate(&self, index: usize) -> bool {
        let mut copyable = false;
        self.groups[index].tree.for_each_pane(&mut |key| {
            copyable |= self.tools.get(&key).is_none_or(Item::returns);
        });
        copyable
    }

    /// Whether a view opens again. A script in one file would run again, Sessions of
    /// another host would show this computer, and a view of a host would connect.
    fn returns(&self, item: &Item) -> bool {
        let sessions = self.sessions.view.as_ref();
        match item {
            Item::Plugin(name) => !self.docks.plugins.contains_key(name),
            Item::Sessions(_) => sessions.is_none_or(|s| s.route.host() == self.primary.host()),
            Item::Host(..) => false,
            _ => true,
        }
    }

    /// A tab for a copy, or what closes of it.
    pub(super) fn describe_tab(
        &self,
        index: usize,
        closing: Option<&HashSet<u64>>,
        cx: &App,
    ) -> Option<Closed> {
        let group = self.groups.get(index)?.clone();
        let mut parts = Vec::new();
        let mut place = Place::Tab;
        group.tree.for_each_pane(&mut |key| {
            if closing.is_some_and(|keys| !keys.contains(&key)) {
                place = Place::Pane;
                return;
            }
            if let Some(item) = self.tools.get(&key) {
                let part = match item {
                    // Whether it may continue is decided when it returns.
                    Item::Agent(_, saved) if closing.is_some() => {
                        let agent = &saved.conversation;
                        let folder = agent.directory.to_str().map(str::to_owned);
                        Part::Terminal(Terminal {
                            service: Service::Local(self.primary.clone()),
                            instance: String::new(),
                            id: 0,
                            access: Access::Control,
                            font: saved.font,
                            chat: saved.chat,
                            launcher: None,
                            launched: None,
                            conversation: Arc::new(Mutex::new(Some(agent.clone()))),
                            folder: Arc::new(folder.into()),
                        })
                    }
                    _ if closing.is_none() && !item.returns() => return,
                    _ if closing.is_some() && !self.returns(item) => return,
                    _ => Part::View(item.clone(), self.docks.saved_view(item, cx)),
                };
                return parts.push((key, part));
            }
            let Some(page) = self.terminal_in(key) else {
                return;
            };
            let page = page.read(cx);
            // An agent that somebody started in a shell belongs to a typed command.
            let events = page.feed.as_ref().filter(|feed| {
                page.frame.inline.is_none() && matches!(feed.location, Location::Local(_))
            });
            let launcher = page
                .launched_entry()
                .map(launcher::terminal::reader)
                .or_else(|| events.map(|feed| feed.plugin.clone()))
                // Say that it is missing instead of opening a shell.
                .or_else(|| {
                    let launched = page.launched.as_ref();
                    launched.map(|launch| launcher::terminal::reader(&launch.entry))
                });
            let conversation = page
                .agent
                .last()
                .filter(|_| page.route == self.primary && self.can_resume(cx))
                .cloned();
            parts.push((
                key,
                Part::Terminal(Terminal {
                    service: match page.route.host() {
                        None => Service::Local(page.route.clone()),
                        Some(host) => Service::Remote(host.clone()),
                    },
                    instance: page.view.instance.clone(),
                    id: page.view.id,
                    access: page.view.access,
                    font: page.grid.metrics.font as u8,
                    chat: matches!(page.mode, Mode::Chat(_) | Mode::Sleeping),
                    launcher,
                    launched: page.launched.clone(),
                    conversation: Arc::new(Mutex::new(conversation)),
                    // Only a list tells the folder on another computer.
                    folder: match page.route.host() {
                        None => page.view.folder.clone(),
                        Some(_) => Arc::new(page.shown_folder().into()),
                    },
                }),
            ));
        });
        (!parts.is_empty()).then(|| Closed::new(index, group, parts, place))
    }

    /// Call this before the user closes a view in a dock.
    pub(super) fn remember_docked(&mut self, side: Side, item: &Item, cx: &App) {
        let dock = &self.docks.slots[side as usize];
        if dock.key(item).is_none() || !self.returns(item) {
            return;
        }
        let dock = dock.clone();
        let mut left = dock.clone();
        left.remove(item);
        let part = Part::View(item.clone(), self.docks.saved_view(item, cx));
        let place = Place::Dock(Box::new(dock), left.size);
        let closed = Closed::new(0, Group::new(0), vec![(0, part)], place);
        self.closed.add(vec![closed]);
    }

    /// Call this before the panes with these keys close.
    pub(super) fn remember_closed(&mut self, keys: &HashSet<u64>, cx: &mut Context<Self>) {
        // The first of several tabs comes back first, so that all positions fit.
        let mut closed: Vec<_> = (0..self.groups.len())
            .rev()
            .filter_map(|index| self.describe_tab(index, Some(keys), cx))
            .collect();
        if !closed.is_empty() {
            self.learn_closed(keys, &mut closed, cx);
        }
        // A kept session can go to another folder and end before its tab comes back.
        if self.launchers.is_some() {
            let parts = closed.iter().flat_map(|tab| &tab.parts);
            let mut route = None;
            let mut kept = Vec::new();
            for (_, part) in parts {
                if let Part::Terminal(terminal) = part
                    && let Service::Local(local) = &terminal.service
                {
                    route.get_or_insert_with(|| local.clone());
                    kept.push(terminal.clone());
                }
            }
            cx.background_spawn(async move {
                let Some(route) = route else { return };
                if let Ok(list) = sessions(route).await {
                    for terminal in kept {
                        if let Some(entry) = terminal.live(&list) {
                            wire::note_folder(entry.pid, &terminal.folder);
                        }
                    }
                }
            })
            .detach();
        }
        self.closed.add(closed);
    }

    /// These tabs close before it is known what their agents show now.
    fn learn_closed(&self, keys: &HashSet<u64>, closed: &mut [Closed], cx: &mut Context<Self>) {
        let agents = self.read_closing_agents(keys, cx);
        let (looking, looked) = async_channel::bounded(1);
        let mut shown = Vec::new();
        for tab in closed {
            tab.looked = Some(looked.clone());
            for (key, part) in &tab.parts {
                if let Part::Terminal(terminal) = part
                    && let Some(page) = self.terminal_in(*key)
                {
                    shown.push((page.clone(), terminal.conversation.clone()));
                }
            }
        }
        cx.spawn(async move |_, cx| {
            let agents = agents.await;
            cx.update(|cx| {
                for (page, conversation) in shown {
                    if agents.contains(&page) {
                        *conversation.lock().unwrap() = page.read(cx).agent.last().cloned();
                    }
                }
            });
            drop(looking);
        })
        .detach();
    }

    /// A session came back in some other way, in any window.
    pub(super) fn forget_closed(
        &mut self,
        session: &wire::Session,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        self.closed.attached(&session.instance, session.id);
        let own = w.window_handle().window_id();
        for window in cx.windows() {
            if window.window_id() != own
                && let Some(window) = window.downcast::<Self>()
            {
                let _ = window.update(cx, |tabs, _, _| {
                    tabs.closed.attached(&session.instance, session.id);
                });
            }
        }
    }

    /// Reuse a connection of this window or of the panes before this one.
    fn route_again(&self, terminal: &Terminal, routes: &mut Vec<Route>, cx: &App) -> Result<Route> {
        let host = match &terminal.service {
            Service::Local(route) => return Ok(route.clone()),
            Service::Remote(host) => host,
        };
        if let Some(route) = routes.iter().find(|route| route.host() == Some(host)) {
            return Ok(route.clone());
        }
        let route = self.route_to(host, cx)?;
        routes.push(route.clone());
        Ok(route)
    }

    pub(super) fn show_duplicate(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.describe_tab(index, None, cx) {
            let work = self.duplicate_tab(tab, w, cx);
            self.show_when_open(work, w, cx);
        }
    }

    /// Open a copy beside a tab. The result is its selected pane.
    pub(super) fn duplicate_tab(
        &mut self,
        tab: Closed,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Task<Result<u64>>> {
        let beside = tab.group.selected;
        let local_instance = self.primary_instance.clone();
        let mut routes = Vec::new();
        let jobs = tab
            .parts
            .iter()
            .map(|(key, part)| {
                let start = |route, instance, parent, reader, cwd| Start {
                    route,
                    instance,
                    parent,
                    resume: None,
                    reader,
                    entry: None,
                    argv: vec![],
                    cwd,
                    dims: None,
                };
                let job = match part {
                    Part::Terminal(t) => {
                        let route = self.route_again(t, &mut routes, cx)?;
                        // The host knows the folder and the workspace of the original.
                        let start = start(
                            route,
                            Some(t.instance.clone()),
                            Some(t.id),
                            t.launcher.clone(),
                            None,
                        );
                        Job::Start(Box::new(start), t.font)
                    }
                    Part::View(Item::Agent(_, saved), _) => {
                        let agent = &saved.conversation;
                        let folder = agent.directory.to_str().map(str::to_owned);
                        Job::Start(
                            Box::new(start(
                                self.primary.clone(),
                                local_instance.clone(),
                                None,
                                agent.launcher.then(|| launcher::terminal::anew(agent)),
                                folder,
                            )),
                            saved.font,
                        )
                    }
                    Part::View(item, saved) => Job::View(item.clone(), saved.clone()),
                };
                Ok((*key, job))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(self.open_again(tab, jobs, Some(beside), w, cx))
    }

    /// The tab with most of its stack, or else with most of the panes around it.
    fn home_of(&self, closed: &Closed) -> Option<usize> {
        let tree = &closed.group.tree;
        let shared = |group: &Group| {
            let stack = tree.members(closed.parts[0].0).iter();
            let mut count = 0;
            tree.for_each_pane(&mut |key| count += usize::from(group.tree.contains(key)));
            let stack = stack.filter(|key| group.tree.contains(**key)).count();
            (stack, count)
        };
        let tabs = self.groups.iter().map(shared).enumerate();
        let most = tabs.rev().max_by_key(|(_, shared)| *shared);
        most.filter(|(_, (_, count))| *count > 0).map(|(i, _)| i)
    }

    /// Bring back what was closed last, or the entry with this number, and show it.
    pub(super) fn reopen_closed(
        &mut self,
        id: Option<u64>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let mut found = self.closed.0.iter().rev();
        let tab = found.find(|tab| id.is_none_or(|id| tab.id == id));
        let tab = tab.ok_or_else(|| anyhow!(tr("Nothing to reopen")))?;
        let docked = |(_, part): &_| matches!(part, Part::View(..));
        // Views whose tab is gone go to their usual dock.
        let direct = match &tab.place {
            Place::Tab => false,
            Place::Pane => tab.parts.iter().all(docked) && self.home_of(tab).is_none(),
            Place::Dock(..) => true,
        };
        let id = tab.id;
        if !direct {
            let work = self.reopen_tab(id, w, cx)?;
            self.show_when_open(Ok(work), w, cx);
            return Ok(());
        }
        let tab = self.closed.remove(id).unwrap();
        for (_, part) in tab.parts {
            let Part::View(item, saved) = part else {
                continue;
            };
            if let Some(saved) = saved {
                self.docks.reopen_view(&item, saved);
            }
            if let Place::Dock(old, size) = &tab.place {
                let side = old.side();
                let dock = &mut self.docks.slots[side as usize];
                dock.put_back(item.clone(), old, *size);
                let size = dock.size;
                self.set_dock_size(side, size, w);
            }
            if matches!(item, Item::Sessions(_)) {
                self.sessions.reopened = Some(self.primary.clone());
            }
            self.open_tool(item, w, cx);
        }
        Ok(())
    }

    /// Bring back this closed tab or pane. The result is its selected pane.
    pub(super) fn reopen_tab(
        &mut self,
        id: u64,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Task<Result<u64>>> {
        let tab = self.closed.remove(id);
        let tab = tab.ok_or_else(|| anyhow!(tr("Nothing to reopen")))?;
        let mut open = None;
        let mut routes = Vec::new();
        let jobs: Result<Vec<_>> = tab
            .parts
            .iter()
            .filter_map(|(key, part)| {
                let (shown, job) = match part {
                    Part::Terminal(t) => match self.route_again(t, &mut routes, cx) {
                        Ok(route) => (
                            self.pane_showing(&t.instance, t.id, cx),
                            Job::Return(route, t.clone()),
                        ),
                        Err(e) => return Some(Err(e)),
                    },
                    Part::View(item, saved) => (None, Job::View(item.clone(), saved.clone())),
                };
                open = open.or(shown);
                shown.is_none().then_some(Ok((*key, job)))
            })
            .collect();
        let jobs = match jobs {
            Ok(jobs) => jobs,
            Err(e) => {
                self.closed.postpone(tab);
                return Err(e);
            }
        };
        if jobs.is_empty() {
            // Its sessions came back another way. Show them.
            let key = open.filter(|key| self.tab_with(*key).is_some());
            return key
                .map(|key| Task::ready(Ok(key)))
                .ok_or_else(|| anyhow!(tr("Nothing to reopen")));
        }
        Ok(self.open_again(tab, jobs, None, w, cx))
    }

    /// Open all panes and then add the tab, or change nothing. The work goes on
    /// if the caller leaves. `beside` is a pane of the tab before the new one.
    fn open_again(
        &mut self,
        tab: Closed,
        mut jobs: Vec<(u64, Job)>,
        beside: Option<u64>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<u64>> {
        self.rename_views(&mut jobs, beside.is_some());
        let resume = self.can_resume(cx);
        let work = cx.spawn_in(w, async move |this, cx| {
            let mut ready = Vec::new();
            let mut started = Vec::new();
            let result = async {
                tab.settled().await;
                let mut lists: HashMap<String, Sessions> = HashMap::new();
                let mut tries = 5;
                for (key, job) in jobs {
                    let mut launched = None;
                    let (start, font, chat, conversation) = match job {
                        Job::View(item, saved) => {
                            ready.push((key, Ready::View(item, saved)));
                            continue;
                        }
                        Job::Start(start, font) => (*start, font, false, None),
                        Job::Return(route, t) => {
                            let load =
                                |cx: &gpui::AsyncApp| cx.background_spawn(sessions(route.clone()));
                            let path = route.path().to_owned();
                            let mut list = match lists.remove(&path) {
                                Some(list) => list,
                                None => {
                                    // SSH can wait for a person. Only this step may be
                                    // given up: a shell before it can already run.
                                    let (cancel, canceled) = async_channel::bounded(1);
                                    this.update(cx, |tabs, _| {
                                        let busy = matches!(tabs.panel, Some(Panel::Busy));
                                        tabs.sessions.dial = busy.then_some(cancel);
                                    })?;
                                    let given_up = async {
                                        if canceled.recv().await.is_err() {
                                            std::future::pending::<()>().await;
                                        }
                                        Err(ErrorKind::Interrupted.into())
                                    };
                                    let list = future::or(load(cx), given_up).await;
                                    this.update(cx, |tabs, _| tabs.sessions.dial = None)?;
                                    list?
                                }
                            };
                            // The service can still count the pane that just closed.
                            while tries > 0
                                && t.access == Access::Control
                                && t.live(&list).is_some_and(|entry| entry.controlled)
                            {
                                tries -= 1;
                                async_io::Timer::after(Duration::from_millis(100)).await;
                                list = load(cx).await?;
                            }
                            let fate = t.fate(&list, resume);
                            let mut start = Start {
                                route: route.clone(),
                                instance: Some(list.0.clone()),
                                parent: None,
                                resume: None,
                                reader: None,
                                entry: None,
                                argv: vec![],
                                cwd: None,
                                dims: None,
                            };
                            lists.insert(path, list);
                            match fate {
                                Fate::Resume(conversation) => {
                                    let saved = Sleeping::new(conversation, t.chat, t.font);
                                    ready.push((key, Ready::View(Item::agent(saved), None)));
                                    continue;
                                }
                                Fate::Attach(access) => {
                                    start.resume = Some((t.id, access));
                                    // The service does not know who started it.
                                    launched = t.launched;
                                    let conversation = t.conversation.lock().unwrap().clone();
                                    (start, t.font, t.chat, conversation)
                                }
                                Fate::Shell(folder) => {
                                    // The host checks a remote folder itself.
                                    let local =
                                        this.update(cx, |tabs, _| tabs.on_this_computer(&route))?;
                                    start.cwd = if local {
                                        existing(folder, cx).await.or_else(home)
                                    } else {
                                        folder
                                    };
                                    (start, t.font, false, None)
                                }
                            }
                        }
                    };
                    let route = start.route.clone();
                    let new = start.resume.is_none();
                    let mut session = this
                        .update_in(cx, |tabs, w, cx| tabs.start_session(start, w, cx))?
                        .await?;
                    session.launched = session.launched.or(launched);
                    if new {
                        started.push((route.clone(), session.instance.clone(), session.id));
                    }
                    ready.push((
                        key,
                        Ready::Terminal {
                            route,
                            session: Box::new(session),
                            font,
                            chat,
                            conversation,
                        },
                    ));
                }
                anyhow::Ok(())
            }
            .await;
            let closed = tab.clone();
            let result = match result {
                Ok(()) => this
                    .update_in(cx, |tabs, w, cx| {
                        // Another command can have opened one meanwhile.
                        let mut open = None;
                        ready.retain(|(_, part)| {
                            let (there, key) = match part {
                                Ready::View(item @ Item::Plugin(_), _) => {
                                    (tabs.items().any(|v| v == item), tabs.tool_id(item))
                                }
                                Ready::View(..) => return true,
                                Ready::Terminal { session, .. } => {
                                    let key = tabs.pane_showing(&session.instance, session.id, cx);
                                    (key.is_some(), key)
                                }
                            };
                            open = open.or(key);
                            !there
                        });
                        if ready.is_empty() {
                            return open.ok_or_else(|| anyhow!(tr("Nothing to reopen")));
                        }
                        let at = beside
                            .and_then(|key| tabs.tab_with(key))
                            .map_or(closed.index, |i| i + 1);
                        Ok(tabs.insert_again(closed, ready, at, beside.is_some(), w, cx))
                    })
                    .flatten(),
                Err(e) => {
                    // A session can only end once nobody holds it.
                    drop(ready);
                    Err(e)
                }
            };
            if result.is_err() {
                cx.background_spawn(discard(started)).await;
                if beside.is_none() {
                    let _ = this.update(cx, |tabs, _| tabs.closed.postpone(tab));
                }
            }
            result
        });
        Self::settle(work, cx)
    }

    /// The original views can still be open. A view that returns keeps its name,
    /// which others remember. Files keeps its choice of an editor.
    fn rename_views(&self, jobs: &mut [(u64, Job)], copy: bool) {
        let mut names = HashMap::new();
        for (_, job) in &mut *jobs {
            if let Job::View(item, saved) = job {
                if let Some(saved) = saved
                    && copy
                {
                    saved.stay();
                }
                let new = match &*item {
                    Item::Agent(_, saved) => Item::agent((**saved).clone()),
                    item if !copy && !self.items().any(|open| open == item) => item.clone(),
                    item => item.fresh(),
                };
                names.insert(std::mem::replace(item, new.clone()), new);
            }
        }
        for (_, job) in jobs {
            if let Job::View(_, Some(saved)) = job {
                saved.editor = saved.editor.and_then(|id| {
                    let old = Item::Builtin(Kind::Editor, id);
                    let open = self.docks.panes.contains_key(&old);
                    names.get(&old).map(Item::id).or(open.then_some(id))
                });
            }
        }
    }

    fn insert_again(
        &mut self,
        tab: Closed,
        ready: Vec<(u64, Ready)>,
        at: usize,
        copy: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> u64 {
        let mut keys = HashMap::new();
        for (old, part) in ready {
            self.next_key += 1;
            let key = self.next_key;
            keys.insert(old, key);
            match part {
                Ready::View(item, saved) => {
                    if let Some(saved) = saved {
                        self.docks.reopen_view(&item, saved);
                    }
                    if matches!(item, Item::Sessions(_)) {
                        self.sessions.reopened = Some(self.primary.clone());
                    }
                    self.tools.insert(key, item);
                }
                Ready::Terminal {
                    route,
                    session,
                    font,
                    chat,
                    conversation,
                } => {
                    let settings = Settings {
                        rich: chat,
                        metrics: grid::Metrics::configured(cx, Some(font.into())),
                    };
                    self.push(key, route, *session, settings, w, cx);
                    if let Some((_, page)) = self.pages.last() {
                        page.update(cx, |page, _| page.restore_agent(conversation));
                    }
                }
            }
        }
        let home = match tab.place {
            Place::Pane => self.home_of(&tab),
            _ => None,
        };
        let old = tab.group.tree.clone();
        let mut group = tab
            .group
            .retain(&mut keys.keys().copied().collect())
            .expect("a tab has at least one pane");
        if let Some(home) = home {
            let Group { tree, selected, .. } = &mut self.groups[home];
            group.tree.for_each_pane(&mut |key| {
                tree.put_back(key, &old);
            });
            keys.iter().for_each(|(old, new)| tree.swap(*old, *new));
            // The caller brings it to the front.
            tree.activate(*selected);
        }
        // Panes that closed before these find them under the new keys.
        if !copy && !tab.moved {
            let others = self.closed.0.iter_mut();
            for other in others.filter(|other| matches!(other.place, Place::Pane)) {
                keys.iter()
                    .for_each(|(old, new)| other.group.tree.swap(*old, *new));
            }
        }
        group.remap(&keys);
        let key = group.selected;
        if home.is_some() {
            self.refresh_layout(w, cx);
            self.update_window_events(w, cx);
            return key;
        }
        if matches!(tab.place, Place::Pane) {
            group.name = None;
            group.color = Default::default();
        }
        // A dialog, menu or drag that began meanwhile can refer to a position, and
        // so can an action that waits for the input method.
        let free = matches!(self.panel, None | Some(Panel::Busy))
            && self.view_menu.is_none()
            && self.drag.is_none()
            && !self
                .active_page()
                .is_some_and(|(_, page)| page.read(cx).handoff.is_some());
        self.add_tab_quietly(group, free.then_some(at + 1), false, w, cx);
        key
    }

    /// Wait for a tab that a person opens, and select it.
    pub(super) fn show_when_open(
        &mut self,
        work: Result<Task<Result<u64>>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let work = match work {
            Ok(work) => work,
            Err(e) => return self.present(Panel::ViewError(e.to_string()), w, cx),
        };
        self.present(Panel::Busy, w, cx);
        cx.spawn_in(w, async move |this, cx| {
            let result = work.await;
            let _ = this.update_in(cx, |tabs, w, cx| match result {
                Ok(key) => {
                    tabs.finish_pending(None, w, cx);
                    if tabs.panel.is_none() && tabs.tab_with(key).is_some() {
                        tabs.select_view(key, w, cx);
                    }
                }
                Err(e) => {
                    let canceled = e
                        .downcast_ref::<std::io::Error>()
                        .is_some_and(|e| e.kind() == ErrorKind::Interrupted);
                    let error = (!canceled).then(|| Panel::ViewError(e.to_string()));
                    tabs.finish_pending(error, w, cx)
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn terminal() -> Terminal {
        Terminal {
            service: Service::Local(Route::Primary("/local".into())),
            instance: "a".into(),
            id: 7,
            access: Access::Control,
            font: 14,
            chat: false,
            launcher: None,
            launched: None,
            conversation: Arc::default(),
            folder: wire::LastFolder::default(),
        }
    }

    fn sessions(instance: &str, controlled: bool, exit: Option<&str>) -> Sessions {
        let entries = json!([{"id":7,"pid":1,"controlled":controlled,"exit":exit}]);
        (instance.into(), serde_json::from_value(entries).unwrap())
    }

    fn tab(ids: &[u64]) -> Closed {
        let part = |id: &u64| {
            let terminal = Terminal {
                id: *id,
                ..terminal()
            };
            (*id, Part::Terminal(terminal))
        };
        Closed {
            id: ids[0],
            index: 0,
            group: Group::new(ids[0]),
            parts: ids.iter().map(part).collect(),
            place: Place::Tab,
            moved: false,
            postponed: false,
            looked: None,
        }
    }

    fn view(item: Item, root: &str) -> Closed {
        let saved = json!({"root":root,"file":null,"editor":null});
        let part = Part::View(item, Some(serde_json::from_value(saved).unwrap()));
        Closed {
            place: Place::Pane,
            parts: vec![(0, part)],
            ..tab(&[50])
        }
    }

    fn ids(closed: &ClosedTabs) -> Vec<Vec<u64>> {
        let keys = |tab: &Closed| tab.parts.iter().map(|(key, _)| *key).collect();
        closed.0.iter().map(keys).collect()
    }

    #[test]
    fn tabs_and_views_share_a_list_but_commands_see_only_tabs() {
        let files = || view(Item::Builtin(Kind::Files, 1), "/work");
        let mut closed = ClosedTabs::default();
        closed.add(vec![files()]);
        assert!(!closed.is_empty() && !closed.has_tabs());
        assert_eq!((closed.local(true), closed.local(false)), (None, Some(50)));
        closed.add(vec![tab(&[1]), files()]);
        assert_eq!(
            (closed.local(true), closed.local(false)),
            (Some(1), Some(50))
        );
        closed.add((2..11).map(|id| tab(&[id])).collect());
        assert_eq!(closed.0.len(), LIMIT);
        assert_eq!(ids(&closed)[0], [0]);
        // Only the tabs go to another window.
        let moved = closed.take();
        assert!(moved.len() == 9 && moved.iter().all(|tab| tab.moved));
        assert!(closed.is_empty());
    }

    #[test]
    fn a_plugin_needs_the_permission_of_an_agent() {
        let mut tab = tab(&[1]);
        assert_eq!(tab.traits(false), (true, false));
        let plugin = Item::Plugin("custom".into());
        tab.parts.push((2, Part::View(plugin, None)));
        assert_eq!(tab.traits(false), (true, true));
    }

    #[test]
    fn tabs_of_another_window_are_in_the_order_of_closing() {
        let mut closed = ClosedTabs::default();
        closed.add((10..20).map(|id| tab(&[id])).collect());
        let plugin = || Item::Plugin("custom".into());
        let open = HashSet::from([plugin()]);
        let mut shown = tab(&[40]);
        shown.parts = view(plugin(), "/").parts;
        closed.merge(vec![tab(&[5]), shown, tab(&[15]), tab(&[30])], &open);
        let order: Vec<_> = closed.0.iter().map(|tab| tab.id).collect();
        assert_eq!(order, [12, 13, 14, 15, 15, 16, 17, 18, 19, 30]);
        // One that could not open stays behind the others.
        closed.0 = vec![tab(&[1])];
        closed.postpone(tab(&[2]));
        closed.merge(vec![tab(&[3])], &open);
        let order: Vec<_> = closed.0.iter().map(|tab| tab.id).collect();
        assert_eq!(order, [2, 1, 3]);
        // So does one that could not open in the other window.
        let mut other = ClosedTabs::default();
        other.add(vec![tab(&[4])]);
        other.postpone(tab(&[5]));
        closed.merge(other.take(), &open);
        let order: Vec<_> = closed.0.iter().map(|tab| tab.id).collect();
        assert_eq!(order, [2, 5, 1, 3, 4]);
    }

    #[test]
    fn a_view_that_the_user_opened_again_leaves_the_list() {
        let mut closed = ClosedTabs::default();
        let sessions = || Item::Sessions(0);
        let mut mixed = view(sessions(), "/");
        mixed.parts.push(tab(&[1]).parts.remove(0));
        closed.add(vec![tab(&[2]), view(sessions(), "/"), mixed]);
        closed.shown(&HashSet::from([sessions()]));
        assert_eq!(ids(&closed), [[2], [1]]);
        closed.0.clear();
        let files = |root| view(Item::Builtin(Kind::Files, 1), root);
        closed.add(vec![files("/work"), files("/work"), files("/other")]);
        closed.opened(Kind::Git, Path::new("/work"));
        assert_eq!(closed.0.len(), 3);
        closed.opened(Kind::Files, Path::new("/work"));
        closed.opened(Kind::Files, Path::new("/new"));
        assert_eq!(closed.0.len(), 2);
    }

    #[test]
    fn a_tab_that_cannot_open_waits_behind_the_others() {
        let mut closed = ClosedTabs::default();
        closed.add(vec![tab(&[1]), tab(&[2]), tab(&[3])]);
        let failed = closed.0.pop().unwrap();
        closed.postpone(failed);
        assert_eq!(ids(&closed), [[3], [1], [2]]);
        // A full list drops the oldest, which is the one that failed.
        closed.add((10..17).map(|id| tab(&[id])).collect());
        assert_eq!(closed.0.len(), LIMIT);
        closed.postpone(tab(&[99]));
        assert!(!ids(&closed).contains(&vec![99]));
        closed.add(vec![tab(&[20])]);
        assert_eq!((closed.0.len(), ids(&closed)[0][0]), (LIMIT, 1));
    }

    #[test]
    fn a_command_skips_tabs_of_another_host() {
        let remote = |id| {
            let mut tab = tab(&[id, id + 1]);
            // One pane on another host is enough.
            if let Part::Terminal(terminal) = &mut tab.parts[1].1 {
                terminal.service = Service::Remote(Host {
                    target: "workstation".into(),
                    socket: "/control".into(),
                });
            }
            tab
        };
        let mut closed = ClosedTabs::default();
        closed.add(vec![remote(1)]);
        assert!(closed.local(true).is_none());
        closed.add(vec![tab(&[3]), tab(&[4]), remote(5), remote(7)]);
        assert_eq!(closed.local(true), Some(4));
        // A question about it goes on while another tab closes.
        closed.add(vec![tab(&[9])]);
        assert_eq!(closed.get(4).unwrap().parts[0].0, 4);
        assert_eq!(closed.local(true), Some(9));
    }

    #[test]
    fn an_attached_session_leaves_the_list() {
        let mut closed = ClosedTabs::default();
        let mut with_files = tab(&[4]);
        with_files
            .parts
            .push((5, Part::View(Item::Builtin(Kind::Files, 1), None)));
        closed.add(vec![tab(&[1]), tab(&[1, 2]), with_files]);
        closed.attached("other", 1);
        assert_eq!(ids(&closed), [vec![1], vec![1, 2], vec![4, 5]]);
        closed.attached("a", 1);
        assert_eq!(ids(&closed), [vec![2], vec![4, 5]]);
        closed.attached("a", 4);
        assert_eq!(ids(&closed), [vec![2]]);
    }

    #[test]
    fn a_running_session_returns_and_is_never_taken_from_another_window() {
        let mut t = terminal();
        let fate = |t: &Terminal, controlled| t.fate(&sessions("a", controlled, None), true);
        assert_eq!(fate(&t, false), Fate::Attach(Access::Control));
        assert_eq!(fate(&t, true), Fate::Attach(Access::Watch));
        t.access = Access::Watch;
        assert_eq!(fate(&t, false), Fate::Attach(Access::Watch));
    }

    #[test]
    fn an_ended_session_becomes_a_shell_in_its_last_folder() {
        let t = terminal();
        *t.folder.lock().unwrap() = Some("/last".into());
        let last = Fate::Shell(Some("/last".into()));
        let ended = sessions("a", false, Some("exit status: 0"));
        assert_eq!(t.fate(&ended, true), last);
        assert_eq!(t.fate(&("a".into(), vec![]), true), last);
        // Another service reuses the number for a session of somebody else.
        assert_eq!(t.fate(&sessions("b", false, None), true), last);
    }

    #[test]
    fn an_ended_agent_continues_only_if_the_settings_allow_it() {
        let conversation: Conversation = serde_json::from_value(json!({
            "agent":"claude","id":"0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f01",
            "directory":"/work","launcher":true,
        }))
        .unwrap();
        let t = Terminal {
            conversation: Arc::new(Mutex::new(Some(conversation.clone()))),
            ..terminal()
        };
        let gone = ("a".into(), vec![]);
        assert_eq!(t.fate(&gone, true), Fate::Resume(conversation));
        assert_eq!(t.fate(&gone, false), Fate::Shell(None));
        // While it runs, nothing may start a second one.
        let live = sessions("a", false, None);
        assert_eq!(t.fate(&live, true), Fate::Attach(Access::Control));
    }

    #[test]
    fn a_tab_that_opens_again_waits_for_what_its_agent_showed_last() {
        let conversation = |id: &str| -> Conversation {
            let value = json!({"agent":"claude","id":id,"directory":"/","launcher":true});
            serde_json::from_value(value).unwrap()
        };
        let mut closed = tab(&[7]);
        let (looking, looked) = async_channel::bounded(1);
        closed.looked = Some(looked);
        // Closing another tab of the same session later has its own record.
        let later = tab(&[7]);
        let part = |tab: &Closed| match &tab.parts[0].1 {
            Part::Terminal(terminal) => terminal.clone(),
            Part::View(..) => unreachable!(),
        };
        let found = part(&closed).conversation;
        *found.lock().unwrap() = Some(conversation("old"));
        let look = async move {
            futures_lite::future::yield_now().await;
            *found.lock().unwrap() = Some(conversation("new"));
            drop(looking);
        };
        let open = async {
            closed.settled().await;
            part(&closed).fate(&("a".into(), vec![]), true)
        };
        let (fate, ()) = async_io::block_on(futures_lite::future::zip(open, look));
        assert_eq!(fate, Fate::Resume(conversation("new")));
        assert_eq!(
            part(&later).fate(&("a".into(), vec![]), true),
            Fate::Shell(None)
        );
    }
}
