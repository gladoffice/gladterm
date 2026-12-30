//! One local endpoint per workspace window. The UI thread owns pane identity
//! and focus. Clients wait for a new pane or a guarded paste to complete.
mod agent;
pub(super) mod ask;
mod call;
mod changes;
mod checksums;
mod dock;
mod editor;
mod events;
mod file;
mod git;
mod guide;
mod host;
mod icons;
mod layout;
mod notification;
mod pane;
mod permission;
mod plugin;
mod restart;
mod screenshot;
mod search;
mod settings;
mod shortcut;
mod skill;
mod status;
mod tab;
mod terminal;
mod theme;
pub(super) mod update;
mod window;

pub(super) use ask::Questions;
pub(super) use call::failure;
pub(super) use changes::Changes;
pub(super) use pane::Queue;

use super::{Mode, Placement, Tabs};
use crate::wire::Foreground;
use anyhow::{Result, bail, ensure};
use async_io::Timer;
use futures_lite::{
    future,
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
};
use gladterm_control::{
    Action, Direction, PaneInfo, Request, WindowInfo,
    commands::{Call, Failure},
    permission::{Level, Query},
};
use gpui::{App, AppContext, Context, EntityId, Task, Window};
use serde_json::{Value, json};
use std::{collections::HashSet, io, path::PathBuf, process, time::Duration};

type Reply = Result<Value, String>;

// Unlink the socket when its workspace drops. The last window can quit GPUI
// before its canceled async listener gets another turn.
pub(super) struct Listener {
    window: u64,
    _guard: gladterm_control::WindowGuard,
    _task: Task<()>,
}

#[derive(Default)]
pub(super) struct Launch {
    pub cwd: Option<String>,
    pub argv: Vec<String>,
    pub reply: Option<async_channel::Sender<Result<Value, Failure>>>,
    pub origin: Option<super::LaunchOrigin>,
}

fn split(direction: Direction) -> Placement {
    let (axis, before) = pane::split(direction);
    Placement::Split(axis, before)
}

fn custom_title(title: &str) -> Result<Option<String>> {
    let name = title.trim();
    ensure!(
        name.is_empty() || crate::worker::caption(name, 80),
        "Use one line of up to 80 characters."
    );
    Ok((!name.is_empty()).then(|| name.to_owned()))
}

/// What a handler of a command knows besides its arguments.
#[derive(Clone)]
pub(super) struct Order {
    pub window: u64,
    /// The pane to work on, for commands `on Pane`, `on Tab` or `on Terminal`.
    /// The key stays valid while tabs move. The pane can close meanwhile.
    target: Option<u64>,
    /// The document without a name that the command writes to.
    untitled: Option<editor::DocumentId>,
    /// The terminal, INSTANCE:SESSION. Commands `on Terminal` also reach
    /// sessions that have no pane in this window.
    terminal: Option<String>,
    /// The closed tab that `tab reopen` brings back.
    reopen: Option<u64>,
    /// The panes that `tab close` and `window close` meant.
    doomed: HashSet<u64>,
    /// The selected pane at the time of the request.
    pub selected: Option<u64>,
    /// What a new terminal inherits: from the caller, or from the terminal that
    /// was selected at the time of the request.
    pub launch: super::LaunchOrigin,
    /// The service that counts the session to attach.
    pub instance: Option<String>,
    /// The saved host that the command names, as before any question.
    host: Option<super::remote::Host>,
    /// The pane of the calling terminal, if this window has it.
    #[allow(dead_code)]
    pub caller: Option<u64>,
    /// Without it, leave the focus, the visible tab and the window order alone.
    #[allow(dead_code)]
    pub focus: bool,
    /// The process behind the command.
    pid: u32,
    call: Call,
    /// What the user meant with "Allow once". Nothing else may get the input.
    pub receiver: Option<Foreground>,
}

impl Order {
    #[allow(dead_code)]
    pub fn pane(&self) -> Result<u64> {
        self.target
            .ok_or_else(|| Failure::missing("Choose a pane with --pane N.").into())
    }

    /// The number of the chosen local session, for commands `on Terminal`.
    #[allow(dead_code)]
    pub fn session(&self) -> Result<u64> {
        self.terminal
            .as_deref()
            .and_then(|token| token.split_once(':')?.1.parse().ok())
            .ok_or_else(|| {
                Failure::missing(match self.target {
                    Some(_) => "This pane has no terminal. See pane list.",
                    None => "Choose a terminal with --session N. See terminal list.",
                })
                .into()
            })
    }

