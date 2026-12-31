//! Files dropped from another program, and files dragged out of Files. They go
//! where a dragged view would go. The paths are on this computer, whatever
//! host a terminal shows.
use super::{Group, Item, Kind, Tabs, opening::resolve};
use crate::{
    BAR,
    context_menu::popup,
    i18n::{msg, tr},
    tabs::{cross_window::Landing, layout::Rect, pane_drag::Source, toolbar, windows},
    theme::Theme,
    views::{Batch, Open, OpenFile},
};
use gpui::{
    App, Context, Div, DragMoveEvent, ExternalPaths, Stateful, Task, Window, div, prelude::*, px,
    rgb, rgba,
};
use std::path::PathBuf;

const LIMIT: usize = 20;

/// What a drag over this window brings.
pub(in crate::tabs) struct Incoming {
    /// From a Files pane of this window. Files panes take it as a move.
    own: bool,
    /// Known after looking at the disk.
    folders_only: Option<bool>,
    _check: Task<()>,
}

/// Folders and files. A path that leads nowhere is a file, whose Editor says
/// what is wrong.
fn sort(paths: Vec<PathBuf>) -> (Vec<PathBuf>, Vec<PathBuf>) {
    paths
        .into_iter()
        .map(|path| resolve(&path).map_or(path, |(real, _)| real))
        .partition(|path| path.is_dir())
}

fn paths(entries: &Batch) -> Vec<PathBuf> {
    entries.iter().map(|entry| entry.path.clone()).collect()
}

impl Tabs {
    pub(in crate::tabs) fn take_files(root: Div, cx: &Context<Self>) -> Div {
        let root = root
            .on_drag_move(
                cx.listener(|tabs, e: &DragMoveEvent<ExternalPaths>, _, cx| {
                    // A tab from another GladTerm window has no paths.
                    if tabs.incoming.is_none() && !e.drag(cx).0.is_empty() {
                        tabs.note_drag(false, e.drag(cx).0.to_vec(), cx);
                    }
                }),
            )
            .on_drag_move(cx.listener(|tabs, e: &DragMoveEvent<Batch>, _, cx| {
                if tabs.incoming.is_none() {
                    tabs.note_drag(true, paths(e.drag(cx)), cx);
                }
            }));
        Self::take_drops(root, cx)
    }

    fn note_drag(&mut self, own: bool, paths: Vec<PathBuf>, cx: &Context<Self>) {
        let job = cx.background_spawn(async move { paths.iter().all(|path| path.is_dir()) });
        self.incoming = Some(Incoming {
            own,
            folders_only: None,
            _check: cx.spawn(async move |this, cx| {
                let folders_only = job.await;
                let _ = this.update(cx, |tabs, cx| {
                    if let Some(incoming) = &mut tabs.incoming {
                        incoming.folders_only = Some(folders_only);
                        cx.notify();
                    }
                });
            }),
        });
    }

    fn take_drops(target: Div, cx: &Context<Self>) -> Div {
        target
            .on_drop(cx.listener(|tabs, paths: &ExternalPaths, w, cx| {
                if paths.0.is_empty() {
                    tabs.drop_from_window(w, cx);
                } else {
                    w.activate_window();
                    tabs.drop_paths(paths.0.to_vec(), w, cx);
                }
            }))
            .on_drop(cx.listener(|tabs, entries: &Batch, w, cx| {
                if !tabs.over_files(w) {
                    tabs.drop_paths(paths(entries), w, cx);
                }
            }))
    }

    /// Let New tab or New window in the title bar take files, too.
    pub(in crate::tabs) fn take_files_at(
        target: Stateful<Div>,
        new_window: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let open =
            move |tabs: &mut Self, paths: Vec<PathBuf>, w: &mut Window, cx: &mut Context<Self>| {
                if !paths.is_empty() {
                    let to = (!new_window).then_some(Landing::Tab(usize::MAX));
                    w.activate_window();
                    tabs.open_paths(paths, to, w, cx);
                }
            };
        target
            .on_drop(cx.listener(move |tabs, paths: &ExternalPaths, w, cx| {
                open(tabs, paths.0.to_vec(), w, cx);
            }))
            .on_drop(cx.listener(move |tabs, entries: &Batch, w, cx| {
                open(tabs, paths(entries), w, cx);
            }))
    }

