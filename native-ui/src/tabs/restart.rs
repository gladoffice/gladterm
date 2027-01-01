//! Continue in the installed program. The next process opens its window first
//! and says so. Only then does this one save its layout and close, so a program
//! that cannot start changes nothing. The next process waits for the end of
//! this one, which releases the sessions, and shows the layout again. It also
//! replaces the service if the user confirmed that.
use super::{
    Mode, Panel, Route, Tabs,
    control::{ask::confirm_restart, update::outdated},
    dialog::{Dialog, Outcome, Prompt},
    docks::Item,
    resume::within,
    settings_window::SettingsWindow,
    wire,
    workspace::{
        OpenPane,
        portable::{Layouts, Wish},
    },
};
use crate::{
    i18n::{msg, tr},
    platform::files,
};
use anyhow::{Context as _, Result, bail, ensure};
use futures_lite::future;
use gladterm_control::{
    commands::restart::seen, is_fixed_installation, program_name, spawn_service, without_console,
};
use gpui::{
    App, AppContext, AsyncApp, AsyncWindowContext, Context, FocusHandle, Global, Task, WeakEntity,
    Window, WindowHandle, WindowId,
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::{Duration, Instant},
};

const READY: &[u8] = b"ready\n";
const GO: &[u8] = b"go\n";
/// For installations where every version has its own folder.
const NO_KEYCHAIN: &str = "The GladTerm service was started outside the desktop, for example over SSH. Programs in its terminals cannot use the login keychain, so Claude Code or gh may appear signed out. When your sessions can end, restart the service in Settings → About & updates.";
const FIXED: &str = "This copy of GladTerm always starts the same version. Close its windows, then open the new version and restart the service there if needed.";
const START: Duration = Duration::from_secs(20);
/// Windows that take no input for a restart get it back after this time.
const HANDOVER: Duration = Duration::from_secs(10);

/// The service that the user agreed to end, with every session of it.
struct Ending {
    instance: String,
    sessions: Vec<u64>,
}

/// One restart at a time for all windows of this process.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum State {
    #[default]
    Idle,
    /// It looks at the sessions or waits for the answer of the user.
    Asking,
    Leaving,
}

impl Global for State {}

impl State {
    pub(super) fn get(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }

    fn set(self, cx: &mut App) {
        cx.set_global(self);
        cx.refresh_windows();
    }

    /// Refuse a second restart before anything of it starts.
    fn begin(self, cx: &mut App) -> Result<()> {
        ensure!(
            Self::get(cx) == Self::Idle,
            tr("Finish the current operation in the main window first.")
        );
        self.set(cx);
        Ok(())
    }
}

/// A new file for the layouts. A message can name the file of an earlier
/// restart, so that one stays.
fn layout_file() -> Result<PathBuf> {
    let dir = files::state_dir()?;
    let id = std::process::id();
    // A write that took too long can still end, so no other restart uses its name.
    static USED: AtomicUsize = AtomicUsize::new(0);
    let mut names =
        std::iter::repeat_with(|| USED.fetch_add(1, Ordering::Relaxed)).map(|n| match n {
            0 => dir.join(format!("restart-{id}.json")),
            _ => dir.join(format!("restart-{id}-{n}.json")),
        });
    Ok(names.find(|path| path.symlink_metadata().is_err()).unwrap())
}

async fn save(path: &Path, layouts: Layouts) -> Result<()> {
    let (path, data) = (path.to_owned(), serde_json::to_vec(&layouts.json()?)?);
    let written = aside(move || crate::theme::write(&path, &data, true)).await;
    written.unwrap_or_else(|| Err(anyhow::anyhow!("The write ended early.")))
}

/// Run something that blocks for long outside of the shared threads.
pub(super) async fn aside<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (send, result) = async_channel::bounded(1);
    thread::spawn(move || {
        let _ = send.send_blocking(work());
    });
    result.recv().await.ok()
}