    fn query(&self, level: Level, object: Option<String>) -> Query {
        Query {
            pid: self.pid,
            call: self.call.clone(),
            level,
            object,
            approved: false,
        }
    }
}

/// What a request from before the catalog means. Chosen before any question.
struct Older {
    /// The pane it names, or the selected one.
    pane: Option<u64>,
    /// The local terminal in that pane, INSTANCE:SESSION.
    terminal: Option<String>,
    closed: Option<u64>,
    launch: super::LaunchOrigin,
    /// The view with the keyboard.
    view: Option<EntityId>,
}

/// What must still be selected when an older request runs.
#[derive(Debug, PartialEq)]
enum Scope {
    Pane,
    Tab,
    Any,
}

fn scope(req: &Request) -> Scope {
    use Action::*;
    match req {
        Request::Perform { action } => match action {
            Rename | Next | Previous | Last | MoveLeft | MoveRight | TabColor | DuplicateTab
            | Rotate | Balance => Scope::Tab,
            NewTab | ReopenTab | Claude | Codex | OpenCode | Notifications | Sessions | Hosts => {
                Scope::Any
            }
            ScreenshotAll | NewWindow | PaneMenu => Scope::Pane,
            _ if matches!(action.spec().group, "Workspace" | "Tools" | "Window") => Scope::Any,
            _ => Scope::Pane,
        },
        Request::SplitPane { .. } | Request::GetPaneDirection { .. } => Scope::Pane,
        _ => Scope::Any,
    }
}

/// The result of a handler.
pub(super) enum Answer {
    Now(Value),
    /// The caller can cancel it by ending.
    #[allow(dead_code)]
    Later(Task<Result<Value>>),
    /// One JSON line per item until the sender drops. An error ends it.
    #[allow(dead_code)]
    Stream(async_channel::Receiver<Result<Value, Failure>>),
}

impl Answer {
    pub fn now(reply: impl serde::Serialize) -> Result<Self> {
        Ok(Self::Now(serde_json::to_value(reply)?))
    }

    /// Answer after a job on the UI thread, such as `cx.spawn_in(...)`.
    #[allow(dead_code)]
    pub fn later<T: serde::Serialize + 'static>(
        work: Task<Result<T>>,
        cx: &mut Context<Tabs>,
    ) -> Result<Self> {
        Ok(Self::Later(cx.spawn(async move |_, _| {
            Ok(serde_json::to_value(work.await?)?)
        })))
    }

    /// Answer after work that must not block the UI thread, such as files.
    #[allow(dead_code)]
    pub fn background<T: serde::Serialize + 'static>(
        work: impl Future<Output = Result<T>> + Send + 'static,
        cx: &mut Context<Tabs>,
    ) -> Result<Self> {
        Ok(Self::Later(cx.background_spawn(async move {
            Ok(serde_json::to_value(work.await?)?)
        })))
    }
}

/// Release a stalled peer. Dropping the connection never retries an action.
async fn timed<T>(work: impl Future<Output = io::Result<T>>) -> io::Result<T> {
    future::or(work, async {
        Timer::after(Duration::from_secs(4)).await;
        Err(io::Error::from(io::ErrorKind::TimedOut))
    })
    .await
}

async fn read_request(stream: &mut crate::platform::local::Stream) -> io::Result<Request> {
    let mut line = Vec::new();
    BufReader::new(stream.take(gladterm_control::MAX_REQUEST as u64))
        .read_until(b'\n', &mut line)
        .await?;
    if line.last() != Some(&b'\n') {
        return Err(io::Error::other("Incomplete or oversized window request."));
    }
    Ok(serde_json::from_slice(&line)?)
}

/// The permission that an agent needs for a request from before the catalog, as
/// used by `gladterm cli`, Lua and MCP.
fn older_level(req: &Request) -> Level {
    match req {
        Request::GetText { .. } => Level::Read,
        Request::SendText { .. } | Request::Chat { .. } => Level::Input,
        Request::Perform { action } => action_level(*action),
        Request::Spawn { argv, .. } | Request::SplitPane { argv, .. } if !argv.is_empty() => {
            Level::Input
        }
        _ => Level::Layout,
    }
}

