//! A host-wide view, independent of the visible tabs. Observation never
//! attaches a PTY. Opening one goes through the normal handoff checks.
use super::{
    Access, Action, Placement, Tabs,
    docks::{Item, Side},
    toolbar::tip,
};
use crate::{
    i18n::{msg, tr},
    overview::{Overview, State, Summary},
    theme::{Color, Theme, UiColors},
    wire,
};
use gpui::{Context, Div, FontWeight, Task, Window, div, prelude::*, px, rgb};
use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    time::Duration,
};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Page {
    #[default]
    Projects,
    Agents,
    Inbox,
}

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
    page: Page,
    feed: Activity,
    error: Option<String>,
    folded: HashSet<u64>,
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

fn status(state: State, ui: UiColors) -> (&'static str, u32) {
    use State::*;
    let light = Color(ui.panel).is_light();
    let warning = if light { ui.warning } else { 0xffbb65 };
    let (label, color) = match state {
        Approval => ("Needs approval", warning),
        Failed => ("Failed", ui.error),
        Working => ("Working", if light { 0x005a78 } else { 0x6dd3ff }),
        Completed => ("Completed", if light { 0x006147 } else { 0x70deba }),
        Ready => ("Ready", if light { 0x154e84 } else { 0x93d4ff }),
        Unknown => ("Unknown", ui.muted),
        Running => ("Running", ui.muted),
        Exited => ("Exited", ui.muted),
        Unavailable => ("Check adapter", warning),
        Interrupted => ("Interrupted", warning),
    };
    (tr(label), color)
}

fn project(s: &Summary) -> &str {
    s.workspace
        .as_deref()
        .or(s.directory.as_deref())
        .unwrap_or_else(|| tr("Default"))
}

impl Tabs {
    pub(super) fn toggle_board(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let side = self.docks.edge(&Item::Board).unwrap_or(Side::Left);
        let slot = &mut self.docks.slots[side as usize];
        if slot.active() == Some(&Item::Board) {
            slot.visible = false;
        } else {
            if self.board.is_none() {
                slot.size = slot.size.max(side.default_size(Some(&Item::Board)));
            }
            slot.select(Item::Board);
        }
        self.docks_changed(w, cx);
    }

