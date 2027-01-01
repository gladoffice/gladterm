//! An expanded folder keeps its rows during refresh. Collapsing it cancels
//! its listing, and hiding Files releases the entire watch group.
mod arrange;
mod ignored;
mod status;
pub(super) use arrange::{Contents, Counts, fact_time};
pub(super) use ignored::{Refresh, Rules, untracked};
pub(super) use status::Status;

use super::{
    Entry, Views, data, display_path, editor_views, files_views,
    look::Mode,
    msg, process,
    transfer::{Clip, Relocation, relocated},
};
use crate::platform::files::watch;
use gpui::{AppContext, Context, Task};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Default)]
pub(super) struct Listing {
    pub contents: Contents,
    pub message: Option<String>,
    /// For a missing folder, those above it up to the first that exists.
    above: Vec<PathBuf>,
    task: Option<Task<()>>,
    dirty: bool,
    pub complete: bool,
    /// The rows wait for a first answer about ignored files.
    open: bool,
}

pub(super) struct Monitor {
    paths: async_channel::Sender<HashSet<PathBuf>>,
    /// The open folders on the screen.
    open: HashSet<PathBuf>,
    /// These and the folders with rules for them.
    watched: HashSet<PathBuf>,
    _task: Task<()>,
}

pub(super) struct Selected {
    path: PathBuf,
    details: Option<data::Details>,
    _task: Task<()>,
}

/// The folders above, up to the first one that exists.
pub(super) fn missing_above(folder: &Path) -> Vec<PathBuf> {
    let mut above = Vec::new();
    for dir in folder.ancestors().skip(1) {
        above.push(dir.to_owned());
        if dir.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
            break;
        }
    }
    above
}

#[test]
fn a_missing_folder_is_awaited_from_the_first_one_that_exists() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert_eq!(missing_above(&root.join("a")), [root]);
    let [a, b] = ["a", "a/b"].map(|name| root.join(name));
    assert_eq!(missing_above(&b.join("c")), [b, a, root.to_owned()]);
}

impl Views {
    /// Folders are still being read or ordered.
    pub(super) fn listing(&self) -> bool {
        self.sorting.is_some()
            || self.unanswered()
            || self
                .dirs
                .iter()
                .any(|(path, dir)| (dir.task.is_some() || !dir.complete) && !self.hides(path))
    }

    /// An open folder that is hidden or inside a hidden one. It stays open, but
    /// nothing reads it until it is shown again.
    pub(super) fn hides(&self, folder: &Path) -> bool {
        let order = self.look.order();
        folder
            .ancestors()
            .take_while(|dir| *dir != self.root && dir.starts_with(&self.root))
            .any(|dir| {
                let above = dir.parent().and_then(|above| self.dirs.get(above));
                above.is_some_and(|above| above.contents.hides(dir, order))
            })
    }

    pub(super) fn clear_dirs(&mut self) {
        self.monitor = None;
        self.file_status = Status::default();
        self.ignoring = Refresh::default();
        self.dirs.clear();
        self.counts = Counts::default();
        self.sorting = None;
        self.multi.clear();
        self.tree.clear();
        self.selected_info = None;
        self.tree_scroll = Default::default();
    }

