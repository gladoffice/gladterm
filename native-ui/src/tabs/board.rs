//! A host-wide view, independent of the visible tabs. Observation never
//! attaches a PTY. Opening one goes through the normal handoff checks.
use super::{
    Access, Action, Placement, Route, Tabs, control::ask::agent_title, docks::Item,
    launcher::terminal,
};
use crate::{
    button::{button, first_stop, step, stop},
    i18n::{msg, tr},
    overview::{Overview, State, Summary},
    platform::notification,
    speech::Spoken,
    theme::{Color, Theme, UiColors},
    views::show_time,
    wire,
};
use gladterm_control::{
    commands::{
        events,
        notification::{Entry, Urgency},
    },
    permission::Caller,
};
use gpui::{
    App, Context, Div, FocusHandle, FontWeight, KeyDownEvent, Modifiers, Stateful,
    SystemNotification, Task, Window, div, prelude::*, px, rgb,
};
use serde_json::json;
use std::{
    cell::OnceCell,
    collections::{HashSet, VecDeque},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant, SystemTime},
};

/// The Inbox keeps this many alerts and as many messages.
const KEPT: usize = 64;

/// The time between two looks at a host while Sessions or Inbox shows it, and
/// while it is only watched for alerts.
const WATCHING: Duration = Duration::from_secs(2);
const WAITING: Duration = Duration::from_secs(5);

/// The window whose Inbox the user saw last.
struct LastInbox(gpui::WindowId);
impl gpui::Global for LastInbox {}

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

    fn add(&mut self, instance: &str, alert: &Alert) {
        if !self.contains(instance, alert) {
            self.0.push_back((instance.into(), alert.id, alert.event));
        }
        if self.0.len() > 4 * KEPT {
            self.0.pop_front();
        }
    }
}

/// The offset of the notice of the service with the state shown for it, or
/// nothing for the end of the program.
type Event = Option<(u64, State)>;

/// Numbers are unique in this process, so that a click on a system notification
/// finds the window it belongs to.
fn next_number() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

/// What a program or the user sent with `gladterm notification show`.
pub(super) struct Message {
    pub number: u64,
    time: f64,
    read: bool,
    from: Caller,
    /// The pane and the terminal in it, as service and session.
    pane: u64,
    terminal: Option<(String, u64)>,
    pub title: String,
    pub text: Option<String>,
    pub urgency: Urgency,
    /// The desktop can still show it.
    system: bool,
    focus: RowFocus,
}

