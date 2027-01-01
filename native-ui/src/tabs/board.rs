//! A host-wide view, independent of the visible tabs. Observation never
//! attaches a PTY. Opening one goes through the normal handoff checks.
use super::{
    Access, Action, LaunchOrigin, Placement, Route, Tabs,
    control::{Launch, ask::agent_title},
    launcher::terminal,
    notice::Notice,
    preview::Which,
    program_notices::{Service, Shown},
    session_line::About,
    session_name,
    titles::{Mark, shown_path},
};
use crate::{
    Handoff,
    i18n::{msg, tr},
    overview::{Overview, State, Summary},
    packages::Seen,
    platform::notification,
    sound,
    theme::{Color, Preferences, UiColors},
    wire,
    worker::calls::Kind,
};
use gladterm_control::{
    commands::{
        events,
        notification::{Entry, Urgency},
    },
    permission::Caller,
};
use gpui::{App, Context, SystemNotification, Task, Window, prelude::*};
use serde_json::json;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

/// The list keeps this many alerts and as many messages.
const KEPT: usize = 64;

/// The time between two looks at a host while Sessions or the open list of
/// notifications shows it, and while it is only watched for alerts.
const WATCHING: Duration = Duration::from_secs(2);
const WAITING: Duration = Duration::from_secs(5);

/// Alerts that the user has read in any window of this process, oldest first.
/// Each window numbers its own, so they go by service, session and event.
#[derive(Default)]
pub(super) struct ReadAlerts(VecDeque<(String, u64, Event)>);
impl gpui::Global for ReadAlerts {}

impl ReadAlerts {
    fn contains(&self, instance: &str, alert: &Alert) -> bool {
        self.0
            .iter()
            .any(|(i, id, event)| *id == alert.id && *event == alert.event && i == instance)
    }

    /// Returns whether it is new.
    fn add(&mut self, instance: &str, alert: &Alert) -> bool {
        let new = !self.contains(instance, alert);
        if new {
            self.0.push_back((instance.into(), alert.id, alert.event));
        }
        if self.0.len() > 4 * KEPT {
            self.0.pop_front();
        }
        new
    }
}

/// Alerts that any window has announced. The others collect the same ones.
#[derive(Default)]
struct Announced(ReadAlerts);
impl gpui::Global for Announced {}

/// The sessions that the user muted in any window, as service and session.
#[derive(Clone, Default)]
struct Muted(HashSet<(String, u64)>);

impl Muted {
    fn has(&self, instance: &str, session: u64) -> bool {
        self.0.iter().any(|(i, id)| i == instance && *id == session)
    }
}
impl gpui::Global for Muted {}

impl Muted {
    /// Forget the sessions of this service that are gone. `known` holds the ones
    /// from before the question, because the answer can miss newer ones.
    fn prune(&mut self, known: &Self, now: &Overview) {
        if known.0.is_empty() {
            return;
        }
        let live: HashSet<_> = now.sessions.iter().map(|s| s.id).collect();
        self.0.retain(|session| {
            session.0 != now.instance || live.contains(&session.1) || !known.0.contains(session)
        });
    }
}

/// The offset of the notice of the service with the state shown for it, or
/// nothing for the end of the program.
type Event = Option<(u64, State)>;

/// Numbers are unique in this process, so that a click on a system notification
/// finds the window it belongs to.
fn next_number() -> u64 {
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

static LAST: AtomicU64 = AtomicU64::new(0);

/// No notification has a higher number yet.
pub(super) fn last_number() -> u64 {
    LAST.load(Ordering::Relaxed)
}

/// A terminal, as service and session.
pub(super) type SessionPlace = (String, u64);

/// Where a message leads.
#[derive(Clone)]
pub struct MessagePlace {
    /// The pane and the terminal in it.
    pane: u64,
    terminal: Option<SessionPlace>,
    /// The terminal is on this computer.
    local: bool,
}

/// The panes that go to another window.
pub(super) struct Moving<'a> {
    /// Their new keys.
    pub panes: &'a HashMap<u64, u64>,
    /// The new pane of each terminal in them.
    pub terminals: Vec<(SessionPlace, u64)>,
}

/// The messages that go with them, for the list, of programs, and in the window.
pub(super) struct Luggage {
    messages: Vec<Message>,
    shown: Vec<Shown>,
    notice: Option<Notice>,
}

impl MessagePlace {
    /// Go along with the terminal, or with the pane if it has none.
    pub(super) fn follow(&mut self, moving: &Moving) -> bool {
        let to = match &self.terminal {
            Some(own) => {
                let mut all = moving.terminals.iter();
                all.find(|(terminal, _)| terminal == own).map(|(_, to)| to)
            }
            None => moving.panes.get(&self.pane),
        };
        self.pane = *to.unwrap_or(&self.pane);
        to.is_some()
    }

    /// Session numbers of another computer mean nothing here.
    fn session(&self) -> Option<u64> {
        let local = self.terminal.as_ref().filter(|_| self.local);
        local.map(|(_, id)| *id)
    }
}

/// What a program or the user sent with `gladterm notification show`.
pub(super) struct Message {
    pub number: u64,
    time: f64,
    from: Caller,
    pub place: MessagePlace,
    pub title: String,
    pub text: Option<String>,
    pub urgency: Urgency,
    /// The session that it names, or that a click leads to.
    about: Option<About>,
    /// The desktop can still show it.
    system: bool,
}

impl Message {
    fn withdraw(&mut self, cx: &mut App) {
        if std::mem::take(&mut self.system) {
            notification::withdraw(&self.tag(), cx);
        }
    }

    /// For the desktop. A click finds the terminal even if the message is read by
    /// then.
    fn tag(&self) -> String {
        match &self.place.terminal {
            Some((instance, id)) => format!("{TAG}{}-{id}-{instance}", self.number),
            None => format!("{TAG}{}", self.number),
        }
    }

    /// Who sent it. This line is always there, so that a program cannot pass its
    /// text off as a question of GladTerm.
    pub fn origin(&self) -> String {
        match (&self.from.session, &self.from.agent) {
            (Some(session), agent) => {
                let name = agent.as_deref().map_or_else(|| tr("Terminal"), agent_title);
                msg(
                    "{}  ·  Session {}",
                    &[&name, &format_args!("(PTY) {session}")],
                )
            }
            (None, _) => tr("Message").into(),
        }
    }
}

#[derive(Default)]
pub(super) struct Messages {
    list: VecDeque<Message>,
    /// When which session sent something in the last minute.
    recent: VecDeque<(Option<u64>, Instant)>,
    /// Sessions whose alert this window shows on the desktop, as service and
    /// session.
    popups: Vec<(String, u64)>,
    /// The last number of alerts from this window, see [`Group`].
    group: u64,
}

impl Messages {
    const PERIOD: Duration = Duration::from_secs(60);
    const PER_SESSION: usize = 10;
    const TOTAL: usize = 30;

    /// Count one more message. Returns the seconds to wait if there were too many.
    fn admit(&mut self, session: Option<u64>, now: Instant) -> Result<(), u64> {
        let age = |at: &Instant| now.saturating_duration_since(*at);
        while self
            .recent
            .front()
            .is_some_and(|(_, at)| age(at) >= Self::PERIOD)
        {
            self.recent.pop_front();
        }
        let mut own = self.recent.iter().filter(|(from, _)| *from == session);
        let oldest = if own.clone().count() >= Self::PER_SESSION {
            own.next()
        } else if self.recent.len() >= Self::TOTAL {
            self.recent.front()
        } else {
            None
        };
        if let Some((_, at)) = oldest {
            return Err((Self::PERIOD - age(at)).as_secs() + 1);
        }
        self.recent.push_back((session, now));
        Ok(())
    }
}

struct Alert {
    number: u64,
    time: f64,
    id: u64,
    event: Event,
    title: String,
    about: About,
    state: State,
    /// Whether an agent ran in the session.
    agent: bool,
}

/// What the list shows, the newest first.
pub(super) struct Notes {
    /// Why nothing or too little is in the list.
    pub notice: Option<String>,
    pub list: Vec<Note>,
}

pub(super) struct Note {
    pub number: u64,
    pub time: f64,
    pub source: Source,
    pub title: String,
    pub about: Option<About>,
    pub text: Text,
}

/// A session has only one alert, and a newer one takes its place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Source {
    Session(u64),
    Message(u64),
}

pub(super) enum Text {
    State(State),
    Message {
        origin: String,
        text: Option<String>,
        urgent: bool,
    },
}

/// The unread alerts of one service, newest first and one for each session. They
/// outlive a look at another host.
#[derive(Default)]
pub(super) struct Activity {
    snapshot: Option<Overview>,
    /// The notice and the state of the last alert of each session, read or not.
    last: HashMap<u64, (u64, State)>,
    alerts: VecDeque<Alert>,
}

