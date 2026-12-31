//! Open a tab again: a copy beside it, or the last one that was closed. Sessions
//! that still run are attached. Everything else is a new process. Never keep or
//! repeat a command that somebody typed.
use super::{
    Access, Mode, Panel, Route, Settings, Start, Tabs,
    docks::{Item, SavedPane},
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

/// A tab with all that is needed to open it again. Only in memory.
#[derive(Clone)]
pub(super) struct Closed {
    /// Unique in this process, also after its window closed.
    id: u64,
    index: usize,
    group: Group,
    parts: Vec<(u64, Part)>,
    /// Closes once it is known what the agents showed at the end.
    looked: Option<async_channel::Receiver<()>>,
}

impl Closed {
    fn new(index: usize, group: Group, parts: Vec<(u64, Part)>) -> Option<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        (!parts.is_empty()).then(|| Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            index,
            group,
            parts,
            looked: None,
        })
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

    /// Whether everything is on this computer, and whether agents start.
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
                Part::View(item, _) => agent |= matches!(item, Item::Agent(..)),
            }
        }
        (local, agent)
    }
}

/// The last closed tabs of a window, the newest at the end. Never saved.
#[derive(Default)]
pub(super) struct ClosedTabs(Vec<Closed>);

impl ClosedTabs {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The tab closed last with everything on this computer. Commands reopen
    /// only such tabs.
    fn last_local(&self) -> Option<usize> {
        self.0.iter().rposition(|tab| tab.traits(false).0)
    }

    pub fn local(&self) -> Option<u64> {
        self.last_local().map(|index| self.0[index].id)
    }

    pub fn get(&self, id: u64) -> Option<&Closed> {
        self.0.iter().find(|tab| tab.id == id)
    }

    pub fn take(&mut self) -> Vec<Closed> {
        std::mem::take(&mut self.0)
    }

    pub fn add(&mut self, closed: Vec<Closed>) {
        self.0.extend(closed);
        let extra = self.0.len().saturating_sub(LIMIT);
        self.0.drain(..extra);
    }

    /// A tab that could not open must not stand in front of the others.
    fn postpone(&mut self, tab: Closed) {
        if self.0.len() < LIMIT {
            self.0.insert(0, tab);
        }
    }

    /// Somebody attached this session. What was known about it is out of date.
    fn attached(&mut self, instance: &str, id: u64) {
        self.0.retain_mut(|tab| {
            let before = tab.parts.len();
            tab.parts.retain(|(_, part)| {
                !matches!(part, Part::Terminal(t) if t.id == id && t.instance == instance)
            });
            // Do not bring back only the tools that stood beside it.
            let runs = |(_, part): &(u64, Part)| {
                matches!(part, Part::Terminal(_) | Part::View(Item::Agent(..), _))
            };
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
            copyable |= !matches!(self.tools.get(&key), Some(Item::Plugin(_)));
        });
        copyable
    }

    pub(super) fn describe_tab(&self, index: usize, cx: &App) -> Option<Closed> {
        let group = self.groups.get(index)?.clone();
        let mut parts = Vec::new();
        group.tree.for_each_pane(&mut |key| {
            if let Some(item) = self.tools.get(&key) {
                // Opening a tab again never runs a plugin.
                if !matches!(item, Item::Plugin(_)) {
                    let saved = self.docks.saved_view(item, cx);
                    parts.push((key, Part::View(item.clone(), saved)));
                }
                return;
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
        Closed::new(index, group, parts)
    }

    /// Call this before the panes with these keys close. It keeps the tabs that
    /// close as a whole.
    pub(super) fn remember_closed(&mut self, keys: &HashSet<u64>, cx: &mut Context<Self>) {
        // The first of several tabs comes back first, so that all positions fit.
        let mut closed: Vec<_> = (0..self.groups.len())
            .rev()
            .filter(|&index| {
                let mut whole = true;
                self.groups[index]
                    .tree
                    .for_each_pane(&mut |key| whole &= keys.contains(&key));
                whole
            })
            .filter_map(|index| self.describe_tab(index, cx))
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
        if let Some(tab) = self.describe_tab(index, cx) {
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

    /// Bring back this closed tab, or the one that was closed last. The result is
    /// its selected pane.
    pub(super) fn reopen_tab(
        &mut self,
        id: Option<u64>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Task<Result<u64>>> {
        let index = match id {
            Some(id) => self.closed.0.iter().position(|tab| tab.id == id),
            None => self.closed.0.len().checked_sub(1),
        };
        let index = index.ok_or_else(|| anyhow!(tr("No closed tab to reopen")))?;
        let tab = self.closed.0.remove(index);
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
                .ok_or_else(|| anyhow!(tr("No closed tab to reopen")));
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
        self.rename_views(&mut jobs);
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
            let group = tab.group.clone();
            let index = tab.index;
            let result = match result {
                Ok(()) => this.update_in(cx, |tabs, w, cx| {
                    let at = beside
                        .and_then(|key| tabs.tab_with(key))
                        .map_or(index, |i| i + 1);
                    tabs.insert_again(group, ready, at, w, cx)
                }),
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

    /// The original views can still be open. Files keeps its choice of an editor.
    fn rename_views(&self, jobs: &mut [(u64, Job)]) {
        let mut names = HashMap::new();
        for (_, job) in &mut *jobs {
            if let Job::View(item, _) = job {
                let new = match &*item {
                    Item::Agent(_, saved) => Item::agent((**saved).clone()),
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
        group: Group,
        ready: Vec<(u64, Ready)>,
        at: usize,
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
        let mut group = group
            .retain(&mut keys.keys().copied().collect())
            .expect("a tab has at least one pane");
        group.remap(&keys);
        let key = group.selected;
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
            looked: None,
        }
    }

    fn ids(closed: &ClosedTabs) -> Vec<Vec<u64>> {
        let keys = |tab: &Closed| tab.parts.iter().map(|(key, _)| *key).collect();
        closed.0.iter().map(keys).collect()
    }

    #[test]
    fn a_tab_without_copyable_panes_cannot_reopen() {
        assert!(Closed::new(0, Group::new(1), vec![]).is_none());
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
        assert!(closed.local().is_none());
        closed.add(vec![tab(&[3]), tab(&[4]), remote(5), remote(7)]);
        assert_eq!(closed.last_local(), Some(2));
        assert_eq!(closed.local(), Some(4));
        // A question about it goes on while another tab closes.
        closed.add(vec![tab(&[9])]);
        assert_eq!(closed.get(4).unwrap().parts[0].0, 4);
        assert_eq!(closed.local(), Some(9));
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