/// What an agent needs for a desktop action. A new action must choose its level.
fn action_level(action: Action) -> Level {
    use Action::*;
    match action {
        // The picture shows the text of any view, also of a file or a Chat.
        ScreenshotArea | ScreenshotAll | ScreenshotScroll | PickColor => Level::Read,
        // These start programs or write to a terminal or the clipboard.
        Copy | Paste | Primary | DuplicateTab | ReopenTab | Claude | OpenCode | Codex | AcpChat => {
            Level::Input
        }
        // Closing can end sessions, depending on the settings.
        CloseTab | CloseOthers | CloseRight | ClosePane | ClearScrollback | PluginsOff => {
            Level::Manage
        }
        NewTab | Rename | Next | Previous | Last | MoveLeft | MoveRight | TabColor | Detach => {
            Level::Layout
        }
        SplitRight | SplitDown | SplitLeft | SplitUp | PreviousPane | Cycle | Zoom | Left
        | Right | Up | Down | Wider | Narrower | Taller | Shorter | Balance | Rotate | Promote => {
            Level::Layout
        }
        Notifications | Sessions | Hosts | ConnectionLog | PreviousUserMessage
        | NextUserMessage | Reconnect => Level::Layout,
        Search | FileSearch | HistorySearch | Files | FilesIcons | FilesList | FilesDetails
        | FilesHidden | FilesIgnored | Editor | Git | ChooseProject => Level::Layout,
        Fold | Unfold | FoldAll | UnfoldAll | FoldLevel1 | FoldLevel2 | FoldLevel3 => Level::Layout,
        Find | LineUp | LineDown | PageUp | PageDown | Start | End | FontUp | FontDown
        | FontReset => Level::Layout,
        Tools | NewWindow | Minimize | Maximize | Fullscreen | Settings | Plugins | Palette
        | Keys | Help | TabMenu | PaneMenu | Permission | Buttons | CheckUpdates => Level::Layout,
    }
}

/// Why an older request cannot do this. Nobody has to be asked about it.
fn only_desktop(action: Action) -> Option<&'static str> {
    use Action::*;
    Some(match action {
        Paste | Primary | Copy => "Use the desktop for clipboard actions.",
        ClearScrollback => "Clear scrollback in the desktop.",
        // The system dialog answers to a person, not to a script.
        ScreenshotArea | ScreenshotScroll | PickColor => {
            "Use the desktop to select an area or pick a color."
        }
        TabColor => "Use gladterm tab color.",
        Permission => "Only a person can answer an agent.",
        // The next Enter of the user would press a button.
        Buttons => "Use the desktop to go to the buttons.",
        ClosePane | CloseTab | CloseOthers | CloseRight => {
            "Close tabs in the desktop to review affected panes and drafts."
        }
        _ => return None,
    })
}

impl Tabs {
    pub(super) fn listen(w: &mut Window, cx: &mut Context<Self>) -> io::Result<Listener> {
        let (window_id, socket, guard) = gladterm_control::bind_window()?;
        let socket = crate::platform::local::Listener::new(socket)?;
        let task = cx.spawn_in(w, async move |this, cx| {
            loop {
                let mut client = match socket.accept().await {
                    Ok(c) => c,
                    Err(e) => {
                        eprintln!("Window listener stopped. {e}");
                        break;
                    }
                };
                let exchange = async {
                    let result = match read_request(&mut client).await {
                        Err(e) => Err(e.to_string()),
                        // Finding a window needs the list, also to ask the user.
                        Ok(Request::List) => this
                            .update(cx, |tabs, cx| {
                                json!(WindowInfo {
                                    window: window_id,
                                    title: tabs.window_title.clone(),
                                    panes: tabs.local_panes(cx),
                                })
                            })
                            .map_err(|e| e.to_string()),
                        Ok(req) => return Ok(Some(req)),
                    };
                    let response = match result {
                        Ok(v) => json!({"ok":v}),
                        Err(e) => json!({"error":e}),
                    };
                    let mut line = serde_json::to_vec(&response)?;
                    line.push(b'\n');
                    client.write_all(&line).await?;
                    Ok(None)
                };
                if let Ok(Some(req)) = timed(exchange).await {
                    // It can wait for the user, so take the next request.
                    let _ = this.update_in(cx, |_, w, cx| {
                        cx.spawn_in(w, async move |this, cx| {
                            // The peer left. Nobody waits for an error.
                            let new = matches!(req, Request::Command(_) | Request::Ask { .. });
                            let _ = if new {
                                call::serve(this, client, window_id, req, cx).await
                            } else {
                                call::serve_older(this, client, req, cx).await
                            };
                        })
                        .detach();
                    });
                }
            }
        });
        Ok(Listener {
            window: window_id,
            _guard: guard,
            _task: task,
        })
    }

