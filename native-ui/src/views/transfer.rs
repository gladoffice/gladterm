//! One local file operation path for the menu, clipboard and drag targets.
use super::{
    Entry, UiColors, Views, button, data, display_path, editor_views, files_views, git, git_views,
    msg, multi, notice, tr,
};
use crate::platform::{files, process::CancelOnDrop};
use crate::tabs::dialog::{self, Dialog, Prompt};
use gpui::{App, Context, Div, Entity, FocusHandle, Task, Window, div, prelude::*, rgb};
use std::{
    collections::{HashMap, HashSet},
    ffi::{OsStr, OsString},
    io,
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

impl gpui::Global for Clip {}

impl Clip {
    pub fn get(cx: &App) -> Option<&Self> {
        cx.try_global::<Self>()
    }

    pub fn store(selection: &[Entry], transfer: Transfer, cx: &mut App) {
        let mut entries = multi::roots(selection);
        // Visible rows and rename batches both need fast clipboard lookups.
        entries.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        cx.set_global(Self { entries, transfer });
        Self::redraw(cx);
    }

    fn redraw(cx: &mut App) {
        for files in files_views(cx) {
            cx.notify(files.entity_id());
        }
    }

    pub(super) fn invalidate(moves: &[Relocation<'_>], cx: &mut App) {
        if Self::get(cx).is_some_and(|clip| {
            moves.iter().any(|&(from, _)| {
                let i = clip
                    .entries
                    .partition_point(|entry| entry.path.as_path() < from);
                clip.entries
                    .get(i)
                    .is_some_and(|entry| entry.path.starts_with(from))
            })
        }) {
            cx.remove_global::<Self>();
            Self::redraw(cx);
        }
    }

    pub fn is_cut(&self, item: &Entry) -> bool {
        self.transfer == Transfer::Move
            && self
                .entries
                .binary_search_by(|e| e.path.cmp(&item.path))
                .is_ok_and(|i| self.entries[i].inode == item.inode)
    }
}

pub(super) type Relocation<'a> = (&'a Path, Option<&'a Path>);

/// Where a path at or below a moved entry went. None is outside or in the Trash.
pub(crate) fn relocated(path: &Path, (from, to): Relocation<'_>) -> Option<PathBuf> {
    let (suffix, to) = (path.strip_prefix(from).ok()?, to?);
    Some(if suffix.as_os_str().is_empty() {
        to.to_owned()
    } else {
        to.join(suffix)
    })
}

#[derive(Clone)]
pub(super) enum Change {
    Transfer(Transfer, PathBuf),
    Rename(PathBuf),
    /// Copy each entry beside itself under a free name.
    Duplicate,
    Trash,
    /// Undo a move. The current paths lead to the old ones.
    Back(HashMap<PathBuf, PathBuf>),
}

/// The last move of this pane. It can be undone until the next one.
pub(super) struct Moved {
    text: String,
    /// Each entry at its new place, and its old path.
    entries: Vec<(Entry, PathBuf)>,
}

impl Moved {
    fn new(completed: &[(Entry, Option<PathBuf>)]) -> Option<Self> {
        let entries: Vec<_> = completed
            .iter()
            .filter_map(|(item, dest)| {
                let moved = Entry {
                    path: dest.clone()?,
                    details: None,
                    ..item.clone()
                };
                Some((moved, item.path.clone()))
            })
            .collect();
        let folder = entries.first()?.0.path.parent()?;
        let old: Vec<_> = completed.iter().map(|(item, _)| item.clone()).collect();
        Some(Self {
            text: msg(
                "Moved {} from {} to {}.",
                &[
                    &names(&old),
                    &parents(old.iter().map(|item| &item.path)),
                    &display_path(folder),
                ],
            ),
            entries,
        })
    }
}

pub(super) fn some(items: Vec<String>) -> String {
    let first = items[..items.len().min(3)].join(", ");
    if items.len() > 3 {
        format!("{first}…")
    } else {
        first
    }
}

pub(super) fn names(entries: &[Entry]) -> String {
    let name = |e: &Entry| display_path(Path::new(e.path.file_name().unwrap_or_default()));
    let names = some(entries.iter().map(name).collect());
    match entries.len() {
        1 => names,
        n => format!("{} ({names})", msg("{} items", &[&n])),
    }
}

fn parents<'a>(paths: impl Iterator<Item = &'a PathBuf>) -> String {
    let mut folders: Vec<_> = paths.filter_map(|path| path.parent()).collect();
    folders.sort_unstable();
    folders.dedup();
    some(folders.into_iter().map(display_path).collect())
}

/// The entries that are standard folders or contain one.
pub(super) fn standard_warning(entries: &[Entry]) -> Option<String> {
    let folders = files::standard_folders();
    let standard: Vec<_> = entries
        .iter()
        .filter(|item| {
            folders
                .iter()
                .any(|folder| files::within(folder, &item.path))
        })
        .map(|item| display_path(&item.path))
        .collect();
    (!standard.is_empty()).then(|| {
        msg(
            "Programs look for files and settings in {}. They may not find them after this change.",
            &[&some(standard)],
        )
    })
}

/// Moves finish in one step. Only a copy can be canceled.
pub(super) struct Running {
    _task: Task<()>,
    copy: Option<CancelOnDrop>,
    moving: Vec<PathBuf>,
    /// A command waits for the result.
    pub(super) report: Option<async_channel::Sender<Report>>,
}

/// What a command learns about its change.
pub(crate) struct Report {
    pub completed: Vec<(PathBuf, Option<PathBuf>)>,
    pub warning: Option<String>,
    pub error: Option<String>,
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
    warnings: Vec<String>,
    error: Option<String>,
}

/// The path with `word` and a number from two on at the end of its name. A
/// folder has no extension, and that of "a.tar.gz" has two parts.
pub(super) fn numbered(path: &Path, is_dir: bool, word: &str, n: usize) -> PathBuf {
    let whole = Path::new(path.file_name().unwrap_or_default());
    let (mut stem, mut extension) = (whole, OsString::new());
    while !is_dir && let Some(end) = stem.extension() {
        // Only "tar" can come before another one.
        if !extension.is_empty() && end != "tar" {
            break;
        }
        extension = [OsStr::new("."), end, &extension].into_iter().collect();
        stem = Path::new(stem.file_stem().unwrap_or_default());
    }
    let mut name = stem.as_os_str().to_owned();
    name.push(word);
    if n > 1 {
        name.push(format!(" {n}"));
    }
    name.push(extension);
    path.with_file_name(name)
}

/// Run `op` with a path through the real folder of an entry, which stays the
/// same one meanwhile. No folder above may be a link.
pub(super) fn pinned<T>(path: &Path, op: impl FnOnce(&Path) -> io::Result<T>) -> io::Result<T> {
    // The drive on Windows.
    let root = path.ancestors().last().unwrap();
    files::with_project_file(root, path.strip_prefix(root).unwrap(), op)
}

fn taken(old: &Path) -> String {
    msg(
        "Cannot undo the move. {} exists again.",
        &[&display_path(old)],
    )
}

impl Change {
    fn copies(&self) -> bool {
        matches!(self, Self::Transfer(Transfer::Copy, _) | Self::Duplicate)
    }

    // Refuse the whole selection before writing if a name is taken, two
    // sources would collide, or a destination lies inside any selected tree.
    // run() rechecks identity and publishes without overwriting on each step.
    fn preflight(&self, entries: &[Entry], canceled: &AtomicBool) -> Result<(), String> {
        if let Self::Back(old) = self {
            for entry in entries {
                if entry.fetch_details().is_none() {
                    return Err(msg(
                        "Cannot undo the move. {} was changed or moved again.",
                        &[&display_path(&entry.path)],
                    ));
                }
                let old = &old[&entry.path];
                if old.symlink_metadata().is_ok() {
                    return Err(taken(old));
                }
            }
            return Ok(());
        }
        if entries.len() < 2 {
            return Ok(());
        }
        let folder = if let Self::Transfer(_, folder) = self {
            Some(files::canonicalize(folder).map_err(|error| {
                msg(
                    "Cannot transfer {}. Check the destination and permissions. {}",
                    &[&display_path(folder), &error],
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
                if entry.is_dir && files::within(folder, &entry.path) {
                    return Err(tr("Choose a destination outside this folder.").into());
                }
                let name = entry.path.file_name().unwrap();
                if !seen.insert(name) || folder.join(name).symlink_metadata().is_ok() {
                    conflicts.push(display_path(Path::new(name)));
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
                    result.warnings.extend(warning);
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
            io::ErrorKind::AlreadyExists if let Self::Back(old) = self => taken(&old[path]),
            io::ErrorKind::AlreadyExists if matches!(self, Self::Rename(_)) => {
                tr("That name is taken. Choose a different name.").to_owned()
            }
            io::ErrorKind::AlreadyExists => {
                tr("That name is taken. Choose a different folder.").to_owned()
            }
            io::ErrorKind::CrossesDevices => {
                tr("Move works on one drive. Copy the item to the other drive first.").to_owned()
            }
            _ if cfg!(windows) && matches!(self, Self::Trash) => msg(
                "Cannot move {} to the Recycle Bin. {}",
                &[&path.display(), &e],
            ),
            _ if cfg!(target_os = "linux") && matches!(self, Self::Trash) => msg(
                "Cannot move {} to Trash. Check GIO and folder permissions. {}",
                &[&display_path(path), &e],
            ),
            // These messages already say what to do.
            io::ErrorKind::Other => e.to_string(),
            _ => msg(
                "Cannot transfer {}. Check the destination and permissions. {}",
                &[&display_path(path), &e],
            ),
        };
        let dest = match self {
            Self::Trash => None,
            Self::Rename(path) => Some(path.clone()),
            Self::Back(old) => Some(old[path].clone()),
            // The copy below still refuses a name that is taken in between.
            Self::Duplicate => (1..)
                .map(|n| numbered(path, item.is_dir, " copy", n))
                .find(|path| path.symlink_metadata().is_err()),
            Self::Transfer(_, folder) => {
                let folder = files::canonicalize(folder).map_err(error)?;
                if item.is_dir && files::within(&folder, path) {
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
        let written = pinned(path, |source| {
            let meta = files::link_info(source)?;
            if !item.identifies(&meta) {
                return Err(io::Error::other(tr(
                    "This item changed. Refresh Files and select it again.",
                )));
            }
            if let Some(target) = &dest {
                pinned(target, |new| {
                    if self.copies() {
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
        let warning = written.map(|(name, flaw)| msg(flaw, &[&display_path(Path::new(&name))]));
        Ok((dest, warning))
    }
}

impl Views {
    /// Ask first if the caller wants it or a standard folder would change. The
    /// dialog starts at Cancel. Other changes start at once. Finding the standard
    /// folders reads files, so the pane is busy until then.
    pub(super) fn review_change(
        &mut self,
        entries: Vec<Entry>,
        change: Change,
        ask: bool,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        if change.copies() {
            return self.change_entries(entries, change, None, cx);
        }
        if self.updating() {
            return;
        }
        let items = entries.clone();
        let warning = cx.background_spawn(async move { standard_warning(&items) });
        let task = cx.spawn_in(w, async move |this, cx| {
            let warning = warning.await;
            let _ = this.update_in(cx, |v, w, cx| {
                v.changing = None;
                cx.notify();
                if (ask || warning.is_some()) && Dialog::is_open(w, cx) {
                    // The user went on. The question would replace what they typed.
                    let text = "Finish the current operation in the main window first.";
                    v.notice = Some(tr(text).into());
                    return;
                }
                v.confirm_first(entries, change, ask, warning, w, cx);
            });
        });
        self.changing = Some(Running {
            _task: task,
            copy: None,
            moving: Vec::new(),
            report: None,
        });
        cx.notify();
    }

    /// The question of `review_change`, if it needs one.
    pub(super) fn confirm_first(
        &mut self,
        entries: Vec<Entry>,
        change: Change,
        ask: bool,
        warning: Option<String>,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        let from = parents(entries.iter().map(|item| &item.path));
        let (action, question) = match &change {
            Change::Transfer(Transfer::Move, folder) if ask || warning.is_some() => (
                tr("Move"),
                msg(
                    "Move {} from {} to {}?",
                    &[&names(&entries), &from, &display_path(folder)],
                ),
            ),
            Change::Back(old) if warning.is_some() => (
                tr("Move"),
                msg(
                    "Move {} from {} to {}?",
                    &[&names(&entries), &from, &parents(old.values())],
                ),
            ),
            Change::Rename(path) if warning.is_some() => (
                tr("Rename"),
                msg(
                    "Rename {} to {}?",
                    &[
                        &display_path(&entries[0].path),
                        &display_path(Path::new(path.file_name().unwrap())),
                    ],
                ),
            ),
            _ => return self.change_entries(entries, change, None, cx),
        };
        if !self.can_change(&entries, matches!(change, Change::Rename(_)), cx) {
            return;
        }
        let views = cx.weak_entity();
        Dialog::open(
            action,
            question,
            Prompt::Confirm { action, warning },
            w,
            cx,
            move |_, dialog, _, cx| {
                views.update(cx, |v, cx| {
                    v.confirm_change(entries.clone(), change.clone(), dialog, cx)
                })?
            },
        );
    }

    /// Start the change of a dialog. It stays open with an error while a command
    /// changes files with this pane, because only its own change can finish it.
    pub(super) fn confirm_change(
        &mut self,
        entries: Vec<Entry>,
        change: Change,
        dialog: gpui::WeakEntity<Dialog>,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<dialog::Outcome> {
        anyhow::ensure!(!self.updating(), tr("Updating files…"));
        self.change_entries(entries, change, Some(dialog), cx);
        Ok(if self.updating() {
            dialog::Outcome::Pending
        } else {
            dialog::Outcome::Done
        })
    }

    fn undo_move(&mut self, w: &Window, cx: &mut Context<Self>) {
        let Some(moved) = &self.moved else { return };
        let entries = moved.entries.iter().map(|(item, _)| item.clone());
        let old = moved.entries.iter();
        let old = old.map(|(item, old)| (item.path.clone(), old.clone()));
        let (entries, back) = (entries.collect(), Change::Back(old.collect()));
        self.review_change(entries, back, false, w, cx);
    }

    /// What the last move did, with a way back.
    pub(super) fn last_move(&self, ui: UiColors, cx: &Context<Self>) -> Option<Div> {
        let moved = self.moved.as_ref().filter(|_| !self.updating())?;
        let undo =
            button(ui, "Undo", false).on_click(cx.listener(|v, _, w, cx| v.undo_move(w, cx)));
        let close = super::browser::tool("Close", crate::icon!("x", 14.), ui).on_click(
            cx.listener(|v, _, _, cx| {
                v.moved = None;
                cx.notify();
            }),
        );
        Some(
            div()
                .flex_none()
                .border_t_1()
                .border_color(rgb(ui.border))
                .child(notice(ui, &moved.text).pb_1())
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap_1()
                        .px_2()
                        .pb_2()
                        .child(undo)
                        .child(close),
                ),
        )
    }

    /// An open document with edits that this change would lose.
    pub(super) fn unsaved(
        entries: &[Entry],
        rename: bool,
        cx: &App,
    ) -> Option<(Entity<Self>, FocusHandle)> {
        editor_views(cx).into_iter().find_map(|editor| {
            let view = editor.read(cx);
            let (_, target) = view
                .dirty_documents(cx)
                .find(|(path, _)| entries.iter().any(|item| path.starts_with(&item.path)))?;
            let target = target.clone();
            // Renaming keeps open buffers (including drafts) attached to the
            // same inode. A save, however, replaces that inode.
            let keep = rename && !view.editor_saving();
            (!keep).then_some((editor, target))
        })
    }

    pub(super) fn can_change(
        &mut self,
        entries: &[Entry],
        rename: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.updating() {
            return false;
        }
        if let Some((editor, target)) = Self::unsaved(entries, rename, cx) {
            editor.update(cx, |v, cx| {
                v.select_buffer(&target, cx);
                // Stay in Files. A second Delete must not reach the document.
                v.guard_edit(cx);
            });
            self.notice = Some(tr("Save or discard your edits first.").into());
            cx.notify();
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
        let remove = !change.copies();
        let transfer = matches!(change, Change::Transfer(Transfer::Move, _));
        let undo = matches!(change, Change::Back(_));
        if self.updating() || remove && !self.can_change(&entries, rename, cx) {
            return;
        }
        self.notice = None;
        self.cancel_navigation();
        let copy = (!remove).then(CancelOnDrop::default);
        let canceled = copy.as_ref().map(CancelOnDrop::flag).unwrap_or_default();
        let count = entries.len();
        let moving = if remove {
            entries.iter().map(|item| item.path.clone()).collect()
        } else {
            Vec::new()
        };
        let job = cx.background_spawn(async move { change.perform(entries, &canceled) });
        let task = cx.spawn(async move |this, cx| {
            let mut result = job.await;
            let _ = this.update(cx, |v, cx| {
                let running = v.changing.take();
                let canceled = running.as_ref().is_some_and(Running::canceled);
                let report = running.and_then(|r| r.report);
                let command = report.is_some();
                if let Some(report) = report {
                    let completed = result.completed.iter();
                    // The button in the window stops a copy without an error.
                    let stopped = canceled && result.completed.len() < count;
                    let _ = report.try_send(Report {
                        completed: completed
                            .map(|(item, dest)| (item.path.clone(), dest.clone()))
                            .collect(),
                        warning: (!result.warnings.is_empty()).then(|| result.warnings.join("\n")),
                        error: if stopped {
                            Some("The copy was canceled in the window.".into())
                        } else {
                            result.error.clone()
                        },
                    });
                }
                if remove {
                    for editor in editor_views(cx) {
                        if editor.read(cx).editor_error() == Some(tr(data::WAIT)) {
                            editor.update(cx, |view, cx| {
                                view.editor_mut().unwrap().error = None;
                                cx.notify();
                            });
                        }
                    }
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
                // A long list would cover the tree.
                let more = result.warnings.len() > 3;
                result.warnings.truncate(3);
                let mut warning = result.warnings.join(" · ");
                if more {
                    warning.push_str(" …");
                }
                v.notice = if done < count {
                    let mut status = format!("{} {done}/{count}", tr("Completed"));
                    if !canceled && let Some(error) = result.error {
                        status.push_str(&format!(" · {error}"));
                    }
                    if !warning.is_empty() {
                        status.push_str(&format!(" · {warning}"));
                    }
                    Some(status)
                } else {
                    (!warning.is_empty()).then_some(warning).or_else(|| {
                        // A copy of the root lands beside it, where this tree ends.
                        let copy = result.completed[0].1.as_ref()?;
                        let hidden = !remove && !command && !copy.starts_with(&v.root);
                        hidden.then(|| msg("Copied to {}", &[&super::display_path(copy)]))
                    })
                };
                if remove {
                    v.multi.clear();
                    let moved = result
                        .completed
                        .iter()
                        .map(|(item, dest)| (item.path.as_path(), dest.as_deref()))
                        .collect::<Vec<_>>();
                    let items = result.completed.iter().map(|(item, _)| item);
                    let folders = items.map(|item| (!item.link).then_some(item.is_dir));
                    v.broadcast_moves(&moved, &folders.collect::<Vec<_>>(), cx);
                }
                if transfer {
                    // A command never takes away the way back that is offered.
                    if !command || v.moved.is_none() {
                        v.moved = Moved::new(&result.completed);
                    }
                } else if undo && let Some(moved) = &mut v.moved {
                    let back = |path: &PathBuf| {
                        let mut done = result.completed.iter();
                        done.any(|(_, dest)| dest.as_ref() == Some(path))
                    };
                    moved.entries.retain(|(_, old)| !back(old));
                    if moved.entries.is_empty() {
                        v.moved = None;
                    }
                }
                let mut changed = HashSet::new();
                for (item, dest) in &result.completed {
                    if remove && let Some(parent) = item.path.parent() {
                        changed.insert(parent);
                    }
                    if let Some(parent) = dest.as_deref().and_then(Path::parent) {
                        changed.insert(parent);
                    }
                }
                let target = result.completed[0].1.as_deref().and_then(Path::parent);
                v.show_changed(changed, target, cx);
            });
        });
        self.changing = Some(Running {
            _task: task,
            copy,
            moving,
            report: None,
        });
        cx.notify();
    }

    /// Read these folders again everywhere, and open `target` in this pane.
    pub(super) fn show_changed(
        &mut self,
        mut folders: HashSet<&Path>,
        target: Option<&Path>,
        cx: &mut Context<Self>,
    ) {
        Self::refresh_worktrees(&folders, cx);
        for files in files_views(cx) {
            if files.entity_id() != cx.entity_id() {
                files.update(cx, |view, cx| view.refresh_folders(&folders, cx));
            }
        }
        if let Some(target) = target
            && target.starts_with(&self.root)
            && !self.dirs.contains_key(target)
        {
            self.expand(target.to_owned(), cx);
            folders.remove(target);
        }
        self.refresh_folders(&folders, cx);
        cx.notify();
    }

    /// A move or trash could take a file away while its replacement is staged.
    pub(super) fn moving(path: &Path, cx: &App) -> bool {
        files_views(cx).iter().any(|files| {
            files
                .read(cx)
                .changing
                .as_ref()
                .is_some_and(|r| r.moving.iter().any(|source| path.starts_with(source)))
        })
    }

    // Saving atomically replaces the file. Refresh its identity everywhere
    // before another pane can use a cut or copied entry.
    pub(super) fn update_saved_entry(
        path: &Path,
        old_inode: u64,
        inode: u64,
        details: data::Details,
        cx: &mut App,
    ) {
        if let Some(i) = Clip::get(cx).and_then(|clip| {
            clip.entries
                .binary_search_by(|entry| entry.path.as_path().cmp(path))
                .ok()
        }) {
            let entry = &mut cx.global_mut::<Clip>().entries[i];
            if entry.inode == old_inode {
                entry.inode = inode;
                entry.details = Some(details);
            }
        }
        for files in files_views(cx) {
            files.update(cx, |view, cx| {
                view.saved_row(path, old_inode, inode, details, cx)
            });
        }
        Self::refresh_worktrees(&HashSet::from([path]), cx);
    }

    fn refresh_worktrees(affected: &HashSet<&Path>, cx: &mut App) {
        for git in git_views(cx) {
            let view = git.read(cx);
            // A hidden list of changes loads them when it is shown again.
            if (view.visible || view.git_panel.source_open())
                && affected.iter().any(|path| path.starts_with(&view.root))
            {
                git.update(cx, |v, cx| {
                    if v.git_panel.source_open() {
                        v.files_changed(cx);
                    } else if v.git == git::Mode::Worktree {
                        v.refresh(cx);
                    }
                });
            }
        }
    }

    /// A change of files is running. The next one has to wait.
    pub(super) fn updating(&self) -> bool {
        self.changing.is_some()
    }

    /// A file operation is still running, or a canceled one is cleaning up.
    pub(crate) fn busy(&self) -> bool {
        self.updating() || !self.archives.is_empty()
    }

    fn cancel_copy(&mut self, cx: &mut Context<Self>) {
        if let Some(copy) = self.changing.as_ref().and_then(|r| r.copy.as_ref()) {
            copy.cancel();
        }
        cx.notify();
    }

    /// Everything that `busy` means, because the window closes.
    pub(crate) fn cancel_transfer(&mut self, cx: &mut Context<Self>) {
        self.cancel_copy(cx);
        for job in &self.archives {
            job.cancel();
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
        Some(row.child(notice(ui, label).flex_1().min_w_0()).when(
            running.copy.is_some() && !canceled,
            |row| {
                row.child(
                    button(ui, "Cancel", false)
                        .flex_none()
                        .on_click(cx.listener(|v, _, _, cx| v.cancel_copy(cx))),
                )
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::files::{Inspect, MetadataExt, symlink};
    use std::fs;

    fn entry(path: &Path) -> Entry {
        let metadata = crate::platform::files::link_info(path).unwrap();
        Entry {
            details: None,
            inode: metadata.ino(),
            path: path.into(),
            is_dir: metadata.is_dir(),
            link: false,
        }
    }

    #[test]
    fn a_number_goes_before_the_whole_extension() {
        for (name, is_dir, word, n, expected) in [
            ("a.txt", false, " copy", 1, "a copy.txt"),
            ("a.txt", false, " copy", 2, "a copy 2.txt"),
            ("a.txt", true, " copy", 1, "a.txt copy"),
            ("a.txt", false, "", 1, "a.txt"),
            ("a.tar.gz", false, "", 2, "a 2.tar.gz"),
            (".profile", false, "", 3, ".profile 3"),
            ("项目.zip", false, "", 2, "项目 2.zip"),
        ] {
            let path = numbered(&Path::new("/x").join(name), is_dir, word, n);
            assert_eq!(path, Path::new("/x").join(expected));
        }
    }

    #[test]
    fn preflight_checks_all_names_before_the_first_move() {
        let dir = files::tempdir().unwrap();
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
    fn undo_moves_back_only_the_same_entries_to_free_places() {
        let dir = tempfile::tempdir().unwrap();
        let root = files::canonicalize(dir.path()).unwrap();
        let target = root.join("target");
        fs::create_dir(&target).unwrap();
        let (a, b) = (root.join("a"), root.join("b"));
        fs::create_dir(&a).unwrap();
        fs::write(&b, "original").unwrap();
        let canceled = AtomicBool::new(false);
        let go = Change::Transfer(Transfer::Move, target.clone());
        let done = go.perform(vec![entry(&a), entry(&b)], &canceled).completed;
        let moved = Moved::new(&done).unwrap();
        assert!(moved.text.contains(&target.display().to_string()));
        let undo = || {
            let old = moved.entries.iter();
            let old = old.map(|(item, old)| (item.path.clone(), old.clone()));
            let entries = moved.entries.iter().map(|(item, _)| item.clone());
            Change::Back(old.collect()).perform(entries.collect(), &canceled)
        };

        // One taken place keeps everything at the destination.
        fs::write(&b, "new").unwrap();
        let result = undo();
        assert!(result.error.is_some() && result.completed.is_empty());
        assert!(!a.exists());
        fs::remove_file(&b).unwrap();

        // Another file took the name of a moved one.
        fs::rename(target.join("b"), target.join("kept")).unwrap();
        fs::write(target.join("b"), "other").unwrap();
        assert!(undo().error.is_some());
        assert!(!a.exists() && !b.exists());
        fs::rename(target.join("kept"), target.join("b")).unwrap();

        assert_eq!(undo().completed.len(), 2);
        assert!(a.is_dir());
        assert_eq!(fs::read_to_string(b).unwrap(), "original");
    }

    #[test]
    fn batch_copy_recurses_once_and_rejects_a_selected_descendant_as_target() {
        let dir = files::tempdir().unwrap();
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
        let dir = files::tempdir().unwrap();
        let path = dir.path().join("source");
        fs::write(&path, "original").unwrap();
        let item = Entry {
            details: None,
            inode: path.info().unwrap().ino(),
            path: path.clone(),
            is_dir: false,
            link: false,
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
