//! `gladterm plugin`
use super::{Answer, Order};
use crate::{
    dock_plugin::{self, PluginView, Row},
    i18n::msg,
    packages,
    platform::files,
    plugin_paths,
    plugins::{self, Review},
    tabs::{Quiet, Tabs, layout::Group, settings_window::SettingsWindow},
    theme::Preferences,
};
use anyhow::{Context as _, Result, anyhow};
use gladterm_control::{
    commands::{
        Failure, FilePath, Nothing,
        plugin::{
            Folder, InWindow, ScriptInfo, ScriptKind, ScriptList, ScriptPane, ViewPage, ViewRow,
        },
    },
    permission::Level,
};
use gpui::{App, AppContext, Context, Entity, Task, Window};
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
};

const EVENTS: &str = "window-events";

fn folder(kind: ScriptKind) -> io::Result<PathBuf> {
    let config = plugin_paths::config_dir()?;
    Ok(match kind {
        ScriptKind::View => config.join("views"),
        ScriptKind::Adapter | ScriptKind::Plugin => plugin_paths::directory()?,
        ScriptKind::Hook => config.join("chat-hooks"),
        ScriptKind::WindowEvents | ScriptKind::Window | ScriptKind::Startup => config,
    })
}

/// The name of an adapter as in `gladterm run NAME`.
fn adapter_name(path: &str) -> Option<&str> {
    Path::new(path)
        .file_name()?
        .to_str()?
        .strip_suffix(".chat.lua")
}

/// Chat loads these in the order of their names.
fn hooks() -> Result<Vec<PathBuf>> {
    let dir = folder(ScriptKind::Hook)?;
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e).with_context(|| format!("Cannot list {}", dir.display())),
    };
    let mut files = entries
        .map(|entry| Ok(entry?.path()))
        .collect::<io::Result<Vec<_>>>()?;
    files.retain(|path| path.extension().is_some_and(|ext| ext == "lua"));
    files.sort();
    Ok(files)
}

/// What the window knows about running scripts.
struct Running {
    /// Views by name, with the error of a stopped one.
    views: HashMap<String, Option<String>>,
    adapters: HashSet<String>,
    events: Option<Option<String>>,
    /// Plugins in folders that are on. The others are off.
    packages: HashMap<String, packages::State>,
    /// GLADTERM_NO_STARTUP turns the scripts of windows off.
    off: bool,
}

impl Running {
    /// Read the folders. Discovery never runs a script.
    fn list(self) -> Result<ScriptList> {
        let info = |kind, name: &str, file: &Path, state: &str, error| ScriptInfo {
            name: name.into(),
            kind,
            state: state.into(),
            error,
            file: file.to_string_lossy().into_owned(),
        };
        let mut scripts = Vec::new();
        for (name, path) in dock_plugin::discover()? {
            let (state, error) = match self.views.get(&name) {
                None => ("installed", None),
                Some(None) => ("open", None),
                Some(error) => ("failed", error.clone()),
            };
            scripts.push(info(ScriptKind::View, &name, &path, state, error));
        }
        // GladTerm alpha.1 refuses the whole list for a kind that it does not know.
        let mut folders = Vec::new();
        let on: Vec<_> = self.packages.keys().cloned().collect();
        for (id, package) in packages::discover(&on)? {
            use packages::State;
            let (state, error) = match self.packages.get(&id) {
                None | Some(State::Off) => ("off", package.err()),
                Some(State::Waiting) => match package.err() {
                    None => ("installed", None),
                    error => ("failed", error),
                },
                Some(State::Running) => ("running", None),
                Some(State::Failed(error)) => ("failed", Some(error.clone())),
            };
            let file = folder(ScriptKind::Plugin)?.join(&id).join("main.lua");
            folders.push(info(ScriptKind::Plugin, &id, &file, state, error));
        }
        for (_, path) in plugins::installed()? {
            let state = if self.adapters.contains(&path) {
                "open"
            } else {
                "installed"
            };
            let name = adapter_name(&path).unwrap_or(&path);
            scripts.push(info(
                ScriptKind::Adapter,
                name,
                Path::new(&path),
                state,
                None,
            ));
        }
        for path in hooks()? {
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            // Chat refuses a folder with a link in it.
            let error = (!path.symlink_metadata()?.is_file())
                .then(|| "Use a regular file. Chat does not start with a link here.".into());
            let state = if error.is_some() {
                "failed"
            } else {
                "installed"
            };
            scripts.push(info(ScriptKind::Hook, &name, &path, state, error));
        }
        for (kind, name) in [
            (ScriptKind::WindowEvents, EVENTS),
            (ScriptKind::Window, "window"),
            (ScriptKind::Startup, "startup"),
        ] {
            let path = folder(kind)?.join(format!("{name}.lua"));
            if !path.is_file() {
                continue;
            }
            let (state, error) = match (&self.events, kind) {
                // The service runs this one. Its environment can differ.
                (_, ScriptKind::Startup) => ("installed", None),
                _ if self.off => ("off", None),
                (Some(None), ScriptKind::WindowEvents) => ("running", None),
                (Some(error), ScriptKind::WindowEvents) => ("failed", error.clone()),
                _ => ("installed", None),
            };
            scripts.push(info(kind, name, &path, state, error));
        }
        Ok(ScriptList { scripts, folders })
    }
}

