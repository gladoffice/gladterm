//! Open a tab again: a copy beside it, or the last one that was closed. Sessions
//! that still run are attached. Everything else is a new process. Never keep or
//! repeat a command that somebody typed.
use super::{
    Access, Mode, Panel, Route, Settings, Start, Tabs,
    docks::{Item, SavedPane},
    grid,
    layout::Group,
    resume::Sleeping,
    wire,
};
use crate::{feed::Location, i18n::tr, views::Kind};
use anyhow::{Result, anyhow, ensure};
use gladterm_control::Conversation;
use gpui::{App, Context, Task, Window, prelude::*};
use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    path::Path,
    sync::Arc,
};

const LIMIT: usize = 10;

/// A terminal as it was in its tab.
#[derive(Clone)]
struct Terminal {
    route: Route,
    instance: String,
    id: u64,
    access: Access,
    font: u8,
    chat: bool,
    /// The launcher that started it, such as `claude` or `acp:opencode`.
    launcher: Option<String>,
    conversation: Option<Conversation>,
    /// Shared with the search for it, which can still go on.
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
    index: usize,
    group: Group,
    parts: Vec<(u64, Part)>,
}

impl Closed {
    /// Whether everything is on this computer, and whether agents start.
    pub fn traits(&self, copy: bool) -> (bool, bool) {
        let mut local = true;
        let mut agent = false;
        for (_, part) in &self.parts {
            match part {
                Part::Terminal(terminal) => {
                    local &= terminal.route.host().is_none();
                    agent |= if copy {
                        terminal.launcher.is_some()
                    } else {
                        terminal.conversation.is_some()
                    };
                }
                Part::View(item, _) => agent |= matches!(item, Item::Agent(..)),
            }
        }
        (local, agent)
    }
}

/// How a pane opens.
enum Job {
    View(Item, Option<SavedPane>),
    /// A new process, with the size of the text.
    Start(Box<Start>, u8),
    /// Attach the session or replace it.
    Return(Terminal),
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

impl Terminal {
    fn fate(&self, instance: &str, entries: &[wire::Entry], resume: bool, local: bool) -> Fate {
        // A replacement service gives the same numbers to other sessions.
        let entry = entries
            .iter()
            .find(|entry| entry.id == self.id && instance == self.instance);
        if let Some(entry) = entry.filter(|entry| entry.exit.is_none()) {
            // Never take control away from another window.
            return Fate::Attach(if entry.controlled {
                Access::Watch
            } else {
                self.access
            });
        }
        if let Some(conversation) = self.conversation.as_ref().filter(|_| resume) {
            return Fate::Resume(conversation.clone());
        }
        let folder = self.folder.lock().unwrap().clone();
        Fate::Shell(folder.or_else(|| entry?.folder(local)))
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

    pub(super) fn describe_tab(&self, index: usize, cx: &App) -> Closed {
        let group = self.groups[index].clone();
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
            let launcher = page
                .feed
                .as_ref()
                .filter(|feed| {
                    page.frame.inline.is_none() && matches!(feed.location, Location::Local(_))
                })
                .map(|feed| feed.plugin.clone());
            let conversation = page
                .agent
                .last()
                .filter(|_| page.route == self.primary)
                .cloned();
            parts.push((
                key,
                Part::Terminal(Terminal {
                    route: page.route.clone(),
                    instance: page.view.instance.clone(),
                    id: page.view.id,
                    access: page.view.access,
                    font: page.grid.metrics.font as u8,
                    chat: matches!(page.mode, Mode::Chat(_) | Mode::Sleeping),
                    launcher,
                    conversation,
                    folder: page.view.folder.clone(),
                }),
            ));
        });
        Closed {
            index,
            group,
            parts,
        }
    }

    /// Call this before the panes with these keys close. It keeps the tabs that
    /// close as a whole.
    pub(super) fn remember_closed(&mut self, keys: &HashSet<u64>, cx: &App) {
        // The first of several tabs comes back first, so that all positions fit.
        let closed: Vec<_> = (0..self.groups.len())
            .rev()
            .filter(|&index| {
                let mut whole = true;
                self.groups[index]
                    .tree
                    .for_each_pane(&mut |key| whole &= keys.contains(&key));
                whole
            })
            .map(|index| self.describe_tab(index, cx))
            .filter(|tab| !tab.parts.is_empty())
            .collect();
        // A kept session can end before its tab comes back.
        let mut hosts: Vec<(Route, Vec<Terminal>)> = Vec::new();
        for (_, part) in closed.iter().flat_map(|tab| &tab.parts) {
            if let Part::Terminal(terminal) = part {
                match hosts.iter_mut().find(|(r, _)| *r == terminal.route) {
                    Some((_, list)) => list.push(terminal.clone()),
                    None => hosts.push((terminal.route.clone(), vec![terminal.clone()])),
                }
            }
        }
        for (route, terminals) in hosts {
            let local = self.on_this_computer(&route);
            cx.background_spawn(async move {
                let Ok(list) = wire::SessionList::load(route.path()).await else {
                    return;
                };
                for terminal in terminals {
                    let entry = list
                        .entries
                        .iter()
                        .find(|e| e.id == terminal.id && list.instance == terminal.instance);
                    if let Some(folder) = entry.and_then(|entry| entry.folder(local)) {
                        *terminal.folder.lock().unwrap() = Some(folder);
                    }
                }
            })
            .detach();
        }
        self.take_closed(closed);
    }