    /// Files moves its own entries, so they never open there.
    fn over_files(&self, w: &Window) -> bool {
        let at = w.mouse_position();
        let is_files = |item: Option<&Item>| matches!(item, Some(Item::Builtin(Kind::Files, _)));
        let geometry = &self.geometry;
        let mut panes = geometry.panes.iter();
        let mut docks = geometry.docks.iter();
        panes.any(|(key, area)| area.contains(at) && is_files(self.tools.get(key)))
            || docks.any(|&(side, key, area)| {
                let items = &self.docks.slots[side as usize].items;
                area.contains(at) && is_files(items.get(key as usize))
            })
    }

    /// The place below the pointer, by the rules for a view of another window.
    fn file_landing(&self, w: &Window, cx: &App) -> Option<(Landing, Rect)> {
        let at = w.mouse_position();
        // Beside the tabs, only New tab and New window take files.
        if f32::from(at.y) < BAR && toolbar::insertion(&self.scroll, at).is_none() {
            return None;
        }
        let view = Item::Builtin(Kind::Editor, 0);
        self.landing(Some(&view), false, w, cx)
    }

    /// Show where a drop would go, exactly as for a view. It lies above
    /// notices and menus, which would keep the drop from the root, and takes
    /// the drop itself.
    pub(in crate::tabs) fn incoming_highlight(
        &mut self,
        w: &Window,
        cx: &Context<Self>,
    ) -> Option<Div> {
        if !cx.has_active_drag() {
            self.incoming = None;
        }
        let incoming = self.incoming.as_ref()?;
        if incoming.own && self.over_files(w) {
            return None;
        }
        let (_, area) = self.file_landing(w, cx)?;
        // The mark between two tabs has no room for a label.
        let mark = area.y < BAR;
        let label = incoming.folders_only.filter(|_| !mark);
        let label = label.map(|folders_only| {
            tr(if folders_only {
                "Open folder"
            } else {
                "Open in Editor"
            })
        });
        let accent = Theme::get(cx).accent.0;
        let highlight = Self::take_drops(area.element(), cx);
        Some(
            highlight
                // Below the permission card it neither shows nor takes a drop.
                // The pointer is rarely on the mark itself.
                .when(!mark, |s| {
                    s.invisible()
                        .drag_over::<ExternalPaths>(|s, _, _, _| s.visible())
                        .drag_over::<Batch>(|s, _, _, _| s.visible())
                })
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba((accent << 8) | 0x48))
                .border_2()
                .border_color(rgb(accent))
                .children(label.map(|label| popup(cx).child(div().px_2().py(px(2.)).child(label)))),
        )
    }

    fn drop_paths(&mut self, paths: Vec<PathBuf>, w: &mut Window, cx: &mut Context<Self>) {
        if let Some((to, _)) = self.file_landing(w, cx) {
            return self.open_paths(paths, Some(to), w, cx);
        }
        let at = w.mouse_position();
        if let Some(reason) = self.no_new_view(cx) {
            self.show_result(tr(reason).into(), cx);
        } else if self.geometry.panes.iter().any(|(_, r)| r.contains(at)) {
            let reason = "Enlarge this pane or close another view before splitting it again.";
            self.show_result(tr(reason).into(), cx);
        }
    }

    /// Why this window cannot open a view right now.
    fn no_new_view(&self, cx: &App) -> Option<&'static str> {
        (self.dialog.is_some() || !self.can_move_view(cx)).then(|| {
            self.blocked(cx)
                .unwrap_or("Finish the current operation in the main window first.")
        })
    }

    /// Open files in a new Editor, or a folder in a new Files pane, at a place
    /// in this window. Without a place they get a window of their own. Nothing
    /// here reaches a terminal.
    pub(in crate::tabs) fn open_paths(
        &mut self,
        paths: Vec<PathBuf>,
        to: Option<Landing>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let job = cx.background_spawn(async move { sort(paths) });
        cx.spawn_in(w, async move |tabs, cx| {
            let sorted = job.await;
            let _ = tabs.update_in(cx, |tabs, w, cx| {
                if let Some(reason) = tabs.no_new_view(cx) {
                    return tabs.show_result(tr(reason).into(), cx);
                }
                match to {
                    Some(to) => {
                        // A menu that opened meanwhile refers to positions of tabs.
                        tabs.dismiss_menu(w, cx);
                        tabs.open_sorted(sorted, to, w, cx);
                    }
                    None => tabs.open_desktop(windows::Open::Paths(sorted), w, cx),
                }
            });
        })
        .detach();
    }

    /// Files take the place. A folder that comes with them opens in the usual
    /// Files pane.
    pub(in crate::tabs) fn open_sorted(
        &mut self,
        (folders, mut files): (Vec<PathBuf>, Vec<PathBuf>),
        to: Landing,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if folders.len() > 1 || files.len() > LIMIT {
            let limit = msg("At most {} files and one folder open at once.", &[&LIMIT]);
            self.show_result(limit, cx);
        }
        files.truncate(LIMIT);
        let mut folder = folders.into_iter().next();
        let kind = if files.is_empty() {
            Kind::Files
        } else {
            Kind::Editor
        };
        // The center of a view of this kind means the view itself.
        let over = match &to {
            Landing::Pane(key, None) => self.tools.get(key),
            Landing::Dock(_, item, None) => Some(item),
            _ => None,
        };
        let over = over
            .filter(|item| matches!(item, Item::Builtin(k, _) if *k == kind))
            .filter(|item| self.docks.panes.contains_key(item))
            .cloned();
        let new = over.is_none();
        let item = over.unwrap_or_else(|| Item::Builtin(kind, 0).fresh());
        if new {
            self.create_pane(item.clone(), w, cx);
        }
        if let Some(last) = files.last() {
            self.file_opened(last, cx);
        }
        self.docks.panes[&item].view.update(cx, |v, cx| {
            if kind == Kind::Files
                && let Some(folder) = folder.take()
            {
                // A terminal that it follows would cancel the choice.
                v.pin_directory(cx);
                v.navigate(folder, cx);
            }
            // Editors share the edits of a file that is open in several.
            for path in files {
                let file = OpenFile {
                    root: path.parent().unwrap_or(&path).to_owned(),
                    path,
                    how: Open::Keep,
                    location: None,
                };
                v.receive_file(file, cx);
            }
        });
        if new {
            self.land(item.clone(), to, w, cx);
        } else {
            self.open_tool(item.clone(), w, cx);
        }
        if let Some(folder) = folder {
            let files = self.shown_files();
            self.open_tool(files.clone(), w, cx);
            let view = &self.docks.panes[&files].view;
            view.update(cx, |v, cx| {
                v.pin_directory(cx);
                v.navigate(folder, cx);
            });
            self.open_tool(item, w, cx);
        }
    }

    /// Put a new view where a drag ended. A place that is gone by now becomes
    /// a new tab.
    fn land(&mut self, item: Item, to: Landing, w: &mut Window, cx: &mut Context<Self>) {
        let end = self.groups.len();
        let slot = match to {
            Landing::Pane(key, split) if self.tab_with(key).is_some() => {
                return self.place_view(Source::Pinned(item), Some(key), split, w, cx);
            }
            Landing::Dock(side, anchor, split) if self.docks.edge(&anchor) == Some(side) => {
                return self.drop_tool(side, item, anchor, split, w, cx);
            }
            Landing::Tab(slot) => slot.min(end),
            _ => end,
        };
        self.next_key += 1;
        self.tools.insert(self.next_key, item);
        let group = Group::new(self.next_key);
        self.add_tab_quietly(group, Some(slot + 1), true, w, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::files;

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
        // A file below a linked folder. No view opens the link as its folder.
        std::fs::write(folder.join("inside.txt"), "").unwrap();
        paths.push(home.join("a").join("inside.txt"));
        expected.1.push(folder.join("inside.txt"));
        assert_eq!(sort(paths), expected);
    }
}