fn rows(rows: &[Row]) -> ViewPage {
    let row = |row: &Row| {
        let (kind, text, button) = match row {
            Row::Heading(text) => ("heading", text, None),
            Row::Text(text) => ("text", text, None),
            Row::Copy(text) => ("copy", text, None),
            Row::Button { text, id } => ("button", text, Some(id.clone())),
        };
        ViewRow {
            kind: kind.into(),
            text: text.to_string(),
            button,
        }
    };
    ViewPage {
        rows: rows.iter().map(row).collect(),
    }
}

fn stopped(error: &str) -> anyhow::Error {
    anyhow!("The view stopped. Use plugin reload. {error}")
}

/// The rows once Lua has finished, or its error.
fn settled(view: &Entity<PluginView>, cx: &mut Context<Tabs>) -> Task<Result<ViewPage>> {
    let (tx, changes) = async_channel::bounded(1);
    let changed = cx.observe(view, move |_, _, _| {
        let _ = tx.try_send(());
    });
    let view = view.downgrade();
    cx.spawn(async move |_, cx| {
        let _changed = changed;
        let closed = || Failure::missing("The view was closed.");
        loop {
            let page = view
                .read_with(cx, |view, _| {
                    view.page()
                        .map(|page| page.map(rows).map_err(str::to_owned))
                })
                .map_err(|_| closed())?;
            if let Some(page) = page {
                return page.map_err(|e| stopped(&e));
            }
            changes.recv().await.map_err(|_| closed())?;
        }
    })
}

