//! Update Git decorations separately from directory enumeration, so a slow
//! repository never holds up a folder opening or a keyboard selection.
use crate::{
    platform::process,
    theme::{Color, UiColors},
    views::{Kind, Views, data::git::status, editor_views, files_views},
};
use gpui::{App, AppContext, Context, Div, Task, div, prelude::*, rgb};
use std::{path::Path, time::Duration};

#[derive(Default)]
pub(in crate::views) struct Status {
    pub(super) snapshot: status::Snapshot,
    task: Option<Task<()>>,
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
                files.update(cx, |view, cx| view.queue_status(cx));
            }
        }
    }

    pub(in crate::views) fn queue_status(&mut self, cx: &mut Context<Self>) {
        if !self.visible.contains(&Kind::Files) {
            return;
        }
        let root = self.root.clone();
        let cancel = process::CancelOnDrop::default();
        let flag = cancel.flag();
        let job = cx.background_spawn(async move {
            async_io::Timer::after(Duration::from_millis(250)).await;
            process::cancelable(flag, || status::load(&root).unwrap_or_default())
        });
        self.file_status.task = Some(cx.spawn(async move |this, cx| {
            let _cancel = cancel;
            let snapshot = job.await;
            let _ = this.update(cx, |v, cx| {
                let current = &mut v.file_status.snapshot;
                let sync = current.watch != snapshot.watch;
                let repaint = current.paths != snapshot.paths;
                *current = snapshot;
                if sync && v.monitor.is_some() {
                    v.sync_watches(cx);
                }
                if repaint {
                    cx.notify();
                }
            });
        }));
    }
}