async fn in_time<T>(work: impl Future<Output = Result<T>>) -> Result<T> {
    let result = within(HANDOVER, work).await;
    result.context("The service or the disk did not answer.")?
}

fn check_settings(cx: &App) -> Result<()> {
    ensure!(
        SettingsWindow::edited(cx).is_none(),
        tr("Save or discard your edits first.")
    );
    Ok(())
}

/// Take no input in any window, so that the next process shows what is here.
/// Returns what had the keyboard.
fn suspend(cx: &mut App) -> Vec<(WindowHandle<Tabs>, Option<FocusHandle>)> {
    let windows = cx.windows();
    let windows = windows.iter().filter_map(|w| w.downcast::<Tabs>());
    windows
        .filter_map(|window| {
            let focus = window.update(cx, |tabs, w, cx| {
                let focus = w.focused(cx);
                tabs.present(Panel::Busy, w, cx);
                focus
            });
            Some((window, focus.ok()?))
        })
        .collect()
}

/// The panes in the tabs of all windows.
fn open_panes(cx: &App) -> HashSet<(WindowId, OpenPane)> {
    let windows = cx.windows().into_iter();
    windows
        .filter_map(|w| {
            Some((
                w.window_id(),
                w.downcast::<Tabs>()?.read(cx).ok()?.panes(cx),
            ))
        })
        .flat_map(|(id, panes)| panes.into_iter().map(move |pane| (id, pane)))
        .collect()
}

/// Go on after a failure. A window that the user wanted to close closes now.
fn go_on(windows: Vec<(WindowHandle<Tabs>, Option<FocusHandle>)>, cx: &mut App) {
    for (window, focus) in windows {
        let _ = window.update(cx, |tabs, w, cx| {
            if tabs.waiting() {
                tabs.finish_pending(None, w, cx);
                if let Some(focus) = focus.filter(|_| tabs.panel.is_none()) {
                    w.focus(&focus, cx);
                }
            }
        });
    }
}