impl Message {
    fn withdraw(&mut self, cx: &mut App) {
        if std::mem::take(&mut self.system) {
            notification::withdraw(&format!("{TAG}{}", self.number), cx);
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
    muted: HashSet<(String, u64)>,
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
    state: State,
    read: bool,
    focus: RowFocus,
}

/// The keyboard focus of a row, made when the row is first drawn.
type RowFocus = OnceCell<FocusHandle>;

/// The numbers of the entries that are read, or of those that are not.
fn numbers(messages: &Messages, alerts: &VecDeque<Alert>, read: bool) -> Vec<u64> {
    let messages = messages.list.iter().map(|m| (m.number, m.read));
    let alerts = alerts.iter().map(|a| (a.number, a.read));
    let all = messages.chain(alerts);
    all.filter_map(|(number, is)| (is == read).then_some(number))
        .collect()
}

/// The time of an entry of today, otherwise its date.
fn clock(time: f64, now: SystemTime) -> String {
    let time = show_time(SystemTime::UNIX_EPOCH + Duration::from_secs_f64(time));
    let now = show_time(now);
    match (time.split_once(' '), now.split_once(' ')) {
        (Some((day, clock)), Some((today, _))) => if day == today { clock } else { day }.into(),
        _ => time,
    }
}

/// An alert or a message in the Inbox.
struct Row {
    number: u64,
    time: f64,
    read: bool,
    focus: FocusHandle,
    /// What a screen reader calls it, and what it adds after the time.
    label: String,
    details: String,
    /// The first line, and those below it.
    head: Div,
    lines: Vec<Div>,
}

impl Row {
    fn render(self, w: &Window, cx: &Context<Tabs>) -> Stateful<Div> {
        const GROUP: &str = "notification";
        let ui = Theme::get(cx).ui();
        let number = self.number;
        let small = crate::theme::pane_text(cx);
        let time = clock(self.time, SystemTime::now());
        let unread = (!self.read).then(|| tr("Unread"));
        let details = unread.into_iter().chain([time.as_str(), &self.details]);
        let details = details.collect::<Vec<_>>().join(" · ");
        let focused = self.focus.is_focused(w);
        // The mark of the title bar. The yellow alone would fade on a light row.
        let edge = match Color(ui.panel).is_light() {
            true => 0x8a5300,
            false => 0xffbb65,
        };
        let dot = div().size(px(8.)).flex_none().when(!self.read, |s| {
            s.rounded_full()
                .bg(rgb(0xffbb65))
                .border_1()
                .border_color(rgb(edge))
        });
        let open = button(("open-notification", number), self.label.clone());
        let open = first_stop(open, &self.focus, cx)
            .aria_description(details)
            .flex_1()
            .min_w_0()
            .rounded_md()
            .py_2()
            .pl_2()
            .when(self.read, |s| s.text_color(rgb(ui.muted)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(dot)
                    .child(self.head.flex_1().min_w_0().truncate())
                    .child(
                        div()
                            .flex_none()
                            .text_size(small)
                            .text_color(rgb(ui.muted))
                            .child(time),
                    ),
            )
            .children(self.lines.into_iter().map(|line| line.pl_4()))
            .on_click(cx.listener(move |t, _, w, cx| t.open_entry(number, w, cx)));
        let remove = button(
            ("remove-notification", number),
            msg("Remove {}", &[&self.label]),
        )
        .flex_none()
        .size(px(24.))
        .mt_1()
        .mr_1()
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .text_color(rgb(ui.muted))
        .hover(|s| s.text_color(rgb(ui.text)))
        .opacity(if focused { 1. } else { 0. })
        .group_hover(GROUP, |s| s.opacity(1.))
        .tooltip(super::tip(format!("{}    Delete", tr("Remove"))))
        .child(crate::icon!("x", 14.))
        .on_click(cx.listener(move |t, _, w, cx| t.remove_entry(number, w, cx)));
        div()
            .id(("notification", number))
            .group(GROUP)
            .mb_1()
            .flex()
            .items_start()
            .gap_1()
            .rounded_md()
            .bg(rgb(ui.panel))
            .hover(move |s| s.bg(rgb(ui.hover)))
            .child(open)
            .child(remove)
    }
}

/// The last alert of each session of one service, newest first. They outlive a
/// look at another host.
#[derive(Default)]
pub(super) struct Activity {
    snapshot: Option<Overview>,
    alerts: VecDeque<Alert>,
}

impl Activity {
    fn accept(&mut self, next: Overview) -> bool {
        let old = self.snapshot.as_ref();
        if old == Some(&next) {
            return false;
        }
        self.alerts
            .retain(|a| next.sessions.binary_search_by_key(&a.id, |s| s.id).is_ok());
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
            let last = self.alerts.iter().find(|a| a.id == entry.id);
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
                // The result of the turn that a request covered until now.
                let covered = !waits
                    && state != State::Unknown
                    && last
                        .and_then(|a| a.event)
                        .is_some_and(|(of, was)| of == at && was != state);
                // A plain message says less than the unread result of a turn.
                let less = state == State::Unknown
                    && last.is_some_and(|a| {
                        !a.read && matches!(a.state, State::Completed | State::Failed)
                    });
                if less || !covered && previous.and_then(|s| s.notice) == entry.notice {
                    continue;
                }
                shown
            } else {
                continue;
            };
            // The keyboard stays on the row of this session.
            let old = self.alerts.iter().position(|a| a.id == entry.id);
            let old = old.and_then(|i| self.alerts.remove(i));
            let focus = old.map(|a| a.focus).unwrap_or_default();
            self.alerts.push_front(Alert {
                number: next_number(),
                time: events::now(),
                id: entry.id,
                event,
                title: label(entry).to_owned(),
                state: event.map_or(State::Exited, |(_, state)| state),
                read: false,
                focus,
            });
            self.alerts.truncate(KEPT);
        }
        self.snapshot = Some(next);
        true
    }

    /// The numbers of the unread alerts of these sessions.
    fn unread_of(&self, sessions: &[u64]) -> Vec<u64> {
        let unread = self.alerts.iter().filter(|a| !a.read);
        let theirs = unread.filter(|a| sessions.contains(&a.id));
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
    /// Whether Sessions or Inbox is on screen.
    visible: bool,
    _job: Task<()>,
}
fn label(entry: &Summary) -> &str {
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
    pub(super) fn has_inbox(&self) -> bool {
        self.tool_id(&Item::Inbox).is_some() || self.docks.edge(&Item::Inbox).is_some()
    }

    // Selecting Inbox clears the active PTY. Keep monitoring its host while
    // a tab still owns the route, without extending the life of an SSH tunnel.
    pub(super) fn inbox_route(&self, cx: &gpui::App) -> Option<Route> {
        let board = self.board.as_ref()?;
        self.pages.iter().find_map(|(_, page)| {
            let page = page.read(cx);
            (page.route.path() == board.path && page.view.instance == board.instance)
                .then(|| page.route.clone())
        })
    }

    pub(super) fn toggle_inbox(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.tool_visible(&Item::Inbox)
            && let Some(side) = self.docks.edge(&Item::Inbox)
        {
            self.docks.slots[side as usize].remove(&Item::Inbox);
            self.dock_changed(side);
            self.show(w, cx);
        } else {
            self.open_tool(Item::Inbox, w, cx);
        }
    }

    // Browsing another host changes both the source of alerts and where
    // opening an alert should attach, even while the current tab stays local.
    fn board_target<'a>(&'a self, cx: &'a gpui::App) -> Option<(&'a Route, &'a str, Placement)> {
        if let Some(s) = &self.sessions.view {
            Some((&s.route, &s.list.instance, Placement::FromSessions))
        } else {
            let page = self.active_page()?.1.read(cx);
            Some((&page.route, &page.view.instance, Placement::Tab))
        }
    }

    /// The service to watch, as path and instance, and whether it is on this
    /// computer.
    fn watched(&self, cx: &App) -> Option<(String, String, bool)> {
        if let Some((route, instance, _)) = self.board_target(cx) {
            let local = route.host().is_none();
            return Some((route.path().into(), instance.into(), local));
        }
        // A selected tool has no host. Go on with the last one while a tab still
        // uses it or its list is loading, otherwise watch this computer.
        if let Some(b) = &self.board
            && (self.sessions.load.is_some() || self.inbox_route(cx).is_some())
        {
            return Some((b.path.clone(), b.instance.clone(), b.local));
        }
        let instance = self.primary_instance.clone();
        let local = instance.filter(|_| self.primary.host().is_none());
        local.map(|instance| (self.primary.path().into(), instance, true))
    }

    fn board_visible(&self) -> bool {
        self.tool_visible(&Item::Inbox) || self.sessions_visible()
    }

    /// Watch the host of the current tab as long as the window is open.
    pub(super) fn sync_board(&mut self, cx: &mut Context<Self>) {
        if !self.drawn {
            return;
        }
        self.see_messages(cx);
        let watched = self.watched(cx);
        let visible = self.board_visible();
        if let (Some(b), Some((path, instance, _))) = (&mut self.board, &watched)
            && b.path == *path
            && b.instance == *instance
        {
            // Show the present state at once. A hidden board only waits longer.
            let appeared = visible && !b.visible;
            b.visible = visible;
            if appeared {
                self.look_now(cx);
            }
            self.read_visible(cx);
            return;
        }
        if let Some(old) = self.board.take() {
            self.feeds.insert(old.instance, old.feed);
        }
        self.board = watched.map(|(path, instance, local)| Board {
            // What this window collected before it showed another host.
            feed: self.feeds.remove(&instance).unwrap_or_default(),
            _job: Self::watch(path.clone(), instance.clone(), cx),
            instance,
            path,
            local,
            visible,
            error: None,
        });
        self.sync_read(cx);
        self.read_visible(cx);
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
                let result = cx
                    .background_spawn(async move { wire::overview(&socket, &expected).await })
                    .await;
                let pause = this.update(cx, |tabs, cx| tabs.accept_overview(&instance, result, cx));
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
        cx: &mut Context<Self>,
    ) -> Option<Duration> {
        let before = self.marks(cx);
        let board = self.board.as_mut().filter(|b| b.instance == instance)?;
        let visible = board.visible;
        let mut named = false;
        let changed = match result {
            Ok(data) => {
                let list = self.sessions.view.as_ref().map(|s| &s.list);
                let refresh = list.is_some_and(|list| list_changed(list, &data));
                let recovered = board.error.take().is_some();
                let last = board.feed.alerts.front().map_or(0, |a| a.number);
                let changed = board.feed.accept(data) || recovered;
                self.report_alerts(last, cx);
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

    /// What the title bar shows of the board: unread alerts and the state of
    /// each terminal.
    fn marks(&self, cx: &App) -> (usize, Vec<Option<State>>) {
        let state = |(_, page): &(u64, gpui::Entity<super::Client>)| self.state_of(page.read(cx));
        let states = self.pages.iter().map(state).collect();
        (self.unread_notifications(), states)
    }

    /// In the active window the user sees what happened in a session whose
    /// terminal or Chat is visible. The Inbox alone reads nothing.
    pub(super) fn read_visible(&mut self, cx: &mut Context<Self>) {
        if !self.focused {
            return;
        }
        let Some(board) = &self.board else { return };
        let shown = self.shown_sessions(&board.instance, cx);
        let seen = board.feed.unread_of(&shown);
        if !seen.is_empty() && !self.mark_notifications_read(&seen, cx).is_empty() {
            cx.notify();
        }
    }

    /// The user turned to this window or to other panes in it. The desktop need
    /// not point there any longer. What a program says about its own terminal is
    /// now read. Another message can say something that is not on screen.
    pub(super) fn see_messages(&mut self, cx: &mut Context<Self>) {
        if !self.focused || self.messages.list.is_empty() {
            return;
        }
        let mut terminals = Vec::new();
        let mut sessions = Vec::new();
        for (key, page) in self.pages.iter().filter(|(key, _)| self.pane_visible(*key)) {
            terminals.extend(self.local_terminal(*key, cx));
            let page = page.read(cx);
            sessions.push((page.route.path(), page.view.id));
        }
        let read = self.program_notices.messages_of(&sessions);
        let seen = |message: &Message| match &message.terminal {
            Some(terminal) => terminals.contains(terminal),
            None => self.pane_visible(message.pane),
        };
        let seen: Vec<_> = self.messages.list.iter().map(seen).collect();
        for (message, _) in self.messages.list.iter_mut().zip(seen).filter(|(_, s)| *s) {
            message.withdraw(cx);
        }
        if !read.is_empty() && !self.mark_notifications_read(&read, cx).is_empty() {
            cx.notify();
        }
    }

    /// Whether the center of this window shows the pane.
    fn pane_visible(&self, key: u64) -> bool {
        self.groups
            .get(self.group)
            .is_some_and(|group| group.tree.visible(key))
            && self.zoomed.is_none_or(|z| z == key)
    }

    /// The sessions of a service that are on screen in this window.
    fn shown_sessions(&self, instance: &str, cx: &App) -> Vec<u64> {
        let pages = self.pages.iter().filter(|(key, _)| self.pane_visible(*key));
        let views = pages.map(|(_, page)| &page.read(cx).view);
        let own = views.filter(|view| view.instance == instance);
        own.map(|view| view.id).collect()
    }

    /// Take over what the user read in another window.
    pub(super) fn sync_read(&mut self, cx: &mut Context<Self>) {
        let (Some(board), Some(known)) = (&mut self.board, cx.try_global::<ReadAlerts>()) else {
            return;
        };
        let mut read = Vec::new();
        for alert in board.feed.alerts.iter_mut().filter(|a| !a.read) {
            if known.contains(&board.instance, alert) {
                alert.read = true;
                read.push(alert.number);
            }
        }
        if !read.is_empty() {
            self.changed("notification.read", || json!({"ids":read}));
            cx.notify();
        }
    }

    /// Show the Inbox that was in front last, in this window or another one of
    /// this process. Without one, add it to the left dock of this window.
    pub(super) fn open_inbox(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let here = w.window_handle().window_id();
        let last = cx.try_global::<LastInbox>().map(|last| last.0);
        if self.tool_visible(&Item::Inbox) || last == Some(here) && self.has_inbox() {
            return self.open_tool(Item::Inbox, w, cx);
        }
        let mut others: Vec<_> = cx.windows();
        others.retain(|other| other.window_id() != here);
        // The last one first, and this window before the rest.
        others.sort_by_key(|other| Some(other.window_id()) != last);
        for other in others.iter().filter_map(|other| other.downcast::<Tabs>()) {
            if Some(other.window_id()) != last && self.has_inbox() {
                break;
            }
            let found = other.update(cx, |tabs, w, cx| {
                let found = tabs.has_inbox();
                if found {
                    w.activate_window();
                    tabs.open_tool(Item::Inbox, w, cx);
                }
                found
            });
            if matches!(found, Ok(true)) {
                return;
            }
        }
        self.open_tool(Item::Inbox, w, cx);
    }

    /// Remember the window whose Inbox the user saw last.
    pub(super) fn note_inbox(&mut self, w: &Window, cx: &mut Context<Self>) {
        if w.is_window_active() && self.tool_visible(&Item::Inbox) {
            cx.set_global(LastInbox(w.window_handle().window_id()));
        }
    }

    pub(super) fn visit(&mut self, id: u64, w: &mut Window, cx: &mut Context<Self>) {
        let Some(board) = &self.board else { return };
        let Some(entry) = board
            .feed
            .snapshot
            .as_ref()
            .and_then(|s| s.sessions.iter().find(|e| e.id == id))
        else {
            return;
        };
        if let Some((key, _)) = self.pages.iter().find(|(_, p)| {
            let view = &p.read(cx).view;
            view.instance == board.instance && view.id == id
        }) {
            self.select_view(*key, w, cx);
        } else {
            let access = if entry.controlled {
                Access::Watch
            } else {
                Access::Control
            };
            let Some((route, instance, placement)) = self.board_target(cx) else {
                return;
            };
            if route.path() != board.path || instance != board.instance {
                return;
            }
            self.connect(Some((id, access)), placement, w, cx);
        }
    }

    pub(super) fn render_inbox(&self, w: &Window, cx: &Context<Self>) -> Div {
        let ui = Theme::get(cx).ui();
        let small = crate::theme::pane_text(cx);
        let target = self.board_target(cx);
        let host = target.map(|(route, _, _)| match route.host() {
            Some(host) => host.target.clone(),
            None => tr("This host").to_owned(),
        });
        let loading = || Some(tr("Loading sessions…").to_owned());
        let notice = match &self.board {
            _ if host.is_none() => self.sessions.error.clone().or_else(loading),
            None => loading(),
            Some(board) if board.error.is_some() => board.error.clone(),
            Some(board) if board.feed.snapshot.is_none() => loading(),
            Some(board) if board.feed.alerts.is_empty() && self.messages.list.is_empty() => {
                Some(tr("No new alerts.").to_owned())
            }
            Some(_) => None,
        };
        // Icons leave the host readable in the narrowest dock.
        type Change = fn(&mut Tabs, &[u64], &mut Context<Tabs>) -> Vec<u64>;
        let action = |label: &'static str, icon: Div, entries: Vec<u64>, change: Change| {
            stop(button(label, tr(label)), cx)
                .tab_stop(!entries.is_empty())
                .flex_none()
                .size(px(26.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_md()
                .tooltip(super::tip(tr(label)))
                .child(icon)
                .map(|s| {
                    // It keeps the keyboard when a press leaves nothing to do.
                    if entries.is_empty() {
                        return s.opacity(0.4).cursor_default();
                    }
                    s.text_color(rgb(ui.link))
                        .hover(|s| s.bg(rgb(ui.hover)))
                        .on_click(cx.listener(move |t, _, _, cx| {
                            change(t, &entries, cx);
                            cx.notify();
                        }))
                })
        };
        let header = div()
            .px_1()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .text_color(rgb(ui.muted))
            .text_size(small)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(host.unwrap_or_default()),
            )
            .child(action(
                "Mark all read",
                crate::icon!("check-check", 16.),
                self.entries(false),
                Self::mark_notifications_read,
            ))
            .child(action(
                "Clear read",
                crate::icon!("trash", 16.),
                self.entries(true),
                Self::clear_notifications,
            ));
        let mut rows: Vec<_> = self
            .messages
            .list
            .iter()
            .map(|m| message_row(m, cx))
            .collect();
        if let Some(board) = &self.board {
            let alerts = board.feed.alerts.iter();
            rows.extend(alerts.map(|a| self.alert_row(&board.instance, a, cx)));
        }
        rows.sort_by_key(|row| std::cmp::Reverse(row.number));
        let rows = rows.into_iter().map(|row| row.render(w, cx));
        let list = div()
            .id("alerts")
            .track_scroll(&self.inbox_scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .children(notice.map(|text| {
                div()
                    .id("inbox-notice")
                    .spoken(text.clone())
                    .p_2()
                    .text_size(small)
                    .text_color(rgb(ui.muted))
                    .child(text)
            }))
            .children(rows);
        div()
            .size_full()
            .flex()
            .flex_col()
            .p_2()
            .gap_2()
            .child(header)
            .child(crate::scrollbar::Panel(list))
    }

    fn alert_row(&self, instance: &str, alert: &Alert, cx: &Context<Self>) -> Row {
        let (text, color) = status(alert.state, Theme::get(cx).ui());
        let text = match alert.state {
            State::Unknown => tr("Message"),
            State::Approval => tr("Approval requested"),
            _ => text,
        };
        let session = self.known_session(instance, alert.id, cx);
        let title = format!("{}  ·  {session}", alert.title);
        Row {
            number: alert.number,
            time: alert.time,
            read: alert.read,
            focus: row_focus(&alert.focus, cx),
            label: title.clone(),
            details: text.into(),
            head: weight(div(), alert.read).child(title),
            lines: vec![
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(crate::theme::pane_text(cx))
                    .text_color(rgb(color))
                    .child(crate::icon!("circle-fill", 7.))
                    .child(text),
            ],
        }
    }

    /// Move between the rows of the Inbox. GPUI presses the focused one.
    pub(super) fn inbox_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let modifiers = e.keystroke.modifiers;
        let plain = modifiers == Modifiers::default();
        let back = match e.keystroke.key.as_str() {
            "escape" if !cx.has_active_drag() => {
                self.show(w, cx);
                self.swallow_held = true;
                return true;
            }
            // The keyboard of a Mac has only Backspace. Each press removes one
            // entry, because nothing brings it back.
            key if plain
                && (key == "delete" || key == "backspace" && cfg!(target_os = "macos")) =>
            {
                return e.is_held || self.remove_focused(w, cx);
            }
            "home" | "end" if plain && !self.row_order().is_empty() => false,
            "up" if plain => true,
            "down" if plain => false,
            "tab" if plain || modifiers == Modifiers::shift() => modifiers.shift,
            _ => return false,
        };
        let rows = self.row_order();
        let focused = |w: &Window| {
            let mut rows = rows.iter();
            rows.position(|(_, row)| row.get().is_some_and(|row| row.is_focused(w)))
        };
        let row = match e.keystroke.key.as_str() {
            "home" => rows.first(),
            "end" => rows.last(),
            "down" if focused(w).is_none() => rows.first(),
            _ => None,
        };
        match row.and_then(|(_, row)| row.get()) {
            Some(row) => w.focus(row, cx),
            None => step(back, w, cx),
        }
        if let Some(i) = focused(w) {
            // A notice can stand above the rows.
            let above = self
                .inbox_scroll
                .children_count()
                .saturating_sub(rows.len());
            self.inbox_scroll.scroll_to_item(above + i);
        }
        // Past the last row the keyboard waits at the top of the list.
        if !self.inbox_focus.contains_focused(w, cx) {
            w.focus(&self.inbox_focus, cx);
        }
        cx.notify();
        true
    }

    fn entries(&self, read: bool) -> Vec<u64> {
        let none = VecDeque::new();
        let board = self.board.as_ref();
        numbers(
            &self.messages,
            board.map_or(&none, |b| &b.feed.alerts),
            read,
        )
    }

    /// The rows from top to bottom, the newest first.
    fn row_order(&self) -> Vec<(u64, &RowFocus)> {
        let alerts = self.board.iter().flat_map(|board| &board.feed.alerts);
        let messages = self.messages.list.iter().map(|m| (m.number, &m.focus));
        let mut rows: Vec<_> = messages
            .chain(alerts.map(|a| (a.number, &a.focus)))
            .collect();
        rows.sort_by_key(|(number, _)| std::cmp::Reverse(*number));
        rows
    }

    fn remove_focused(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let focused = |focus: &RowFocus| focus.get().is_some_and(|f| f.is_focused(w));
        let rows = self.row_order();
        let Some((number, _)) = rows.into_iter().find(|(_, f)| focused(f)) else {
            return false;
        };
        self.remove_entry(number, w, cx);
        true
    }

    /// Remove one entry without opening it. The keyboard goes on with the next.
    fn remove_entry(&mut self, number: u64, w: &mut Window, cx: &mut Context<Self>) {
        let rows = self.row_order();
        let Some(i) = rows.iter().position(|(n, _)| *n == number) else {
            return;
        };
        let focused = rows[i].1.get().is_some_and(|f| f.is_focused(w));
        let next = rows.get(i + 1).or(i.checked_sub(1).map(|i| &rows[i]));
        let next = next.and_then(|(_, focus)| focus.get().cloned());
        self.take_back_notification(number, cx);
        self.clear_notifications(&[number], cx);
        if focused {
            w.focus(next.as_ref().unwrap_or(&self.inbox_focus), cx);
        }
        cx.notify();
    }

    fn open_entry(&mut self, number: u64, w: &mut Window, cx: &mut Context<Self>) {
        let mut alerts = self.board.iter().flat_map(|board| &board.feed.alerts);
        if let Some(id) = alerts.find(|a| a.number == number).map(|a| a.id) {
            self.mark_notifications_read(&[number], cx);
            self.choose_action(Action::Visit(id), w, cx);
        } else {
            self.open_message(number, w, cx);
        }
        cx.notify();
    }

    /// The number of unread messages, and of unread alerts of the watched host.
    pub(super) fn unread_notifications(&self) -> usize {
        self.entries(false).len()
    }

    /// Tell listeners about alerts that are newer than `last`. Those of muted
    /// sessions do not count as unread.
    fn report_alerts(&mut self, last: u64, cx: &mut Context<Self>) {
        let Some(board) = &mut self.board else {
            return;
        };
        for alert in &mut board.feed.alerts {
            alert.read |= self
                .messages
                .muted
                .iter()
                .any(|(instance, id)| *id == alert.id && *instance == board.instance);
        }
        let board = self.board.as_ref().unwrap();
        let new = board.feed.alerts.iter().filter(|a| a.number > last);
        for alert in new.collect::<Vec<_>>().into_iter().rev() {
            self.changed("notification.added", || {
                let session = board.local.then_some(alert.id);
                json!({"id":alert.number, "session":session, "status":alert.state})
            });
        }
        self.sync_read(cx);
    }

    /// The local terminal in a pane, as service and session.
    fn local_terminal(&self, pane: u64, cx: &App) -> Option<(String, u64)> {
        let (_, page) = self.pages.iter().find(|(key, _)| *key == pane)?;
        let page = page.read(cx);
        (page.route.host().is_none()).then(|| (page.view.instance.clone(), page.view.id))
    }

    /// Add a message to the Inbox and show it. The error is a sentence for the
    /// sender. Returns the number, and whether the window and the system show it.
    pub(super) fn add_message(
        &mut self,
        from: Caller,
        pane: u64,
        (title, text, urgency): (String, Option<String>, Urgency),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(u64, bool, bool), String> {
        if let Err(seconds) = self.messages.admit(from.session, Instant::now()) {
            return Err(format!(
                "Too many notifications. Wait {seconds} seconds and combine them."
            ));
        }
        let muted = from.session.is_some_and(|session| {
            let sender = self.pages.iter().find_map(|(key, _)| {
                self.local_terminal(*key, cx)
                    .filter(|(_, id)| *id == session)
            });
            sender.is_some_and(|terminal| self.messages.muted.contains(&terminal))
        });
        let number = next_number();
        let mut message = Message {
            number,
            time: events::now(),
            read: muted,
            terminal: self.local_terminal(pane, cx),
            from,
            pane,
            title,
            text,
            urgency,
            system: false,
            focus: RowFocus::new(),
        };
        self.changed("notification.added", || {
            let text = match &message.text {
                Some(text) => format!("{}: {text}", message.title),
                None => message.title.clone(),
            };
            json!({
                "id":number, "pane":pane, "session":message.terminal.as_ref().map(|t| t.1),
                "from":message.from.session, "urgency":urgency, "text":text,
            })
        });
        let shown = !muted && self.show_notification(&message, cx);
        let system = !muted
            && match urgency {
                Urgency::Low => false,
                Urgency::Normal => !w.is_window_active(),
                Urgency::Critical => true,
            };
        if system {
            message.system = true;
            let title = format!("{} · {}", message.origin(), message.title);
            let text = message.text.clone().unwrap_or_default();
            show_in_system(format!("{TAG}{number}"), title, text, cx);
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
    pub(super) fn open_message(&mut self, number: u64, w: &mut Window, cx: &mut Context<Self>) {
        self.mark_notifications_read(&[number], cx);
        self.hide_notification(number, cx);
        let Some(message) = self.messages.list.iter().find(|m| m.number == number) else {
            return;
        };
        // The terminal can have a new pane, and another one its old pane.
        let pane = match &message.terminal {
            Some(terminal) => self
                .pages
                .iter()
                .map(|(key, _)| *key)
                .find(|key| self.local_terminal(*key, cx).as_ref() == Some(terminal)),
            None => Some(message.pane),
        };
        match pane.filter(|pane| self.groups.iter().any(|g| g.tree.contains(*pane))) {
            Some(pane) => self.choose_action(Action::Select(pane), w, cx),
            None => self.report_closed(cx),
        }
    }

    /// Returns those that were unread.
    pub(super) fn mark_notifications_read(
        &mut self,
        numbers: &[u64],
        cx: &mut Context<Self>,
    ) -> Vec<u64> {
        let mut changed = Vec::new();
        for message in &mut self.messages.list {
            if !numbers.contains(&message.number) {
                continue;
            }
            message.withdraw(cx);
            if !message.read {
                message.read = true;
                changed.push(message.number);
            }
        }
        if let Some(board) = &mut self.board {
            for alert in &mut board.feed.alerts {
                if !alert.read && numbers.contains(&alert.number) {
                    alert.read = true;
                    changed.push(alert.number);
                    // The other windows watch this and follow.
                    cx.default_global::<ReadAlerts>()
                        .add(&board.instance, alert);
                }
            }
        }
        if !changed.is_empty() {
            self.changed("notification.read", || json!({"ids":changed}));
        }
        changed
    }

    /// The window closes, and its messages with it.
    pub(super) fn withdraw_messages(&mut self, cx: &mut App) {
        for message in &mut self.messages.list {
            message.withdraw(cx);
        }
    }

    /// Returns those that existed.
    pub(super) fn clear_notifications(
        &mut self,
        numbers: &[u64],
        cx: &mut Context<Self>,
    ) -> Vec<u64> {
        // What the user removes here is not news in another window.
        self.mark_notifications_read(numbers, cx);
        let mut cleared = Vec::new();
        let mut keep = |number| {
            let keep = !numbers.contains(&number);
            if !keep {
                cleared.push(number);
            }
            keep
        };
        self.messages.list.retain(|m| keep(m.number));
        if let Some(board) = &mut self.board {
            board.feed.alerts.retain(|a| keep(a.number));
        }
        if !cleared.is_empty() {
            self.changed("notification.cleared", || json!({"ids":cleared}));
        }
        cleared
    }

    /// The Inbox for the command line, the newest entry first.
    pub(super) fn notifications(&self, cx: &App) -> Vec<Entry> {
        let messages = self.messages.list.iter().map(|m| Entry {
            id: m.number,
            time: m.time,
            read: m.read,
            from: m
                .from
                .session
                .map(|_| m.from.agent.clone().unwrap_or_else(|| "terminal".into())),
            session: m.terminal.as_ref().map(|t| t.1),
            pane: Some(m.pane),
            status: None,
            urgency: Some(m.urgency),
            title: m.title.clone(),
            text: m.text.clone(),
        });
        let alerts = self.board.iter().flat_map(|board| {
            board.feed.alerts.iter().map(|a| Entry {
                id: a.number,
                time: a.time,
                read: a.read,
                from: None,
                session: board.local.then_some(a.id),
                pane: self.pages.iter().map(|(key, _)| *key).find(|key| {
                    self.local_terminal(*key, cx)
                        .is_some_and(|(instance, id)| id == a.id && instance == board.instance)
                }),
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
    pub(super) fn mute(&mut self, pane: u64, mute: bool, cx: &App) -> bool {
        let Some(terminal) = self.local_terminal(pane, cx) else {
            return false;
        };
        if mute {
            self.messages.muted.insert(terminal);
        } else {
            self.messages.muted.remove(&terminal);
        }
        true
    }

    pub(super) fn muted(&self) -> Vec<u64> {
        let mut muted: Vec<_> = self.messages.muted.iter().map(|(_, id)| *id).collect();
        muted.sort_unstable();
        muted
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

    /// Name the tabs of agents that the service recognizes in a shell.
    fn sync_agents(&self, cx: &mut Context<Self>) -> bool {
        let mut changed = false;
        for (_, page) in &self.pages {
            let view = &page.read(cx).view;
            let Some(summary) = self.summary(&view.instance, view.id) else {
                continue;
            };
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

fn row_focus(focus: &RowFocus, cx: &App) -> FocusHandle {
    let new = || cx.focus_handle().tab_index(0).tab_stop(true);
    focus.get_or_init(new).clone()
}

fn weight(title: Div, read: bool) -> Div {
    title.when(!read, |s| s.font_weight(FontWeight::SEMIBOLD))
}

fn message_row(message: &Message, cx: &App) -> Row {
    let ui = Theme::get(cx).ui();
    let small = crate::theme::pane_text(cx);
    // The color of the origin marks an urgent message.
    let urgent = message.urgency == Urgency::Critical;
    let color = if urgent { ui.warning } else { ui.muted };
    let details = urgent.then(|| tr("Warning").to_owned()).into_iter();
    let details = details
        .chain([message.origin()])
        .chain(message.text.clone());
    let title = weight(div(), message.read)
        .whitespace_normal()
        .child(message.title.clone());
    let text = message.text.clone().map(|text| {
        div()
            .whitespace_normal()
            .text_size(small)
            .text_color(rgb(ui.muted))
            .child(text)
    });
    Row {
        number: message.number,
        time: message.time,
        read: message.read,
        focus: row_focus(&message.focus, cx),
        label: message.title.clone(),
        details: details.collect::<Vec<_>>().join(" · "),
        head: div()
            .text_size(small)
            .text_color(rgb(color))
            .child(message.origin()),
        lines: [title].into_iter().chain(text).collect(),
    }
}

const TAG: &str = "gladterm-message-";

/// Show something on the desktop. A click opens the message with this tag.
pub(super) fn show_in_system(tag: String, title: String, body: String, cx: &mut App) {
    let notification = SystemNotification {
        tag: tag.into(),
        title: title.into(),
        body: body.into(),
        actions: vec![],
    };
    notification::show(notification, open_from_system, cx);
}

fn open_from_system(tag: &str, cx: &mut App) {
    let Some(number) = tag.strip_prefix(TAG).and_then(|n| n.parse().ok()) else {
        return;
    };
    for window in cx.windows() {
        let Some(window) = window.downcast::<Tabs>() else {
            continue;
        };
        let found = window.update(cx, |tabs, w, cx| {
            let found = tabs.messages.list.iter().any(|m| m.number == number);
            if found {
                w.activate_window();
                tabs.open_message(number, w, cx);
            }
            found
        });
        if matches!(found, Ok(true)) {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_session_cannot_flood_the_inbox_or_silence_the_others() {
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
    fn inbox_ignores_replay_tracks_distinct_turns_and_drops_closed_sessions() {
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

    #[test]
    fn only_read_entries_are_cleared_and_only_unread_ones_marked() {
        let mut feed = Activity::default();
        feed.accept(one(1, State::Working, None));
        feed.accept(one(1, State::Failed, Some((3, State::Failed))));
        let message = |number, read| Message {
            number,
            time: 0.,
            read,
            from: Caller::default(),
            pane: 1,
            terminal: None,
            title: "Done".into(),
            text: None,
            urgency: Urgency::Normal,
            system: false,
            focus: RowFocus::new(),
        };
        let messages = Messages {
            list: [message(900, false), message(800, true)].into(),
            ..Messages::default()
        };
        let alert = feed.alerts[0].number;
        assert_eq!(numbers(&messages, &feed.alerts, true), [800]);
        assert_eq!(numbers(&messages, &feed.alerts, false), [900, alert]);
        feed.alerts[0].read = true;
        assert_eq!(numbers(&messages, &feed.alerts, true), [800, alert]);
    }

    #[test]
    fn a_row_shows_the_time_today_and_the_date_before() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let shown = show_time(now);
        let (_, time) = shown.split_once(' ').unwrap();
        assert_eq!(clock(1_700_000_000., now), time);
        let before = clock(1_700_000_000. - 3. * 86_400., now);
        assert_eq!((before.len(), before.contains(':')), (10, false));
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
            assert!(feed.alerts.iter().all(|a| a.state == state && !a.read));
            // The next look does not repeat it.
            let mut same = one(1, state, notice);
            same.sessions[0].controlled = true;
            assert!(feed.accept(same));
            assert_eq!(feed.alerts.len(), alerts, "{state:?}");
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
            read.add("test", &feed.alerts[0]);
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
            feed.alerts[0].read = seen;
            feed.accept(one(1, State::Working, Some((5, State::Unknown))));
            assert_eq!(feed.alerts.len(), 1);
            assert_eq!(feed.alerts[0].state, shown);
        }
    }

    #[test]
    fn only_the_unread_alerts_of_shown_sessions_are_seen() {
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
        assert!(feed.unread_of(&[]).is_empty() && feed.unread_of(&[3]).is_empty());
        assert_eq!(numbers.len(), 2);
        assert_eq!(feed.unread_of(&[1]), [numbers[1]]);
        assert_eq!(feed.unread_of(&[2, 1]), numbers);
        feed.alerts[1].read = true;
        assert!(feed.unread_of(&[1]).is_empty());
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
