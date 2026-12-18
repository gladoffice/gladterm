//! A host-wide view, independent of the visible tabs. Observation never
//! attaches a PTY. Opening one goes through the normal handoff checks.
use super::{Access, Action, Placement, Route, Tabs, docks::Item};
use crate::{
    i18n::{msg, tr},
    overview::{Overview, State, Summary},
    theme::{Color, Theme, UiColors},
    wire,
};
use gpui::{Context, Div, Task, Window, div, prelude::*, rgb};
use std::{collections::VecDeque, time::Duration};

struct Alert {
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
                    id: entry.id,
                    title: label(entry).to_owned(),
                    state,
                    read: false,
                });
                self.alerts.truncate(64);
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
    feed: Activity,
    error: Option<String>,
    _job: Task<()>,
}
impl Board {
    pub(super) fn unread(&self) -> usize {
        self.feed.alerts.iter().filter(|a| !a.read).count()
    }
}

fn label(entry: &Summary) -> &str {
    match entry.agent.as_deref() {
        Some("claude") => "Claude Code",
        Some("codex") => "Codex",
        Some("opencode") => "OpenCode",
        Some(name) => name,
        None => entry.program.as_deref().unwrap_or_else(|| tr("Terminal")),
    }
}

pub(super) fn status_label(state: State) -> &'static str {
    use State::*;
    tr(match state {
        Approval => "Needs approval",
        Blocked => "Prompt",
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
        if let Some(slot) = self
            .docks
            .slots
            .iter_mut()
            .find(|s| s.active() == Some(&Item::Inbox))
        {
            slot.remove(&Item::Inbox);
            self.show(w, cx);
        } else {
            self.open_tool(Item::Inbox, w, cx);
        }
    }

    // Browsing another host changes both the source of alerts and where
    // opening an alert should attach, even while the current tab stays local.
    fn board_target<'a>(&'a self, cx: &'a gpui::App) -> Option<(&'a Route, &'a str, Placement)> {
        if let Some(s) = &self.sessions {
            Some((&s.route, &s.list.instance, Placement::FromSessions))
        } else {
            let page = self.active_page()?.1.read(cx);
            Some((&page.route, &page.view.instance, Placement::Tab))
        }
    }

    pub(super) fn sync_board(&mut self, cx: &mut Context<Self>) {
        if !self.has_inbox() && !self.sessions_visible() {
            self.board = None;
            return;
        }
        let Some((route, instance, _)) = self.board_target(cx) else {
            // A tool pane needs the session list before it can open alerts.
            if self.session_load.is_none() {
                self.board = None;
            }
            return;
        };
        let path = route.path().to_owned();
        let instance = instance.to_owned();
        let visible = self.tool_visible(&Item::Inbox);
        if let Some(b) = self
            .board
            .as_mut()
            .filter(|b| b.instance == instance && b.path == path)
        {
            if visible {
                for alert in &mut b.feed.alerts {
                    alert.read = true;
                }
            }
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
                                .as_ref()
                                .is_some_and(|s| list_changed(&s.list, &data));
                            let recovered = b.error.take().is_some();
                            let changed = b.feed.accept(data) || recovered;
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
                .text_size(crate::theme::ui_text(cx, 13.))
                .text_color(rgb(ui.muted))
                .child(text)
        };
        let loading = || tr("Loading sessions…").to_owned();
        let Some((route, _, _)) = self.board_target(cx) else {
            return root.child(notice(self.session_error.clone().unwrap_or_else(loading)));
        };
        let host = route
            .host()
            .map_or_else(|| tr("This host"), |h| h.target.as_str());
        let Some(board) = self.board.as_ref() else {
            return root.child(notice(loading()));
        };
        if let Some(error) = &board.error {
            return root.child(notice(error.clone()));
        }
        if board.feed.snapshot.is_none() {
            return root.child(notice(loading()));
        };
        let header = div()
            .px_1()
            .flex()
            .items_center()
            .justify_between()
            .text_color(rgb(ui.muted))
            .text_size(crate::theme::ui_text(cx, 12.))
            .child(div().min_w_0().truncate().child(host.to_owned()))
            .child(
                div()
                    .id("Clear")
                    .px_1()
                    .cursor_pointer()
                    .text_color(rgb(ui.link))
                    .child(tr("Clear"))
                    .on_click(cx.listener(|t, _, _, cx| {
                        t.board.as_mut().unwrap().feed.alerts.clear();
                        cx.notify();
                    })),
            );

        root = root.child(header);
        let mut rows = div().id("alerts").flex_1().min_h_0().overflow_y_scroll();
        if board.feed.alerts.is_empty() {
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
                            .text_size(crate::theme::ui_text(cx, 13.))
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
        let Some(mut sessions) = self.sessions.take() else {
            return false;
        };
        let changed = self.resolve_states(&mut sessions.list, cx);
        if changed {
            sessions.picker.rebuild(&sessions.list);
        }
        self.sessions = Some(sessions);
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

    pub(super) fn agent_status(&self, cx: &gpui::App, state: State, ui: UiColors) -> Div {
        let (text, color) = status(state, ui);
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .text_size(crate::theme::ui_text(cx, 12.))
            .text_color(rgb(color))
            .child(crate::icon!("circle-fill", 7.))
            .child(text)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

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
