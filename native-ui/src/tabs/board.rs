//! A host-wide view, independent of the visible tabs. Observation never
//! attaches a PTY. Opening one goes through the normal handoff checks.
use super::{Access, Action, Placement, Route, Tabs, docks::Item, toolbar::tip};
use crate::{
    i18n::{msg, tr},
    overview::{Overview, State, Summary},
    theme::{Color, Theme, UiColors},
    wire,
};
use gpui::{Context, Div, Task, Window, div, prelude::*, px, rgb};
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
    launch: Option<u64>,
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

pub(super) fn status(state: State, ui: UiColors) -> (&'static str, u32) {
    use State::*;
    let light = Color(ui.panel).is_light();
    let color = match state {
        Approval | Unavailable | Interrupted => {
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
    pub(super) fn toggle_inbox(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(slot) = self
            .docks
            .slots
            .iter_mut()
            .find(|s| s.active() == Some(&Item::Inbox))
        {
            slot.visible = false;
        } else {
            self.docks.display(Item::Inbox);
        }
        self.show(w, cx);
    }

    // Browsing another host changes both the source of alerts and where
    // opening an alert should attach, even while the current tab stays local.
    fn board_target<'a>(&'a self, cx: &'a gpui::App) -> Option<(&'a Route, &'a str, Placement)> {
        if let Some(s) = &self.sessions {
            Some((&s.route, &s.list.instance, Placement::FromSessions))
        } else {
            let page = self.pages.get(self.current)?.1.read(cx);
            Some((&page.route, &page.view.instance, Placement::Tab))
        }
    }

    pub(super) fn sync_board(&mut self, cx: &mut Context<Self>) {
        if self.docks.edge(&Item::Inbox).is_none() && !self.sessions_visible() {
            self.board = None;
            return;
        }
        let Some((route, instance, _)) = self.board_target(cx) else {
            self.board = None;
            return;
        };
        let path = route.path().to_owned();
        let instance = instance.to_owned();
        if let Some(b) = self
            .board
            .as_mut()
            .filter(|b| b.instance == instance && b.path == path)
        {
            if self
                .docks
                .slots
                .iter()
                .any(|d| d.active() == Some(&Item::Inbox))
            {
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
                            let mut changed = b.feed.accept(data) || recovered;
                            if let Some(mut sessions) = tabs.sessions.take() {
                                if tabs.resolve_states(&mut sessions.list, cx) {
                                    sessions.picker.rebuild(&sessions.list);
                                    changed = true;
                                }
                                tabs.sessions = Some(sessions);
                            }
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
            launch: None,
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
        if let Some(i) = self.pages.iter().position(|(_, p)| {
            let view = &p.read(cx).view;
            view.instance == board.instance && view.id == id
        }) {
            self.select(i, w, cx);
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
        let Some((route, _, _)) = self.board_target(cx) else {
            return root;
        };
        let host = route
            .host()
            .map_or_else(|| tr("This host"), |h| h.target.as_str());
        let Some(board) = self.board.as_ref() else {
            return root;
        };
        let notice = |text: String| {
            div()
                .p_2()
                .text_size(px(13.))
                .text_color(rgb(ui.muted))
                .child(text)
        };
        if let Some(error) = &board.error {
            return root.child(notice(error.clone()));
        }
        if board.feed.snapshot.is_none() {
            return root.child(notice(tr("Loading sessions…").into()));
        };
        let header = div()
            .px_1()
            .flex()
            .items_center()
            .justify_between()
            .text_color(rgb(ui.muted))
            .text_size(px(12.))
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
                tr("No new alerts. Keep Inbox open or minimized to follow this host.").into(),
            ));
        }
        for (i, a) in board.feed.alerts.iter().enumerate() {
            let (text, color) = status(a.state, ui);
            let text = if a.state == State::Approval {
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
                            .text_size(px(13.))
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

        root.child(rows)
    }

    fn summary(&self, instance: &str, id: u64) -> Option<&Summary> {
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

    pub(super) fn resolve_states(&self, list: &mut wire::SessionList, cx: &gpui::App) -> bool {
        let mut changed = false;
        for entry in &mut list.entries {
            let state = if entry.exit.is_some() {
                State::Exited
            } else if let Some(s) = self.summary(&list.instance, entry.id) {
                s.state
            } else if entry.agent.is_none() && entry.program.is_some() {
                State::Running
            } else {
                State::Unknown
            };
            let resolved = self.session_state(&list.instance, entry.id, state, cx);
            changed |= resolved != entry.state;
            entry.state = resolved;
        }
        changed
    }

    pub(super) fn agent_status(&self, state: State, ui: UiColors) -> Div {
        let (text, color) = status(state, ui);
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .text_size(px(12.))
            .text_color(rgb(color))
            .child(crate::icon!("circle-fill", 7.))
            .child(text)
    }

    pub(super) fn project_launcher(
        &self,
        instance: &str,
        first: u64,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Div {
        let root = div().flex().items_center().gap_1();
        let Some((_, current)) = self.pages.get(self.current) else {
            return root;
        };
        let page = current.read(cx);
        let Some(source) = self.summary(instance, first) else {
            return root;
        };
        if page.view.instance != instance || matches!(page.mode, crate::Mode::Disconnected) {
            return root;
        }
        let directory = source
            .directory
            .as_deref()
            .unwrap_or_else(|| tr("the default directory"));
        let local = self.launchers.is_some() && page.route.host().is_none();
        let expanded = self.board.as_ref().is_some_and(|b| b.launch == Some(first));
        root.when(local, |row| {
            row.child(
                div()
                    .id(("start-chat", first))
                    .px_1()
                    .text_size(px(12.))
                    .text_color(rgb(ui.link))
                    .cursor_pointer()
                    .rounded_md()
                    .when(expanded, |d| d.bg(rgb(ui.selected)))
                    .hover(move |d| d.bg(rgb(ui.hover)))
                    .child(tr("Chat"))
                    .tooltip(tip(msg("Start Chat in {}", &[&directory])))
                    .on_click(cx.listener(move |tabs, _, _, cx| {
                        cx.stop_propagation();
                        let launch = &mut tabs.board.as_mut().unwrap().launch;
                        *launch = (*launch != Some(first)).then_some(first);
                        cx.notify();
                    })),
            )
        })
        .child(
            div()
                .id(("plus", first))
                .w(px(25.))
                .h(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(crate::icon!("plus", 16.))
                .rounded_md()
                .hover(move |s| s.bg(rgb(ui.hover)))
                .tooltip(tip(msg("New shell in {}", &[&directory])))
                .on_click(cx.listener(move |t, _, w, cx| {
                    cx.stop_propagation();
                    t.choose_action(Action::NewIn(first), w, cx)
                })),
        )
    }

    pub(super) fn project_choices(
        &self,
        instance: &str,
        id: u64,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Option<Div> {
        if self.board.as_ref()?.launch != Some(id) || self.pages.is_empty() {
            return None;
        }
        let source = self.summary(instance, id)?;
        use gladterm_control::Action as Cmd;
        let parent = source.id;
        let target = source
            .directory
            .as_deref()
            .unwrap_or_else(|| tr("the default directory"));
        let header = msg("Start Chat in {}", &[&target]);
        let mut row = div().flex().flex_wrap().gap_1();
        for (cmd, name) in [
            (Cmd::Claude, "Claude"),
            (Cmd::Codex, "Codex"),
            (Cmd::OpenCode, "OpenCode"),
        ] {
            let hint = msg(
                "{} · Shift-click to copy the current Chat draft without sending.",
                &[&tr(cmd.spec().title)],
            );
            row = row.child(
                div()
                    .id((name, parent))
                    .flex()
                    .items_center()
                    .gap_1()
                    .rounded_md()
                    .py_1()
                    .px_2()
                    .text_size(px(12.))
                    .text_color(rgb(ui.link))
                    .bg(rgb(ui.control))
                    .hover(|d| d.bg(rgb(ui.selected)))
                    .cursor_pointer()
                    .children(crate::icons::action_mark(cmd, 14.))
                    .child(name)
                    .tooltip(tip(hint))
                    .on_click(cx.listener(move |tabs, e: &gpui::ClickEvent, w, cx| {
                        cx.stop_propagation();
                        let page = tabs.pages[tabs.current].1.read(cx);
                        if tabs.panel.is_some() || tabs.unavailable(cmd, page).is_some() || page.composing(cx) {
                            return;
                        }
                        let mut launch = super::control::Launch {
                            parent: Some(parent),
                            ..Default::default()
                        };
                        if e.modifiers().shift {
                            let text = page.reader.editable_text(cx).ok().filter(|s| !s.is_empty() && page.chat.is_some());
                            let Some(text) = text else {
                                tabs.pages[tabs.current].1.update(cx, |page,cx| page.status(
                                    "Write a Chat draft first or click without Shift to open an empty Chat.", cx));
                                return;
                            };
                            launch.draft = Some(text.to_owned());
                        }
                        tabs.board.as_mut().unwrap().launch = None;
                        tabs.connect_with(None, Placement::chat(cmd).unwrap(), Some(launch), w, cx);
                    })),
            );
        }
        Some(
            div()
                .mt_2()
                .p_2()
                .rounded_md()
                .bg(rgb(ui.panel))
                .child(
                    div()
                        .id(("project-target", parent))
                        .truncate()
                        .text_size(px(12.))
                        .text_color(rgb(ui.muted))
                        .mb_1()
                        .tooltip(tip(header.clone()))
                        .child(header),
                )
                .child(row),
        )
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