/// The caller can stop waiting at any time, for example with Ctrl+C. The work
/// goes on and resets the state.
fn detached(work: Task<Result<()>>, cx: &App) -> Task<Result<()>> {
    let (send, done) = async_channel::bounded(1);
    let executor = cx.foreground_executor();
    executor
        .spawn(async move {
            let _ = send.send(work.await).await;
        })
        .detach();
    executor.spawn(async move { done.recv().await? })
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
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            // It can need a moment to end, and a window must not wait for that.
            thread::spawn(move || child.wait());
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
            let list = wire::SessionList::brief(socket).await.map_err(|e| {
                // Without a service its own reason matters.
                match &problem {
                    Some(problem) => anyhow::anyhow!("{problem} ({e})"),
                    None => e.into(),
                }
            })?;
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
                    // Without this the window waits forever and cannot close.
                    if tabs.waiting() {
                        tabs.finish_pending(None, w, cx);
                    }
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
            ensure!(
                tabs.commit_messages(tabs.items(), cx).is_none(),
                "{} · {}",
                tr("Commit message"),
                tr("Save or discard your edits first.")
            );
            let views = || tabs.docks.panes.values().map(|pane| pane.view.read(cx));
            ensure!(
                views().all(|view| !view.editor_protected(cx))
                    && tabs.unsaved_hosts(tabs.items(), cx).is_empty(),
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
                    && !tabs.replacing(cx)
                    && !tabs.resume.starting(),
                tr("Finish the current operation in the main window first.")
            );
            ensure!(
                !tabs.items().any(|item| matches!(item, Item::Plugin(_))),
                tr("Close the plugin views first. A restart does not bring them back.")
            );
        }
        check_settings(cx)
    }

    /// Continue with all windows of this process in the installed program.
    pub(super) fn restart_window(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<()>> {
        let bin = self.launchers.as_deref().unwrap_or(Path::new(""));
        if is_fixed_installation(bin) {
            return Task::ready(Err(anyhow::Error::msg(tr(FIXED))));
        }
        if let Err(e) = State::Leaving.begin(cx) {
            return Task::ready(Err(e));
        }
        let work = self.hand_over(None, w, cx);
        let work = cx.spawn(async move |_, cx| {
            let result = work.await;
            if result.is_err() {
                cx.update(|cx| State::Idle.set(cx));
            }
            result
        });
        detached(work, cx)
    }

    /// Without a failure this process ends.
    fn hand_over(
        &mut self,
        confirmed: Option<Found>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<()>> {
        let confirming = confirmed.is_some();
        let layouts = self
            .check_restart(confirming, cx)
            .and_then(|()| self.describe_layouts(true, true, w, cx));
        let temporary = self.temporary && self.other_windows(cx).all(|tabs| tabs.temporary);
        let files_only = cx.has_global::<crate::MainWindow>();
        let no_plugins = !crate::packages::allowed(cx);
        let program = program_name("gladterm");
        let mut command = Command::new(self.launchers.clone().unwrap_or_default().join(program));
        command
            .arg("--internal-restart")
            .arg(self.primary.path())
            .arg("--project")
            .arg(&self.docks.project);
        cx.spawn_in(w, async move |tabs, cx| {
            let layouts = layouts?;
            let file = in_time(async {
                let file = aside(layout_file).await.context("No result")??;
                save(&file, layouts.await?.0).await?;
                Ok(file)
            })
            .await?;
            command.arg("--restart").arg(&file);
            if temporary {
                command.arg("--temporary");
            }
            if files_only {
                command.arg("--files");
            }
            if no_plugins {
                command.env(gladterm_control::NO_PLUGINS, "1");
            }
            for value in confirmed.iter().flat_map(Found::args) {
                command.arg("--end").arg(value);
            }
            let result = async {
                let next = cx
                    .background_spawn(Successor::start(command))
                    .await
                    .map_err(|e| {
                        anyhow::anyhow!(msg(
                            "The installed program did not start. This window stays open. {}",
                            &[&format_args!("{e:#}")]
                        ))
                    })?;
                // The user could go on working while it started, but not from here on.
                tabs.update_in(cx, |tabs, _, cx| tabs.check_restart(confirming, cx))??;
                // Not inside of an update of one window: each one saves the others.
                let app: &mut AsyncApp = cx;
                let windows = app.update(suspend);
                let saved = in_time(async {
                    let app: &mut AsyncApp = cx;
                    for write in app.update(save_windows) {
                        if let Err(e) = write.await {
                            eprintln!("Cannot save the window layout. {e}");
                        }
                    }
                    let app: &mut AsyncApp = cx;
                    let panes = app.update(|cx| open_panes(cx));
                    let layouts = tabs
                        .update_in(cx, |tabs, w, cx| tabs.describe_layouts(true, true, w, cx))??;
                    save(&file, layouts.await?.0).await?;
                    if let Some(found) = &confirmed {
                        ensure!(
                            Found::load(&tabs, 1, cx).await?.is_within(found),
                            tr("Another program runs now. Check the list again.")
                        );
                    }
                    Ok(panes)
                })
                .await;
                let app: &mut AsyncApp = cx;
                app.update(|cx| {
                    let result = saved
                        .and_then(|panes| {
                            // A command can open one that the layouts lack.
                            ensure!(
                                open_panes(cx).is_subset(&panes),
                                tr("Finish the current operation in the main window first.")
                            );
                            check_settings(cx)
                        })
                        .and_then(|()| next.take_over());
                    match &result {
                        Ok(()) => leave(cx),
                        Err(_) => go_on(windows, cx),
                    }
                    result
                })
            }
            .await;
            if result.is_err() {
                thread::spawn(move || fs::remove_file(file));
            }
            result
        })
    }

    /// List what a new service ends and let the user decide. `clicked` in this
    /// window opens a dialog. For a command a card appears that takes no focus.
    /// The task ends once the question is about to show.
    pub(super) fn ask_restart_service(
        &mut self,
        clicked: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<()>> {
        if let Err(e) = State::Asking.begin(cx) {
            return Task::ready(Err(e));
        }
        let ready = self.check_restart(false, cx);
        let bin = self.launchers.clone().unwrap_or_default();
        let resume = self.can_resume(cx);
        let work = cx.spawn_in(w, async move |tabs, cx| {
            let start = async {
                ready?;
                let found = Found::load(&tabs, 0, cx).await?;
                let socket = tabs.read_with(cx, |tabs, _| tabs.primary.path().to_owned())?;
                let folder = bin.clone();
                let check = cx
                    .background_spawn(async move { outdated(folder, Path::new(&socket)) })
                    .await?;
                let fixed = is_fixed_installation(&bin);
                ensure!(check || !fixed, tr(FIXED));
                anyhow::Ok((found, check))
            };
            match start.await {
                Ok((found, newer)) => {
                    cx.spawn(async move |cx| {
                        let result = ask(&tabs, found, newer, resume, clicked, cx).await;
                        // The window can be gone, but its process goes on.
                        let app: &mut AsyncApp = cx;
                        if result.is_ok() && app.update(|cx| State::get(cx) == State::Leaving) {
                            return;
                        }
                        app.update(|cx| State::Idle.set(cx));
                        if let Err(e) = result {
                            let _ =
                                tabs.update(cx, |tabs, cx| tabs.show_message(format!("{e:#}"), cx));
                        }
                    })
                    .detach();
                    Ok(())
                }
                Err(e) => {
                    let app: &mut AsyncApp = cx;
                    app.update(|cx| State::Idle.set(cx));
                    Err(e)
                }
            }
        });
        detached(work, cx)
    }

    fn restart_dialog(
        &self,
        text: String,
        warning: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> async_channel::Receiver<WeakEntity<Dialog>> {
        let (send, answer) = async_channel::unbounded();
        let action = tr("Restart service");
        let prompt = Prompt::Confirm { action, warning };
        w.activate_window();
        Dialog::open(action, text, prompt, w, cx, move |_, dialog, _, _| {
            let _ = send.try_send(dialog);
            Ok(Outcome::Pending)
        });
        answer
    }
}

/// Ask until the user cancels or the restart runs. The list appears again if
/// something started since the user saw it.
async fn ask(
    tabs: &WeakEntity<Tabs>,
    mut found: Found,
    newer: bool,
    resume: bool,
    clicked: bool,
    cx: &mut AsyncWindowContext,
) -> Result<()> {
    let mut changed = false;
    loop {
        let (detail, warning) = found.texts(newer, resume, changed);
        let list = found.lines.join("\n");
        let answers = if clicked {
            let text = format!("{detail}\n\n{list}");
            Some(tabs.update_in(cx, |tabs, w, cx| {
                tabs.check_restart(false, cx)?;
                anyhow::Ok(tabs.restart_dialog(text, warning, w, cx))
            })??)
        } else if confirm_restart(tabs, detail, warning, list, cx).await? {
            None
        } else {
            return Ok(());
        };
        // A failure shows in the dialog, which can try again.
        loop {
            let dialog = match &answers {
                Some(answers) => match answers.recv().await {
                    Ok(dialog) => Some(dialog),
                    Err(_) => return Ok(()),
                },
                None => None,
            };
            let step = async {
                let now = Found::load(tabs, 0, cx).await?;
                if !now.is_within(&found) {
                    return Ok(Some(now));
                }
                let work = tabs.update_in(cx, |tabs, w, cx| {
                    State::Leaving.set(cx);
                    tabs.hand_over(Some(now), w, cx)
                })?;
                work.await.map(|()| None)
            };
            let step = step.await;
            let app: &mut AsyncApp = cx;
            match (step, dialog) {
                (Ok(None), _) => return Ok(()),
                (Ok(Some(now)), dialog) => {
                    if let Some(dialog) = dialog {
                        app.update(|cx| Dialog::finish(dialog, Ok(()), cx));
                    }
                    found = now;
                    changed = true;
                    break;
                }
                (Err(e), Some(dialog)) => app.update(|cx| {
                    State::Asking.set(cx);
                    Dialog::finish(dialog, Err(format!("{e:#}")), cx);
                }),
                (Err(e), None) => return Err(e),
            }
        }
    }
}

/// Whether macOS refuses the login keychain to the programs of this service.
async fn lacks_keychain(socket: &str) -> bool {
    let list = crate::wire::SessionList::brief(socket).await;
    list.is_ok_and(|list| !list.desktop)
}

impl Tabs {
    /// Tell why programs seem signed out before the user looks for the reason.
    pub(super) fn check_keychain(&self, cx: &mut Context<Self>) {
        if !cfg!(target_os = "macos") || self.primary.host().is_some() || cx.windows().len() > 1 {
            return;
        }
        let socket = self.primary.path().to_owned();
        let check = cx.background_spawn(async move { lacks_keychain(&socket).await });
        cx.spawn(async move |tabs, cx| {
            if check.await {
                let _ = tabs.update(cx, |tabs, cx| tabs.show_message(tr(NO_KEYCHAIN).into(), cx));
            }
        })
        .detach();
    }
}

/// Another start can still use the normal file if the next program fails.
fn save_windows(cx: &mut App) -> Vec<Task<std::io::Result<()>>> {
    let windows = cx.windows();
    let windows = windows.iter().filter_map(|w| w.downcast::<Tabs>());
    windows
        .filter_map(|window| {
            let save = window.update(cx, |tabs, w, cx| tabs.save_closing(w, cx));
            save.ok()
        })
        .collect()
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
        let check = cx.background_spawn(async move {
            let fixed = is_fixed_installation(&bin);
            match outdated(bin, Path::new(&socket)) {
                _ if cfg!(target_os = "macos")
                    && future::block_on(lacks_keychain(&socket)) =>
                {
                    Some(NO_KEYCHAIN)
                }
                Ok(true) => Some("The running service is not the installed version. Restart it to use the update."),
                _ if fixed => Some(FIXED),
                _ => None,
            }
        });
        cx.spawn(async move |settings, cx| {
            let note = check.await;
            let _ = settings.update(cx, |settings, cx| {
                settings.editor.service_note = note;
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
                    tabs.ask_restart_service(true, w, cx)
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
/// Their views end now, so nobody types into them after the last check.
fn leave(cx: &mut App) {
    for window in cx.windows() {
        let _ = window.update(cx, |_, w, cx| super::child_window::blank(w, cx));
    }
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

/// The sessions of the service at one moment.
struct Found {
    ending: Ending,
    lines: Vec<String>,
    /// Sessions in which a program may run, and its name if known. Its process
    /// can change all the time, for example in a loop.
    busy: HashMap<u64, Option<String>>,
}

impl Found {
    /// `starting` counts the windows of the next process.
    async fn load(
        tabs: &WeakEntity<Tabs>,
        starting: usize,
        cx: &mut AsyncWindowContext,
    ) -> Result<Self> {
        let (socket, open, count) = tabs.read_with(cx, |tabs, cx| {
            let windows: Vec<_> = std::iter::once(tabs)
                .chain(tabs.other_windows(cx))
                .collect();
            let pages = windows.iter().flat_map(|tabs| &tabs.pages);
            let open = pages.map(|(_, page)| page.read(cx).view.id).collect();
            (
                tabs.primary.path().to_owned(),
                open,
                windows.len() + starting,
            )
        })?;
        cx.background_spawn(async move { find(&socket, &open, count).await })
            .await
    }

    /// The command that ends the service compares them once more.
    fn args(&self) -> Vec<String> {
        let program = |id| self.busy.get(id).map(Option::as_deref);
        let sessions = self.ending.sessions.iter();
        let sessions = sessions.map(|id| seen(*id, program(id)));
        std::iter::once(self.ending.instance.clone())
            .chain(sessions)
            .collect()
    }

    /// Whether the user saw everything that this would end.
    fn is_within(&self, seen: &Self) -> bool {
        self.ending.instance == seen.ending.instance
            && self
                .ending
                .sessions
                .iter()
                .all(|id| seen.ending.sessions.contains(id))
            && self
                .busy
                .iter()
                .all(|(id, program)| seen.busy.get(id) == Some(program))
    }

    /// The explanation and the warning.
    fn texts(&self, newer: bool, resume: bool, changed: bool) -> (String, Option<String>) {
        let mut text = tr("This ends every terminal of the local service, also those that other windows or devices use. Then the layout returns and shells start again in their folders.").to_owned();
        for (show, more) in [
            (
                resume,
                "Saved agent conversations continue when you open their tabs.",
            ),
            (
                !newer,
                "The service already is the installed version. A restart does not change it.",
            ),
        ] {
            if show {
                text += "\n";
                text += tr(more);
            }
        }
        if changed {
            text = format!(
                "{}\n{text}",
                tr("Another program runs now. Check the list again.")
            );
        }
        let warning = match self.busy.len() {
            0 => None,
            1 => Some(tr("A program may still be running. Unsaved work may be lost.").to_owned()),
            count => Some(msg(
                "Programs may still be running in {} sessions. Unsaved work may be lost.",
                &[&count],
            )),
        };
        (text, warning)
    }
}

/// `open` are the sessions in the windows of this process. Other processes have
/// windows if there are more than `count`.
async fn find(socket: &str, open: &HashSet<u64>, count: usize) -> Result<Found> {
    ensure!(
        gladterm_control::Client::windows()?.len() <= count,
        tr("Close the other GladTerm windows first.")
    );
    let mut list = wire::SessionList::named(socket).await?;
    let (mut lines, mut hidden, mut busy) = (Vec::new(), Vec::new(), HashMap::new());
    let sessions: Vec<_> = list.entries.iter().map(|entry| entry.id).collect();
    for (i, id) in sessions.iter().enumerate() {
        // The whole folder comes at the end.
        let name = list.entries[i].name.as_deref();
        let mut line = super::session_name(*id, name, None);
        if list.entries[i].exit.is_some() {
            line += &format!(" · {}", tr("Exited"));
        } else {
            let reply = list.check_idle(*id).await.ok();
            if !reply.as_ref().is_some_and(|reply| reply.idle_shell) {
                let target = reply.and_then(|reply| reply.target);
                let program = target.map(|target| target.program);
                let name = program.as_deref().map_or(tr("Status unknown"), |program| {
                    crate::chat::Harness::lookup(program).map_or(program, |harness| harness.title())
                });
                line += &format!(" · {name}");
                busy.insert(*id, program);
            }
        }
        if let Some(folder) = list.entries[i].folder() {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_user_saw_can_end() {
        let found = |instance: &str, sessions: &[u64], busy: &[(u64, &str)]| Found {
            ending: Ending {
                instance: instance.into(),
                sessions: sessions.to_vec(),
            },
            lines: vec![],
            busy: busy
                .iter()
                .map(|(id, program)| (*id, Some((*program).into())))
                .collect(),
        };
        let seen = found("a", &[1, 2], &[(2, "sleep")]);
        assert_eq!(seen.args(), ["a", "1-idle-shell", "2-sleep"]);
        assert!(found("a", &[1, 2], &[(2, "sleep")]).is_within(&seen));
        assert!(found("a", &[1], &[]).is_within(&seen));
        // A new session, another service, a program that started and one that
        // followed another.
        assert!(!found("a", &[1, 2, 3], &[(2, "sleep")]).is_within(&seen));
        assert!(!found("b", &[1, 2], &[(2, "sleep")]).is_within(&seen));
        assert!(!found("a", &[1, 2], &[(1, "vim"), (2, "sleep")]).is_within(&seen));
        assert!(!found("a", &[1, 2], &[(2, "vim")]).is_within(&seen));
    }
}
