//! One local file operation path for the menu, clipboard and drag targets.
use super::{
    Entry, UiColors, Views, button, data, msg,
    multi::{self, Batch},
    note, tr,
};
use crate::platform::{files, process::CancelOnDrop};
use crate::tabs::dialog::Dialog;
use gpui::{Context, Div, Stateful, Task, div, prelude::*, rgb};
use std::{
    collections::HashSet,
    io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Transfer {
    Copy,
    Move,
}

#[derive(Clone)]
pub(super) struct Clip {
    pub entries: Vec<Entry>,
    pub transfer: Transfer,
}

impl Clip {
    pub fn from_selection(selection: &[Entry], transfer: Transfer) -> Self {
        let mut entries = multi::roots(selection);
        if transfer == Transfer::Move {
            // Dim cut rows without scanning the entire clipboard per visible row.
            entries.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        }
        Self { entries, transfer }
    }

    pub fn is_cut(&self, item: &Entry) -> bool {
        self.transfer == Transfer::Move
            && self
                .entries
                .binary_search_by(|e| e.path.cmp(&item.path))
                .is_ok_and(|i| self.entries[i].inode == item.inode)
    }
}

pub(super) enum Change {
    Transfer(Transfer, PathBuf),
    Rename(PathBuf),
    Trash,
}

/// Moves finish in one step. Only a copy can be canceled.
pub(super) struct Running {
    _task: Task<()>,
    copy: Option<CancelOnDrop>,
}

impl Running {
    fn canceled(&self) -> bool {
        self.copy.as_ref().is_some_and(CancelOnDrop::canceled)
    }
}

/// Where the item went, and a warning about a copied file.
type Outcome = (Option<PathBuf>, Option<String>);

#[derive(Default)]
struct Progress {
    completed: Vec<(Entry, Option<PathBuf>)>,
    warning: Option<String>,
    error: Option<String>,
}

impl Change {
    // Refuse the whole selection before writing if a name is taken, two
    // sources would collide, or a destination lies inside any selected tree.
    // run() rechecks identity and publishes without overwriting on each step.
    fn preflight(&self, entries: &[Entry], canceled: &AtomicBool) -> Result<(), String> {
        if entries.len() < 2 {
            return Ok(());
        }
        let folder = if let Self::Transfer(_, folder) = self {
            Some(folder.canonicalize().map_err(|error| {
                msg(
                    "Cannot transfer {}. Check the destination and permissions. {}",
                    &[&folder.display(), &error],
                )
            })?)
        } else {
            None
        };
        let mut seen = HashSet::new();
        let mut conflicts = Vec::new();
        for entry in entries {
            if canceled.load(Ordering::Relaxed) {
                return Ok(());
            }
            if entry.fetch_details().is_none() {
                return Err(tr("This item changed. Refresh Files and select it again.").into());
            }
            if let Some(folder) = &folder {
                if entry.is_dir && folder.starts_with(&entry.path) {
                    return Err(tr("Choose a destination outside this folder.").into());
                }
                let name = entry.path.file_name().unwrap();
                if !seen.insert(name) || folder.join(name).symlink_metadata().is_ok() {
                    conflicts.push(name.to_string_lossy());
                }
            }
        }
        if conflicts.is_empty() {
            return Ok(());
        }
        Err(format!(
            "{} ({}) {}",
            tr("That name is taken. Choose a different folder."),
            conflicts.len(),
            conflicts[..conflicts.len().min(3)].join(", ")
        ))
    }

    fn perform(&self, entries: Vec<Entry>, canceled: &AtomicBool) -> Progress {
        let mut result = Progress::default();
        if let Err(error) = self.preflight(&entries, canceled) {
            result.error = Some(error);
            return result;
        }
        for item in entries {
            if canceled.load(Ordering::Relaxed) {
                break;
            }
            match self.run(&item, canceled) {
                Ok((dest, warning)) => {
                    result.completed.push((item, dest));
                    if warning.is_some() {
                        result.warning = warning;
                    }
                }
                Err(error) => {
                    result.error = Some(error);
                    break;
                }
            }
        }
        result
    }

    fn run(&self, item: &Entry, canceled: &AtomicBool) -> Result<Outcome, String> {
        let path = &item.path;
        let error = |e: io::Error| match e.kind() {
            io::ErrorKind::AlreadyExists if matches!(self, Self::Rename(_)) => {
                tr("That name is taken. Choose a different name.").to_owned()
            }
            io::ErrorKind::AlreadyExists => {
                tr("That name is taken. Choose a different folder.").to_owned()
            }
            io::ErrorKind::CrossesDevices => {
                tr("Move works on one drive. Copy the item to the other drive first.").to_owned()
            }
            _ if matches!(self, Self::Trash) => msg(
                "Cannot move {} to Trash. Check GIO and folder permissions. {}",
                &[&path.display(), &e],
            ),
            // These messages already say what to do.
            io::ErrorKind::Other => e.to_string(),
            _ => msg(
                "Cannot transfer {}. Check the destination and permissions. {}",
                &[&path.display(), &e],
            ),
        };
        let dest = match self {
            Self::Trash => None,
            Self::Rename(path) => Some(path.clone()),
            Self::Transfer(_, folder) => {
                let folder = folder.canonicalize().map_err(error)?;
                if item.is_dir && folder.starts_with(path) {
                    return Err(tr("Choose a destination outside this folder.").into());
                }
                let target = folder.join(path.file_name().unwrap());
                if *path == target {
                    return Err(tr("Choose a different destination folder.").into());
                }
                Some(target)
            }
        };
        // Clipboard entries survive navigating to a different root. Open both
        // parent paths without following symlinks, including after a refresh.
        let root = Path::new("/");
        let written = files::with_project_file(root, path.strip_prefix(root).unwrap(), |source| {
            let meta = source.symlink_metadata()?;
            if meta.ino() != item.inode
                || !(if item.is_dir {
                    meta.is_dir()
                } else {
                    meta.is_file()
                })
            {
                return Err(io::Error::other(tr(
                    "This item changed. Refresh Files and select it again.",
                )));
            }
            if let Some(target) = &dest {
                files::with_project_file(root, target.strip_prefix(root).unwrap(), |new| {
                    if matches!(self, Self::Transfer(Transfer::Copy, _)) {
                        files::copy_into(source, new, canceled)
                    } else {
                        files::rename_new(source, new).map(|()| None)
                    }
                })
            } else {
                files::trash(source).map(|()| None)
            }
        })
        .map_err(error)?;
        let warning = written.map(|name| {
            msg(
                "{} changed during the copy. Check the copy, or copy again when no program is writing to it.",
                &[&Path::new(&name).display()],
            )
        });
        Ok((dest, warning))
    }
}

impl Views {
    pub(super) fn drop_folder(
        row: Stateful<Div>,
        folder: PathBuf,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let target = folder.clone();
        row.drag_over::<Batch>(move |s, entries, _, _| {
            if entries
                .iter()
                .all(|item| item.path.parent() == Some(&target))
                || entries.iter().any(|item| target.starts_with(&item.path))
            {
                s
            } else {
                s.bg(rgb(ui.selected))
                    .text_color(rgb(ui.link))
                    .border_1()
                    .border_color(rgb(ui.accent))
            }
        })
        .on_drop(cx.listener(move |v, items: &Batch, _, cx| {
            cx.stop_propagation();
            let mut entries = multi::roots(items);
            entries.retain(|item| item.path.parent() != Some(&folder));
            if !entries.is_empty() && !entries.iter().any(|item| folder.starts_with(&item.path)) {
                v.change_entries(
                    entries,
                    Change::Transfer(Transfer::Move, folder.clone()),
                    None,
                    cx,
                );
            }
        }))
    }

    pub(super) fn can_change(
        &mut self,
        entries: &[Entry],
        rename: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.busy() {
            return false;
        }
        if rename {
            return !self.editor_saving();
        }
        let target = self
            .dirty_documents(cx)
            .find(|(path, _)| entries.iter().any(|item| path.starts_with(&item.path)))
            .map(|(_, focus)| focus.clone());
        if let Some(target) = target {
            self.select_buffer(&target, cx);
            if let Some(kind) = self.guard_edit(cx) {
                cx.emit(kind);
            }
            return false;
        }
        true
    }

    pub(super) fn change_entries(
        &mut self,
        entries: Vec<Entry>,
        change: Change,
        dialog: Option<gpui::WeakEntity<Dialog>>,
        cx: &mut Context<Self>,
    ) {
        let rename = matches!(change, Change::Rename(_));
        let remove = !matches!(change, Change::Transfer(Transfer::Copy, _));
        if self.changing.is_some() || remove && !self.can_change(&entries, rename, cx) {
            return;
        }
        self.notice = None;
        self.cancel_navigation();
        let copy = (!remove).then(CancelOnDrop::default);
        let canceled = copy.as_ref().map(CancelOnDrop::flag).unwrap_or_default();
        let count = entries.len();
        let job = cx.background_spawn(async move { change.perform(entries, &canceled) });
        let task = cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |v, cx| {
                let canceled = v.changing.take().is_some_and(|r| r.canceled());
                let waiting = tr(data::WAIT);
                if let Some(edit) = v.editor_mut()
                    && edit.error.as_deref() == Some(waiting)
                {
                    edit.error = None;
                }
                let done = result.completed.len();
                if done == 0 {
                    if let Some(error) = result.error {
                        if let Some(dialog) = dialog {
                            Dialog::finish(dialog, Err(error), cx);
                        } else {
                            v.notice = (!canceled).then_some(error);
                        }
                    }
                    cx.notify();
                    return;
                }
                if let Some(dialog) = dialog {
                    Dialog::finish(dialog, Ok(()), cx);
                }
                v.notice = if done < count {
                    let mut status = format!("{} {done}/{count}", tr("Completed"));
                    if !canceled && let Some(error) = result.error {
                        status.push_str(&format!(" · {error}"));
                    }
                    Some(status)
                } else {
                    result.warning
                };
                if remove {
                    v.multi.clear();
                }
                let mut refresh = HashSet::new();
                let mut removed_dirs = false;
                for (item, dest) in result.completed {
                    if remove {
                        if v.clipboard.as_ref().is_some_and(|clip| {
                            clip.entries.iter().any(|e| e.path.starts_with(&item.path))
                        }) {
                            v.clipboard = None;
                        }
                        if rename
                            && item.is_dir
                            && let Some(target) = dest.as_ref().filter(|d| d.starts_with(&v.root))
                        {
                            let expanded: Vec<_> = v
                                .dirs
                                .keys()
                                .filter_map(|dir| {
                                    let suffix = dir.strip_prefix(&item.path).ok()?;
                                    Some(target.join(suffix))
                                })
                                .collect();
                            for dir in expanded {
                                v.expand(dir, cx);
                            }
                        }
                        if item.is_dir {
                            let old_len = v.dirs.len();
                            v.dirs.retain(|d, _| !d.starts_with(&item.path));
                            removed_dirs |= v.dirs.len() != old_len;
                        }
                        if let Some(parent) = item.path.parent()
                            && v.dirs.contains_key(parent)
                            && dest.as_deref().and_then(Path::parent) != Some(parent)
                        {
                            refresh.insert(parent.to_owned());
                        }
                        if let Some(selected) = &v.selection
                            && let Ok(suffix) = selected.strip_prefix(&item.path)
                        {
                            v.selection =
                                dest.as_ref().filter(|d| d.starts_with(&v.root)).map(|d| {
                                    if suffix.as_os_str().is_empty() {
                                        d.clone()
                                    } else {
                                        d.join(suffix)
                                    }
                                });
                        }
                        v.move_documents(&item.path, dest.as_deref(), cx);
                    }
                    if let Some(parent) = dest.as_deref().and_then(Path::parent)
                        && parent.starts_with(&v.root)
                    {
                        refresh.insert(parent.to_owned());
                    }
                }
                if removed_dirs {
                    v.sync_watches(cx);
                }
                for parent in refresh {
                    v.expand(parent, cx);
                }
                v.reset_git();
                v.load_visible(cx);
            });
        });
        self.changing = Some(Running { _task: task, copy });
        cx.notify();
    }

    /// A move or trash could take a file away while its replacement is staged.
    pub(super) fn moving(&self) -> bool {
        self.changing.as_ref().is_some_and(|r| r.copy.is_none())
    }

    /// A file operation is still running, or a canceled copy is cleaning up.
    pub(crate) fn busy(&self) -> bool {
        self.changing.is_some()
    }

    pub(crate) fn cancel_transfer(&mut self, cx: &mut Context<Self>) {
        if let Some(copy) = self.changing.as_ref().and_then(|r| r.copy.as_ref()) {
            copy.cancel();
            cx.notify();
        }
    }

    pub(super) fn transfer_status(&self, ui: UiColors, cx: &Context<Self>) -> Option<Div> {
        let running = self.changing.as_ref()?;
        let canceled = running.canceled();
        let label = if canceled {
            tr("Canceling…")
        } else {
            tr("Updating files…")
        };
        let row = div().flex_none().flex().items_center().pr_2();
        Some(row.child(note(ui, label).flex_1().min_w_0()).when(
            running.copy.is_some() && !canceled,
            |row| {
                row.child(
                    button(ui, "Cancel", false)
                        .flex_none()
                        .on_click(cx.listener(|v, _, _, cx| v.cancel_transfer(cx))),
                )
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    fn entry(path: &Path) -> Entry {
        let metadata = path.symlink_metadata().unwrap();
        Entry {
            details: None,
            inode: metadata.ino(),
            path: path.into(),
            is_dir: metadata.is_dir(),
        }
    }

    #[test]
    fn preflight_checks_all_names_before_the_first_move() {
        let dir = tempfile::tempdir().unwrap();
        let other = dir.path().join("elsewhere");
        let target = dir.path().join("target");
        fs::create_dir(&other).unwrap();
        fs::create_dir(&target).unwrap();
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        let duplicate = other.join("a");
        for path in [&a, &b, &duplicate] {
            fs::write(path, "original").unwrap();
        }
        let action = Change::Transfer(Transfer::Move, target.clone());
        let canceled = AtomicBool::new(false);
        let moves = |a: &Path, b: &Path| action.perform(vec![entry(a), entry(b)], &canceled);
        assert!(moves(&a, &duplicate).error.is_some());
        assert!(!target.join("a").exists());
        symlink("missing", target.join("b")).unwrap();
        assert!(moves(&a, &b).error.is_some());
        assert!(!target.join("a").exists());
        assert!(a.exists() && b.exists());
        fs::remove_file(target.join("b")).unwrap();
        assert_eq!(moves(&a, &b).completed.len(), 2);
        assert!(!a.exists() && !b.exists());
        assert!(target.join("a").exists() && target.join("b").exists());
    }

    #[test]
    fn batch_copy_recurses_once_and_rejects_a_selected_descendant_as_target() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("parent");
        let child = source.join("child");
        let sibling = dir.path().join("sibling");
        let target = dir.path().join("target");
        fs::create_dir(&source).unwrap();
        fs::create_dir(&target).unwrap();
        fs::write(&child, "inner").unwrap();
        fs::write(&sibling, "outer").unwrap();
        let selected = vec![entry(&source), entry(&child), entry(&sibling)];
        let roots = multi::roots(&selected);
        assert_eq!(roots.len(), 2);
        let invalid = Change::Transfer(Transfer::Copy, source.clone());
        assert!(invalid.preflight(&roots, &AtomicBool::new(false)).is_err());
        let action = Change::Transfer(Transfer::Copy, target.clone());
        let result = action.perform(roots, &AtomicBool::new(false));
        assert_eq!(result.completed.len(), 2);
        assert!(!target.join("child").exists());
        assert_eq!(
            fs::read_to_string(target.join("parent/child")).unwrap(),
            "inner"
        );
        assert_eq!(fs::read_to_string(target.join("sibling")).unwrap(), "outer");
    }

    #[test]
    fn move_rejects_replaced_sources_and_destination_links() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("source");
        fs::write(&path, "original").unwrap();
        let item = Entry {
            details: None,
            inode: path.metadata().unwrap().ino(),
            path: path.clone(),
            is_dir: false,
        };
        let folder = dir.path().join("to");
        fs::create_dir(&folder).unwrap();
        let link = folder.join("source");
        symlink("missing", &link).unwrap();
        let action = Change::Transfer(Transfer::Move, folder);
        let canceled = AtomicBool::new(false);
        assert!(action.run(&item, &canceled).is_err());
        assert_eq!(fs::read_link(&link).unwrap(), Path::new("missing"));
        fs::remove_file(&link).unwrap();
        fs::rename(&path, dir.path().join("original")).unwrap();
        fs::write(&path, "replacement").unwrap();
        assert!(action.run(&item, &canceled).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "replacement");
    }
}
