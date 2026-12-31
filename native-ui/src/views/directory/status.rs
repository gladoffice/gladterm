//! Update Git decorations separately from directory enumeration, so a slow
//! repository never holds up a folder opening or a keyboard selection.
use crate::{
    platform::process,
    theme::{Color, UiColors},
    views::{Views, data::git::status, editor_views, files_views, git_views},
};
use gpui::{App, AppContext, Context, Div, Task, div, prelude::*, rgb};
use std::{
    path::Path,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(in crate::views) struct Status {
    pub(in crate::views) snapshot: status::Snapshot,
    task: Option<Task<()>>,
    // Files changed since the running query started.
    dirty: bool,
}

impl Status {
    pub(in crate::views) fn badge(&self, path: &Path, ui: UiColors) -> Option<Div> {
        let mark = self.snapshot.paths.get(path)?;
        let green = if Color(ui.panel).is_light() {
            0x107448
        } else {
            0x58d9a1
        };
        let code = |s: &str, color| div().text_color(rgb(color)).child(s.to_owned());
        Some(
            div()
                .flex()
                .flex_none()
                .ml_1()
                .gap_1()
                .when(mark.added, |row| row.child(code("A", green)))
                .when(mark.modified, |row| row.child(code("M", ui.warning)))
                .when(mark.conflict, |row| row.child(code("U", ui.error)))
                .when(mark.deleted != 0, |row| {
                    row.child(code(&format!("D{}", mark.deleted), ui.error))
                }),
        )
    }
}

impl Views {
    pub(super) fn refresh_editor_marks(repo: &Path, cx: &mut App) {
        for editor in editor_views(cx) {
            if editor
                .read(cx)
                .file()
                .is_some_and(|path| path.starts_with(repo))
            {
                editor.update(cx, |v, cx| v.refresh_git_changes(cx));
            }
        }
    }

    pub(in crate::views) fn git_changed(repo: &Path, cx: &mut App) {
        Self::refresh_editor_marks(repo, cx);
        for files in files_views(cx) {
            if files.read(cx).root.starts_with(repo) {
                files.update(cx, |view, cx| {
                    // Show the user's own Git action without waiting for an older query.
                    view.file_status.task = None;
                    view.queue_status(cx)
                });
            }
        }
    }

    // Canceling a query on every write would never show a slow repository's
    // status while files keep changing. Finish it, then query once more.
    pub(in crate::views) fn queue_status(&mut self, cx: &mut Context<Self>) {
        if !self.visible {
            return;
        }
        self.file_status.dirty = true;
        if self.file_status.task.is_some() {
            return;
        }
        let root = self.root.clone();
        let cancel = process::CancelOnDrop::default();
        self.file_status.task = Some(cx.spawn(async move |this, cx| {
            let mut pause = Duration::from_millis(250);
            loop {
                async_io::Timer::after(pause).await;
                if this.update(cx, |v, _| v.file_status.dirty = false).is_err() {
                    return;
                }
                let started = Instant::now();
                let (root, flag) = (root.clone(), cancel.flag());
                let snapshot = cx
                    .background_spawn(async move {
                        process::cancelable(flag, || status::load(&root).unwrap_or_default())
                    })
                    .await;
                // Keep a slow repository from using a core while files change.
                pause = (started.elapsed() * 4)
                    .clamp(Duration::from_millis(250), Duration::from_secs(5));
                let again = this.update(cx, |v, cx| {
                    v.show_status(snapshot, cx);
                    v.recheck_git(cx);
                    if !v.file_status.dirty {
                        v.file_status.task = None;
                    }
                    v.file_status.dirty
                });
                if !again.unwrap_or(false) {
                    return;
                }
            }
        }));
    }

    /// Files reports changes outside `.git`, at the pace of its own queries.
    fn recheck_git(&self, cx: &App) {
        let repo = &self.file_status.snapshot.repo;
        for git in git_views(cx) {
            let git = git.read(cx);
            if !repo.as_os_str().is_empty() && git.root.starts_with(repo) {
                git.git_panel.recheck();
            }
        }
    }

    fn show_status(&mut self, snapshot: status::Snapshot, cx: &mut Context<Self>) {
        let current = &mut self.file_status.snapshot;
        let sync = current.watch != snapshot.watch;
        let moved = current.repo != snapshot.repo;
        let branch = moved || current.branch != snapshot.branch;
        let repaint = current.paths != snapshot.paths;
        *current = snapshot;
        if branch {
            let repo = current.repo.clone();
            if moved && !repo.as_os_str().is_empty() {
                super::super::project::remember(&repo, cx);
            }
            Self::branch_changed(&repo, cx);
            // A plugin can show it in any pane.
            if crate::packages::enabled(cx) {
                cx.refresh_windows();
            }
            cx.notify();
        }
        if sync && self.monitor.is_some() {
            self.sync_watches(cx);
        }
        if repaint {
            self.git_sorted(cx);
            cx.notify();
        }
    }
}
