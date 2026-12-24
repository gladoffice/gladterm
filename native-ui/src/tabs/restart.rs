//! Continue in the installed program. The next process opens its window first
//! and says so. Only then does this one save its layout and close, so a program
//! that cannot start changes nothing. The next process waits for the end of
//! this one, which releases the sessions, and shows the layout again. It also
//! replaces the service if the user confirmed that.
use super::{
    Mode, Panel, Route, Tabs,
    control::update::outdated,
    dialog::{Dialog, Outcome, Prompt},
    settings_window::SettingsWindow,
    wire,
    workspace::portable::{Layouts, Wish},
};
use crate::{
    i18n::{msg, tr},
    platform::files,
};
use anyhow::{Context as _, Result, bail, ensure};
use futures_lite::future;
use gladterm_control::{program_name, spawn_service, without_console};
use gpui::{App, AppContext, Context, Task, Window};
use std::{
    collections::HashSet,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const READY: &[u8] = b"ready\n";
const GO: &[u8] = b"go\n";
const START: Duration = Duration::from_secs(20);

/// The service that the user agreed to end, with every session of it.
struct Ending {
    instance: String,
    sessions: Vec<u64>,
}

impl Ending {
    fn args(&self) -> Vec<String> {
        let ids = self.sessions.iter().map(u64::to_string);
        std::iter::once(self.instance.clone()).chain(ids).collect()
    }
}

fn save(layouts: Layouts) -> Result<PathBuf> {
    let path = files::state_dir()?.join("restart.json");
    crate::theme::write(&path, &serde_json::to_vec(&layouts.json()?)?, true)?;
    Ok(path)
}

/// Run something that blocks for long outside of the shared threads.
async fn aside<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (send, result) = async_channel::bounded(1);
    thread::spawn(move || {
        let _ = send.send_blocking(work());
    });
    result.recv().await.ok()
}

/// The next process. It ends if it does not take over. On Windows the launcher
/// is gone by then, and the desktop ends itself when its input closes.
struct Successor(Option<Child>);

impl Successor {
    async fn start(mut command: Command) -> Result<Self> {
        command.stdin(Stdio::piped()).stdout(Stdio::piped());
        // The shell that started this window must not end the next one.
        let mut child = spawn_service(&mut command)?;
        let mut output = child.stdout.take().unwrap();
        let next = Self(Some(child));
        let ready = aside(move || {
            let mut line = [0; READY.len()];
            output.read_exact(&mut line).is_ok() && line == READY
        });
        let late = async {
            async_io::Timer::after(START).await;
            None
        };
        match future::or(ready, late).await {
            Some(true) => Ok(next),
            Some(false) => bail!("gladterm-ui ended during its start."),
            None => bail!("gladterm-ui did not answer in {} seconds.", START.as_secs()),
        }
    }

    fn take_over(mut self) -> Result<()> {
        let child = self.0.as_mut().unwrap();
        let input = child.stdin.as_mut().unwrap();
        input.write_all(GO)?;
        input.flush()?;
        // The pipe closes when this process ends, which is the signal to go on.
        std::mem::forget(self.0.take());
        Ok(())
    }
}

