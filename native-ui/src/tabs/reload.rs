//! Apply settings files that an editor, agent or script changed to every
//! window. hosts.json needs no reload because its readers open it when used.
use super::{Tabs, palette::Bindings, preferences::Reload, settings_window::SettingsWindow};
use crate::{
    agents::{Agent, Kind},
    platform::files::{Inspect, MetadataExt, watch},
    plugin_paths::config_dir,
    theme::Preferences,
};
use futures_lite::future;
use gpui::{App, prelude::*};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    time::Duration,
};

const FILES: [&str; 4] = ["settings.json", "keys.json", "tui.json", "acp.json"];

/// The settings folder, its themes and on Linux the folders of linked files.
/// Editors replace files, so watching a file itself would lose it. The other
/// systems report whole trees, and a link can point into a home folder.
fn folders() -> HashSet<PathBuf> {
    let Ok(config) = config_dir() else {
        return HashSet::new();
    };
    let own = [config.clone(), config.join("themes")];
    let linked = FILES
        .into_iter()
        .filter(|_| cfg!(target_os = "linux"))
        .filter_map(|name| {
            let path = config.join(name).canonicalize().ok()?;
            // Files in the Nix store never change. Only the link does.
            Some(path.parent()?.to_owned()).filter(|dir| !dir.starts_with("/nix/store"))
        });
    own.iter()
        .filter_map(|dir| dir.canonicalize().ok())
        .chain(linked)
        .collect()
}

/// Whether nothing would report the return of a folder that is gone.
fn missing(watched: &HashSet<PathBuf>) -> bool {
    let dangling = |config: PathBuf| {
        FILES.iter().any(|name| {
            let path = config.join(name);
            path.is_symlink() && !path.exists()
        })
    };
    watched.is_empty() || config_dir().is_ok_and(dangling)
}

/// Which version of a file this is: number, size and time of the last change.
type Stamp = (u64, u64, i64, i64);

/// The files that count, through their links. Other files change nothing.
fn stamps() -> HashMap<PathBuf, Stamp> {
    let Ok(config) = config_dir() else {
        return HashMap::new();
    };
    let themes = std::fs::read_dir(config.join("themes"));
    let themes = themes.into_iter().flatten().flatten().map(|e| e.path());
    FILES
        .map(|name| config.join(name))
        .into_iter()
        .chain(themes)
        .filter_map(|path| {
            let info = path.info().ok()?;
            let stamp = (info.ino(), info.len(), info.mtime(), info.mtime_nsec());
            Some((path, stamp))
        })
        .collect()
}

struct Loaded {
    preferences: anyhow::Result<Option<Reload>>,
    keys: anyhow::Result<Option<Bindings>>,
    agents: [anyhow::Result<Option<Vec<Agent>>>; 2],
}

/// `shown` is an error from the start, to clear it once the file is correct.
pub(crate) fn watch_settings(mut shown: Option<String>, cx: &mut App) {
    cx.spawn(async move |cx| {
        let (paths, subscriptions) = async_channel::unbounded();
        let (updates, changes) = async_channel::bounded(1);
        let worker = cx.background_spawn(watch::monitor(subscriptions, updates));
        let mut watched = None;
        let mut known = cx.background_spawn(async { stamps() }).await;
        loop {
            let (next, missing) = cx
                .background_spawn(async {
                    let next = folders();
                    let missing = missing(&next);
                    (next, missing)
                })
                .await;
            if watched.as_ref() != Some(&next) {
                let _ = paths.try_send(next.clone());
                watched = Some(next);
            }
            let changed = async { changes.recv().await.is_ok() };
            let later = async {
                if !missing {
                    future::pending::<()>().await;
                }
                async_io::Timer::after(Duration::from_secs(5)).await;
                true
            };
            if !future::or(changed, later).await {
                break;
            }
            let now = cx.background_spawn(async { stamps() }).await;
            if now != known {
                let (current, open, os) = cx.update(|cx| {
                    (
                        cx.global::<Preferences>().clone(),
                        SettingsWindow::find(cx).is_some(),
                        cx.platform_info().os,
                    )
                });
                let (loaded, current, after) = cx
                    .background_spawn(async move {
                        let loaded = Loaded {
                            preferences: Reload::read(&current, open),
                            keys: Bindings::reread(os),
                            agents: Kind::ALL.map(Kind::reread),
                        };
                        (loaded, current, stamps())
                    })
                    .await;
                // A save during the read has its own change notification.
                if now == after && cx.update(|cx| *cx.global::<Preferences>() == current) {
                    known = now;
                    cx.update(|cx| apply(loaded, &mut shown, cx));
                }
            }
        }
        // The files still apply to the next start.
        if let Err(e) = worker.await {
            eprintln!("Cannot watch the settings folder: {e}");
        }
    })
    .detach();
}

/// Own saves already match the values in use, so nothing happens for them.
/// `shown` is the last problem, to report each one only once.
fn apply(loaded: Loaded, shown: &mut Option<String>, cx: &mut App) {
    let windows: Vec<_> = cx.windows();
    let mut windows: Vec<_> = windows
        .iter()
        .filter_map(|w| w.downcast::<Tabs>())
        .collect();
    let active = cx.active_window();
    windows.sort_by_key(|w| active.is_none_or(|active| active.window_id() != w.window_id()));
    let Some(window) = windows.first() else {
        return;
    };
    let _ = window.update(cx, |tabs, w, cx| {
        let agents = Kind::ALL
            .into_iter()
            .zip(loaded.agents)
            .map(|(kind, agents)| agents.map(|a| kind.reload(a)));
        let problems: Vec<_> = [
            loaded
                .preferences
                .and_then(|p| tabs.reload_preferences(p, w, cx)),
            loaded.keys.and_then(|keys| tabs.reload_keys(keys, w, cx)),
        ]
        .into_iter()
        .chain(agents)
        .filter_map(|result| Some(format!("{:#}", result.err()?)))
        .collect();
        let problem = (!problems.is_empty()).then(|| problems.join("\n"));
        if *shown == problem {
            return;
        }
        let old = std::mem::replace(shown, problem.clone());
        if let Some(problem) = problem {
            tabs.show_message(problem, cx);
        } else if let Some(old) = old {
            tabs.clear_message(&old, cx);
            for other in &windows[1..] {
                let _ = other.update(cx, |tabs, _, cx| tabs.clear_message(&old, cx));
            }
        }
    });
    if let Some(settings) = SettingsWindow::find(cx) {
        let _ = settings.update(cx, |s, w, cx| s.show_agents(w, cx));
    }
}