impl Tabs {
    pub(super) fn plugin_command(
        &mut self,
        request: InWindow,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        match request {
            InWindow::Status {} => {
                let running = self.running_scripts(cx);
                Answer::background(async move { running.list() }, cx)
            }
            InWindow::Open { name } => self.open_script(name, order, w, cx),
            InWindow::Show { name } => Answer::later(settled(self.view(&name)?, cx), cx),
            // A press from here could run a command with the rights of the plugin.
            InWindow::Press { name, .. }
                if !self.docks.plugins.contains_key(&name)
                    && cx.global::<Preferences>().enabled_plugins.contains(&name) =>
            {
                Err(Failure::denied(format!(
                    "Only the user presses the buttons of {name}, in the window."
                ))
                .into())
            }
            InWindow::Press { name, button } => {
                let view = self.view(&name)?.clone();
                view.update(cx, |view, cx| {
                    let page = view
                        .page()
                        .ok_or_else(|| anyhow!("The view is still working. Try again."))?
                        .map_err(stopped)?;
                    let known = page
                        .iter()
                        .any(|row| matches!(row, Row::Button { id, .. } if *id == button));
                    if !known {
                        return Err(Failure::missing(format!(
                            "No button {button:?} in {name}. See plugin show."
                        ))
                        .into());
                    }
                    view.press(button, cx);
                    Ok::<_, anyhow::Error>(())
                })?;
                Answer::later(settled(&view, cx), cx)
            }
            InWindow::Reload { name } if name == EVENTS => {
                if !folder(ScriptKind::WindowEvents)?
                    .join("window-events.lua")
                    .is_file()
                {
                    return Err(Failure::missing(
                        "No window-events.lua. See plugin folder window-events.",
                    )
                    .into());
                }
                self.load_window_events("window-config-reloaded", w, cx);
                self.title(w, cx);
                Answer::now(Nothing)
            }
            InWindow::Reload { name }
                if !self.docks.plugins.contains_key(&name)
                    && packages::state(&name, cx).is_some_and(|s| s != packages::State::Off) =>
            {
                packages::reload(&name, cx);
                Answer::now(Nothing)
            }
            InWindow::Reload { name } => {
                let view = self.view(&name)?.clone();
                view.update(cx, PluginView::reload);
                let page = settled(&view, cx);
                Answer::later(cx.spawn(async move |_, _| page.await.map(|_| Nothing)), cx)
            }
            InWindow::Off { name } => {
                let on = &cx.global::<Preferences>().enabled_plugins;
                if let Some(name) = name.as_ref().filter(|name| !on.contains(name)) {
                    return Err(Failure::missing(format!(
                        "No plugin {name:?} is on. See plugin status."
                    ))
                    .into());
                }
                let off = self.turn_off_plugins(name, w, cx);
                Answer::later(cx.spawn(async move |_, _| off.await.map(|()| Nothing)), cx)
            }
            InWindow::Update { file, yes } => update(file, yes, order, w, cx),
            InWindow::Folder { kind, open } => {
                let path = folder(kind.unwrap_or(ScriptKind::Adapter))?;
                let reply = Folder {
                    folder: path.to_string_lossy().into_owned(),
                };
                if !open {
                    return Answer::now(reply);
                }
                // It starts a program, like file launch.
                let permit = self.permit(order, Level::Input, None, w, cx)?;
                let work = cx.spawn(async move |_, cx| {
                    permit.await?;
                    cx.update(|cx| {
                        files::create_private_dir(&path)?;
                        cx.open_with_system(&path);
                        Ok(reply)
                    })
                });
                Answer::later(work, cx)
            }
        }
    }

    fn running_scripts(&self, cx: &App) -> Running {
        let views = self.docks.plugins.iter().map(|(name, view)| {
            let error = view.read(cx).page().and_then(Result::err);
            (name.clone(), error.map(str::to_owned))
        });
        let adapters = self.pages.iter().filter_map(|(_, page)| {
            let feed = page.read(cx).feed.as_ref()?;
            Some(feed.plugin.clone())
        });
        let on = cx.global::<Preferences>().enabled_plugins.iter();
        let packages = on.map(|id| {
            // Without plugins in this process the switch is still on.
            let state = packages::state(id, cx).unwrap_or(packages::State::Off);
            (id.clone(), state)
        });
        Running {
            packages: packages.collect(),
            views: views.collect(),
            adapters: adapters.collect(),
            events: self.events.as_ref().map(|events| events.error.clone()),
            off: std::env::var_os("GLADTERM_NO_STARTUP").is_some_and(|s| s == "1"),
        }
    }