impl Activity {
    fn accept(&mut self, next: Overview) -> bool {
        let old = self.snapshot.as_ref();
        if old == Some(&next) {
            return false;
        }
        let exists = |id| next.sessions.binary_search_by_key(&id, |s| s.id).is_ok();
        self.alerts.retain(|a| exists(a.id));
        self.last.retain(|id, _| exists(*id));
        for entry in &next.sessions {
            let previous = old.and_then(|old| {
                let i = old.sessions.binary_search_by_key(&entry.id, |s| s.id);
                Some(&old.sessions[i.ok()?])
            });
            let waits = matches!(entry.state, State::Approval | State::Blocked);
            // A finished turn does not hide that a subagent still asks.
            let shown = entry
                .notice
                .map(|(at, state)| (at, if waits { entry.state } else { state }));
            let event = if old.is_none() {
                // The first look establishes a baseline. It replays no completion,
                // but a program that waits still needs an answer.
                if !waits {
                    continue;
                }
                shown.or(Some((0, entry.state)))
            } else if entry.state == State::Exited
                && previous.is_none_or(|s| s.state != State::Exited)
            {
                None
            } else if let Some((at, state)) = shown {
                // A parent finishing changes the notice offset, but the
                // subagent still has the same unanswered request.
                if waits
                    && previous.is_some_and(|s| s.state == state)
                    && matches!(
                        entry.notice,
                        Some((_, State::Completed | State::Failed | State::Interrupted))
                    )
                {
                    self.last.insert(entry.id, (at, state));
                    continue;
                }
                // The result of the turn that a request covered until now.
                let covered = !waits
                    && state != State::Unknown
                    && self
                        .last
                        .get(&entry.id)
                        .is_some_and(|(of, was)| *of == at && *was != state);
                // A plain message says less than the unread result of a turn.
                let less = state == State::Unknown
                    && self.alerts.iter().any(|a| {
                        a.id == entry.id && matches!(a.state, State::Completed | State::Failed)
                    });
                if less || !covered && previous.and_then(|s| s.notice) == entry.notice {
                    continue;
                }
                shown
            } else {
                continue;
            };
            match event {
                Some(event) => self.last.insert(entry.id, event),
                None => self.last.remove(&entry.id),
            };
            self.alerts.retain(|a| a.id != entry.id);
            self.alerts.push_front(Alert {
                number: next_number(),
                time: events::now(),
                id: entry.id,
                event,
                title: label(entry).to_owned(),
                about: About::of(entry),
                state: event.map_or(State::Exited, |(_, state)| state),
                agent: entry.agent.is_some() || previous.is_some_and(|s| s.agent.is_some()),
            });
            self.alerts.truncate(KEPT);
        }
        self.snapshot = Some(next);
        true
    }

    /// The numbers of the alerts of these sessions.
    fn alerts_of(&self, sessions: &[u64]) -> Vec<u64> {
        let theirs = self.alerts.iter().filter(|a| sessions.contains(&a.id));
        theirs.map(|a| a.number).collect()
    }
}

pub(super) struct Board {
    instance: String,
    path: String,
    /// Whether the numbers of its sessions belong to the service of this computer.
    local: bool,
    feed: Activity,
    error: Option<String>,
    /// Whether Sessions or the list of notifications was on screen at the last look.
    visible: bool,
    _job: Task<()>,
}
pub(super) fn label(entry: &Summary) -> &str {
    match entry.agent.as_deref() {
        Some(name) => agent_title(name),
        None => entry.program.as_deref().unwrap_or_else(|| tr("Terminal")),
    }
}

pub(super) fn status_label(state: State) -> &'static str {
    use State::*;
    tr(match state {
        Approval => "Needs approval",
        Blocked => "Needs input",
        Failed => "Failed",
        Working => "Working",
        Completed => "Completed",
        Ready => "Ready",
        Unknown => "Unknown",
        Running => "Running",
        Exited => "Exited",
        Unavailable => "Check adapter",
        Interrupted => "Interrupted",
    })
}

/// What happened in the session of an alert.
pub(super) fn alert_label(state: State) -> &'static str {
    match state {
        State::Unknown => tr("Message"),
        State::Approval => tr("Approval requested"),
        _ => status_label(state),
    }
}

pub(crate) fn status(state: State, ui: UiColors) -> (&'static str, u32) {
    use State::*;
    let light = Color(ui.panel).is_light();
    let color = match state {
        Approval | Blocked | Unavailable | Interrupted => {
            if light {
                ui.warning
            } else {
                0xffbb65
            }
        }
        Failed => ui.error,
        Working => {
            if light {
                0x005a78
            } else {
                0x6dd3ff
            }
        }
        Completed => {
            if light {
                0x006147
            } else {
                0x70deba
            }
        }
        Ready => {
            if light {
                0x154e84
            } else {
                0x93d4ff
            }
        }
        Unknown | Running | Exited => ui.muted,
    };
    (status_label(state), color)
}

// Compare with the displayed list so a refresh skipped during a rename or
// IME composition is picked up on the next poll.
fn list_changed(list: &wire::SessionList, overview: &Overview) -> bool {
    list.instance == overview.instance
        && (list.entries.len() != overview.sessions.len()
            || list.entries.iter().zip(&overview.sessions).any(|(a, b)| {
                a.id != b.id
                    || a.program != b.program
                    || a.agent != b.agent
                    || a.controlled != b.controlled
                    || a.directory != b.directory
                    || a.workspace != b.workspace
                    || a.exit.is_some() != (b.state == State::Exited)
            }))
}

impl Tabs {
    /// The route of the watched service, if a tab uses it. Selecting a tool leaves
    /// no active PTY. This does not extend the life of an SSH tunnel.
    pub(super) fn board_route(&self, cx: &App) -> Option<Route> {
        let board = self.board.as_ref()?;
        self.page_route(&board.path, &board.instance, cx)
    }

    fn page_route(&self, path: &str, instance: &str, cx: &App) -> Option<Route> {
        self.pages.iter().find_map(|(_, page)| {
            let page = page.read(cx);
            (page.route.path() == path && page.view.instance == instance)
                .then(|| page.route.clone())
        })
    }

    /// The same for a service that only Sessions shows or that has no tab yet.
    fn source(&self, path: &str, instance: &str, cx: &App) -> Option<Route> {
        let listed = self.sessions.view.as_ref();
        let listed = listed.map(|s| (&s.route, s.list.instance.as_str()));
        let primary = self.primary_instance.as_deref();
        let primary = primary.map(|instance| (&self.primary, instance));
        listed
            .into_iter()
            .chain(primary)
            .find(|(route, i)| route.path() == path && *i == instance)
            .map(|(route, _)| route.clone())
            .or_else(|| self.page_route(path, instance, cx))
    }

    /// The path, service and alerts of each host, the watched one first.
    fn activity(&self) -> impl Iterator<Item = (&str, &str, &Activity)> {
        let board = self.board.iter();
        let board = board.map(|b| (b.path.as_str(), b.instance.as_str(), &b.feed));
        let others = self.feeds.iter();
        board.chain(others.map(|(i, (path, feed))| (path.as_str(), i.as_str(), feed)))
    }

    /// The service to watch, as path and instance, and whether it is on this
    /// computer.
    fn watched(&self, cx: &App) -> Option<(String, String, bool)> {
        // Browsing another host in Sessions changes the source of the alerts.
        let listed = self.sessions.view.as_ref();
        let listed = listed.map(|s| (&s.route, &s.list.instance));
        let target = listed.or_else(|| {
            let page = self.active_page()?.1.read(cx);
            Some((&page.route, &page.view.instance))
        });
        if let Some((route, instance)) = target {
            let local = route.host().is_none();
            return Some((route.path().into(), instance.clone(), local));
        }
        // A selected tool has no host. Go on with the last one while a tab still
        // uses it or its list is loading, otherwise watch this computer.
        if let Some(b) = &self.board
            && (self.sessions.load.is_some() || self.board_route(cx).is_some())
        {
            return Some((b.path.clone(), b.instance.clone(), b.local));
        }
        let instance = self.primary_instance.clone();
        let local = instance.filter(|_| self.primary.host().is_none());
        local.map(|instance| (self.primary.path().into(), instance, true))
    }

    /// Whether the last look at the watched service failed.
    pub(super) fn board_failed(&self) -> bool {
        self.board.as_ref().is_some_and(|b| b.error.is_some())
    }

    fn board_visible(&self) -> bool {
        self.shows_popup(Which::Notifications) || self.sessions_visible()
    }

    /// Watch the host of the current tab as long as the window is open.
    pub(super) fn sync_board(&mut self, cx: &mut Context<Self>) {
        if !self.drawn {
            return;
        }
        self.see_messages(cx);
        let watched = self.watched(cx);
        let visible = self.board_visible();
        if let (Some(b), Some((path, instance, _))) = (&self.board, &watched)
            && b.path == *path
            && b.instance == *instance
        {
            self.show_board(cx);
            self.read_visible(cx);
            return;
        }
        if let Some(old) = self.board.take() {
            self.feeds.insert(old.instance, (old.path, old.feed));
        }
        // A restarted service has a new name, and its old sessions are gone.
        if let Some((path, instance, _)) = &watched {
            self.feeds.retain(|i, (old, _)| {
                let stays = old != path || i == instance;
                if !stays && cx.has_global::<Muted>() {
                    cx.global_mut::<Muted>().0.retain(|(muted, _)| muted != i);
                }
                stays
            });
        }
        self.board = watched.map(|(path, instance, local)| Board {
            // What this window collected before it showed another host.
            feed: self
                .feeds
                .remove(&instance)
                .map_or_else(Activity::default, |(_, feed)| feed),
            _job: Self::watch(path.clone(), instance.clone(), cx),
            instance,
            path,
            local,
            visible,
            error: None,
        });
        self.sync_read(cx);
        self.read_visible(cx);
        self.withdraw_popups(cx);
    }