    pub(super) fn startup(bin: PathBuf, cx: &mut Context<Self>) {
        let Ok(dir) = crate::plugin_paths::config_dir() else {
            return;
        };
        let script = dir.join("window.lua");
        if !script.is_file() {
            return;
        }
        let job = cx.background_spawn(async move {
            let mut cmd = process::Command::new(bin);
            gladterm_control::without_console(&mut cmd);
            cmd.arg("lua")
                .arg(script)
                .env("GLADTERM_WINDOW", process::id().to_string())
                .env("GLADTERM_NO_STARTUP", "1")
                .stdin(process::Stdio::null())
                .status()
        });
        cx.spawn(async move |this, cx| {
            let error = match job.await {
                Ok(status) if status.success() => return,
                Ok(status) => status.to_string(),
                Err(e) => e.to_string(),
            };
            let message = crate::i18n::msg(
                "window.lua failed ({}). Run gladterm lua manually to see the error.",
                &[&error],
            );
            let _ = this.update(cx, |tabs, cx| {
                if let Some((_, page)) = tabs.active_page() {
                    page.update(cx, |p, cx| p.status(message, cx));
                }
            });
        })
        .detach()
    }

    fn is_local(&self, index: usize, cx: &App) -> bool {
        self.pages[index].1.read(cx).route.host().is_none()
    }

    fn local_panes(&self, cx: &App) -> Vec<PaneInfo> {
        (0..self.pages.len())
            .filter(|&i| self.is_local(i, cx))
            .map(|i| self.pane_info(i, cx))
            .collect()
    }

    pub(super) fn pane_info(&self, index: usize, cx: &App) -> PaneInfo {
        let (pane, client) = &self.pages[index];
        let page = client.read(cx);
        let group = self
            .groups
            .iter()
            .position(|g| g.tree.contains(*pane))
            .unwrap();
        PaneInfo {
            pane: *pane,
            session: page.view.id,
            instance: page.view.instance.clone(),
            tab: group + 1,
            title: self.tab_title(group, cx),
            active: Some(index) == self.current,
            watching: page.view.watching(),
            rows: page.frame.rows,
            cols: page.frame.cols,
        }
    }