    /// Save a switch without letting the window wait for the disk. Two of them
    /// keep their order, and quitting waits for them. The same edit then applies
    /// to the settings in use and to an open Settings window. It can be there
    /// already, because this window also watches the file.
    pub(in crate::tabs) fn change_plugins(
        &mut self,
        edit: impl Fn(&mut Preferences) + Send + 'static,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<()>> {
        let in_use = cx.global::<Preferences>().clone();
        let save = files::after_others(move || {
            let saved = Preferences::change(&Preferences::path()?, in_use, &edit);
            saved.map_err(|e| {
                anyhow!(msg(
                    "Check write access to gladterm/settings.json. {}",
                    &[&format_args!("{e:#}")]
                ))
            })?;
            anyhow::Ok(edit)
        });
        cx.spawn_in(w, async move |tabs, cx| {
            let edit = save.await??;
            tabs.update_in(cx, |tabs, w, cx| {
                let mut options = cx.global::<Preferences>().clone();
                edit(&mut options);
                tabs.apply_preferences(options, w, cx);
                if let Some(open) = SettingsWindow::find(cx) {
                    // It can only fail if the window closed. Then it needs no update.
                    let _ = open.update(cx, |settings, _, cx| {
                        settings.editor.follow(&edit);
                        cx.notify();
                    });
                }
            })
        })
    }

