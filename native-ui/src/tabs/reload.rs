//! Apply settings files that an editor, agent or script changed to every
//! window. hosts.json needs no reload because its readers open it when used.
use super::{Tabs, settings_window::SettingsWindow};
use crate::{agents, platform::files::watch, plugin_paths::config_dir};
use gpui::{App, prelude::*};
use std::{collections::HashSet, path::PathBuf};

/// The settings folder, its themes and the folders of linked files. Editors
/// replace files, so watching a file itself would lose it.
fn folders() -> HashSet<PathBuf> {
    let Ok(config) = config_dir() else {
        return HashSet::new();
    };
    let files = ["settings.json", "keys.json", "acp.json"]
        .into_iter()
        .filter_map(|name| {
            let path = config.join(name).canonicalize().ok()?;
            Some(path.parent()?.to_owned())
        });
    let own = [config.clone(), config.join("themes")];
    own.iter()
        .filter_map(|dir| dir.canonicalize().ok())
        .chain(files)
        .collect()
}

pub(crate) fn watch_settings(cx: &mut App) {
    cx.spawn(async |cx| {
        let (paths, subscriptions) = async_channel::unbounded();
        let (updates, changes) = async_channel::bounded(1);
        let worker = cx.background_spawn(watch::monitor(subscriptions, updates));
        let mut watched = None;
        let mut shown = None;
        loop {
            let next = cx.background_spawn(async { folders() }).await;
            // The first answer only confirms the subscription.
            let first = watched.is_none();
            if watched.as_ref() != Some(&next) {
                let _ = paths.try_send(next.clone());
                watched = Some(next);
            }
            if changes.recv().await.is_err() {
                break;
            }
            if !first {
                cx.update(|cx| apply(&mut shown, cx));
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
fn apply(shown: &mut Option<String>, cx: &mut App) {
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
        let problems: Vec<_> = [
            tabs.reload_preferences(w, cx),
            tabs.reload_keys(w, cx),
            agents::reload(),
        ]
        .into_iter()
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