    fn handle(
        &mut self,
        req: Request,
        older: Older,
        receiver: Option<Foreground>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Task<Reply>> {
        let local = |i: usize| self.is_local(i, cx);
        let find = |id| {
            self.pages
                .iter()
                .position(|(key, _)| *key == id)
                .filter(|&i| local(i))
                .ok_or_else(|| anyhow::anyhow!("Unknown local pane. Use gladterm cli list."))
        };
        let active = self.active_page();
        // The terminal of a pane can end, and another one can start there.
        let changed = "The terminal changed. Check gladterm cli list and try again.";
        ensure!(
            !self.has_another(older.pane, older.terminal.as_deref(), cx),
            changed
        );
        let named = || {
            older
                .pane
                .ok_or_else(|| anyhow::anyhow!("The tab was closed."))
        };
        if matches!(req, Request::GetText { .. }) {
            let i = find(named()?)?;
            return Ok(Task::ready(Ok(Value::String(
                self.pages[i].1.read(cx).frame.logical_lines().join("\n"),
            ))));
        }
        ensure!(
            self.panel.is_none()
                && self.dialog.is_none()
                && self.view_menu.is_none()
                && self.drag.is_none(),
            "Finish the open dialog or drag first."
        );
        ensure!(!self.tool_composing(cx), "Finish IME input first.");
        if let Some((_, client)) = active {
            let page = client.read(cx);
            ensure!(
                local(self.current.unwrap()),
                "Select a local session first."
            );
            ensure!(
                !page.composing(cx)
                    && page.handoff.is_none()
                    && page.menu.is_none()
                    && !matches!(
                        page.mode,
                        Mode::Sending { .. } | Mode::Review { .. } | Mode::Paused
                    ),
                "Finish editing or reviewing the active pane first."
            );
        } else {
            ensure!(
                !self.groups.is_empty() && self.primary.host().is_none(),
                "Open a local tab in this window first."
            );
        }
        let same = match scope(&req) {
            Scope::Pane => self.groups.get(self.group).map(|g| g.selected) == older.pane,
            Scope::Tab => older
                .pane
                .is_none_or(|pane| self.tab_with(pane) == Some(self.group)),
            Scope::Any => true,
        };
        ensure!(
            same,
            "Another tab or pane was selected meanwhile. Check and try again."
        );
        // A tab of another host is not in the list.
        let tab_of = |key| {
            if !self.tools.contains_key(&key) {
                find(key)?;
            }
            self.tab_with(key)
                .ok_or_else(|| anyhow::anyhow!("The tab was closed."))
        };
        let launch = older.launch.clone();
        match req {
            Request::List | Request::GetText { .. } | Request::Command(_) | Request::Ask { .. } => {
                unreachable!()
            }
            Request::ActivatePane { pane } => {
                find(pane)?;
                self.select_view(pane, w, cx);
            }
            Request::ActivateTab { .. } => {
                let index = tab_of(named()?)?;
                self.select_view(self.groups[index].selected, w, cx);
            }
            Request::SetTabTitle { title } => {
                let index = tab_of(named()?)?;
                self.groups[index].name = custom_title(&title)?;
                self.title(w, cx);
                cx.notify();
            }
            Request::SetWindowTitle { title } => {
                self.window_title = custom_title(&title)?;
                self.title(w, cx);
            }
            Request::GetPaneDirection { direction } => {
                let pane = self
                    .neighbour(direction.focus_action())
                    .filter(|&key| find(key).is_ok());
                return Ok(Task::ready(Ok(json!(pane))));
            }
            Request::Perform { action } => {
                let placement = match action {
                    Action::NewTab => Placement::Tab,
                    Action::SplitLeft => split(Direction::Left),
                    Action::SplitRight => split(Direction::Right),
                    Action::SplitUp => split(Direction::Up),
                    Action::SplitDown => split(Direction::Down),
                    _ => {
                        // Relative actions can implicitly change the target of the next
                        // keystroke. Never let a layout client select an unlisted SSH pane.
                        ensure!(
                            (0..self.pages.len()).all(local),
                            "Use a local-only window for desktop actions. Select a local pane by ID in a mixed window."
                        );
                        if action == Action::ScreenshotAll {
                            self.capture(older.view, w, cx)
                                .map_err(anyhow::Error::msg)?;
                            return Ok(Task::ready(Ok(Value::Null)));
                        }
                        if let Some(chat) = Placement::chat(action) {
                            return self.control_launch(chat, None, vec![], launch, w, cx);
                        }
                        if action == Action::ReopenTab {
                            let id = older
                                .closed
                                .ok_or_else(|| anyhow::anyhow!("No closed tab to reopen"))?;
                            let work = self.reopen_tab(Some(id), w, cx)?;
                            self.show_when_open(Ok(work), w, cx);
                            return Ok(Task::ready(Ok(Value::Null)));
                        }
                        self.run_command(action, w, cx)
                            .map_err(anyhow::Error::msg)?;
                        return Ok(Task::ready(Ok(Value::Null)));
                    }
                };
                return self.control_launch(placement, None, vec![], launch, w, cx);
            }
            Request::Chat {
                action,
                cwd,
                source,
            } => {
                let chat = Placement::chat(action)
                    .ok_or_else(|| anyhow::anyhow!("Choose Claude Code, Codex or OpenCode."))?;
                if let Some(source) = source {
                    ensure!(
                        active.is_some_and(|(_, client)| {
                            let page = client.read(cx);
                            !page.view.watching()
                                && source == format!("{}:{}", page.view.instance, page.view.id)
                        }),
                        "Return to the shell that requested Chat and try again."
                    );
                }
                return self.control_launch(chat, Some(cwd), vec![], launch, w, cx);
            }
            Request::Spawn { cwd, argv } => {
                return self.control_launch(Placement::Tab, cwd, argv, launch, w, cx);
            }
            Request::SplitPane {
                direction,
                cwd,
                argv,
            } => {
                return self.control_launch(split(direction), cwd, argv, launch, w, cx);
            }
            Request::SendText { pane, text } => {
                let Some((id, client)) = active else {
                    bail!("Focus the local terminal that should receive the text.");
                };
                let page = client.read(cx);
                ensure!(
                    pane == *id
                        && page.accepts_input()
                        && !page.ime.review_paste()
                        && page.focus.is_focused(w)
                        && w.is_window_active(),
                    "Focus the active local terminal and finish IME input first."
                );
                ensure!(
                    !text.is_empty() && !text.chars().any(char::is_control),
                    "Paste one line without control characters."
                );
                let data = crate::grid::paste(&text, page.frame.mode("bracketed"))
                    .map_err(anyhow::Error::msg)?;
                let (tx, rx) = async_channel::bounded(1);
                client.update(cx, |p, cx| {
                    p.guarded_paste(data, p.frame.seq, receiver, Some(tx), w, cx)
                });
                return Ok(cx.background_spawn(async move {
                    rx.recv()
                        .await
                        .map_err(|_| "Paste interrupted. Check the prompt.")?
                        .map(|_| Value::Null)
                }));
            }
        }
        Ok(Task::ready(Ok(Value::Null)))
    }

    fn control_launch(
        &mut self,
        placement: Placement,
        cwd: Option<String>,
        argv: Vec<String>,
        launch: super::LaunchOrigin,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Task<Reply>> {
        ensure!(
            launch.route.host().is_none(),
            "Select a local session first."
        );
        ensure!(
            self.active_page()
                .is_none_or(|(_, page)| !matches!(page.read(cx).mode, Mode::Disconnected)),
            "Reconnect to the local session first."
        );
        if let Placement::Split(axis, _) = placement {
            ensure!(
                self.can_split(axis, w),
                "Enlarge the pane before splitting."
            );
        }
        let (tx, rx) = async_channel::bounded(1);
        self.connect_with(
            None,
            placement,
            Some(Launch {
                cwd,
                argv,
                reply: Some(tx),
                origin: Some(launch),
            }),
            w,
            cx,
        );
        Ok(cx.background_spawn(async move {
            match rx.recv().await {
                Ok(result) => result.map_err(|failure| failure.message),
                Err(_) => Err("Window closed. Check the session list.".into()),
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_request_depends_only_on_what_it_changes() {
        let perform = |action| scope(&Request::Perform { action });
        for action in [Action::Maximize, Action::Files, Action::ReopenTab] {
            assert_eq!(perform(action), Scope::Any, "{action:?}");
        }
        for action in [Action::Rename, Action::MoveLeft, Action::DuplicateTab] {
            assert_eq!(perform(action), Scope::Tab, "{action:?}");
        }
        for action in [Action::SplitRight, Action::FontUp, Action::Zoom] {
            assert_eq!(perform(action), Scope::Pane, "{action:?}");
        }
        let title = Request::SetTabTitle { title: "a".into() };
        assert_eq!(scope(&title), Scope::Any);
    }

    #[test]
    fn an_action_needs_at_least_the_level_of_its_command() {
        for spec in gladterm_control::commands::GROUPS
            .iter()
            .flat_map(|group| group.commands())
        {
            for action in spec.covers.iter().filter_map(|name| Action::named(name)) {
                // The action only opens the search bar for the user.
                if action != Action::Find {
                    let level = older_level(&Request::Perform { action });
                    assert!(level >= spec.level, "{}", action.id());
                }
            }
        }
        for spec in Action::ALL {
            if Placement::chat(spec.action).is_some() {
                assert_eq!(action_level(spec.action), Level::Input);
            }
        }
    }

    #[test]
    fn actions_that_wait_for_a_person_are_refused() {
        use Action::*;
        for action in [
            Copy,
            Paste,
            ScreenshotArea,
            ScreenshotScroll,
            PickColor,
            ClosePane,
        ] {
            assert!(only_desktop(action).is_some(), "{}", action.id());
        }
        for action in [NewTab, Files, ScreenshotAll, Claude] {
            assert_eq!(only_desktop(action), None, "{}", action.id());
        }
    }
}