    /// Show the present state at once. A hidden board only waits longer.
    pub(super) fn show_board(&mut self, cx: &mut Context<Self>) {
        let visible = self.board_visible();
        let Some(board) = &mut self.board else { return };
        let appeared = visible && !board.visible;
        board.visible = visible;
        if appeared {
            self.look_now(cx);
        }
    }

    /// Ask the watched service now instead of after the pause.
    pub(super) fn look_now(&mut self, cx: &mut Context<Self>) {
        if let Some(b) = &mut self.board {
            b._job = Self::watch(b.path.clone(), b.instance.clone(), cx);
        }
    }

    /// Ask one service again and again. This holds a path and no route, because
    /// it must not keep an SSH tunnel alive after its last view closes.
    fn watch(path: String, instance: String, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                let (socket, expected) = (path.clone(), instance.clone());
                let muted = cx.update(|cx| cx.try_global::<Muted>().cloned().unwrap_or_default());
                let result = cx
                    .background_spawn(async move { wire::overview(&socket, &expected).await })
                    .await;
                let pause = this.update(cx, |tabs, cx| {
                    tabs.accept_overview(&instance, result, &muted, cx)
                });
                let Ok(Some(pause)) = pause else { break };
                async_io::Timer::after(pause).await;
            }
        })
    }

    /// Returns the time until the next look, or nothing after a change of hosts.
    fn accept_overview(
        &mut self,
        instance: &str,
        result: std::io::Result<Overview>,
        muted: &Muted,
        cx: &mut Context<Self>,
    ) -> Option<Duration> {
        let before = self.marks(cx);
        // The list closes without a word to the board.
        let visible = self.board_visible();
        let board = self.board.as_mut().filter(|b| b.instance == instance)?;
        board.visible = visible;
        let mut named = false;
        let changed = match result {
            Ok(data) => {
                if cx.has_global::<Muted>() {
                    cx.global_mut::<Muted>().prune(muted, &data);
                }
                let list = self.sessions.view.as_ref().map(|s| &s.list);
                let refresh = list.is_some_and(|list| list_changed(list, &data));
                let recovered = board.error.take().is_some();
                let last = board.feed.alerts.front().map_or(0, |a| a.number);
                // What waited before this window opened is no news.
                let news = board.feed.snapshot.is_some();
                let changed = board.feed.accept(data) || recovered;
                self.report_alerts(last, news, cx);
                self.read_visible(cx);
                let changed = self.sync_activity(cx) || changed;
                named = self.sync_agents(cx);
                if refresh {
                    self.update_sessions(false, cx);
                }
                changed
            }
            Err(e) => {
                let error = Some(e.to_string());
                let changed = board.error != error;
                board.error = error;
                changed
            }
        };
        // Without a list on screen only the marks in the title bar can change.
        if named || changed && (visible || before != self.marks(cx)) {
            cx.notify();
        }
        Some(if visible { WATCHING } else { WAITING })
    }

    /// What the title bar shows of the board: the number of notifications and
    /// the state of each terminal.
    fn marks(&self, cx: &App) -> (usize, Vec<Option<State>>) {
        let state = |(_, page): &(u64, gpui::Entity<super::Client>)| self.state_of(page.read(cx));
        let states = self.pages.iter().map(state).collect();
        (self.notification_count(), states)
    }

    /// In the active window the user sees what happened in a session whose
    /// terminal or Chat is visible. Opening the list reads nothing.
    pub(super) fn read_visible(&mut self, cx: &mut Context<Self>) {
        if !self.focused {
            return;
        }
        let Some(board) = &self.board else { return };
        let shown = self.shown_sessions(cx);
        let shown = shown.filter(|(instance, _)| *instance == board.instance);
        let shown: Vec<_> = shown.map(|(_, id)| id).collect();
        let seen = board.feed.alerts_of(&shown);
        if !seen.is_empty() && !self.mark_notifications_read(&seen, cx).is_empty() {
            cx.notify();
        }
    }

    /// The user turned to this window or to other panes in it. The desktop need
    /// not point there any longer. What a program says about its own terminal is
    /// now read, unless it is critical: the terminal does not show it. For the same
    /// reason the notice in the window stays for its time.
    pub(super) fn see_messages(&mut self, cx: &mut Context<Self>) {
        if !self.focused || self.messages.list.is_empty() {
            return;
        }
        let mut terminals = Vec::new();
        let mut sessions = Vec::new();
        for (_, page) in self.pages.iter().filter(|(key, _)| self.pane_visible(*key)) {
            let page = page.read(cx);
            terminals.push((page.view.instance.clone(), page.view.id));
            sessions.push((Service::of(page), page.view.id));
        }
        let mut read = self.program_notices.messages_of(&sessions);
        let critical = self.messages.list.iter();
        let critical = critical.filter(|m| m.urgency == Urgency::Critical);
        let critical: Vec<_> = critical.map(|m| m.number).collect();
        read.retain(|number| !critical.contains(number));
        let seen = |message: &Message| match &message.place.terminal {
            Some(terminal) => terminals.contains(terminal),
            None => self.pane_visible(message.place.pane),
        };
        let seen: Vec<_> = self.messages.list.iter().map(seen).collect();
        for (message, _) in self.messages.list.iter_mut().zip(seen).filter(|(_, s)| *s) {
            message.withdraw(cx);
        }
        let event = "notification.read";
        if !read.is_empty() && !self.remove_notifications(&read, event, cx).is_empty() {
            cx.notify();
        }
    }

    /// Whether the center of this window shows the pane.
    pub(super) fn pane_visible(&self, key: u64) -> bool {
        self.groups
            .get(self.group)
            .is_some_and(|group| group.tree.visible(key))
            && self.zoomed.is_none_or(|z| z == key)
    }

    /// The sessions on screen in this window, as service and session. A pane
    /// without a connection shows nothing new.
    fn shown_sessions<'a>(&'a self, cx: &'a App) -> impl Iterator<Item = (&'a str, u64)> {
        let pages = self.pages.iter().filter(|(key, _)| self.pane_visible(*key));
        let pages = pages.map(|(_, page)| page.read(cx));
        let live = pages.filter(|page| !matches!(page.mode, super::Mode::Disconnected));
        live.map(|page| (page.view.instance.as_str(), page.view.id))
    }

    /// Take over what the user read in another window.
    pub(super) fn sync_read(&mut self, cx: &mut Context<Self>) {
        let Some(known) = cx.try_global::<ReadAlerts>() else {
            return;
        };
        for (instance, (_, feed)) in &mut self.feeds {
            feed.alerts.retain(|alert| !known.contains(instance, alert));
        }
        let Some(board) = &mut self.board else { return };
        let mut read = Vec::new();
        board.feed.alerts.retain(|alert| {
            let known = known.contains(&board.instance, alert);
            if known {
                read.push(alert.number);
            }
            !known
        });
        if !read.is_empty() {
            self.withdraw_popups(cx);
            self.changed("notification.read", || json!({"ids":read}));
            cx.notify();
        }
    }

    /// Go to the session of an alert, also when the alert is read by now. It stays
    /// unread until its terminal is there.
    pub(super) fn visit(&mut self, place: SessionPlace, w: &mut Window, cx: &mut Context<Self>) {
        let (instance, id) = place;
        if let Some(key) = self.pane_showing(&instance, id, cx) {
            self.select_view(key, w, cx);
            let board = self.board.as_ref().filter(|b| b.instance == instance);
            let read = board.map(|b| b.feed.alerts_of(&[id])).unwrap_or_default();
            self.mark_notifications_read(&read, cx);
            return;
        }
        let Some((path, controlled)) = self.listed_session(&instance, id) else {
            return self.report_closed(cx);
        };
        let Some(route) = self.source(path, &instance, cx) else {
            return;
        };
        let access = if controlled {
            Access::Watch
        } else {
            Access::Control
        };
        let origin = LaunchOrigin {
            route,
            instance: Some(instance),
            parent: None,
        };
        let launch = Launch {
            origin: Some(origin),
            ..Default::default()
        };
        self.connect_with(Some((id, access)), Placement::Tab, Some(launch), w, cx);
    }

    /// The pane that shows a session.
    pub(super) fn pane_showing(&self, instance: &str, id: u64, cx: &App) -> Option<u64> {
        self.panes_showing(instance, id, cx).next()
    }

    fn panes_showing(&self, instance: &str, id: u64, cx: &App) -> impl Iterator<Item = u64> {
        let pages = self.pages.iter().filter(move |(_, page)| {
            let view = &page.read(cx).view;
            view.id == id && view.instance == instance
        });
        pages.map(|(key, _)| *key)
    }

    /// The path of the service of a session, and whether a window controls it,
    /// as of the last look.
    fn listed_session(&self, instance: &str, id: u64) -> Option<(&str, bool)> {
        let (path, _, feed) = self.activity().find(|(_, i, _)| *i == instance)?;
        let sessions = &feed.snapshot.as_ref()?.sessions;
        let entry = sessions.iter().find(|e| e.id == id)?;
        Some((path, entry.controlled))
    }

    /// What the open list shows.
    pub(super) fn notes(&self, cx: &App) -> Notes {
        let messages = self.messages.list.iter().map(|m| Note {
            number: m.number,
            time: m.time,
            source: Source::Message(m.number),
            title: m.title.clone(),
            about: m.about.as_ref().map(|about| self.with_name(about, cx)),
            text: Text::Message {
                origin: m.origin(),
                text: m.text.clone(),
                urgent: m.urgency == Urgency::Critical,
            },
        });
        let alerts = self.board.iter().flat_map(|board| {
            board.feed.alerts.iter().map(|a| {
                let about = self.with_name(&a.about, cx);
                let session = session_name(a.id, about.name.as_deref(), about.path.as_deref());
                Note {
                    number: a.number,
                    time: a.time,
                    source: Source::Session(a.id),
                    title: format!("{}  ·  {session}", about.program),
                    about: Some(about),
                    text: Text::State(a.state),
                }
            })
        });
        let mut list: Vec<_> = messages.chain(alerts).collect();
        list.sort_by_key(|note| std::cmp::Reverse(note.number));
        let notice = match &self.board {
            Some(board) if board.error.is_some() => board.error.clone(),
            Some(board) if board.feed.snapshot.is_some() => list
                .is_empty()
                .then(|| tr("No new notifications.").to_owned()),
            _ => Some(tr("Loading sessions…").to_owned()),
        };
        Notes { notice, list }
    }

    /// What a click on a notification does, if it is still in the list.
    pub(super) fn notification_action(&self, number: u64) -> Option<Action> {
        let message = self.messages.list.iter().find(|m| m.number == number);
        if let Some(message) = message {
            return Some(Action::OpenMessage(number, message.place.clone()));
        }
        self.activity().find_map(|(_, instance, feed)| {
            let alert = feed.alerts.iter().find(|a| a.number == number)?;
            Some(Action::Visit((instance.to_owned(), alert.id)))
        })
    }

    /// Bring this window to the front and go to what a notification is about. The
    /// desktop asks for it, so this window need not be active yet.
    fn jump(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        let active = w.is_window_active();
        w.activate_window();
        if self.blocked(cx).is_some() {
            return;
        }
        self.close_launcher(w, cx);
        if let Some((_, page)) = self.active_page() {
            page.update(cx, |page, cx| {
                let gate = page.ime.outside_switch(active);
                page.begin_handoff(Handoff::Tab(action), gate, w, cx);
            });
        } else {
            self.perform_action(action, w, cx);
        }
        cx.notify();
    }

    /// The length of the list: all messages and the alerts of the watched host.
    pub(super) fn notification_count(&self) -> usize {
        let alerts = self.board.as_ref().map_or(0, |b| b.feed.alerts.len());
        self.messages.list.len() + alerts
    }

    /// Tell listeners about alerts that are newer than `last`. Those of muted
    /// sessions count as read. The user hears of `news`.
    fn report_alerts(&mut self, last: u64, news: bool, cx: &mut Context<Self>) {
        let Some(mut board) = self.board.take() else {
            return;
        };
        for alert in &mut board.feed.alerts {
            if alert.number > last {
                alert.about.local = board.local;
                self.describe(&board.instance, &mut alert.about, cx);
            }
        }
        self.board = Some(board);
        let board = self.board.as_ref().unwrap();
        let new = board.feed.alerts.iter().filter(|a| a.number > last);
        for alert in new.collect::<Vec<_>>().into_iter().rev() {
            self.changed("notification.added", || {
                let session = board.local.then_some(alert.id);
                json!({"id":alert.number, "session":session, "status":alert.state})
            });
        }
        let muted = cx.try_global::<Muted>().into_iter().flat_map(|m| &m.0);
        let muted = muted.filter(|(i, _)| *i == board.instance);
        let muted: Vec<_> = muted.map(|(_, id)| *id).collect();
        let muted = board.feed.alerts_of(&muted);
        self.mark_notifications_read(&muted, cx);
        let board = self.board.as_ref().unwrap();
        let new = board.feed.alerts.iter().filter(|a| a.number > last);
        let numbers: Vec<_> = new.map(|a| a.number).collect();
        if !numbers.is_empty() {
            Self::ask_about(
                board.path.clone(),
                board.instance.clone(),
                numbers,
                news,
                cx,
            );
        }
        self.sync_read(cx);
        self.withdraw_popups(cx);
    }

    /// Ask a service once for the names and current folders of the sessions in
    /// new entries. After its end a session keeps the folder that was known.
    /// With that, `news` can go to the desktop.
    fn ask_about(
        path: String,
        instance: String,
        numbers: Vec<u64>,
        news: bool,
        cx: &mut Context<Self>,
    ) {
        // Like the watch, this must not keep an SSH tunnel alive.
        cx.spawn(async move |this, cx| {
            let socket = path.clone();
            let list = cx.background_spawn(async move { wire::SessionList::named(&socket).await });
            let list = list.await;
            // Before this window is in the middle of an update.
            let seen = cx.update(|cx| if news { seen_sessions(cx) } else { vec![] });
            let _ = this.update(cx, |tabs, cx| {
                let Ok(list) = list else {
                    if news {
                        tabs.announce(&instance, &numbers, None, &seen, cx);
                    }
                    return;
                };
                let mut pages = tabs.pages.iter().map(|(_, page)| &page.read(cx).route);
                if let Some(route) = pages.find(|route| route.path() == path).cloned() {
                    tabs.note_sessions(&route, &list, cx);
                }
                // An open list has priority over the tabs, and could be older.
                let view = tabs.sessions.view.as_mut().map(|view| &mut view.list);
                if let Some(shown) = view.filter(|shown| shown.instance == list.instance) {
                    for entry in &mut shown.entries {
                        if let Some(new) = list.index_of(entry.id).map(|i| &list.entries[i]) {
                            entry.name.clone_from(&new.name);
                        }
                    }
                }
                let messages = tabs.messages.list.iter_mut();
                let messages = messages.filter_map(|m| Some((m.number, m.about.as_mut()?)));
                // The window can show another host by now.
                let feeds = tabs.board.iter_mut().map(|b| &mut b.feed);
                let feeds = feeds.chain(tabs.feeds.values_mut().map(|(_, feed)| feed));
                let alerts = feeds.flat_map(|feed| &mut feed.alerts);
                let alerts = alerts.map(|a| (a.number, &mut a.about));
                for (number, about) in messages.chain(alerts) {
                    if numbers.contains(&number)
                        && about.instance == list.instance
                        && let Some(entry) = list.index_of(about.number).map(|i| &list.entries[i])
                    {
                        about.name.clone_from(&entry.name);
                        if entry.current.is_some() {
                            about.path.clone_from(&entry.current);
                        }
                    }
                }
                if news {
                    tabs.announce(&instance, &numbers, Some(&list), &seen, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn request_detail(
        &self,
        instance: &str,
        feed: &Activity,
        alert: &Alert,
        cx: &App,
    ) -> Option<String> {
        alert.event?;
        // The unread alert can outlive the request or cover a different event.
        let sessions = &feed.snapshot.as_ref()?.sessions;
        let entry = sessions.iter().find(|s| s.id == alert.id)?;
        if entry.state != alert.state || entry.notice != alert.event {
            return None;
        }
        self.pages.iter().find_map(|(_, page)| {
            let page = page.read(cx);
            if page.view.id != alert.id
                || page.view.instance != instance
                || !page.in_chat()
                || page.frame.exit.is_some()
            {
                return None;
            }
            crate::request_preview::describe(page.chat.as_ref()?)
        })
    }

    /// Tell the user about alerts with a sound, and on the desktop while another
    /// program is in front. Nobody needs a hint about a terminal in `seen`.
    fn announce(
        &mut self,
        instance: &str,
        numbers: &[u64],
        list: Option<&wire::SessionList>,
        seen: &[(String, u64)],
        cx: &mut Context<Self>,
    ) {
        /// More than these become one.
        const SINGLE: usize = 3;
        let popups = cx.global::<Preferences>().popup_notifications;
        // The window can show another host by now.
        let Some((.., feed)) = self.activity().find(|(_, i, _)| *i == instance) else {
            return;
        };
        if !popups && !sound::is_on(cx) {
            return;
        }
        let failed = |id| {
            let entry = list.and_then(|list| Some(&list.entries[list.index_of(id)?]));
            let exit = entry.and_then(|entry| entry.exit.as_deref());
            exit.is_some_and(|exit| exit != "exit status: 0")
        };
        let mut new = Vec::new();
        for alert in feed.alerts.iter().rev() {
            if !numbers.contains(&alert.number)
                || seen.iter().any(|(i, id)| *id == alert.id && i == instance)
                // Closing a shell is no news.
                || alert.event.is_none() && !alert.agent && !failed(alert.id)
            {
                continue;
            }
            if cx.default_global::<Announced>().0.add(instance, alert) {
                new.push(alert);
            }
        }
        if new.is_empty() {
            return;
        }
        sound::ring(cx);
        if !popups || cx.active_window().is_some() {
            return;
        }
        if new.len() > SINGLE {
            let new: Vec<_> = new.iter().map(|alert| alert.id).collect();
            // The entry that an older popup shows is gone.
            self.messages.popups.retain(|(i, id)| {
                let old = *i == instance && new.contains(id);
                if old {
                    notification::withdraw(&session_tag(i, *id), cx);
                }
                !old
            });
            self.messages.group = next_number();
            cx.set_global(Group(self.messages.group));
            let title = msg("{} new notifications", &[&new.len()]);
            return show_in_system(GROUP.into(), title, String::new(), cx);
        }
        let mut shown = Vec::new();
        for alert in new {
            let id = alert.id;
            let about = &alert.about;
            let number = about.number.to_string();
            let name = about.name.as_ref().unwrap_or(&number);
            let title = format!("{} · {name}", about.program);
            let mut text = alert_label(alert.state).to_owned();
            if cx.global::<Preferences>().notification_request
                && let Some(detail) = self.request_detail(instance, feed, alert, cx)
            {
                text = format!("{text} · {detail}");
            }
            if let Some(path) = &about.path {
                text = format!("{text} · {}", shown_path(path, about.local));
            }
            show_in_system(session_tag(instance, id), title, text, cx);
            shown.push((instance.to_owned(), id));
        }
        for popup in shown {
            if !self.messages.popups.contains(&popup) {
                self.messages.popups.push(popup);
            }
        }
    }

    /// Take back from the desktop what is read or gone.
    pub(super) fn withdraw_popups(&mut self, cx: &mut App) {
        let mut popups = std::mem::take(&mut self.messages.popups);
        popups.retain(|(instance, id)| {
            let mut feeds = self.activity().filter(|(_, i, _)| i == instance);
            let keep = feeds.any(|(.., feed)| feed.alerts.iter().any(|a| a.id == *id));
            if !keep {
                notification::withdraw(&session_tag(instance, *id), cx);
            }
            keep
        });
        self.messages.popups = popups;
        let mut alerts = self.activity().flat_map(|(.., feed)| &feed.alerts);
        if self.shows_group(cx) && alerts.next().is_none() {
            withdraw_group(cx);
        }
    }

    fn shows_group(&self, cx: &App) -> bool {
        let group = cx.try_global::<Group>();
        group.is_some_and(|group| group.0 == self.messages.group)
    }

    /// The terminals on this computer, as pane, service and session.
    fn local_terminals<'a>(&'a self, cx: &'a App) -> impl Iterator<Item = (u64, &'a str, u64)> {
        self.pages
            .iter()
            .map(|(key, page)| (*key, page.read(cx)))
            .filter(|(_, page)| page.route.host().is_none())
            .map(|(key, page)| (key, page.view.instance.as_str(), page.view.id))
    }

    /// The session that sent a message, or the one in the pane it leads to.
    fn message_about(&self, from: &Caller, pane: u64, cx: &App) -> Option<About> {
        let pane = match from.session {
            Some(session) => self.pane_with(session, cx),
            None => Some(pane),
        };
        let page = pane
            .and_then(|pane| self.terminal_in(pane))
            .map(|page| page.read(cx));
        let number = from.session.or(page.map(|page| page.view.id))?;
        let instance = page
            .map(|page| page.view.instance.as_str())
            .or(self.local_instance())
            .unwrap_or_default();
        let agent = from.agent.as_deref();
        let mut about = self
            .summary(instance, number)
            .map(About::of)
            .unwrap_or_else(|| About {
                instance: String::new(),
                number,
                name: None,
                path: None,
                local: false,
                program: agent.map_or_else(|| tr("Terminal"), agent_title).into(),
                mark: Mark::of(agent, None),
            });
        about.local = page.is_none_or(|page| page.route.host().is_none());
        self.describe(instance, &mut about, cx);
        Some(about)
    }

    /// Add a message to the list and show it. The error is a sentence for the
    /// sender. Returns the number, and whether the window and the system show it.
    /// One of a muted session counts as read. So does one whose terminal the user
    /// looks at, as `seen` says, if the window shows it and it is not critical.
    pub(super) fn add_message(
        &mut self,
        from: Caller,
        pane: u64,
        (title, text, urgency): (String, Option<String>, Urgency),
        seen: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(u64, bool, bool), String> {
        if let Err(seconds) = self.messages.admit(from.session, Instant::now()) {
            return Err(format!(
                "Too many notifications. Wait {seconds} seconds and combine them."
            ));
        }
        let muted = from.session.is_some_and(|id| self.is_muted(id, cx));
        let number = next_number();
        let terminal = self.pages.iter().find(|(key, _)| *key == pane);
        let terminal = terminal.map(|(_, page)| page.read(cx));
        let mut message = Message {
            number,
            time: events::now(),
            place: MessagePlace {
                pane,
                terminal: terminal.map(|page| (page.view.instance.clone(), page.view.id)),
                local: terminal.is_some_and(|page| page.route.host().is_none()),
            },
            about: self.message_about(&from, pane, cx),
            from,
            title,
            text,
            urgency,
            system: false,
        };
        self.changed("notification.added", || {
            let text = match &message.text {
                Some(text) => format!("{}: {text}", message.title),
                None => message.title.clone(),
            };
            json!({
                "id":number, "pane":pane, "session":message.place.session(),
                "from":message.from.session, "urgency":urgency, "text":text,
            })
        });
        if muted {
            return Ok((number, false, false));
        }
        // Like the desktop, the sound leaves out what matters little.
        let looking = w.is_window_active() && self.pane_visible(pane);
        if !looking && urgency != Urgency::Low {
            sound::ring(cx);
        }
        let popup = cx.global::<Preferences>().popup_notifications;
        let shown = popup && self.show_notification(&message, cx);
        if seen && shown && urgency != Urgency::Critical {
            self.changed("notification.read", || json!({"ids":[number]}));
            cx.notify();
            return Ok((number, shown, false));
        }
        let system = popup
            && match urgency {
                Urgency::Low => false,
                Urgency::Normal => !w.is_window_active(),
                Urgency::Critical => true,
            };
        if system {
            message.system = true;
            let title = format!("{} · {}", message.origin(), message.title);
            let text = message.text.clone().unwrap_or_default();
            show_in_system(message.tag(), title, text, cx);
        }
        if let Some(about) = message.about.as_ref().filter(|a| !a.instance.is_empty()) {
            let mut pages = self.pages.iter().map(|(_, page)| page.read(cx));
            let page = pages.find(|page| page.view.instance == about.instance);
            let path = page.map_or(self.primary.path(), |page| page.route.path());
            Self::ask_about(path.into(), about.instance.clone(), vec![number], false, cx);
        }
        self.messages.list.push_front(message);
        if self.messages.list.len() > KEPT
            && let Some(mut old) = self.messages.list.pop_back()
        {
            old.withdraw(cx);
        }
        cx.notify();
        Ok((number, shown, system))
    }

    /// What a click on a message does: select its pane.
    pub(super) fn open_message(
        &mut self,
        number: u64,
        place: MessagePlace,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.mark_notifications_read(&[number], cx);
        self.hide_notification(number, cx);
        // The terminal can have a new pane, and another one its old pane.
        // Of several panes with it, the message belongs to the one it came from.
        let pane = match &place.terminal {
            Some((instance, id)) => {
                let panes: Vec<_> = self.panes_showing(instance, *id, cx).collect();
                let own = panes.contains(&place.pane).then_some(place.pane);
                own.or(panes.first().copied())
            }
            None => Some(place.pane),
        };
        match pane.filter(|pane| self.groups.iter().any(|g| g.tree.contains(*pane))) {
            Some(pane) => self.select_view(pane, w, cx),
            None => self.report_closed(cx),
        }
    }

    /// What the user has read leaves the list and the window. Returns what was there.
    pub(super) fn mark_notifications_read(
        &mut self,
        numbers: &[u64],
        cx: &mut Context<Self>,
    ) -> Vec<u64> {
        let read = self.remove_notifications(numbers, "notification.read", cx);
        self.take_back_notifications(&read, cx);
        read
    }

    /// The same without a look at them.
    pub(super) fn clear_notifications(
        &mut self,
        numbers: &[u64],
        cx: &mut Context<Self>,
    ) -> Vec<u64> {
        let cleared = self.remove_notifications(numbers, "notification.cleared", cx);
        self.take_back_notifications(&cleared, cx);
        cleared
    }

    /// The notice in the window goes with its message.
    fn take_back_notifications(&mut self, numbers: &[u64], cx: &mut Context<Self>) {
        for number in numbers {
            self.take_back_notification(*number, cx);
        }
    }

    fn remove_notifications(
        &mut self,
        numbers: &[u64],
        event: &'static str,
        cx: &mut Context<Self>,
    ) -> Vec<u64> {
        let mut removed = Vec::new();
        self.messages.list.retain_mut(|message| {
            let remove = numbers.contains(&message.number);
            if remove {
                message.withdraw(cx);
                removed.push(message.number);
            }
            !remove
        });
        if let Some(board) = &mut self.board {
            board.feed.alerts.retain(|alert| {
                let remove = numbers.contains(&alert.number);
                if remove {
                    removed.push(alert.number);
                    // The other windows watch this and follow.
                    cx.default_global::<ReadAlerts>()
                        .add(&board.instance, alert);
                }
                !remove
            });
        }
        if !removed.is_empty() {
            self.withdraw_popups(cx);
            self.changed(event, || json!({"ids":removed}));
        }
        removed
    }

    /// Hand over the messages of terminals that go to another window.
    pub(super) fn release_messages(&mut self, moving: &Moving) -> Luggage {
        let mut messages = Vec::new();
        for mut message in std::mem::take(&mut self.messages.list) {
            if message.place.follow(moving) {
                messages.push(message);
            } else {
                self.messages.list.push_back(message);
            }
        }
        let mut numbers: Vec<_> = messages.iter().map(|m| m.number).collect();
        let notice = self.release_notice(moving, &mut numbers);
        Luggage {
            messages,
            shown: self.program_notices.release(&numbers),
            notice,
        }
    }

    /// The other side, once the terminals are here.
    pub(super) fn receive_messages(&mut self, luggage: Luggage, cx: &mut Context<Self>) {
        let list = &mut self.messages.list;
        list.extend(luggage.messages);
        list.make_contiguous()
            .sort_by_key(|m| std::cmp::Reverse(m.number));
        while list.len() > KEPT
            && let Some(mut old) = list.pop_back()
        {
            old.withdraw(cx);
        }
        if let Some(notice) = luggage.notice {
            self.receive_notice(notice, cx);
        }
        self.program_notices.receive(luggage.shown);
        self.close_program_notices(cx);
    }

    /// The window closes, and its messages with it.
    pub(super) fn withdraw_messages(&mut self, cx: &mut App) {
        for message in &mut self.messages.list {
            message.withdraw(cx);
        }
        for (instance, id) in self.messages.popups.drain(..) {
            notification::withdraw(&session_tag(&instance, id), cx);
        }
        if self.shows_group(cx) {
            withdraw_group(cx);
        }
    }

    /// The notifications for the command line, the newest entry first.
    pub(super) fn notifications(&self, cx: &App) -> Vec<Entry> {
        let messages = self.messages.list.iter().map(|m| Entry {
            id: m.number,
            time: m.time,
            from: m
                .from
                .session
                .map(|_| m.from.agent.clone().unwrap_or_else(|| "terminal".into())),
            session: m.place.session(),
            pane: Some(m.place.pane),
            status: None,
            urgency: Some(m.urgency),
            title: m.title.clone(),
            text: m.text.clone(),
        });
        let alerts = self.board.iter().flat_map(|board| {
            board.feed.alerts.iter().map(|a| Entry {
                id: a.number,
                time: a.time,
                from: None,
                session: board.local.then_some(a.id),
                pane: self
                    .local_terminals(cx)
                    .find(|(_, instance, id)| *id == a.id && *instance == board.instance)
                    .map(|(key, ..)| key),
                status: json!(a.state).as_str().map(str::to_owned),
                urgency: None,
                title: a.title.clone(),
                text: None,
            })
        });
        let mut entries: Vec<_> = messages.chain(alerts).collect();
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.id));
        entries
    }

    /// Whether this session sent all of these notifications.
    pub(super) fn sent_by(&self, session: Option<u64>, numbers: &[u64]) -> bool {
        let own = |number: &u64| {
            self.messages
                .list
                .iter()
                .any(|m| m.number == *number && m.from.session == session)
        };
        session.is_some() && !numbers.is_empty() && numbers.iter().all(own)
    }

    /// Returns whether the pane has a local terminal.
    pub(super) fn mute(&mut self, pane: u64, mute: bool, cx: &mut App) -> bool {
        let mut terminals = self.local_terminals(cx);
        let Some((_, instance, id)) = terminals.find(|(key, ..)| *key == pane) else {
            return false;
        };
        let terminal = (instance.to_owned(), id);
        drop(terminals);
        let muted = &mut cx.default_global::<Muted>().0;
        if mute {
            muted.insert(terminal);
        } else {
            muted.remove(&terminal);
        }
        true
    }

    /// Whether the user muted this local session. Its pane can be in another window.
    pub(super) fn is_muted(&self, session: u64, cx: &App) -> bool {
        let Some(muted) = cx.try_global::<Muted>() else {
            return false;
        };
        if let Some(instance) = self.local_instance() {
            return muted.has(instance, session);
        }
        let sender = self.local_terminals(cx).find(|(.., id)| *id == session);
        sender.is_some_and(|(_, instance, id)| muted.has(instance, id))
    }

    /// The sessions for which `is_muted` holds.
    pub(super) fn muted(&self, cx: &App) -> Vec<u64> {
        let Some(muted) = cx.try_global::<Muted>().filter(|m| !m.0.is_empty()) else {
            return Vec::new();
        };
        let mut sessions = std::collections::BTreeMap::new();
        if let Some(instance) = self.local_instance() {
            let own = muted.0.iter().filter(|(i, _)| i == instance);
            sessions.extend(own.map(|(_, id)| (*id, true)));
        } else {
            for (_, instance, id) in self.local_terminals(cx) {
                let is_muted = || muted.has(instance, id);
                sessions.entry(id).or_insert_with(is_muted);
            }
        }
        sessions.retain(|_, muted| *muted);
        sessions.into_keys().collect()
    }

    pub(super) fn summary(&self, instance: &str, id: u64) -> Option<&Summary> {
        let data = self
            .board
            .as_ref()?
            .feed
            .snapshot
            .as_ref()
            .filter(|s| s.instance == instance)?;
        let index = data.sessions.binary_search_by_key(&id, |s| s.id).ok()?;
        Some(&data.sessions[index])
    }

    /// An open Chat receives events between two looks at the service.
    pub(super) fn state_of(&self, client: &super::Client) -> Option<State> {
        let view = &client.view;
        let seen = || Some(self.summary(&view.instance, view.id)?.state);
        client.live_activity().or_else(seen)
    }

    /// What plugins may know about a terminal: numbers, words from fixed lists and
    /// its folder, which `Host::view` passes on only with the permission for it.
    /// It has no commands and no text of a program.
    pub(super) fn about_terminal(&self, pane: u64, client: &super::Client) -> Seen {
        let summary = self.summary(&client.view.instance, client.view.id);
        let live = client.live_activity();
        let agent = summary.and_then(|summary| summary.agent.clone());
        let chat = client.chat.as_ref().filter(|_| client.in_chat());
        Seen {
            active_window: self.focused,
            pane: Some(pane),
            session: Some(client.view.id),
            agent: agent.or_else(|| client.recognized.map(str::to_owned)),
            activity: live.or(summary.map(|summary| summary.state)),
            certain: live.is_some() || summary.is_some_and(|summary| summary.certain),
            tool: chat.and_then(|chat| chat.state.tool).map(Kind::word),
            folder: (client.chat.as_ref())
                .and_then(|chat| chat.directory.clone())
                .or_else(|| client.shown_folder()),
            remote: client.route.host().is_some(),
        }
    }

    /// The same for a pane that is being drawn, so nothing else can read it.
    pub(crate) fn seen(&self, id: gpui::EntityId, client: &super::Client) -> Option<Seen> {
        let (pane, _) = self.pages.iter().find(|(_, page)| page.entity_id() == id)?;
        Some(self.about_terminal(*pane, client))
    }

    /// The same for a view beside the terminals. It follows the active one.
    pub(super) fn seen_beside(&self, cx: &App) -> Seen {
        self.current.and_then(|i| self.pages.get(i)).map_or_else(
            || Seen {
                active_window: self.focused,
                ..Seen::default()
            },
            |(pane, page)| self.about_terminal(*pane, page.read(cx)),
        )
    }

    /// Whether the user has to answer something in this window or terminal.
    pub(crate) fn waits(&self, client: &super::Client) -> bool {
        let summary = self.summary(&client.view.instance, client.view.id);
        self.question_open()
            || summary.is_some_and(|s| matches!(s.state, State::Approval | State::Blocked))
    }

    /// Name the tabs of agents that the service recognizes in a shell.
    fn sync_agents(&self, cx: &mut Context<Self>) -> bool {
        let mut changed = false;
        for (_, page) in &self.pages {
            let client = page.read(cx);
            let view = &client.view;
            let Some(summary) = self.summary(&view.instance, view.id) else {
                continue;
            };
            let seq = client.frame.seq;
            if summary.state == State::Blocked
                && client.active
                && client.in_chat()
                && client.direct_group().is_some()
                && !client.form_visible()
                && client
                    .chat
                    .as_ref()
                    .and_then(|c| c.screen_advice)
                    .map(|a| a.0)
                    != Some(seq)
                && let Some(board) = &self.board
            {
                let (path, instance, id) = (board.path.clone(), view.instance.clone(), view.id);
                let page = page.downgrade();
                cx.spawn(async move |_, cx| {
                    let advice = cx
                        .background_spawn(async move {
                            let agents = wire::Agents::open(&path, &instance).await;
                            let agent = agents.ok()?.get(id).await.ok()?;
                            agent.rule?.advice()
                        })
                        .await;
                    let _ = page.update(cx, |page, cx| {
                        if page.frame.seq == seq
                            && let Some(chat) = &mut page.chat
                        {
                            chat.screen_advice = Some((seq, advice));
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
            let program = summary.agent.as_deref().and_then(terminal::program);
            if page.read(cx).recognized != program {
                changed = true;
                page.update(cx, |page, _| page.recognized = program);
            }
        }
        changed
    }

    pub(super) fn sync_activity(&mut self, cx: &gpui::App) -> bool {
        let Some(mut sessions) = self.sessions.view.take() else {
            return false;
        };
        let changed = self.resolve_states(&mut sessions.list, cx);
        if changed {
            sessions.rebuild_pickers();
        }
        self.sessions.view = Some(sessions);
        changed
    }

    pub(super) fn resolve_states(&self, list: &mut wire::SessionList, cx: &gpui::App) -> bool {
        let mut changed = false;
        for entry in &mut list.entries {
            // A live Chat receives events between host polls. Once it sleeps
            // or switches to Terminal, its retained transcript can be stale.
            let live = self.pages.iter().find_map(|(_, page)| {
                let client = page.read(cx);
                if client.view.id == entry.id && client.view.instance == list.instance {
                    client.live_activity()
                } else {
                    None
                }
            });
            let state = if entry.exit.is_some() {
                State::Exited
            } else if let Some(state) = live {
                state
            } else if let Some(s) = self.summary(&list.instance, entry.id) {
                s.state
            } else if entry.agent.is_none() && entry.program.is_some() {
                State::Running
            } else {
                State::Unknown
            };
            changed |= state != entry.state;
            entry.state = state;
        }
        changed
    }
}

const TAG: &str = "gladterm-message-";
const SESSION: &str = "gladterm-session-";
/// Before the number of the window that asks. Each window can have a question.
pub(super) const QUESTION: &str = "gladterm-question-";
/// The number of alerts that arrived together.
const GROUP: &str = "gladterm-group";

/// The desktop shows [`GROUP`], from the window that keeps the same number.
struct Group(u64);
impl gpui::Global for Group {}

/// The user is back in any window, or has read all of them.
pub(super) fn withdraw_group(cx: &mut App) {
    if cx.has_global::<Group>() {
        cx.remove_global::<Group>();
        notification::withdraw(GROUP, cx);
    }
}

/// A newer alert of the session takes the place of the older one.
fn session_tag(instance: &str, id: u64) -> String {
    format!("{SESSION}{id}-{instance}")
}

/// The sessions on screen in the active window, as service and session.
fn seen_sessions(cx: &App) -> Vec<(String, u64)> {
    let windows = cx.windows().into_iter();
    let windows = windows.filter_map(|window| window.downcast::<Tabs>());
    let active = windows
        .filter_map(|window| window.read(cx).ok())
        .find(|tabs| tabs.focused);
    let Some(tabs) = active else { return vec![] };
    let shown = tabs.shown_sessions(cx);
    shown.map(|(instance, id)| (instance.into(), id)).collect()
}

/// Show something on the desktop. A click opens the message with this tag.
pub(super) fn show_in_system(tag: String, title: String, body: String, cx: &mut App) {
    let notification = SystemNotification {
        tag: tag.into(),
        title: title.into(),
        body: body.into(),
        actions: vec![],
    };
    let badge = cx.global::<Preferences>().notification_badge;
    notification::show(notification, badge, open_from_system, cx);
}

fn open_from_system(tag: &str, cx: &mut App) {
    if tag == GROUP {
        return open_group(cx);
    }
    if let Some(window) = tag.strip_prefix(QUESTION) {
        return open_question(window, cx);
    }
    if let Some((id, instance)) = tag.strip_prefix(SESSION).and_then(|t| t.split_once('-')) {
        if let Ok(id) = id.parse() {
            open_session(instance, id, cx);
        }
        return;
    }
    let Some(tag) = tag.strip_prefix(TAG) else {
        return;
    };
    let (number, place) = match tag.split_once('-') {
        Some((number, place)) => (number, place.split_once('-')),
        None => (tag, None),
    };
    let Ok(number) = number.parse() else {
        return;
    };
    for window in cx.windows() {
        let Some(window) = window.downcast::<Tabs>() else {
            continue;
        };
        let found = window.update(cx, |tabs, w, cx| {
            let action = tabs.notification_action(number);
            let found = action.is_some();
            if let Some(action) = action {
                tabs.jump(action, w, cx);
            }
            found
        });
        if matches!(found, Ok(true)) {
            return;
        }
    }
    // It was read when the window came to the front.
    if let Some((id, instance)) = place
        && let Ok(id) = id.parse()
    {
        open_session(instance, id, cx);
    } else {
        activate(cx);
    }
}

/// Go to a session in the window that has its terminal, or in one that can open
/// it. Its alert can be read by now.
fn open_session(instance: &str, id: u64, cx: &mut App) {
    let windows = cx.windows().into_iter();
    let windows = windows.filter_map(|window| window.downcast::<Tabs>());
    let found = windows.filter_map(|window| {
        let tabs = window.read(cx).ok()?;
        let has_it = tabs.pane_showing(instance, id, cx).is_some();
        if !has_it && tabs.listed_session(instance, id).is_none() {
            return None;
        }
        let watched = tabs.board.as_ref().is_some_and(|b| b.instance == instance);
        Some(((has_it, watched), window))
    });
    if let Some((_, window)) = found.max_by_key(|(best, _)| *best) {
        let action = Action::Visit((instance.to_owned(), id));
        let _ = window.update(cx, |tabs, w, cx| tabs.jump(action, w, cx));
    } else {
        activate(cx);
    }
}

/// Show the window that asks. Only the user answers there.
fn open_question(window: &str, cx: &mut App) {
    let asks = |w: &gpui::AnyWindowHandle| w.window_id().as_u64().to_string() == window;
    if let Some(window) = cx.windows().into_iter().find(asks) {
        let _ = window.update(cx, |_, w, _| w.activate_window());
    } else {
        activate(cx);
    }
}

/// Show the list of the window that announced several alerts.
fn open_group(cx: &mut App) {
    let windows = cx.windows().into_iter();
    let mut windows = windows.filter_map(|window| window.downcast::<Tabs>());
    if let Some(window) = windows.find(|w| w.read(cx).is_ok_and(|tabs| tabs.shows_group(cx))) {
        let _ = window.update(cx, |tabs, w, cx| {
            w.activate_window();
            if tabs.blocked(cx).is_none() {
                tabs.dismiss_menu(w, cx);
                tabs.open_popup(Which::Notifications, false, w, cx);
            }
        });
    } else {
        activate(cx);
    }
}

/// What the user clicked is gone. Come to the front all the same.
fn activate(cx: &mut App) {
    let windows = cx.windows().into_iter();
    if let Some(window) = windows.filter_map(|w| w.downcast::<Tabs>()).next() {
        let _ = window.update(cx, |_, w, _| w.activate_window());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_session_cannot_flood_the_list_or_silence_the_others() {
        let mut messages = Messages::default();
        let start = Instant::now();
        for _ in 0..Messages::PER_SESSION {
            assert_eq!(messages.admit(Some(1), start), Ok(()));
        }
        let later = start + Duration::from_secs(20);
        assert_eq!(messages.admit(Some(1), later), Err(41));
        assert_eq!(messages.admit(Some(2), later), Ok(()));
        let after = start + Messages::PERIOD;
        assert_eq!(messages.admit(Some(1), after), Ok(()));
        for session in 3.. {
            if messages.admit(Some(session), after).is_err() {
                assert_eq!(messages.recent.len(), Messages::TOTAL);
                break;
            }
        }
    }

    #[test]
    fn a_message_goes_with_its_terminal_or_else_with_its_pane() {
        let panes = HashMap::from([(4, 1), (5, 2)]);
        let moving = Moving {
            panes: &panes,
            terminals: vec![(("new".into(), 7), 1)],
        };
        let follow = |pane, terminal: Option<(&str, u64)>| {
            let mut place = MessagePlace {
                pane,
                terminal: terminal.map(|(instance, id)| (instance.into(), id)),
                local: true,
            };
            (place.follow(&moving), place.pane)
        };
        assert_eq!(follow(4, Some(("new", 7))), (true, 1));
        // The terminal has had another pane since.
        assert_eq!(follow(3, Some(("new", 7))), (true, 1));
        assert_eq!(follow(5, None), (true, 2));
        // Its old pane shows another terminal, or one of another service.
        assert_eq!(follow(4, Some(("new", 8))), (false, 4));
        assert_eq!(follow(4, Some(("old", 7))), (false, 4));
        assert_eq!(follow(6, None), (false, 6));
    }

    #[test]
    fn a_muted_session_is_forgotten_at_its_end() {
        let entry = |service: &str, id| (service.to_owned(), id);
        let known = Muted(HashSet::from([
            entry("test", 8),
            entry("test", 9),
            entry("other", 9),
        ]));
        let mut muted = known.clone();
        // It started and was muted while the service answered.
        muted.0.insert(entry("test", 10));
        muted.prune(&known, &one(8, State::Ready, None));
        let left = [entry("test", 8), entry("other", 9), entry("test", 10)];
        assert_eq!(muted.0, HashSet::from(left));
    }

    #[test]
    fn the_list_ignores_replay_tracks_distinct_turns_and_drops_closed_sessions() {
        let mut feed = Activity::default();
        let mut data = Overview {
            instance: "test".into(),
            sessions: vec![Summary {
                id: 8,
                pid: 12,
                controlled: false,
                directory: None,
                workspace: None,
                program: None,
                agent: Some("claude".into()),
                state: State::Ready,
                notice: Some((1, State::Completed)),
                certain: true,
            }],
        };
        feed.accept(data.clone());
        assert!(feed.alerts.is_empty());
        for offset in 2..80 {
            data.sessions[0].notice = Some((offset, State::Completed));
            assert!(feed.accept(data.clone()));
            assert!(!feed.accept(data.clone()));
            assert_eq!(feed.alerts.len(), 1);
            assert_eq!(feed.alerts[0].event, data.sessions[0].notice);
        }
        data.sessions[0].state = State::Exited;
        feed.accept(data.clone());
        assert_eq!(feed.alerts.len(), 1);
        assert_eq!(feed.alerts[0].state, State::Exited);
        data.sessions.clear();
        feed.accept(data);
        assert!(feed.alerts.is_empty());
    }

    fn one(id: u64, state: State, notice: Event) -> Overview {
        Overview {
            instance: "test".into(),
            sessions: vec![Summary {
                id,
                pid: 12,
                controlled: false,
                directory: None,
                workspace: None,
                program: None,
                agent: Some("claude".into()),
                state,
                notice,
                certain: true,
            }],
        }
    }

    #[test]
    fn a_program_that_already_waits_is_an_alert_and_an_old_completion_is_not() {
        for (state, notice, alerts) in [
            (State::Approval, Some((3, State::Approval)), 1),
            (State::Blocked, Some((3, State::Blocked)), 1),
            // The parent finished while a subagent still asks.
            (State::Approval, Some((9, State::Completed)), 1),
            (State::Ready, Some((9, State::Completed)), 0),
            (State::Failed, Some((9, State::Failed)), 0),
            (State::Exited, None, 0),
        ] {
            let mut feed = Activity::default();
            feed.accept(one(1, state, notice));
            assert_eq!(feed.alerts.len(), alerts, "{state:?}");
            assert!(feed.alerts.iter().all(|a| a.state == state));
            // The next look does not repeat it.
            let mut same = one(1, state, notice);
            same.sessions[0].controlled = true;
            assert!(feed.accept(same));
            assert_eq!(feed.alerts.len(), alerts, "{state:?}");
        }
    }

    #[test]
    fn reading_a_question_keeps_it_read_until_a_new_request() {
        for wait in [State::Approval, State::Blocked] {
            let mut feed = Activity::default();
            feed.accept(one(1, wait, Some((3, wait))));
            let first = feed.alerts.pop_front().unwrap();
            let mut repaint = one(1, wait, Some((3, wait)));
            repaint.sessions[0].controlled = true;
            feed.accept(repaint);
            assert!(feed.alerts.is_empty());
            feed.accept(one(1, wait, Some((9, State::Completed))));
            assert!(feed.alerts.is_empty());
            feed.accept(one(1, wait, Some((12, wait))));
            assert_ne!(feed.alerts[0].number, first.number);
            assert_eq!(feed.alerts[0].event, Some((12, wait)));
        }
    }

    #[test]
    fn a_finished_turn_replaces_a_request_unless_a_subagent_still_asks() {
        for (now, shown) in [
            (State::Ready, State::Completed),
            (State::Approval, State::Approval),
        ] {
            let mut feed = Activity::default();
            feed.accept(one(1, State::Working, None));
            feed.accept(one(1, State::Approval, Some((3, State::Approval))));
            feed.accept(one(1, now, Some((9, State::Completed))));
            let states: Vec<_> = feed.alerts.iter().map(|a| a.state).collect();
            assert_eq!(states, [shown]);
        }
    }

    #[test]
    fn a_covered_result_appears_once_the_subagent_has_its_answer() {
        for result in [State::Failed, State::Completed] {
            let mut feed = Activity::default();
            feed.accept(one(1, State::Working, None));
            feed.accept(one(1, State::Approval, Some((9, result))));
            assert_eq!(feed.alerts[0].state, State::Approval);
            let mut read = ReadAlerts::default();
            // The user has read the request.
            read.add("test", &feed.alerts.pop_front().unwrap());
            feed.accept(one(1, State::Working, Some((9, result))));
            assert_eq!(feed.alerts.len(), 1);
            assert_eq!(feed.alerts[0].state, result);
            assert!(!read.contains("test", &feed.alerts[0]));
            // The same result is no news later.
            let number = feed.alerts[0].number;
            feed.accept(one(1, State::Ready, Some((9, result))));
            assert_eq!(feed.alerts[0].number, number);
        }
    }

    #[test]
    fn an_answer_does_not_bring_back_the_message_of_its_question() {
        let mut feed = Activity::default();
        feed.accept(one(1, State::Blocked, Some((3, State::Blocked))));
        feed.accept(one(1, State::Blocked, Some((5, State::Unknown))));
        assert_eq!(feed.alerts[0].state, State::Blocked);
        let number = feed.alerts[0].number;
        feed.accept(one(1, State::Working, Some((5, State::Unknown))));
        assert_eq!(feed.alerts[0].number, number);
    }

    #[test]
    fn a_plain_message_does_not_replace_an_unread_result() {
        for (seen, shown) in [(false, State::Failed), (true, State::Unknown)] {
            let mut feed = Activity::default();
            feed.accept(one(1, State::Working, None));
            feed.accept(one(1, State::Failed, Some((3, State::Failed))));
            if seen {
                feed.alerts.clear();
            }
            feed.accept(one(1, State::Working, Some((5, State::Unknown))));
            assert_eq!(feed.alerts.len(), 1);
            assert_eq!(feed.alerts[0].state, shown);
        }
    }

    #[test]
    fn only_the_alerts_of_shown_sessions_are_seen() {
        let both = |state, notice| {
            let mut overview = one(1, state, notice);
            overview.sessions.extend(one(2, state, notice).sessions);
            overview
        };
        let mut feed = Activity::default();
        feed.accept(both(State::Working, None));
        feed.accept(both(State::Approval, Some((3, State::Approval))));
        feed.accept(both(State::Ready, Some((4, State::Completed))));
        // Newest first: 2, 1.
        let numbers: Vec<_> = feed.alerts.iter().map(|a| a.number).collect();
        assert!(feed.alerts_of(&[]).is_empty() && feed.alerts_of(&[3]).is_empty());
        assert_eq!(numbers.len(), 2);
        assert_eq!(feed.alerts_of(&[1]), [numbers[1]]);
        assert_eq!(feed.alerts_of(&[2, 1]), numbers);
    }

    #[test]
    fn an_alert_read_in_one_window_is_known_to_the_others() {
        let windows = || {
            let mut feed = Activity::default();
            feed.accept(one(1, State::Working, None));
            feed.accept(one(1, State::Approval, Some((3, State::Approval))));
            feed
        };
        let (first, second) = (windows(), windows());
        assert_ne!(first.alerts[0].number, second.alerts[0].number);
        let mut read = ReadAlerts::default();
        assert!(!read.contains("test", &second.alerts[0]));
        read.add("test", &first.alerts[0]);
        assert!(read.contains("test", &second.alerts[0]));
        assert!(!read.contains("other", &second.alerts[0]));
        // The next request and the end of the program are news again.
        let mut second = second;
        second.accept(one(1, State::Approval, Some((8, State::Approval))));
        assert!(!read.contains("test", &second.alerts[0]));
        second.accept(one(1, State::Exited, None));
        assert!(!read.contains("test", &second.alerts[0]));
        for offset in 0..1000 {
            second.accept(one(1, State::Ready, Some((offset, State::Completed))));
            read.add("test", &second.alerts[0]);
        }
        assert_eq!(read.0.len(), 4 * KEPT);
    }
}