    pub(super) fn sync_board(&mut self, cx: &mut Context<Self>) {
        if self.docks.edge(&Item::Board).is_none() {
            self.board = None;
            return;
        }
        let page = self.pages[self.current].1.read(cx);
        let instance = page.view.instance.clone();
        if self
            .board
            .as_ref()
            .is_some_and(|b| b.instance == instance && b.path == page.route.path())
        {
            return;
        }
        let route = page.route.clone();
        let host = instance.clone();
        let path = route.path().to_owned();
        let job = cx.spawn(async move |this, cx| {
            loop {
                let path = route.path().to_owned();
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
                            b.folded.retain(|id| {
                                data.sessions.binary_search_by_key(id, |s| s.id).is_ok()
                            });
                            let recovered = b.error.take().is_some();
                            b.feed.accept(data) || recovered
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
            page: Page::Projects,
            feed: Activity::default(),
            error: None,
            folded: HashSet::new(),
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
            self.connect(Some((id, access)), Placement::Tab, w, cx);
        }
    }

    pub(super) fn render_board(&self, cx: &Context<Self>) -> Div {
        let ui = Theme::get(cx).ui();
        let board = self.board.as_ref().unwrap();
        let current = self.pages[self.current].1.read(cx);
        let local = self.launchers.is_some()
            && current.route.host().is_none()
            && !matches!(current.mode, crate::Mode::Disconnected);
        let host = current
            .route
            .host()
            .map_or_else(|| tr("This host"), |h| h.target.as_str());
        let mut root = div().size_full().flex().flex_col().p_2().gap_2();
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
        let Some(snapshot) = &board.feed.snapshot else {
            return root.child(notice(tr("Loading sessions…").into()));
        };
        let mut bar = div()
            .flex()
            .flex_none()
            .items_center()
            .p_1()
            .gap_1()
            .rounded_lg()
            .bg(rgb(ui.panel));
        let n = board.unread();
        for (page, name) in [
            (Page::Projects, "Projects"),
            (Page::Agents, "Agents"),
            (Page::Inbox, "Inbox"),
        ] {
            let text = if page == Page::Inbox && n > 0 {
                msg("Inbox {}", &[&n])
            } else {
                tr(name).to_string()
            };
            bar = bar.child(
                div()
                    .id(name)
                    .flex_1()
                    .min_w_0()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .text_size(px(13.))
                    .text_center()
                    .truncate()
                    .when(board.page == page, |s| {
                        s.bg(rgb(ui.selected)).text_color(rgb(ui.text))
                    })
                    .hover(move |s| s.bg(rgb(ui.hover)))
                    .child(text)
                    .on_click(cx.listener(move |t, _, _, cx| {
                        let b = t.board.as_mut().unwrap();
                        b.page = page;
                        b.launch = None;
                        if page == Page::Inbox {
                            for a in &mut b.feed.alerts {
                                a.read = true;
                            }
                        }
                        cx.notify();
                    })),
            );
        }
        let mut agents = snapshot
            .sessions
            .iter()
            .filter(|s| s.agent.is_some())
            .collect::<Vec<_>>();
        let mut header = div()
            .px_1()
            .flex()
            .items_center()
            .justify_between()
            .text_color(rgb(ui.muted))
            .text_size(px(12.))
            .child(div().min_w_0().truncate().child(host.to_owned()));
        if board.page == Page::Inbox {
            header = header.child(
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
        } else {
            let total = snapshot.sessions.len();
            let count = agents.len();
            let summary = match (total == 1, count == 1) {
                (true, true) => "{} session  ·  {} agent",
                (true, false) => "{} session  ·  {} agents",
                (false, true) => "{} sessions  ·  {} agent",
                (false, false) => "{} sessions  ·  {} agents",
            };
            header = header.child(msg(summary, &[&total, &count]));
        }
        root = root.child(bar).child(header);
        let mut rows = div()
            .id(("overview", board.page as usize))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        match board.page {
            Page::Projects => {
                let mut groups = BTreeMap::<_, Vec<&Summary>>::new();
                for s in &snapshot.sessions {
                    // A named workspace can have the same title as a path or "Default".
                    let key = (
                        s.workspace.as_deref(),
                        if s.workspace.is_none() {
                            s.directory.as_deref()
                        } else {
                            None
                        },
                    );
                    groups.entry(key).or_default().push(s);
                }
                for sessions in groups.into_values() {
                    let first = sessions[0].id;
                    let folded = board.folded.contains(&first);
                    let key = project(sessions[0]);
                    let title = sessions[0].workspace.as_deref().unwrap_or_else(|| {
                        key.trim_end_matches('/')
                            .rsplit('/')
                            .next()
                            .filter(|s| !s.is_empty())
                            .unwrap_or(key)
                    });
                    rows = rows.child(
                        div()
                            .flex()
                            .items_center()
                            .mt_1()
                            .gap_1()
                            .child(
                                div()
                                    .id(("project", first))
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .px_1()
                                    .py_1()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .cursor_pointer()
                                    .rounded_md()
                                    .hover(move |s| s.bg(rgb(ui.hover)))
                                    .tooltip(tip(key.to_owned()))
                                    .child(if folded { "▸" } else { "▾" })
                                    .child(div().min_w_0().truncate().child(title.to_owned()))
                                    .child(
                                        div()
                                            .text_color(rgb(ui.muted))
                                            .child(sessions.len().to_string()),
                                    )
                                    .on_click(cx.listener(move |t, _, _, cx| {
                                        let folded = &mut t.board.as_mut().unwrap().folded;
                                        if !folded.remove(&first) {
                                            folded.insert(first);
                                        }
                                        cx.notify();
                                    })),
                            )
                            .when(local, |row| {
                                row.child(
                                    div()
                                        .id(("start-chat", first))
                                        .px_1()
                                        .text_size(px(12.))
                                        .text_color(rgb(ui.link))
                                        .cursor_pointer()
                                        .rounded_md()
                                        .when(board.launch == Some(first), |d| {
                                            d.bg(rgb(ui.selected))
                                        })
                                        .hover(move |d| d.bg(rgb(ui.hover)))
                                        .child(tr("Chat"))
                                        .tooltip(tip(msg(
                                            "Start Chat in {}",
                                            &[&sessions[0]
                                                .directory
                                                .as_deref()
                                                .unwrap_or_else(|| tr("the default directory"))],
                                        )))
                                        .on_click(cx.listener(move |tabs, _, _, cx| {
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
                                    .text_center()
                                    .cursor_pointer()
                                    .text_size(px(18.))
                                    .child("+")
                                    .rounded_md()
                                    .hover(move |s| s.bg(rgb(ui.hover)))
                                    .tooltip(tip(msg(
                                        "New shell in {}",
                                        &[&sessions[0]
                                            .directory
                                            .as_deref()
                                            .unwrap_or_else(|| tr("the default directory"))],
                                    )))
                                    .on_click(cx.listener(move |t, _, w, cx| {
                                        t.choose_action(Action::NewIn(first), w, cx)
                                    })),
                            ),
                    );
                    if local && board.launch == Some(first) {
                        rows = rows.child(self.agent_launchers(sessions[0], ui, cx));
                    }
                    if !folded {
                        for s in sessions {
                            rows = rows.child(self.session_row(s, ui, cx));
                        }
                    }
                }
            }
            Page::Agents => {
                agents.sort_by_key(|s| match s.state {
                    State::Approval => 0,
                    State::Failed | State::Unavailable => 1,
                    State::Working => 2,
                    _ => 3,
                });
                if agents.is_empty() {
                    rows = rows.child(notice(tr("No agents detected.").into()));
                }
                for s in agents {
                    rows = rows.child(self.session_row(s, ui, cx));
                }
                if local && let Some(s) = snapshot.sessions.iter().find(|s| s.id == current.view.id)
                {
                    rows = rows.child(self.agent_launchers(s, ui, cx));
                }
            }
            Page::Inbox => {
                if board.feed.alerts.is_empty() {
                    rows = rows.child(notice(
                        tr("No new alerts. Keep Workspaces open or minimized to follow this host.")
                            .into(),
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
                                    .child(div().size(px(7.)).bg(rgb(color)).rounded_full())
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
            }
        }
        root.child(rows)
    }

    fn agent_launchers(&self, source: &Summary, ui: UiColors, cx: &Context<Self>) -> Div {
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
            row = row.child(div()
                .id((name, parent)).rounded_md().py_1().px_2()
                .text_size(px(12.)).text_color(rgb(ui.link))
                .bg(rgb(ui.control)).hover(|d| d.bg(rgb(ui.selected)))
                .cursor_pointer().child(name)
                .tooltip(tip(msg("{} · Shift-click to copy the current Chat draft without sending.", &[&tr(cmd.spec().title)])))
                .on_click(cx.listener(move |tabs, e: &gpui::ClickEvent, w, cx| {
                    let page = tabs.pages[tabs.current].1.read(cx);
                    if tabs.panel.is_some() || tabs.unavailable(cmd, page).is_some() || page.composing(cx) {
                        return;
                    }
                    let mut launch = super::control::Launch { parent: Some(parent), ..Default::default() };
                    if e.modifiers().shift {
                        let text = page.reader.editable_text(cx).ok().filter(|s| !s.is_empty() && page.chat.is_some());
                        let Some(text) = text else {
                            tabs.pages[tabs.current].1.update(cx, |page,cx| page.status("Write a Chat draft first or click without Shift to open an empty Chat.", cx));
                            return;
                        };
                        launch.draft = Some(text.to_owned());
                    }
                    tabs.board.as_mut().unwrap().launch = None;
                    tabs.connect_with(None, Placement::chat(cmd).unwrap(), Some(launch), w, cx);
                })));
        }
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
            .child(row)
    }

    fn session_row(
        &self,
        entry: &Summary,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = entry.id;
        let (text, color) = status(entry.state, ui);
        let current = self.pages[self.current].1.read(cx);
        let page = self.pages.iter().find(|(_, p)| {
            let view = &p.read(cx).view;
            view.id == id && view.instance == current.view.instance
        });
        let active = id == current.view.id;
        let hint = tr(if page.is_some() {
            "Open"
        } else if entry.controlled {
            "Watch"
        } else {
            "Attach"
        });
        let title = page
            .and_then(|(key, _)| self.groups.iter().find(|g| g.tree.contains(*key)))
            .and_then(|group| group.name.as_deref())
            .unwrap_or_else(|| label(entry));
        let detail = if self.board.as_ref().unwrap().page == Page::Agents {
            project(entry)
        } else {
            hint
        };
        div()
            .id(("pty", id))
            .mt_1()
            .px_2()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .when(active, |s| s.bg(rgb(ui.selected)))
            .hover(move |s| s.bg(rgb(ui.hover)))
            .tooltip(tip(msg(
                "{} session {}  ·  {}  ·  {}",
                &[
                    &hint,
                    &id,
                    &entry.program.as_deref().unwrap_or_else(|| tr("Unknown")),
                    &entry
                        .directory
                        .as_deref()
                        .unwrap_or_else(|| tr("Default directory")),
                ],
            )))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().rounded_full().size(px(7.)).flex_none().bg(rgb(color)))
                    .when_some(
                        entry
                            .agent
                            .as_deref()
                            .and_then(|name| crate::icons::agent_mark(name, 17.)),
                        |d, mark| d.child(mark),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(rgb(ui.text))
                            .child(title.to_owned()),
                    )
                    .child(
                        div()
                            .text_color(rgb(ui.muted))
                            .text_size(px(12.))
                            .child(msg("Session {}", &[&id])),
                    ),
            )
            .child(
                div()
                    .pl(px(15.))
                    .flex()
                    .gap_2()
                    .text_size(px(12.))
                    .text_color(rgb(color))
                    .child(text)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_right()
                            .truncate()
                            .text_color(rgb(ui.muted))
                            .child(detail.to_owned()),
                    ),
            )
            .on_click(cx.listener(move |t, _, w, cx| t.choose_action(Action::Visit(id), w, cx)))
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
                state: State::Completed,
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