    pub(super) fn sync_watches(&mut self, cx: &mut Context<Self>) {
        if !self.visible {
            return;
        }
        let open = self.dirs.keys().filter(|path| !self.hides(path));
        let open: HashSet<_> = open.cloned().collect();
        let mut paths = open.clone();
        paths.extend(self.file_status.snapshot.watch.clone());
        // The folders above tell when a missing root returns.
        if let Some(root) = self.dirs.get(&self.root) {
            paths.extend(root.above.iter().cloned());
        }
        if !self.look.ignored {
            let places = open.iter().map(|path| &self.dirs[path].contents.places);
            paths.extend(places.flat_map(|p| p.above.iter().chain(&p.git)).cloned());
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
                open: HashSet::new(),
                watched: HashSet::new(),
                _task: task,
            }
        });
        // A new watch reports its folder. One that had rules needs its first scan.
        let known = open.difference(&monitor.open);
        let known: Vec<_> = known
            .filter(|path| monitor.watched.contains(*path))
            .cloned()
            .collect();
        monitor.open = open;
        if monitor.watched != paths {
            monitor.watched.clone_from(&paths);
            if monitor.paths.try_send(paths).is_err() {
                return self.reload_directories(cx);
            }
        }
        if !known.is_empty() {
            self.queue_status(cx);
        }
        for path in known {
            self.scan(path, cx);
        }
    }

    pub(super) fn saved_row(
        &mut self,
        path: &Path,
        old_inode: u64,
        inode: u64,
        details: data::Details,
        cx: &mut Context<Self>,
    ) {
        let Some(dir) = path.parent().and_then(|parent| self.dirs.get_mut(parent)) else {
            return;
        };
        // A listing already in flight might still return the old inode.
        dir.dirty |= dir.task.is_some();
        if let Some(i) = dir
            .contents
            .position(path)
            .filter(|&i| dir.contents.entries[i].inode == old_inode)
        {
            let item = &mut Arc::make_mut(&mut dir.contents.entries)[i];
            let old = item.clone();
            let entry = Arc::make_mut(item);
            entry.inode = inode;
            entry.details = Some(details);
            if let Some((_, row)) = self
                .tree
                .iter_mut()
                .find(|(_, entry)| Arc::ptr_eq(entry, &old))
            {
                *row = item.clone();
            }
            if self.selection.as_deref() == Some(path) {
                self.selected_info = None;
            }
            let updated = item.clone();
            self.refresh_selected_entry(&updated, cx);
            cx.notify();
        }
    }

    pub(super) fn refresh_folders(&mut self, folders: &HashSet<&Path>, cx: &mut Context<Self>) {
        if self.visible {
            for &path in folders {
                if self.dirs.contains_key(path) {
                    self.scan(path.to_owned(), cx);
                }
            }
        }
    }

    // A rename seen by one Files tree can affect another tree rooted below
    // it and buffers open in any window, including inactive documents.
    // `folders` tells for each whether it is one, if that is known.
    pub(super) fn broadcast_moves(
        &mut self,
        moves: &[Relocation<'_>],
        folders: &[Option<bool>],
        cx: &mut Context<Self>,
    ) {
        Clip::invalidate(moves, cx);
        super::recent_files::relocate(moves);
        super::bookmarks::relocate(moves, folders, cx);
        self.relocate_tree(moves, cx);
        for files in files_views(cx) {
            if files.entity_id() != cx.entity_id() {
                files.update(cx, |v, cx| v.relocate_tree(moves, cx));
            }
        }
        for editor in editor_views(cx) {
            editor.update(cx, |v, cx| {
                for &(from, to) in moves {
                    v.move_documents(from, to, cx);
                }
            });
        }
    }

    fn relocate_tree(&mut self, moves: &[Relocation<'_>], cx: &mut Context<Self>) {
        let mut moved = false;
        for &(from, to) in moves {
            let relocate = |path: &Path| relocated(path, (from, to));
            let root_moved = self.root.starts_with(from);
            if root_moved {
                let next =
                    relocate(&self.root).unwrap_or_else(|| from.parent().unwrap().to_owned());
                self.file_status = Status::default();
                self.relocate_root(next, cx);
                // An open menu was for the old root.
                self.menu = None;
                if to.is_none() {
                    // A shell inside would lead the pane into the Trash.
                    self.filter = None;
                    self.pin_directory(cx);
                }
            }
            if let Some(filter) = &mut self.filter
                && let Some(path) = filter.hidden.take()
                && self.selection.is_none()
            {
                filter.hidden = if path.starts_with(from) {
                    relocate(&path)
                } else {
                    Some(path)
                };
            }
            if let Some(path) = self.selection.as_deref().filter(|p| p.starts_with(from)) {
                self.selection = relocate(path).filter(|p| p.starts_with(&self.root));
                self.selected_info = None;
                cx.notify();
            }
            if !root_moved && !self.dirs.contains_key(from) {
                continue;
            }
            let expanded: Vec<_> = self
                .dirs
                .keys()
                .filter(|p| p.starts_with(from))
                .cloned()
                .collect();
            for dir in expanded {
                self.dirs.remove(&dir);
                if (root_moved || to.and_then(Path::parent) == from.parent())
                    && let Some(path) = relocate(&dir)
                {
                    self.dirs.entry(path).or_default();
                }
            }
            if root_moved {
                self.dirs.entry(self.root.clone()).or_default();
            }
            moved = true;
        }
        if moved {
            self.rebuild_tree();
            self.sync_watches(cx);
            cx.notify();
        }
    }

    fn changed_entries(&mut self, changes: watch::Changes, cx: &mut Context<Self>) {
        let mut affected = changes.directories;
        // An initial listing also covers repositories discovered while following
        // a shell. Registering the .git watch alone needs no second Git run.
        // Folders above the root only matter for their rules.
        let status = self.file_status.snapshot.watch.as_deref();
        let status = status.filter(|_| !changes.subscription);
        let mut folders = affected.iter().map(PathBuf::as_path);
        let mut files = changes.metadata.iter().filter_map(|path| path.parent());
        let own = |dir: &Path| self.dirs.contains_key(dir) || status == Some(dir);
        if folders.any(own) || files.any(own) {
            self.queue_status(cx);
        }
        if !changes.subscription && !self.look.ignored {
            self.queue_ignored(cx);
            // The rules also count for the numbers of items in closed folders.
            let git = |dir: &Path| {
                let mut dirs = self.dirs.values();
                dirs.any(|open| open.contents.places.git.iter().any(|git| git == dir))
            };
            let renamed = changes.renamed.iter().map(|(_, to)| to);
            let mut files = changes.metadata.iter().chain(renamed);
            if affected.iter().any(|dir| git(dir))
                || files.any(|path| path.ends_with(".gitignore") || path.parent().is_some_and(git))
            {
                self.counts.outdate_all();
                cx.notify();
            }
        }
        if !changes.subscription
            && let Some(admin) = self.file_status.snapshot.watch.as_ref()
            && affected.contains(admin)
        {
            Self::refresh_editor_marks(&self.file_status.snapshot.repo, cx);
        }
        if !changes.renamed.is_empty() {
            let moved = changes
                .renamed
                .iter()
                .map(|(from, to)| (from.as_path(), Some(to.as_path())))
                .collect::<Vec<_>>();
            self.broadcast_moves(&moved, &changes.folders, cx);
        }
        if !changes.metadata.is_empty() {
            self.refresh_stats(&changes.metadata, cx);
            if let Some(path) = &self.selection
                && changes.metadata.contains(path)
            {
                self.selected_info = None;
                cx.notify();
            }
            self.refresh_summary_if_changed(&changes.metadata, cx);
        }
        // An Editor follows its own file, but not the pictures that it previews.
        for editor in editor_views(cx) {
            if editor.read(cx).previews_pictures(cx) {
                editor.update(cx, |v, cx| v.check_document_change(cx));
            }
        }
        // Another folder above it may be the one to wait for now.
        if let Some(root) = self.dirs.get(&self.root)
            && root.above.iter().any(|dir| affected.contains(dir))
        {
            affected.insert(self.root.clone());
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
        self.queue_status(cx);
        for dir in self.dirs.keys().cloned().collect::<Vec<_>>() {
            self.scan(dir, cx);
        }
    }

    fn scan(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.hides(&path) {
            return;
        }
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
        let (send, recv) = async_channel::bounded(2);
        let plan = self.look.clone();
        let without_rules = plan.ignored;
        let old = (listing.complete && !without_rules).then(|| listing.contents.clone());
        let job = cx.background_spawn(async move {
            process::cancelable(flag, || {
                Contents::load(&target, &plan, old.as_ref(), |partial| {
                    if preview {
                        let _ = send.try_send(partial);
                    }
                })
                .map_err(|error| (error, missing_above(&target)))
            })
        });
        listing.task = Some(cx.spawn(async move |this, cx| {
            let _cancel = cancel;
            while let Ok(partial) = recv.recv().await {
                let _ = this.update(cx, |views, cx| {
                    if let Some(dir) = views.dirs.get_mut(&path) {
                        dir.contents = partial;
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
                let mut counts = Vec::new();
                let mut open = without_rules;
                match result {
                    Ok((mut contents, items, found)) => {
                        open |= found.open;
                        // A deleted ignore file has no change of its own.
                        if !preview && dir.contents.places.rules != found.places.rules {
                            views.counts.outdate_all();
                        }
                        contents.places = found.places;
                        if !preview {
                            contents.keep_order(&dir.contents, views.look.order());
                        }
                        dir.contents = contents;
                        counts = items;
                        dir.message = None;
                        dir.above = Vec::new();
                    }
                    Err((error, above)) => {
                        dir.contents = Contents::default();
                        dir.message = Some(error);
                        dir.above = above;
                    }
                }
                // The switch can ask again while a hidden folder has its answer.
                if preview || !open {
                    dir.open = open;
                }
                if open {
                    views.queue_ignored(cx);
                }
                views.counts.outdate(&path, &views.dirs[&path].contents);
                views.counts.extend(counts);
                let missing: Vec<_> = views
                    .dirs
                    .keys()
                    .filter(|child| child.parent() == Some(&path))
                    .filter(|child| !views.dirs[&path].contents.has_folder(child))
                    .cloned()
                    .collect();
                if !missing.is_empty() {
                    views
                        .dirs
                        .retain(|d, _| !missing.iter().any(|p| d.starts_with(p)));
                }
                views.sync_watches(cx);
                views.rebuild_tree();
                if preview
                    && path == views.root
                    && let Some(selected) = &views.selection
                    && let Some(index) =
                        views.tree.iter().position(|(_, row)| &row.path == selected)
                {
                    views.scroll_to(index, gpui::ScrollStrategy::Nearest);
                }
                if rescan {
                    views.scan(path, cx);
                }
                // The order may have changed during the scan, or depend on more
                // than the folder itself.
                views.arrange_folders(cx);
                views.finish_reveal();
                cx.notify();
            });
        }));
    }

    /// Scroll to the selected file once the folders above it are listed.
    pub(super) fn finish_reveal(&mut self) {
        if !self.revealing {
            return;
        }
        let Some(path) = &self.selection else {
            self.revealing = false;
            return;
        };
        if let Some(index) = self.tree.iter().position(|(_, row)| &row.path == path) {
            self.scroll_to(index, gpui::ScrollStrategy::Center);
            self.revealing = false;
        } else if !self.unanswered()
            && self.sorting.is_none()
            && path
                .ancestors()
                .skip(1)
                .take_while(|dir| dir.starts_with(&self.root))
                .all(|dir| {
                    let dirs = self.dirs.get(dir);
                    dirs.is_none_or(|d| d.complete && d.task.is_none()) || self.hides(dir)
                })
        {
            self.notice = Some(msg("Files does not list {}.", &[&display_path(path)]));
            self.revealing = false;
        }
    }

    pub(super) fn rebuild_tree(&mut self) {
        fn append(
            dirs: &HashMap<PathBuf, Listing>,
            path: &Path,
            depth: usize,
            nested: bool,
            filter: &str,
            rows: &mut Vec<(usize, Arc<Entry>)>,
        ) {
            if let Some(dir) = dirs.get(path) {
                for entry in dir.contents.shown() {
                    let start = rows.len();
                    rows.push((depth, entry.clone()));
                    if entry.is_dir && nested {
                        append(dirs, &entry.path, depth + 1, nested, filter, rows);
                    }
                    // A folder also stays for the names it contains.
                    if !filter.is_empty()
                        && rows.len() == start + 1
                        && !super::filename(&entry.path).to_lowercase().contains(filter)
                    {
                        rows.pop();
                    }
                }
            }
        }
        // Keep a visible selection at the same height when rows before it move.
        let lanes = self.lanes();
        let scroll = self.tree_scroll.0.borrow();
        let base = &scroll.base_handle;
        let offset = base.offset();
        let anchor = self.selection.as_ref().and_then(|path| {
            // At the top, new first rows should come into view instead.
            let size = scroll.last_item_size.filter(|_| offset.y < gpui::px(0.))?;
            let previous = self.tree.iter().position(|(_, e)| &e.path == path)? / lanes;
            let height = size.contents.height / self.lines.max(1) as f32;
            let y = offset.y + height * previous as f32;
            (y >= gpui::px(0.) && y < base.bounds().size.height).then_some((path, height, previous))
        });
        let nested = self.look.mode != Mode::Icons;
        let filter = self.filter.as_ref().map_or("", |f| f.text());
        self.tree.clear();
        append(&self.dirs, &self.root, 0, nested, filter, &mut self.tree);
        if let Some((path, height, previous)) = anchor
            && let Some(index) = self.tree.iter().position(|(_, e)| &e.path == path)
            && let index = index / lanes
            && index != previous
        {
            base.set_offset(gpui::point(
                offset.x,
                offset.y + height * (previous as f32 - index as f32),
            ));
        }
        drop(scroll);
        if let Some(filter) = &mut self.filter {
            let kept = filter.hidden.take();
            let selected = self.selection.take().or(kept);
            if self
                .tree
                .iter()
                .any(|(_, e)| Some(&e.path) == selected.as_ref())
            {
                self.selection = selected;
            } else {
                filter.hidden = selected;
            }
        }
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