impl Drop for Successor {
    fn drop(&mut self) {
        if let Some(child) = &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// What the process before this one left.
pub(crate) struct Handover {
    file: PathBuf,
    layouts: Layouts,
    /// The service to replace and its sessions.
    end: Vec<String>,
}

impl Handover {
    pub(crate) fn read(file: PathBuf, end: Vec<String>) -> Result<Self> {
        let layouts = Layouts::own(&fs::read(&file)?)?;
        Ok(Self { file, layouts, end })
    }

    pub(crate) fn placement(&self) -> Option<crate::platform::window::Placement> {
        self.layouts.placement()
    }

    /// Wait for the other process and replace the service. The second value
    /// says why the old service is still there.
    async fn receive(mut self, socket: &str, bin: &Path) -> Result<(Layouts, Option<String>)> {
        std::io::stdout().write_all(READY)?;
        std::io::stdout().flush()?;
        let input = aside(|| {
            let mut input = Vec::new();
            std::io::stdin().read_to_end(&mut input).map(|_| input)
        });
        if input.await.context("The other window ended.")?? != GO {
            // It stays open and has shown the reason.
            std::process::exit(0);
        }
        self.layouts = Layouts::own(&fs::read(&self.file)?)?;
        let mut problem = None;
        if !self.end.is_empty() {
            let mut command = Command::new(bin.join(program_name("gladterm")));
            command
                .arg("--internal-restart-service")
                .arg(socket)
                .args(&self.end)
                .stdin(Stdio::null());
            // The next service must not take these for its shells.
            for name in [
                "GLADTERM_LAUNCHERS",
                "GLADTERM_WINDOW_STARTUP",
                "GLADTERM_WINDOW",
                "GLADTERM_SESSION",
                "GLADTERM_SOCKET",
            ] {
                command.env_remove(name);
            }
            let output = aside(move || without_console(&mut command).output())
                .await
                .context("No result")??;
            if !output.status.success() {
                let text = String::from_utf8_lossy(&output.stderr);
                problem = Some(text.trim().to_owned());
            }
        }
        // The service notices the end of the other process on its own.
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let list = wire::SessionList::brief(socket).await?;
            if !self.layouts.held(&list) {
                break;
            }
            ensure!(
                Instant::now() < deadline,
                "The other window still controls its sessions."
            );
            async_io::Timer::after(Duration::from_millis(20)).await;
        }
        Ok((self.layouts, problem))
    }
}

impl Tabs {
    pub(crate) fn restarted(
        path: String,
        project: PathBuf,
        handover: Handover,
        temporary: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut tabs = Self::blank(Route::Primary(path.clone()), project, temporary, w, cx);
        tabs.present(Panel::Busy, w, cx);
        let bin = tabs.launchers.clone().unwrap_or_default();
        let file = handover.file.clone();
        let received = cx.background_spawn(async move { handover.receive(&path, &bin).await });
        cx.spawn_in(w, async move |tabs, cx| {
            let result = async {
                let (layouts, problem) = received.await?;
                let wish = Wish {
                    dry_run: false,
                    only: None,
                    here: true,
                    replace: true,
                    focus: true,
                    finished: true,
                };
                let (first, others) = layouts.split();
                let open = tabs.update_in(cx, |tabs, w, cx| {
                    if matches!(tabs.panel, Some(Panel::Closing)) {
                        tabs.finish_pending(None, w, cx);
                        bail!("The window closed.");
                    }
                    tabs.panel = None;
                    tabs.restore_layouts(first, wish, w, cx)
                })??;
                open.await?;
                if let Some(others) = others {
                    let wish = Wish {
                        here: false,
                        replace: false,
                        focus: false,
                        ..wish
                    };
                    let open = tabs.update_in(cx, |tabs, w, cx| {
                        tabs.restore_layouts(others, wish, w, cx)
                    })??;
                    open.await?;
                }
                problem.map_or(Ok(()), |text| Err(anyhow::Error::msg(text)))
            }
            .await;
            let _ = tabs.update_in(cx, |tabs, w, cx| match result {
                Ok(()) => {
                    let _ = fs::remove_file(file);
                }
                Err(e) => {
                    let text = msg(
                        "The restart did not finish. {} If something is missing, run gladterm layout restore --file {}",
                        &[&format_args!("{e:#}"), &file.display()],
                    );
                    if tabs.groups.is_empty() && tabs.panel.is_none() {
                        tabs.show(w, cx);
                    }
                    tabs.show_message(text, cx);
                }
            });
        })
        .detach();
        tabs
    }

    /// Whether every window of this process can close without a loss.
    fn check_restart(&self, confirming: bool, cx: &App) -> Result<()> {
        ensure!(
            self.launchers.is_some() && self.primary.host().is_none(),
            "Only windows of the local service can restart. Close this one and open it again."
        );
        let others = self.other_windows(cx).map(|tabs| (tabs, false));
        for (tabs, confirming) in std::iter::once((self, confirming)).chain(others) {
            let pages = || tabs.pages.iter().map(|(_, page)| page.read(cx));
            ensure!(
                tabs.primary == self.primary && pages().all(|page| page.route == self.primary),
                tr("Close the tabs of other hosts first. A restart ends their connections.")
            );
            match tabs.drafts(cx) {
                0 => {}
                1 => bail!(tr("One pane has a local draft.")),
                count => bail!(msg("{} panes have local drafts.", &[&count])),
            }
            let views = || tabs.docks.panes.values().map(|pane| pane.view.read(cx));
            ensure!(
                views().all(|view| !view.editor_protected(cx)),
                tr("Save or discard your edits first.")
            );
            ensure!(
                tabs.can_move_view(cx)
                    && (confirming || tabs.dialog.is_none())
                    && views().all(|view| !view.busy() && !view.editor_saving())
                    && pages().all(|page| {
                        page.handoff.is_none()
                            && !matches!(page.mode, Mode::Review { .. } | Mode::Sending { .. })
                    })
                    && !tabs.replacing(cx),
                tr("Finish the current operation in the main window first.")
            );
        }
        let settings = SettingsWindow::find(cx);
        ensure!(
            !settings.is_some_and(|s| s.read(cx).is_ok_and(|s| s.editor.edited(cx))),
            tr("Save or discard your edits first.")
        );
        Ok(())
    }

