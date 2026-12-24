//! Files dropped from another program, and files dragged from Files onto an
//! Editor. The paths are on this computer, whatever host a terminal shows.
use super::{Item, Kind, Tabs};
use crate::{
    context_menu::popup,
    i18n::{msg, tr},
    platform::files,
    tabs::layout::Rect,
    theme::Theme,
    views::{Batch, Open, OpenFile},
};
use gpui::{
    Context, Div, DragMoveEvent, ExternalPaths, Pixels, Point, Task, Window, div, prelude::*, px,
    rgb, rgba,
};
use std::path::PathBuf;

const LIMIT: usize = 20;

/// What a drag over this window brings.
pub(in crate::tabs) struct Incoming {
    /// From a Files pane of this window. It opens only in an Editor.
    own: bool,
    /// Known after looking at the disk.
    folders_only: Option<bool>,
    _check: Option<Task<()>>,
}

/// Folders and files. A link stands for what it leads to, as in Files.
fn sort(paths: Vec<PathBuf>) -> (Vec<PathBuf>, Vec<PathBuf>) {
    paths
        .into_iter()
        .map(|path| match path.is_symlink() {
            true => files::canonicalize(&path).unwrap_or(path),
            false => path,
        })
        .partition(|path| path.is_dir())
}

/// Folders cannot open in an Editor.
fn files(entries: &Batch) -> Vec<PathBuf> {
    let files = entries.iter().filter(|entry| !entry.is_dir);
    files.map(|entry| entry.path.clone()).collect()
}

impl Tabs {
    pub(in crate::tabs) fn take_files(root: Div, cx: &Context<Self>) -> Div {
        root.on_drag_move(
            cx.listener(|tabs, e: &DragMoveEvent<ExternalPaths>, _, cx| {
                // A tab from another GladTerm window has no paths.
                if tabs.incoming.is_some() || e.drag(cx).0.is_empty() {
                    return;
                }
                let paths = e.drag(cx).0.to_vec();
                let job =
                    cx.background_spawn(async move { paths.iter().all(|path| path.is_dir()) });
                tabs.incoming = Some(Incoming {
                    own: false,
                    folders_only: None,
                    _check: Some(cx.spawn(async move |this, cx| {
                        let folders_only = job.await;
                        let _ = this.update(cx, |tabs, cx| {
                            if let Some(incoming) = &mut tabs.incoming {
                                incoming.folders_only = Some(folders_only);
                                cx.notify();
                            }
                        });
                    })),
                });
            }),
        )
        .on_drag_move(cx.listener(|tabs, e: &DragMoveEvent<Batch>, _, cx| {
            if tabs.incoming.is_none() && e.drag(cx).iter().any(|entry| !entry.is_dir) {
                tabs.incoming = Some(Incoming {
                    own: true,
                    folders_only: Some(false),
                    _check: None,
                });
            }
        }))
        .on_drop(cx.listener(|tabs, paths: &ExternalPaths, w, cx| {
            if paths.0.is_empty() {
                tabs.drop_from_window(w, cx);
            } else {
                w.activate_window();
                tabs.open_local(paths.0.to_vec(), w, cx);
            }
        }))
        .on_drop(cx.listener(|tabs, entries: &Batch, w, cx| {
            let over = tabs.tool_at(w.mouse_position());
            if matches!(over, Some((Item::Builtin(Kind::Editor, _), _))) {
                tabs.open_local(files(entries), w, cx);
            }
        }))
    }

    fn tool_at(&self, at: Point<Pixels>) -> Option<(&Item, Rect)> {
        let panes = self.geometry.panes.iter();
        let docks = self.geometry.docks.iter();
        panes
            .map(|(key, area)| (self.tools.get(key), *area))
            .chain(docks.map(|&(side, key, area)| {
                (
                    self.docks.slots[side as usize].items.get(key as usize),
                    area,
                )
            }))
            .find(|(_, area)| area.contains(at))
            .and_then(|(item, area)| Some((item?, area)))
    }