    pub(super) fn take_closed(&mut self, closed: Vec<Closed>) {
        self.closed.extend(closed);
        let extra = self.closed.len().saturating_sub(LIMIT);
        self.closed.drain(..extra);
    }

    /// Open a copy beside a tab. The result is its selected pane.
    pub(super) fn duplicate_tab(
        &mut self,
        index: usize,
        focus: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Task<Result<u64>>> {
        let tab = self.describe_tab(index, cx);
        let beside = tab.group.selected;
        let local_instance = self.primary_instance.clone();
        let jobs: Vec<_> = tab
            .parts
            .iter()
            .filter_map(|(key, part)| {
                let start = |route, instance, parent, reader, cwd| Start {
                    route,
                    instance,
                    parent,
                    resume: None,
                    reader,
                    argv: vec![],
                    cwd,
                    dims: None,
                };
                let job = match part {
                    Part::Terminal(t) => Job::Start(
                        // The host knows the folder and the workspace of the original.
                        Box::new(start(
                            t.route.clone(),
                            Some(t.instance.clone()),
                            Some(t.id),
                            t.launcher.clone(),
                            None,
                        )),
                        t.font,
                    ),
                    Part::View(Item::Agent(_, saved), _) => {
                        let agent = &saved.conversation;
                        let folder = agent.directory.to_str().map(str::to_owned);
                        Job::Start(
                            Box::new(start(
                                self.primary.clone(),
                                local_instance.clone(),
                                None,
                                agent.launcher.then(|| agent.agent.clone()),
                                folder,
                            )),
                            saved.font,
                        )
                    }
                    Part::View(Item::Inbox, _) => return None,
                    Part::View(item, saved) => Job::View(item.clone(), saved.clone()),
                };
                Some((*key, job))
            })
            .collect();
        ensure!(!jobs.is_empty(), tr("This view can be open only once."));
        Ok(self.open_again(tab, jobs, Some(beside), focus, w, cx))
    }

    /// Bring back the tab that was closed last. The result is its selected pane.
    pub(super) fn reopen_tab(
        &mut self,
        focus: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Task<Result<u64>>> {
        let tab = self
            .closed
            .pop()
            .ok_or_else(|| anyhow!(tr("No closed tab to reopen")))?;
        let mut open = None;
        let jobs: Vec<_> = tab
            .parts
            .iter()
            .filter_map(|(key, part)| {
                let (shown, job) = match part {
                    Part::Terminal(t) => (self.pane_showing(t, cx), Job::Return(t.clone())),
                    Part::View(Item::Inbox, _) => (
                        self.tool_id(&Item::Inbox)
                            .or_else(|| self.docks.edge(&Item::Inbox).map(|_| 0)),
                        Job::View(Item::Inbox, None),
                    ),
                    Part::View(item, saved) => (None, Job::View(item.clone(), saved.clone())),
                };
                open = open.or(shown);
                shown.is_none().then_some((*key, job))
            })
            .collect();
        if jobs.is_empty() {
            // Its sessions came back another way. Show them.
            let key = open.filter(|key| self.tab_with(*key).is_some());
            return key
                .map(|key| Task::ready(Ok(key)))
                .ok_or_else(|| anyhow!(tr("This view can be open only once.")));
        }
        Ok(self.open_again(tab, jobs, None, focus, w, cx))
    }

    fn pane_showing(&self, terminal: &Terminal, cx: &App) -> Option<u64> {
        self.pages.iter().find_map(|(key, page)| {
            let page = page.read(cx);
            (page.route == terminal.route
                && page.view.instance == terminal.instance
                && page.view.id == terminal.id)
                .then_some(*key)
        })
    }

    /// Open all panes and then add the tab, or change nothing. The work goes on
    /// if the caller leaves. `beside` is a pane of the tab before the new one.
    fn open_again(
        &mut self,
        tab: Closed,
        mut jobs: Vec<(u64, Job)>,
        beside: Option<u64>,
        focus: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<u64>> {
        self.rename_views(&mut jobs);
        let resume = self.can_resume(cx);
        let work = cx.spawn_in(w, async move |this, cx| {
            let mut ready = Vec::new();
            let mut started = Vec::new();
            let result = async {
                let mut lists: HashMap<String, (String, Vec<wire::Entry>)> = HashMap::new();
                for (key, job) in jobs {
                    let (start, font, chat, conversation) = match job {
                        Job::View(item, saved) => {
                            ready.push((key, Ready::View(item, saved)));
                            continue;
                        }
                        Job::Start(start, font) => (*start, font, false, None),
                        Job::Return(t) => {
                            let (instance, entries) = match lists.entry(t.route.path().to_owned()) {
                                Entry::Occupied(list) => list.into_mut(),
                                Entry::Vacant(list) => {
                                    let route = t.route.clone();
                                    let load = cx.background_spawn(async move {
                                        route.ensure().await?;
                                        wire::SessionList::load(route.path()).await
                                    });
                                    let found = load.await?;
                                    list.insert((found.instance, found.entries))
                                }
                            };
                            let local =
                                this.update(cx, |tabs, _| tabs.on_this_computer(&t.route))?;
                            let mut start = Start {
                                route: t.route.clone(),
                                instance: Some(instance.clone()),
                                parent: None,
                                resume: None,
                                reader: None,
                                argv: vec![],
                                cwd: None,
                                dims: None,
                            };
                            match t.fate(instance, entries, resume, local) {
                                Fate::Resume(conversation) => {
                                    let saved = Sleeping::new(conversation, t.chat, t.font);
                                    ready.push((key, Ready::View(Item::agent(saved), None)));
                                    continue;
                                }
                                Fate::Attach(access) => {
                                    start.resume = Some((t.id, access));
                                    (start, t.font, t.chat, t.conversation)
                                }
                                Fate::Shell(folder) => {
                                    // The host checks a remote folder itself.
                                    start.cwd = folder
                                        .filter(|path| !local || Path::new(path).is_dir())
                                        .or_else(|| {
                                            let home = std::env::home_dir().filter(|_| local)?;
                                            home.into_os_string().into_string().ok()
                                        });
                                    (start, t.font, false, None)
                                }
                            }
                        }
                    };
                    let route = start.route.clone();
                    let new = start.resume.is_none();
                    let session = this
                        .update_in(cx, |tabs, w, cx| tabs.start_session(start, w, cx))?
                        .await?;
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
                    tabs.insert_again(group, ready, at, focus, w, cx)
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
                    let _ = this.update(cx, |tabs, _| tabs.take_closed(vec![tab]));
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
        focus: bool,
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
                        page.update(cx, |page, _| page.agent.restore(conversation));
                    }
                }
            }
        }
        let mut group = group
            .retain(&mut keys.keys().copied().collect())
            .expect("a tab has at least one pane");
        group.remap(&keys);
        let key = group.selected;
        // A dialog, menu or drag that began meanwhile can refer to a position.
        let free = matches!(self.panel, None | Some(Panel::Busy))
            && self.view_menu.is_none()
            && self.drag.is_none();
        self.add_tab_quietly(group, free.then_some(at + 1), focus, w, cx);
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
                Err(e) => tabs.finish_pending(Some(Panel::ViewError(e.to_string())), w, cx),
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
            route: Route::Primary("/run/control".into()),
            instance: "a".into(),
            id: 7,
            access: Access::Control,
            font: 14,
            chat: false,
            launcher: None,
            conversation: None,
            folder: Arc::default(),
        }
    }

    fn entries(controlled: bool, exit: Option<&str>) -> Vec<wire::Entry> {
        serde_json::from_value(json!([
            {"id":7,"pid":1,"controlled":controlled,"exit":exit,"directory":"/start"},
        ]))
        .unwrap()
    }

    #[test]
    fn a_running_session_returns_and_is_never_taken_from_another_window() {
        let mut t = terminal();
        let fate = |t: &Terminal, controlled| t.fate("a", &entries(controlled, None), true, false);
        assert_eq!(fate(&t, false), Fate::Attach(Access::Control));
        assert_eq!(fate(&t, true), Fate::Attach(Access::Watch));
        t.access = Access::Watch;
        assert_eq!(fate(&t, false), Fate::Attach(Access::Watch));
    }

    #[test]
    fn an_ended_session_becomes_a_shell_in_its_last_folder() {
        let t = terminal();
        let ended = entries(false, Some("exit status: 0"));
        let start = Fate::Shell(Some("/start".into()));
        assert_eq!(t.fate("a", &ended, true, false), start);
        assert_eq!(t.fate("a", &[], true, false), Fate::Shell(None));
        // Another service reuses the number for a session of somebody else.
        let other = entries(false, None);
        assert_eq!(t.fate("b", &other, true, false), Fate::Shell(None));
        *t.folder.lock().unwrap() = Some("/last".into());
        for list in [ended, vec![]] {
            let last = Fate::Shell(Some("/last".into()));
            assert_eq!(t.fate("a", &list, true, false), last);
        }
    }

    #[test]
    fn an_ended_agent_continues_only_if_the_settings_allow_it() {
        let conversation: Conversation = serde_json::from_value(json!({
            "agent":"claude","id":"0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f01",
            "directory":"/work","launcher":true,
        }))
        .unwrap();
        let t = Terminal {
            conversation: Some(conversation.clone()),
            ..terminal()
        };
        assert_eq!(t.fate("a", &[], true, false), Fate::Resume(conversation));
        assert_eq!(t.fate("a", &[], false, false), Fate::Shell(None));
        // While it runs, nothing may start a second one.
        let live = entries(false, None);
        assert_eq!(
            t.fate("a", &live, true, false),
            Fate::Attach(Access::Control)
        );
    }
}
