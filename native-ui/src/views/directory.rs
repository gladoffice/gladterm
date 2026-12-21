//! An expanded folder keeps its rows during refresh. Collapsing it cancels
//! its listing, and hiding Files releases the entire watch group.
use super::{Entry, Kind, Views, data, process};
use crate::platform::files::watch;
use gpui::{AppContext, Context, Task};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Default)]
pub(super) struct Listing {
    pub entries: Vec<Arc<Entry>>,
    pub message: Option<String>,
    task: Option<Task<()>>,
    dirty: bool,
    pub complete: bool,
}

pub(super) struct Monitor {
    paths: async_channel::Sender<HashSet<PathBuf>>,
    _task: Task<()>,
}

pub(super) struct Selected {
    path: PathBuf,
    details: Option<data::Details>,
    _task: Task<()>,
}

impl Views {
    pub(super) fn clear_dirs(&mut self) {
        self.monitor = None;
        self.dirs.clear();
        self.multi.clear();
        self.tree.clear();
        self.selected_info = None;
        self.tree_scroll = Default::default();
    }

    pub(super) fn sync_watches(&mut self, cx: &mut Context<Self>) {
        if !self.visible.contains(&Kind::Files) {
            return;
        }
        let monitor = self.monitor.get_or_insert_with(|| {
            let (send, subscriptions) = async_channel::unbounded();
            let (scheduler, recv) = async_channel::bounded(2);
            let worker = cx.background_spawn(watch::monitor(subscriptions, scheduler));
            let task = cx.spawn(async move |this, cx| {
                while let Ok(changes) = recv.recv().await {
                    if this
                        .update(cx, |v, cx| v.changed_entries(changes, cx))
                        .is_err()
                    {
                        return;
                    }
                }
                // Files is still usable without inotify, including on systems
                // where the user has exhausted their watch quota.
                if worker.await.is_err() {
                    let _ = this.update(cx, |v, cx| v.reload_directories(cx));
                }
            });
            Monitor {
                paths: send,
                _task: task,
            }
        });
        if monitor
            .paths
            .try_send(self.dirs.keys().cloned().collect())
            .is_err()
        {
            self.reload_directories(cx);
        }
    }

    fn changed_entries(&mut self, changes: watch::Changes, cx: &mut Context<Self>) {
        let affected = changes.directories;
        let mut moved = false;
        for (from, to) in changes.renamed {
            if let Some(path) = self.selection.as_ref()
                && let Ok(suffix) = path.strip_prefix(&from)
            {
                self.selection = Some(if suffix.as_os_str().is_empty() {
                    to.clone()
                } else {
                    to.join(suffix)
                });
            }
            let expanded: Vec<_> = self
                .dirs
                .keys()
                .filter(|p| p.starts_with(&from))
                .cloned()
                .collect();
            for dir in expanded {
                self.dirs.remove(&dir);
                let path = if dir == from {
                    to.clone()
                } else {
                    to.join(dir.strip_prefix(&from).unwrap())
                };
                self.dirs.entry(path).or_default();
                moved = true;
            }
            self.move_documents(&from, Some(&to), cx);
        }
        if moved {
            self.sync_watches(cx);
        }
        if !changes.metadata.is_empty() {
            if let Some(path) = &self.selection
                && changes.metadata.contains(path)
            {
                self.selected_info = None;
                cx.notify();
            }
            self.refresh_summary_if_changed(&changes.metadata, cx);
        }
        if let Some(path) = self.file.as_ref()
            && (changes.metadata.contains(path)
                || path.parent().is_some_and(|dir| affected.contains(dir)))
        {
            self.check_document_change(cx);
        }
        for path in affected {
            self.scan(path, cx);
        }
    }

    pub(super) fn expand(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if let std::collections::hash_map::Entry::Vacant(slot) = self.dirs.entry(path.clone()) {
            slot.insert(Listing::default());
            self.sync_watches(cx);
        } else {
            self.scan(path, cx);
        }
    }

    pub(super) fn reload_directories(&mut self, cx: &mut Context<Self>) {
        for dir in self.dirs.keys().cloned().collect::<Vec<_>>() {
            self.scan(dir, cx);
        }
    }

