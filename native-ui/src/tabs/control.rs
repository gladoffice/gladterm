//! One local endpoint per workspace window. The UI thread owns pane identity
//! and focus. Clients wait for a new pane or a guarded paste to complete.
use super::{Axis, Mode, Placement, Tabs};
use anyhow::{Result, bail, ensure};
use async_io::{Async, Timer};
use futures_lite::{
    future,
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
};
use gladterm_control::{Action, Direction, PaneInfo, Request, WindowInfo};
use gpui::{App, AppContext, Context, Task, Window};
use serde_json::{Value, json};
use std::{io, path::PathBuf, process, time::Duration};

type Reply = Result<Value, String>;

// Unlink the socket when its workspace drops. The last window can quit GPUI
// before its canceled async listener gets another turn.
pub(super) struct Listener {
    _guard: gladterm_control::WindowGuard,
    _task: Task<()>,
}

#[derive(Default)]
pub(super) struct Launch {
    pub cwd: Option<String>,
    pub argv: Vec<String>,
    pub reply: Option<async_channel::Sender<Reply>>,
    pub origin: Option<super::LaunchOrigin>,
}

fn split(direction: Direction) -> Placement {
    match direction {
        Direction::Left => Placement::Split(Axis::Across, true),
        Direction::Right => Placement::Split(Axis::Across, false),
        Direction::Up => Placement::Split(Axis::Down, true),
        Direction::Down => Placement::Split(Axis::Down, false),
    }
}

fn custom_title(title: &str) -> Result<Option<String>> {
    let name = title.trim();
    ensure!(
        name.is_empty() || crate::worker::caption(name, 80),
        "Use one line of up to 80 characters."
    );
    Ok((!name.is_empty()).then(|| name.to_owned()))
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

impl Tabs {
    pub(super) fn listen(w: &mut Window, cx: &mut Context<Self>) -> io::Result<Listener> {
        let (window_id, socket, guard) = gladterm_control::bind_window()?;
        let socket = Async::new(socket)?;
        let task = cx.spawn_in(w, async move |this, cx| {
            loop {
                let (mut client, _) = match socket.accept().await {
                    Ok(c) => c,
                    Err(e) => {
                        eprintln!("Window listener stopped. {e}");
                        break;
                    }
                };
                let exchange = async {
                    let result = match read_request(&mut client).await {
                        Err(e) => Err(e.to_string()),
                        Ok(req) => {
                            match this
                                .update_in(cx, |tabs, w, cx| tabs.handle(window_id, req, w, cx))
                            {
                                Ok(Ok(reply)) => reply.await,
                                Ok(Err(e)) | Err(e) => Err(e.to_string()),
                            }
                        }
                    };
                    let response = match result {
                        Ok(v) => json!({"ok":v}),
                        Err(e) => json!({"error":e}),
                    };
                    let mut line = serde_json::to_vec(&response)?;
                    line.push(b'\n');
                    client.write_all(&line).await
                };
                // Release a stalled peer. Dropping the connection never retries an action.
                let _ = future::or(exchange, async {
                    Timer::after(Duration::from_secs(4)).await;
                    Err(io::Error::from(io::ErrorKind::TimedOut))
                })
                .await;
            }
        });
        Ok(Listener {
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
            process::Command::new(bin)
                .arg("lua")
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
        window_id: u64,
        req: Request,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Task<Reply>> {
        let local = |i: usize| self.pages[i].1.read(cx).route.host().is_none();
        if matches!(req, Request::List) {
            let panes = (0..self.pages.len())
                .filter(|&i| local(i))
                .map(|i| self.pane_info(i, cx))
                .collect();
            return Ok(Task::ready(Ok(json!(WindowInfo {
                window: window_id,
                title: self.window_title.clone(),
                panes
            }))));
        }
        let find = |id| {
            self.pages
                .iter()
                .position(|(key, _)| *key == id)
                .filter(|&i| local(i))
                .ok_or_else(|| anyhow::anyhow!("Unknown local pane. Use gladterm cli list."))
        };
        let active = self.active_page();
        if let Request::GetText { pane } = req {
            let Some(key) = pane.or_else(|| active.map(|(key, _)| *key)) else {
                bail!("Select a local terminal or specify its pane ID.");
            };
            let i = find(key)?;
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
        match req {
            Request::List | Request::GetText { .. } => unreachable!(),
            Request::ActivatePane { pane } => {
                find(pane)?;
                self.select_view(pane, w, cx);
            }
            Request::ActivateTab { tab } => {
                ensure!(
                    (1..=self.groups.len()).contains(&tab),
                    "Use a tab index from gladterm cli list."
                );
                let key = self.groups[tab - 1].selected;
                if !self.tools.contains_key(&key) {
                    find(key)?;
                }
                self.select_view(key, w, cx);
            }
            Request::SetTabTitle { title } => {
                self.groups[self.group].name = custom_title(&title)?;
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
                    Action::Paste | Action::Primary | Action::Copy => {
                        bail!("Use the desktop for clipboard actions.")
                    }
                    Action::ClearScrollback => bail!("Clear scrollback in the desktop."),
                    // The system dialog answers to a person, not to a script.
                    Action::ScreenshotArea | Action::ScreenshotScroll | Action::PickColor => {
                        bail!("Use the desktop to select an area or pick a color.")
                    }
                    Action::ClosePane
                    | Action::CloseTab
                    | Action::CloseOthers
                    | Action::CloseRight => {
                        bail!("Close tabs in the desktop to review affected panes and drafts.")
                    }
                    _ => {
                        // Relative actions can implicitly change the target of the next
                        // keystroke. Never let a layout client select an unlisted SSH pane.
                        ensure!(
                            (0..self.pages.len()).all(local),
                            "Use a local-only window for desktop actions. Select a local pane by ID in a mixed window."
                        );
                        if let Some(chat) = Placement::chat(action) {
                            return self.control_launch(chat, None, vec![], w, cx);
                        }
                        self.run_command(action, w, cx)
                            .map_err(anyhow::Error::msg)?;
                        return Ok(Task::ready(Ok(Value::Null)));
                    }
                };
                return self.control_launch(placement, None, vec![], w, cx);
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
                return self.control_launch(chat, Some(cwd), vec![], w, cx);
            }
            Request::Spawn { cwd, argv } => {
                return self.control_launch(Placement::Tab, cwd, argv, w, cx);
            }
            Request::SplitPane {
                direction,
                cwd,
                argv,
            } => {
                return self.control_launch(split(direction), cwd, argv, w, cx);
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
                    p.guarded_paste(data, p.frame.seq, Some(tx), w, cx)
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
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Task<Reply>> {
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
                origin: None,
            }),
            w,
            cx,
        );
        Ok(cx.background_spawn(async move {
            rx.recv()
                .await
                .unwrap_or_else(|_| Err("Window closed. Check the session list.".into()))
        }))
    }
}
