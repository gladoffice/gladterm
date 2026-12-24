//! `gladterm update`
use super::{Answer, Order};
use crate::{
    i18n::msg,
    platform::install::Install,
    tabs::{Tabs, updates::instructions},
    theme::Preferences,
    update::{self, Updates},
};
use anyhow::Result;
use gladterm_control::commands::{
    Call, Code, Failure, Nothing, find,
    update::{Build, Checked, InWindow, NewRelease, Notes, Versions},
};
use gpui::{App, Context, Window};
use std::path::{Path, PathBuf};

const NONE: &str = "No newer release is known. Run update check.";

fn newer(cx: &App) -> Option<NewRelease> {
    let updates = cx.global::<Updates>();
    updates.newer().map(|release| NewRelease {
        version: release.version.to_string(),
        page: release.page(),
        dismissed: updates.dismissed(release),
    })
}

/// The package scripts name the commit. A development build leaves it out,
/// because it would compile the desktop again after every commit.
fn window() -> Build {
    Build {
        version: update::installed().to_string(),
        commit: option_env!("GLADTERM_BUILD_COMMIT")
            .filter(|commit| !commit.is_empty())
            .map(Into::into),
    }
}

/// Ask the program next to this window. An update replaces it on disk.
fn installed(bin: Option<PathBuf>) -> Option<Build> {
    let program = bin?.join(gladterm_control::program_name("gladterm"));
    let mut cmd = std::process::Command::new(program);
    gladterm_control::without_console(&mut cmd);
    let output = cmd
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    Some(Build::parse(std::str::from_utf8(&output.stdout).ok()?))
}

/// `None` if the running service is too old to know this command.
fn service(socket: &Path) -> Result<Option<Build>, Failure> {
    let mut call = Call::new(find("update service").unwrap());
    call.caller = None;
    let stream = gladterm_control::stream(socket)?;
    match gladterm_control::exchange(stream, &call, |_| Ok(())) {
        Ok(value) => serde_json::from_value(value)
            .map(Some)
            .map_err(|e| Failure::new(Code::Failed, e.to_string())),
        Err(failure) if failure.code == Code::Failed => Ok(None),
        Err(failure) => Err(failure),
    }
}

/// Whether the installed service is another one than the running service.
pub(in crate::tabs) fn outdated(bin: PathBuf, socket: &Path) -> Result<bool> {
    let installed = installed(Some(bin)).ok_or_else(|| {
        anyhow::anyhow!(msg(
            "The installed program did not start. This window stays open. {}",
            &[&"gladterm --version"]
        ))
    })?;
    // A service that cannot tell its version is older than this window.
    Ok(service(socket)?.is_none_or(|build| build.differs(&installed)))
}

impl Tabs {
    pub(super) fn update_command(
        &mut self,
        request: InWindow,
        _order: &Order,
        _w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        match request {
            InWindow::Status {} => {
                let window = window();
                let automatic = cx.global::<Preferences>().check_updates;
                let release = newer(cx);
                let bin = self.launchers.clone();
                let socket = self.primary.path().to_owned();
                Answer::background(
                    async move {
                        let installed = installed(bin);
                        let service = service(Path::new(&socket))?;
                        let builds = [Some(&window), installed.as_ref(), service.as_ref()];
                        let known: Vec<_> = builds.into_iter().flatten().collect();
                        let differ = known
                            .iter()
                            .enumerate()
                            .any(|(i, a)| known[i + 1..].iter().any(|b| a.differs(b)));
                        let differ = (differ || service.is_some()).then_some(differ);
                        Ok(Versions {
                            window,
                            installed,
                            service,
                            differ,
                            automatic,
                            release,
                        })
                    },
                    cx,
                )
            }
            InWindow::Check {} => {
                if cx.global::<Updates>().checking() {
                    return Err(Failure::new(
                        Code::Failed,
                        "Another check is running. Try again in a moment.",
                    )
                    .into());
                }
                let check = update::check(cx);
                let (done, result) = async_channel::bounded::<()>(1);
                // The check goes on if the caller ends. Settings shows its result.
                cx.spawn(async move |_, _| {
                    check.await;
                    drop(done);
                })
                .detach();
                Answer::later(
                    cx.spawn(async move |tabs, cx| {
                        let _ = result.recv().await;
                        tabs.update(cx, |_, cx| {
                            let updates = cx.global::<Updates>();
                            if updates.failed() {
                                anyhow::bail!(updates.message().unwrap_or_default());
                            }
                            Ok(Checked {
                                installed: update::installed().to_string(),
                                release: newer(cx),
                            })
                        })?
                    }),
                    cx,
                )
            }
            InWindow::Notes {} => {
                let updates = cx.global::<Updates>();
                let release = updates.newer().ok_or_else(|| Failure::missing(NONE))?;
                let version = release.version.to_string();
                let (instructions, command) = instructions(Install::detect(), &version);
                Answer::now(Notes {
                    page: release.page(),
                    notes: release.notes.clone(),
                    version,
                    instructions,
                    command,
                })
            }
            InWindow::Dismiss { version } => {
                let updates = cx.global::<Updates>();
                let release = updates.newer().ok_or_else(|| Failure::missing(NONE))?;
                // A check may have found another release in the meantime.
                if release.version.to_string() != version {
                    return Err(Failure::missing(format!(
                        "The newer release is {}, not {version}.",
                        release.version
                    ))
                    .into());
                }
                let version = release.version.clone();
                update::dismiss(version, cx);
                Answer::now(Nothing)
            }
        }
    }
}