    /// Frame the Editor below the pointer, or else the whole window.
    pub(in crate::tabs) fn incoming_highlight(
        &mut self,
        w: &Window,
        cx: &Context<Self>,
    ) -> Option<Div> {
        if !cx.has_active_drag() {
            self.incoming = None;
        }
        let incoming = self.incoming.as_ref()?;
        if self.panel.is_some() || self.dialog.is_some() {
            return None;
        }
        let folders_only = incoming.folders_only == Some(true);
        let area = match self.tool_at(w.mouse_position()) {
            Some((Item::Builtin(Kind::Editor, _), area)) if !folders_only => area,
            _ if incoming.own => return None,
            _ => Rect::from_window(w.viewport_size()),
        };
        let label = incoming.folders_only.map(|_| {
            tr(if folders_only {
                "Open folder"
            } else {
                "Open in Editor"
            })
        });
        let accent = Theme::get(cx).accent.0;
        Some(
            area.element()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba((accent << 8) | 0x48))
                .border_2()
                .border_color(rgb(accent))
                .children(label.map(|label| popup(cx).child(div().px_2().py(px(2.)).child(label)))),
        )
    }

    /// Open files in the Editor below the pointer or the usual one, and a
    /// folder in Files. Nothing here reaches a terminal.
    fn open_local(&mut self, paths: Vec<PathBuf>, w: &mut Window, cx: &mut Context<Self>) {
        let over = self
            .tool_at(w.mouse_position())
            .map(|(item, _)| item.clone());
        let job = cx.background_spawn(async move { sort(paths) });
        cx.spawn_in(w, async move |tabs, cx| {
            let (folders, files) = job.await;
            let _ = tabs.update_in(cx, |tabs, w, cx| {
                if let Some(reason) = tabs.blocked(cx) {
                    return tabs.show_result(tr(reason).into(), cx);
                }
                let over = over.filter(|item| tabs.docks.panes.contains_key(item));
                if folders.len() > 1 || files.len() > LIMIT {
                    let limit = msg("At most {} files and one folder open at once.", &[&LIMIT]);
                    tabs.show_result(limit, cx);
                }
                if let Some(folder) = folders.into_iter().next() {
                    let item = over
                        .clone()
                        .filter(|item| matches!(item, Item::Builtin(Kind::Files, _)))
                        .unwrap_or_else(|| tabs.shown_files());
                    tabs.open_tool(item.clone(), w, cx);
                    let view = &tabs.docks.panes[&item].view;
                    view.update(cx, |v, cx| v.navigate(folder, cx));
                }
                let editor = over.filter(|item| matches!(item, Item::Builtin(Kind::Editor, _)));
                for path in files.into_iter().take(LIMIT) {
                    let Some(root) = path.parent().map(ToOwned::to_owned) else {
                        continue;
                    };
                    let item = editor
                        .clone()
                        .or_else(|| tabs.editor_with(&path, cx))
                        .unwrap_or_else(|| tabs.builtin(Kind::Editor));
                    tabs.file_opened(&path, cx);
                    let file = OpenFile {
                        root,
                        path,
                        how: Open::Keep,
                        location: None,
                    };
                    tabs.receive_file(item, None, file, w, cx);
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_open_what_they_lead_to_and_missing_paths_are_files() {
        let home = tempfile::tempdir().unwrap();
        let home = files::canonicalize(home.path()).unwrap();
        // Windows reserves the colon.
        let name = if cfg!(windows) {
            "notes.txt"
        } else {
            "host:notes.txt"
        };
        let (folder, file) = (home.join("folder"), home.join(name));
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(&file, "").unwrap();
        let missing = home.join("missing");
        let mut paths = vec![folder.clone(), file.clone(), missing.clone()];
        let mut expected = (vec![folder.clone()], vec![file.clone(), missing]);
        for (name, target) in [("a", &folder), ("b", &file)] {
            files::symlink(target, home.join(name)).unwrap();
            paths.push(home.join(name));
            let side = if name == "a" {
                &mut expected.0
            } else {
                &mut expected.1
            };
            side.push(target.clone());
        }
        assert_eq!(sort(paths), expected);
    }
}