    /// Continue with all windows of this process in the installed program.
    pub(super) fn restart_window(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<()>> {
        self.restart(None, w, cx)
    }

    fn restart(
        &mut self,
        ending: Option<Ending>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<()>> {
        let confirming = ending.is_some();
        let layouts = self
            .check_restart(confirming, cx)
            .and_then(|()| self.describe_layouts(true, true, w, cx));
        let temporary = self.temporary && self.other_windows(cx).all(|tabs| tabs.temporary);
        let mut command = Command::new(
            self.launchers
                .clone()
                .unwrap_or_default()
                .join(program_name("gladterm")),
        );
        command
            .arg("--internal-restart")
            .arg(self.primary.path())
            .arg("--project")
            .arg(&self.docks.project);
        cx.spawn_in(w, async move |tabs, cx| {
            let (layouts, _) = layouts?.await?;
            command.arg("--restart").arg(save(layouts)?);
            if temporary {
                command.arg("--temporary");
            }
            for value in ending.iter().flat_map(Ending::args) {
                command.arg("--end").arg(value);
            }
            let next = cx
                .background_spawn(Successor::start(command))
                .await
                .map_err(|e| {
                    anyhow::anyhow!(msg(
                        "The installed program did not start. This window stays open. {}",
                        &[&format_args!("{e:#}")]
                    ))
                })?;
            // The user could go on working while it started.
            let layouts =
                tabs.update_in(cx, |tabs, w, cx| tabs.describe_layouts(true, true, w, cx))??;
            save(layouts.await?.0)?;
            tabs.update_in(cx, |tabs, w, cx| {
                tabs.check_restart(confirming, cx)?;
                tabs.save_main_window(w, cx);
                next.take_over()?;
                leave(cx);
                Ok(())
            })?
        })
    }

    /// Another start can still use the normal file if the next program fails.
    fn save_main_window(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let mut saved = vec![self.save_workspace(w, cx)];
        let own = w.window_handle().window_id();
        for other in cx.windows().iter().filter(|other| other.window_id() != own) {
            if let Some(other) = other.downcast::<Self>() {
                saved.extend(other.update(cx, |tabs, w, cx| tabs.save_workspace(w, cx)));
            }
        }
        for e in saved.into_iter().filter_map(Result::err) {
            eprintln!("Cannot save the window layout. {e}");
        }
    }

    /// List what a new service ends and let the user decide.
    pub(super) fn ask_restart_service(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<()>> {
        let ready = self.check_restart(false, cx);
        let windows = std::iter::once(&*self)
            .chain(self.other_windows(cx))
            .collect::<Vec<_>>();
        let count = windows.len();
        let open: HashSet<_> = windows
            .iter()
            .flat_map(|tabs| &tabs.pages)
            .map(|(_, page)| page.read(cx).view.id)
            .collect();
        let socket = self.primary.path().to_owned();
        let resume = self.can_resume(cx);
        let found = cx.background_spawn(async move { find(&socket, &open, count).await });
        cx.spawn_in(w, async move |tabs, cx| {
            ready?;
            let Found {
                ending,
                lines,
                busy,
            } = found.await?;
            tabs.update_in(cx, |tabs, w, cx| {
                tabs.check_restart(false, cx)?;
                let mut text = tr("This ends every terminal of the local service, also those that other windows or devices use. Then the layout returns and shells start again in their folders.").to_owned();
                if resume {
                    text += "\n";
                    text += tr("Saved agent conversations continue when you open their tabs.");
                }
                if !lines.is_empty() {
                    text += &format!("\n\n{}", lines.join("\n"));
                }
                let warning = match busy {
                    0 => None,
                    1 => Some(
                        tr("A program may still be running. Unsaved work may be lost.").to_owned(),
                    ),
                    _ => Some(msg(
                        "Programs may still be running in {} sessions. Unsaved work may be lost.",
                        &[&busy],
                    )),
                };
                let prompt = Prompt::Confirm {
                    action: tr("Restart service"),
                    warning,
                };
                let main = cx.weak_entity();
                w.activate_window();
                Dialog::open(tr("Restart service"), text, prompt, w, cx, move |_, dialog, w, cx| {
                    let ending = Ending {
                        instance: ending.instance.clone(),
                        sessions: ending.sessions.clone(),
                    };
                    let work = main.update(cx, |tabs, cx| tabs.restart(Some(ending), w, cx))?;
                    cx.spawn(async move |cx| {
                        if let Err(e) = work.await {
                            cx.update(|cx| Dialog::finish(dialog, Err(format!("{e:#}")), cx));
                        }
                    })
                    .detach();
                    Ok(Outcome::Pending)
                });
                Ok(())
            })?
        })
    }
}

impl SettingsWindow {
    /// See whether an update needs a new service.
    pub(super) fn check_service(&self, cx: &mut Context<Self>) {
        let Some((bin, socket)) = self.main.read(cx).ok().and_then(|tabs| {
            let local = tabs.primary.host().is_none();
            let bin = tabs.launchers.clone().filter(|_| local)?;
            Some((bin, tabs.primary.path().to_owned()))
        }) else {
            return;
        };
        let check = cx.background_spawn(async move { outdated(bin, Path::new(&socket)) });
        cx.spawn(async move |settings, cx| {
            let outdated = check.await;
            let _ = settings.update(cx, |settings, cx| {
                settings.editor.outdated = outdated;
                cx.notify();
            });
        })
        .detach();
    }

    /// The main window asks or restarts, because this one can close.
    pub(super) fn restart(&self, service: bool, cx: &mut Context<Self>) {
        let main = self.main;
        cx.defer(move |cx| {
            let _ = main.update(cx, |tabs, w, cx| {
                let work = if service {
                    tabs.ask_restart_service(w, cx)
                } else {
                    tabs.restart_window(w, cx)
                };
                cx.spawn_in(w, async move |tabs, cx| {
                    if let Err(e) = work.await {
                        let _ = tabs.update_in(cx, |tabs, w, cx| {
                            w.activate_window();
                            tabs.show_message(format!("{e:#}"), cx);
                        });
                    }
                })
                .detach();
            });
        });
    }
}

/// Close all windows after the replies are out. The process ends with them.
fn leave(cx: &mut App) {
    cx.spawn(async |cx| {
        async_io::Timer::after(Duration::from_millis(200)).await;
        cx.update(|cx| {
            for window in cx.windows() {
                let _ = window.update(cx, |_, w, _| w.remove_window());
            }
        });
    })
    .detach();
}

struct Found {
    ending: Ending,
    lines: Vec<String>,
    /// Sessions in which a program may run.
    busy: usize,
}

/// `open` are the sessions in the `count` windows of this process.
async fn find(socket: &str, open: &HashSet<u64>, count: usize) -> Result<Found> {
    ensure!(
        gladterm_control::Client::windows()?.len() <= count,
        tr("Close the other GladTerm windows first.")
    );
    let mut list = wire::SessionList::brief(socket).await?;
    let (mut lines, mut hidden, mut busy) = (Vec::new(), Vec::new(), 0);
    let sessions: Vec<_> = list.entries.iter().map(|entry| entry.id).collect();
    for (i, id) in sessions.iter().enumerate() {
        let mut line = msg("Session {}", &[id]);
        if list.entries[i].exit.is_some() {
            line += &format!(" · {}", tr("Exited"));
        } else {
            let reply = list.check_idle(*id).await.ok();
            if !reply.as_ref().is_some_and(|reply| reply.idle_shell) {
                busy += 1;
                let target = reply.and_then(|reply| reply.target);
                let program = target.as_ref().map_or(tr("Status unknown"), |target| {
                    crate::chat::Harness::lookup(&target.program)
                        .map_or(target.program.as_str(), |harness| harness.title())
                });
                line += &format!(" · {program}");
            }
        }
        if let Some(folder) = &list.entries[i].directory {
            line += &format!(" · {folder}");
        }
        if open.contains(id) {
            lines.push(line);
        } else {
            hidden.push(line);
        }
    }
    if !hidden.is_empty() {
        lines.push(format!(
            "{} ({})",
            tr("Sessions without tabs"),
            hidden.len()
        ));
        lines.extend(hidden);
    }
    Ok(Found {
        ending: Ending {
            instance: list.instance,
            sessions,
        },
        lines,
        busy,
    })
}