    /// Without a name this turns off all of them. They also stop if the settings
    /// cannot be saved.
    pub(in crate::tabs) fn turn_off_plugins(
        &mut self,
        name: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<()>> {
        packages::stop(name.as_deref(), cx);
        let edit = move |p: &mut Preferences| {
            p.enabled_plugins
                .retain(|other| name.as_ref().is_some_and(|name| name != other));
        };
        self.change_plugins(edit, w, cx)
    }

    pub(in crate::tabs) fn switch_plugin(
        &mut self,
        name: String,
        on: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<()>> {
        if !on {
            return self.turn_off_plugins(Some(name), w, cx);
        }
        let edit = move |p: &mut Preferences| {
            if !p.enabled_plugins.contains(&name) {
                p.enabled_plugins.push(name.clone());
                // Someone can have put another folder there meanwhile.
                p.forget_plugin(&name);
            }
        };
        self.change_plugins(edit, w, cx)
    }

    fn view(&self, name: &str) -> Result<&Entity<PluginView>, Failure> {
        self.docks.plugins.get(name).ok_or_else(|| {
            Failure::missing(format!(
                "No open view {name:?}. See plugin status and plugin open."
            ))
        })
    }

    fn open_script(
        &self,
        name: String,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let focus = order.focus;
        let origin = order.launch.clone();
        let docked = packages::docked(cx).contains(&name);
        let found = {
            let name = name.clone();
            cx.background_executor().spawn(async move {
                let view = dock_plugin::discover()?
                    .into_iter()
                    .find(|(view, _)| *view == name);
                let adapter = plugins::installed()?
                    .into_iter()
                    .map(|(_, path)| path)
                    .find(|path| adapter_name(path) == Some(&name));
                match (view, adapter) {
                    (Some((_, path)), None) => Ok(Err(Some(path))),
                    (None, None) if docked => Ok(Err(None)),
                    (None, Some(reader)) => Ok(Ok(reader)),
                    (Some(_), Some(_)) => Err(anyhow!(
                        "A view and an adapter are called {name}. Rename one of the files."
                    )),
                    (None, None) => Err(Failure::missing(format!(
                        "No view or adapter {name:?}. See plugin status."
                    ))
                    .into()),
                }
            })
        };
        let work = cx.spawn_in(w, async move |tabs, cx| {
            let reader = match found.await? {
                Ok(reader) => reader,
                Err(path) => {
                    let page = tabs.update_in(cx, |tabs, w, cx| {
                        tabs.show_script(name, path, focus, w, cx)
                    })??;
                    // An error in the script is the result.
                    if let Some(page) = page {
                        page.await?;
                    }
                    return Ok(ScriptPane {
                        pane: None,
                        session: None,
                    });
                }
            };
            let start = tabs.update_in(cx, |tabs, w, cx| {
                anyhow::ensure!(
                    tabs.launchers.is_some() && origin.route.host().is_none(),
                    "An adapter needs a local terminal. Select a local tab first."
                );
                let quiet = Quiet {
                    origin: Some(origin),
                    adapter: Some(reader),
                    ..Default::default()
                };
                Ok::<_, anyhow::Error>(tabs.start_quietly(quiet, w, cx))
            })??;
            let (route, session) = start.await?;
            tabs.update_in(cx, |tabs, w, cx| {
                let pane = tabs.insert_quietly(route, session, w, cx);
                tabs.add_tab_quietly(Group::new(pane), None, focus, w, cx);
                let client = tabs.terminal_in(pane).unwrap();
                ScriptPane {
                    pane: Some(pane),
                    session: Some(client.read(cx).view.id),
                }
            })
        });
        Answer::later(Self::settle(work, cx), cx)
    }

    fn show_script(
        &mut self,
        name: String,
        path: Option<PathBuf>,
        focus: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<Task<Result<ViewPage>>>> {
        self.ready_for_command(cx)?;
        let package = path.is_none();
        if focus {
            self.open_plugin_view(name.clone(), path, w, cx);
            w.activate_window();
        } else if !self.docks.plugins.contains_key(&name) {
            let name = name.clone();
            self.keep_keyboard(w, cx, |tabs, w, cx| {
                tabs.open_plugin_view(name, path, w, cx);
            });
        }
        if package {
            return Ok(None);
        }
        Ok(Some(settled(self.view(&name)?, cx)))
    }
}

/// Install over an existing adapter, with the checks of the Plugins page.
fn update(
    file: FilePath,
    yes: bool,
    order: &Order,
    w: &mut Window,
    cx: &mut Context<Tabs>,
) -> Result<Answer> {
    let review = cx.background_spawn(async move { review(file, yes) });
    let order = order.clone();
    let work = cx.spawn_in(w, async move |tabs, cx| {
        // The file can change while the question is open. Install what was read.
        let review = review.await?;
        tabs.update_in(cx, |tabs, w, cx| {
            tabs.permit(&order, Level::Manage, None, w, cx)
        })??
        .await?;
        cx.background_spawn(async move { review.save() }).await?;
        Ok(Nothing)
    });
    Answer::later(work, cx)
}

fn review(file: FilePath, yes: bool) -> Result<Review> {
    if std::path::Path::new(&file.0).is_dir() {
        return Err(Failure::usage(
            "To update a folder, open Plugins and use Paste path to review the changes.",
        )
        .into());
    }
    let review = Review::open(file.0)?;
    let name = review.dest.file_name().unwrap().to_string_lossy();
    let Some(previous) = &review.previous else {
        return Err(Failure::missing(format!(
            "{name} is not installed. Use gladterm plugin install FILE."
        ))
        .into());
    };
    if !yes {
        return Err(Failure::usage(format!(
            "This replaces {name} ({} lines) with {} lines. It can start programs with your rights. Compare the files, then add --yes.",
            previous.lines().count(),
            review.next.lines().count()
        ))
        .into());
    }
    Ok(review)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adapters_have_the_name_that_run_takes() {
        assert_eq!(adapter_name("/c/plugins/length.chat.lua"), Some("length"));
        assert_eq!(adapter_name("/c/plugins/length.lua"), None);
    }

    #[test]
    fn rows_keep_their_kind_and_button() {
        let page = rows(&[
            Row::Copy("git status".into()),
            Row::Button {
                text: "Undo".into(),
                id: "check".into(),
            },
        ]);
        assert_eq!(page.rows[0].kind, "copy");
        assert_eq!(page.rows[0].button, None);
        assert_eq!(page.rows[1].button.as_deref(), Some("check"));
    }
}
