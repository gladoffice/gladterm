//! One local file operation path for the menu, clipboard and drag targets.
use super::{Entry, Kind, UiColors, Views, button, data, msg, note, tr};
use crate::platform::{files, process::CancelOnDrop};
use crate::tabs::dialog::Dialog;
use gpui::{Context, Div, Stateful, Task, div, prelude::*, rgb};
use std::{
    io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Transfer {
    Copy,
    Move,
}

#[derive(Clone)]
pub(super) struct Clip {
    pub entry: Entry,
    pub transfer: Transfer,
}

impl Clip {
    pub fn is_cut(&self, item: &Entry) -> bool {
        self.transfer == Transfer::Move && self.entry == *item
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

impl Change {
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
        row.drag_over::<Entry>(move |s, item, _, _| {
            if item.path.parent() == Some(&target) || target.starts_with(&item.path) {
                s
            } else {
                s.bg(rgb(ui.selected))
                    .text_color(rgb(ui.link))
                    .border_1()
                    .border_color(rgb(ui.accent))
            }
        })
        .on_drop(cx.listener(move |v, item: &Entry, _, cx| {
            cx.stop_propagation();
            if item.path.parent() != Some(&folder) && item.path != folder {
                v.change_entry(
                    item.clone(),
                    Change::Transfer(Transfer::Move, folder.clone()),
                    None,
                    cx,
                );
            }
        }))
    }

    pub(super) fn can_remove(&mut self, path: &Path, cx: &mut Context<Self>) -> bool {
        if self.file.as_ref().is_some_and(|p| p.starts_with(path))
            && let Some(kind) = self.guard_edit(cx)
        {
            cx.emit(kind);
            return false;
        }
        true
    }

    pub(super) fn change_entry(
        &mut self,
        item: Entry,
        change: Change,
        dialog: Option<gpui::WeakEntity<Dialog>>,
        cx: &mut Context<Self>,
    ) {
        let rename = matches!(change, Change::Rename(_));
        let remove = !matches!(change, Change::Transfer(Transfer::Copy, _));
        if self.changing.is_some() || remove && !self.can_remove(&item.path, cx) {
            return;
        }
        self.notice = None;
        self.cancel_navigation();
        let copy = (!remove).then(CancelOnDrop::default);
        let canceled = copy.as_ref().map(CancelOnDrop::flag).unwrap_or_default();
        let job = cx.background_spawn(async move {
            let result = change.run(&item, &canceled);
            (item, result)
        });
        let task = cx.spawn(async move |this, cx| {
            let (item, result) = job.await;
            let _ = this.update(cx, |v, cx| {
                let canceled = v.changing.take().is_some_and(|r| r.canceled());
                let waiting = tr(data::WAIT);
                if let Some(edit) = v.editor_mut()
                    && edit.error.as_deref() == Some(waiting)
                {
                    edit.error = None;
                }
                let dest = match result {
                    Ok((dest, warning)) => {
                        v.notice = warning;
                        dest
                    }
                    Err(error) => {
                        if let Some(dialog) = dialog {
                            Dialog::finish(dialog, Err(error), cx);
                        } else {
                            v.notice = (!canceled).then_some(error);
                        }
                        cx.notify();
                        return;
                    }
                };
                if let Some(dialog) = dialog {
                    Dialog::finish(dialog, Ok(()), cx);
                }
                if remove {
                    if v.clipboard
                        .as_ref()
                        .is_some_and(|clip| clip.entry.path.starts_with(&item.path))
                    {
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
                    v.dirs.retain(|d, _| !d.starts_with(&item.path));
                    if let Some(parent) = item.path.parent()
                        && v.dirs.contains_key(parent)
                        && dest.as_deref().and_then(Path::parent) != Some(parent)
                    {
                        v.expand(parent.to_owned(), cx);
                    }
                    if let Some(selected) = &v.selection
                        && let Ok(suffix) = selected.strip_prefix(&item.path)
                    {
                        v.selection = dest.as_ref().filter(|d| d.starts_with(&v.root)).map(|d| {
                            if suffix.as_os_str().is_empty() {
                                d.clone()
                            } else {
                                d.join(suffix)
                            }
                        });
                    }
                    if let Some(file) = v.file.as_ref()
                        && let Ok(suffix) = file.strip_prefix(&item.path)
                    {
                        let new = dest.as_ref().filter(|d| d.starts_with(&v.root)).map(|d| {
                            if item.is_dir {
                                d.join(suffix)
                            } else {
                                d.clone()
                            }
                        });
                        if new.is_some() || v.guard_edit(cx).is_none() {
                            v.file = new;
                            v.restore_file_address(cx);
                            if v.file.is_none() {
                                v.pages.remove(&Kind::Editor);
                                v.file_scope = false;
                            }
                        } else if let Some(edit) = v.editor_mut() {
                            edit.error = Some(data::gone().into());
                        }
                    }
                }
                if let Some(parent) = dest.as_deref().and_then(Path::parent)
                    && parent.starts_with(&v.root)
                {
                    v.expand(parent.to_owned(), cx);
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