    fn scan(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let Some(listing) = self.dirs.get_mut(&path) else {
            return;
        };
        if listing.task.is_some() {
            listing.dirty = true;
            return;
        }
        let preview = !listing.complete;
        let target = path.clone();
        let cancel = process::CancelOnDrop::default();
        let flag = cancel.flag();
        let (send, recv) = async_channel::bounded(1);
        let job = cx.background_spawn(async move {
            process::cancelable(flag, || {
                data::list_directory(&target, |rows| {
                    if preview {
                        let _ = send.try_send(rows.to_vec());
                    }
                })
            })
        });
        listing.task = Some(cx.spawn(async move |this, cx| {
            let _cancel = cancel;
            if let Ok(rows) = recv.recv().await {
                let _ = this.update(cx, |views, cx| {
                    if let Some(dir) = views.dirs.get_mut(&path) {
                        dir.entries = rows;
                        views.rebuild_tree();
                        cx.notify();
                    }
                });
            }
            let result = job.await;
            let _ = this.update(cx, |views, cx| {
                let Some(dir) = views.dirs.get_mut(&path) else {
                    return;
                };
                dir.task = None;
                let rescan = std::mem::take(&mut dir.dirty);
                dir.complete = true;
                match result {
                    Ok(rows) => {
                        dir.entries = rows;
                        dir.message = None;
                    }
                    Err(error) => {
                        dir.entries.clear();
                        dir.message = Some(error);
                    }
                }
                let subdirs = dir.entries.partition_point(|entry| entry.is_dir);
                let missing: Vec<_> = views
                    .dirs
                    .keys()
                    .filter(|child| child.parent() == Some(&path))
                    .filter(|child| {
                        views.dirs[&path].entries[..subdirs]
                            .binary_search_by(|entry| entry.path.cmp(*child))
                            .is_err()
                    })
                    .cloned()
                    .collect();
                if !missing.is_empty() {
                    views
                        .dirs
                        .retain(|d, _| !missing.iter().any(|p| d.starts_with(p)));
                    views.sync_watches(cx);
                }
                views.rebuild_tree();
                if rescan {
                    views.scan(path, cx);
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn rebuild_tree(&mut self) {
        fn append(
            dirs: &HashMap<PathBuf, Listing>,
            path: &Path,
            depth: usize,
            rows: &mut Vec<(usize, Arc<Entry>)>,
        ) {
            if let Some(dir) = dirs.get(path) {
                for entry in &dir.entries {
                    rows.push((depth, entry.clone()));
                    if entry.is_dir {
                        append(dirs, &entry.path, depth + 1, rows);
                    }
                }
            }
        }
        // Keep a visible selection at the same height when rows before it move.
        let scroll = self.tree_scroll.0.borrow();
        let base = &scroll.base_handle;
        let offset = base.offset();
        let anchor = self.selection.as_ref().and_then(|path| {
            let height = scroll.last_item_size?.item.height;
            let previous = self.tree.iter().position(|(_, e)| &e.path == path)?;
            let y = offset.y + height * previous as f32;
            (y >= gpui::px(0.) && y < base.bounds().size.height).then_some((path, height, previous))
        });
        self.tree.clear();
        append(&self.dirs, &self.root, 0, &mut self.tree);
        if let Some((path, height, previous)) = anchor
            && let Some(index) = self.tree.iter().position(|(_, e)| &e.path == path)
            && index != previous
        {
            base.set_offset(gpui::point(
                offset.x,
                offset.y + height * (previous as f32 - index as f32),
            ));
        }
        drop(scroll);
        self.selected_info = None;
        self.prune_multiselection();
    }

    pub(super) fn file_details(&mut self, cx: &mut Context<Self>) -> Option<data::Details> {
        let path = self.selection.as_ref()?;
        if let Some(info) = &self.selected_info
            && &info.path == path
        {
            return info.details;
        }
        let entry = self.tree.iter().find(|(_, e)| &e.path == path)?.1.clone();
        let job = cx.background_spawn(async move { entry.fetch_details() });
        let task = cx.spawn(async move |this, cx| {
            let details = job.await;
            let _ = this.update(cx, |views, cx| {
                if let Some(info) = &mut views.selected_info {
                    info.details = details;
                    cx.notify();
                }
            });
        });
        self.selected_info = Some(Selected {
            path: path.clone(),
            details: None,
            _task: task,
        });
        None
    }
}
