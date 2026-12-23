//! A host-wide view, independent of the visible tabs. Observation never
//! attaches a PTY. Opening one goes through the normal handoff checks.
use super::{Access, Action, Placement, Route, Tabs, docks::Item};
use crate::{
    i18n::{msg, tr},
    overview::{Overview, State, Summary},
    theme::{Color, Theme, UiColors},
    wire,
};
use gladterm_control::{
    commands::{
        events,
        notification::{Entry, Urgency},
    },
    permission::Caller,
};
use gpui::{App, Context, Div, Stateful, SystemNotification, Task, Window, div, prelude::*, rgb};
use serde_json::json;
use std::{
    collections::{HashSet, VecDeque},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

/// The Inbox keeps this many alerts and as many messages.
const KEPT: usize = 64;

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
}

impl Message {
    /// Who sent it. This line is always there, so that a program cannot pass its
    /// text off as a question of GladTerm.
    pub fn origin(&self) -> String {
        match (&self.from.session, &self.from.agent) {
            (Some(session), agent) => {
                let name = agent.as_deref().map_or_else(|| tr("Terminal"), agent_name);
                msg("{}  ·  Session {}", &[&name, session])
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
    title: String,
    state: State,
    read: bool,
}

#[derive(Default)]
struct Activity {
    snapshot: Option<Overview>,
    alerts: VecDeque<Alert>,
}

impl Activity {
    fn accept(&mut self, next: Overview) -> bool {
        if let Some(old) = &self.snapshot {
            if old == &next {
                return false;
            }
            self.alerts
                .retain(|a| next.sessions.binary_search_by_key(&a.id, |s| s.id).is_ok());
            for entry in &next.sessions {
                let previous = old
                    .sessions
                    .binary_search_by_key(&entry.id, |s| s.id)
                    .ok()
                    .map(|i| &old.sessions[i]);
                let state = if entry.state == State::Exited
                    && previous.is_none_or(|s| s.state != State::Exited)
                {
                    State::Exited
                } else if let Some((_, state)) = entry.notice
                    && previous.and_then(|s| s.notice) != entry.notice
                {
                    state
                } else {
                    continue;
                };
                self.alerts.push_front(Alert {
                    number: next_number(),
                    time: events::now(),
                    id: entry.id,
                    title: label(entry).to_owned(),
                    state,
                    read: false,
                });
                self.alerts.truncate(KEPT);
            }
        }
        // Opening a dashboard establishes a baseline. No historical completion
        // or approval is replayed as a new notification.
        self.snapshot = Some(next);
        true
    }
}

pub(super) struct Board {
    instance: String,
    path: String,
    /// Whether the numbers of its sessions belong to the service of this computer.
    local: bool,
    feed: Activity,
    error: Option<String>,
    _job: Task<()>,
}
fn label(entry: &Summary) -> &str {
    match entry.agent.as_deref() {
        Some(name) => agent_name(name),
        None => entry.program.as_deref().unwrap_or_else(|| tr("Terminal")),
    }
}

fn agent_name(agent: &str) -> &str {
    match agent {
        "claude" => "Claude Code",
        "codex" => "Codex",
        "opencode" => "OpenCode",
        name => name,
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

    pub(super) fn sync_board(&mut self, cx: &mut Context<Self>) {
        let visible = self.tool_visible(&Item::Inbox);
        if visible {
            self.mark_notifications_read(&[]);
        }
        if !self.has_inbox() && !self.sessions_visible() {
            self.board = None;
            return;
        }
        let Some((route, instance, _)) = self.board_target(cx) else {
            // A tool pane needs the session list before it can open alerts.
            if self.sessions.load.is_none() {
                self.board = None;
            }
            return;
        };
        let path = route.path().to_owned();
        let local = route.host().is_none();
        let instance = instance.to_owned();
        if self
            .board
            .as_ref()
            .is_some_and(|b| b.instance == instance && b.path == path)
        {
            return;
        }
        let host = instance.clone();
        // Polling must not keep an SSH tunnel alive after its last view closes.
        let poll_path = path.clone();
        let job = cx.spawn(async move |this, cx| {
            loop {
                let path = poll_path.clone();
                let expected = host.clone();
                let result = cx
                    .background_spawn(async move { wire::overview(&path, &expected).await })
                    .await;
                let active = this.update(cx, |tabs, cx| {
                    let Some(b) = tabs.board.as_mut().filter(|b| b.instance == host) else {
                        return false;
                    };
                    let changed = match result {
                        Ok(data) => {
                            let refresh = tabs
                                .sessions
                                .view
                                .as_ref()
                                .is_some_and(|s| list_changed(&s.list, &data));
                            let recovered = b.error.take().is_some();
                            let last = b.feed.alerts.front().map_or(0, |a| a.number);
                            let changed = b.feed.accept(data) || recovered;
                            tabs.report_alerts(last);
                            let changed = tabs.sync_activity(cx) || changed;
                            if refresh {
                                tabs.update_sessions(false, cx);
                            }
                            changed
                        }
                        Err(e) => {
                            let error = e.to_string();
                            if b.error.as_ref() == Some(&error) {
                                false
                            } else {
                                b.error = Some(error);
                                true
                            }
                        }
                    };
                    if changed {
                        cx.notify();
                    }
                    true
                });
                if !matches!(active, Ok(true)) {
                    break;
                }
                async_io::Timer::after(Duration::from_secs(2)).await;
            }
        });
        self.board = Some(Board {
            instance,
            path,
            local,
            feed: Activity::default(),
            error: None,
            _job: job,
        });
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

    pub(super) fn render_inbox(&self, cx: &Context<Self>) -> Div {
        let ui = Theme::get(cx).ui();
        let mut root = div().size_full().flex().flex_col().p_2().gap_2();
        let notice = |text: String| {
            div()
                .p_2()
                .text_size(crate::theme::pane_text(cx))
                .text_color(rgb(ui.muted))
                .child(text)
        };
        let loading = || tr("Loading sessions…").to_owned();
        let Some((route, _, _)) = self.board_target(cx) else {
            return root
                .children(self.render_messages(cx))
                .child(notice(self.sessions.error.clone().unwrap_or_else(loading)));
        };
        let host = route
            .host()
            .map_or_else(|| tr("This host"), |h| h.target.as_str());
        let Some(board) = self.board.as_ref() else {
            return root
                .children(self.render_messages(cx))
                .child(notice(loading()));
        };
        if let Some(error) = &board.error {
            return root
                .children(self.render_messages(cx))
                .child(notice(error.clone()));
        }
        if board.feed.snapshot.is_none() {
            return root
                .children(self.render_messages(cx))
                .child(notice(loading()));
        };
        let header = div()
            .px_1()
            .flex()
            .items_center()
            .justify_between()
            .text_color(rgb(ui.muted))
            .text_size(crate::theme::pane_text(cx))
            .child(div().min_w_0().truncate().child(host.to_owned()))
            .child(
                div()
                    .id("Clear")
                    .px_1()
                    .cursor_pointer()
                    .text_color(rgb(ui.link))
                    .child(tr("Clear"))
                    .on_click(cx.listener(|t, _, _, cx| {
                        t.clear_notifications(&[]);
                        cx.notify();
                    })),
            );

        root = root.child(header);
        let mut rows = div().id("alerts").flex_1().min_h_0().overflow_y_scroll();
        rows = rows.children(self.render_messages(cx));
        if board.feed.alerts.is_empty() && self.messages.list.is_empty() {
            rows = rows.child(notice(
                tr("No new alerts. Keep Inbox open to follow this host.").into(),
            ));
        }
        for (i, a) in board.feed.alerts.iter().enumerate() {
            let (text, color) = status(a.state, ui);
            let text = if a.state == State::Unknown {
                tr("Message")
            } else if a.state == State::Approval {
                tr("Approval requested")
            } else {
                text
            };
            let id = a.id;
            rows = rows.child(
                div()
                    .id(("alert", i))
                    .mb_1()
                    .p_2()
                    .rounded_md()
                    .bg(rgb(ui.panel))
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(ui.hover)))
                    .child(
                        div()
                            .truncate()
                            .child(msg("{}  ·  Session {}", &[&a.title, &id])),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_size(crate::theme::pane_text(cx))
                            .text_color(rgb(color))
                            .child(crate::icon!("circle-fill", 7.))
                            .child(text),
                    )
                    .on_click(cx.listener(move |t, _, w, cx| {
                        for alert in &mut t.board.as_mut().unwrap().feed.alerts {
                            if alert.id == id {
                                alert.read = true;
                            }
                        }
                        t.choose_action(Action::Visit(id), w, cx);
                        cx.notify();
                    })),
            );
        }

        root.child(crate::scrollbar::Panel(rows))
    }

    fn render_messages(&self, cx: &Context<Self>) -> Vec<Stateful<Div>> {
        let ui = Theme::get(cx).ui();
        let row = |message: &Message| {
            let number = message.number;
            let color = match message.urgency {
                Urgency::Critical => ui.warning,
                _ => ui.muted,
            };
            div()
                .id(("message", number))
                .mb_1()
                .p_2()
                .rounded_md()
                .bg(rgb(ui.panel))
                .cursor_pointer()
                .hover(move |s| s.bg(rgb(ui.hover)))
                .child(
                    div()
                        .truncate()
                        .text_size(crate::theme::pane_text(cx))
                        .text_color(rgb(color))
                        .child(message.origin()),
                )
                .child(div().whitespace_normal().child(message.title.clone()))
                .children(message.text.clone().map(|text| {
                    div()
                        .whitespace_normal()
                        .text_size(crate::theme::pane_text(cx))
                        .text_color(rgb(ui.muted))
                        .child(text)
                }))
                .on_click(cx.listener(move |t, _, w, cx| t.open_message(number, w, cx)))
        };
        self.messages.list.iter().map(row).collect()
    }

    pub(super) fn unread_notifications(&self) -> bool {
        self.messages.list.iter().any(|m| !m.read)
            || self
                .board
                .as_ref()
                .is_some_and(|b| b.feed.alerts.iter().any(|a| !a.read))
    }

    /// Tell listeners about alerts that are newer than `last`. Those of muted
    /// sessions do not count as unread.
    fn report_alerts(&mut self, last: u64) {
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
        let message = Message {
            number,
            time: events::now(),
            read: muted || self.tool_visible(&Item::Inbox),
            terminal: self.local_terminal(pane, cx),
            from,
            pane,
            title,
            text,
            urgency,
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
            show_in_system(&message, cx);
        }
        self.messages.list.push_front(message);
        self.messages.list.truncate(KEPT);
        cx.notify();
        Ok((number, shown, system))
    }

    /// What a click on a message does: select its pane.
    pub(super) fn open_message(&mut self, number: u64, w: &mut Window, cx: &mut Context<Self>) {
        self.mark_notifications_read(&[number]);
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

    /// Without numbers: all of them. Returns those that were unread.
    pub(super) fn mark_notifications_read(&mut self, numbers: &[u64]) -> Vec<u64> {
        let mut changed = Vec::new();
        let messages = self.messages.list.iter_mut();
        let alerts = self.board.iter_mut().flat_map(|b| &mut b.feed.alerts);
        for (number, read) in messages
            .map(|m| (m.number, &mut m.read))
            .chain(alerts.map(|a| (a.number, &mut a.read)))
        {
            if !*read && (numbers.is_empty() || numbers.contains(&number)) {
                *read = true;
                changed.push(number);
            }
        }
        if !changed.is_empty() {
            self.changed("notification.read", || json!({"ids":changed}));
        }
        changed
    }

    /// Without numbers: all of them. Returns those that existed.
    pub(super) fn clear_notifications(&mut self, numbers: &[u64]) -> Vec<u64> {
        let mut cleared = Vec::new();
        let mut keep = |number| {
            let keep = !(numbers.is_empty() || numbers.contains(&number));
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

fn show_in_system(message: &Message, cx: &App) {
    // Installing it again replaces the same handler.
    cx.on_system_notification_response(|response, cx| {
        let Some(number) = response
            .tag
            .strip_prefix(TAG)
            .and_then(|number| number.parse().ok())
        else {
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
    });
    let body = message.text.clone().unwrap_or_default();
    cx.show_system_notification(SystemNotification {
        tag: format!("{TAG}{}", message.number).into(),
        title: format!("{} · {}", message.origin(), message.title).into(),
        // Linux desktops read markup in the body, including links.
        body: if cfg!(target_os = "linux") {
            body.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        } else {
            body
        }
        .into(),
        actions: vec![],
    });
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
        }
        assert_eq!(feed.alerts.len(), 64);
        data.sessions[0].state = State::Exited;
        feed.accept(data.clone());
        assert_eq!(feed.alerts[0].state, State::Exited);
        data.sessions.clear();
        feed.accept(data);
        assert!(feed.alerts.is_empty());
    }
}
