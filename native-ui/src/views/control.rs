//! What commands need from a Files view. They use the same calls as its
//! toolbar and menus, and never move the focus.
use super::{
    Entry, Follow, Kind, Look, Mode, Views, archive,
    look::Column,
    multi, properties,
    transfer::{Change, Report, Transfer},
};
pub(crate) use super::{
    archive::Work,
    edit::{Matches, Query, Spot},
    git::GitTarget,
};
use crate::{
    checksums,
    platform::{
        archive::{Format, Level},
        files,
    },
    plugin_paths,
};
use anyhow::{Result, ensure};
use futures_lite::future;
use gladterm_control::commands::{
    Code, Failure,
    file::{
        ArchiveFormat, Changed, Changes, ColumnInfo, ColumnWidth, CompressionLevel, Entries,
        EntryInfo, FilesView, Made, Order, Properties, Property, Step, ViewMode,
    },
};
use gladterm_control::permission;
use gpui::{App, AsyncWindowContext, Context, Entity, Window};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    time::Duration,
};

/// Where a view is.
#[derive(Clone, Default)]
pub(crate) struct Place {
    pub view: u64,
    pub tab: Option<usize>,
    pub dock: Option<String>,
    pub visible: bool,
}

/// A result that takes longer is reported as still loading.
const PATIENCE: Duration = Duration::from_secs(10);

pub(crate) fn failed(message: impl Into<String>) -> anyhow::Error {
    failure(message).into()
}

fn failure(message: impl Into<String>) -> Failure {
    Failure::new(Code::Failed, message)
}

/// Wait until a view is ready. Nothing runs while it does not change.
pub(crate) async fn settle<V: 'static>(
    view: &Entity<V>,
    ready: impl Fn(&V, &App) -> bool,
    cx: &mut AsyncWindowContext,
) -> Result<bool> {
    settle_within(PATIENCE, view, ready, cx).await
}

pub(crate) async fn settle_within<V: 'static>(
    limit: Duration,
    view: &Entity<V>,
    ready: impl Fn(&V, &App) -> bool,
    cx: &mut AsyncWindowContext,
) -> Result<bool> {
    let (tx, rx) = async_channel::bounded(1);
    let _watch = cx.update(|_, cx| {
        cx.observe(view, move |_, _| {
            let _ = tx.try_send(());
        })
    })?;
    let wait = async {
        loop {
            let done = view.read_with(cx, |v, cx| ready(v, cx));
            if done {
                return true;
            }
            if rx.recv().await.is_err() {
                return false;
            }
        }
    };
    let late = async {
        async_io::Timer::after(limit).await;
        false
    };
    Ok(future::or(wait, late).await)
}

/// The same item without links in the folders above it, as Files lists it.
pub(crate) fn listed(path: &Path) -> Result<PathBuf, Failure> {
    files::entry_path(path).map_err(|e| unavailable(path, &e))
}

/// The item as the tree of a view with this folder names it.
pub(crate) fn in_view(root: &Path, path: &Path) -> Result<PathBuf, Failure> {
    let real = listed(path)?;
    if let Ok(base) = files::canonicalize(root)
        && let Ok(relative) = real.strip_prefix(base)
        && !relative.as_os_str().is_empty()
    {
        return Ok(root.join(relative));
    }
    Ok(real)
}

/// Resolve all links of an existing file or folder.
pub(crate) fn existing(path: &Path) -> Result<PathBuf, Failure> {
    files::canonicalize(path).map_err(|e| unavailable(path, &e))
}

pub(crate) fn unavailable(path: &Path, error: &std::io::Error) -> Failure {
    let code = Failure::from(std::io::Error::from(error.kind())).code;
    Failure::new(code, format!("Cannot open {}. {error}", path.display()))
}

pub(crate) fn existing_folder(path: &Path) -> Result<PathBuf, Failure> {
    let folder = existing(path)?;
    if folder.is_dir() {
        Ok(folder)
    } else {
        Err(Failure::usage(format!(
            "{} is not a folder.",
            path.display()
        )))
    }
}

/// The repository of a command, and its file as Git views name it. A deleted
/// file still has changes, so it does not have to exist.
pub(crate) fn repository(
    view: &Path,
    folder: Option<&Path>,
    file: Option<&Path>,
) -> Result<(PathBuf, Option<PathBuf>), Failure> {
    let near = |file: &Path| {
        let mut folders = file.ancestors().skip(1);
        folders.find(|folder| folder.is_dir()).map(Path::to_owned)
    };
    let folder = match (folder, file.and_then(near)) {
        (Some(folder), _) => existing_folder(folder)?,
        (None, Some(folder)) => existing(&folder)?,
        (None, None) => view.to_owned(),
    };
    let root = super::git::repository(&folder)?;
    let Some(file) = file else {
        return Ok((root, None));
    };
    let real = in_view(&root, file).unwrap_or_else(|_| {
        // Only its last folder is gone or the file itself.
        near(file)
            .and_then(|near| {
                Some(
                    files::canonicalize(&near)
                        .ok()?
                        .join(file.strip_prefix(near).ok()?),
                )
            })
            .unwrap_or_else(|| file.to_owned())
    });
    if !real.starts_with(&root) {
        return Err(Failure::usage(format!(
            "{} is outside of {}.",
            file.display(),
            root.display()
        )));
    }
    Ok((root, Some(real)))
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn column_name(column: Column) -> String {
    // The settings file uses the same names.
    serde_json::to_value(column)
        .ok()
        .and_then(|name| name.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// Names of the same form for the rows that are no columns.
fn property_name(title: &str) -> String {
    let column = all_columns().find(|column| column.title() == title);
    column.map_or_else(
        || title.to_lowercase().replace([' ', '-'], "_"),
        column_name,
    )
}

fn all_columns() -> impl Iterator<Item = Column> {
    Column::GROUPS
        .iter()
        .flat_map(|(_, columns)| columns.iter().copied())
}

pub(crate) fn columns() -> Vec<ColumnInfo> {
    all_columns()
        .map(|column| ColumnInfo {
            column: column_name(column),
            title: column.title().into(),
            width: column.width(),
        })
        .collect()
}

fn parse_column(name: &str) -> Result<Column, Failure> {
    all_columns()
        .find(|column| column_name(*column) == name)
        .ok_or_else(|| Failure::usage(format!("Unknown column {name:?}. See file columns.")))
}

type Widths = (Option<u16>, Vec<(Column, u16)>);

/// `size:90,modified`, or `default`. The name is always first.
fn parse_columns(list: &str) -> Result<Widths, Failure> {
    if list == "default" {
        return Ok((None, Look::columns()));
    }
    let (mut name_width, mut columns) = (None, Vec::<(Column, u16)>::new());
    for part in list.split(',').filter(|part| !part.is_empty()) {
        let (name, width) = match part.split_once(':') {
            Some((name, width)) => {
                let width = width.parse().ok().filter(|w| (40..=2000).contains(w));
                let width = width.ok_or_else(|| {
                    Failure::usage(format!("Use a width from 40 to 2000 in {part:?}."))
                })?;
                (name, Some(width))
            }
            None => (part, None),
        };
        let column = parse_column(name)?;
        if column == Column::Name {
            name_width = width;
        } else if columns.iter().any(|(c, _)| *c == column) {
            return Err(Failure::usage(format!("{name} is in the list twice.")));
        } else {
            columns.push((column, width.unwrap_or(column.width())));
        }
    }
    Ok((name_width, columns))
}

/// Changes of the look that are valid as a whole.
pub(crate) struct LookChange {
    mode: Option<Mode>,
    sort: Option<Column>,
    descending: Option<bool>,
    pub folders_first: Option<bool>,
    pub hidden: Option<bool>,
    pub ignored: Option<bool>,
    icon_size: Option<u16>,
    columns: Option<Widths>,
}

impl LookChange {
    pub fn new(
        mode: Option<ViewMode>,
        sort: Option<&str>,
        order: Option<Order>,
        icon_size: Option<u16>,
        columns: Option<&str>,
    ) -> Result<Self, Failure> {
        if let Some(size) = icon_size.filter(|size| !Look::ICONS.contains(size)) {
            return Err(Failure::usage(format!(
                "Icon size {size} is not available. Use 48, 64, 96, 128, 192 or 256."
            )));
        }
        Ok(Self {
            mode: mode.map(|mode| match mode {
                ViewMode::Icons => Mode::Icons,
                ViewMode::List => Mode::List,
                ViewMode::Details => Mode::Details,
            }),
            sort: sort.map(parse_column).transpose()?,
            descending: order.map(|order| order == Order::Descending),
            folders_first: None,
            hidden: None,
            ignored: None,
            icon_size,
            columns: columns.map(parse_columns).transpose()?,
        })
    }

    fn apply(self, look: &mut Look) {
        look.mode = self.mode.unwrap_or(look.mode);
        if let Some(sort) = self.sort {
            // As in the menu, another column starts ascending.
            look.descending &= look.sort == sort;
            look.sort = sort;
        }
        look.descending = self.descending.unwrap_or(look.descending);
        look.folders_first = self.folders_first.unwrap_or(look.folders_first);
        look.hidden = self.hidden.unwrap_or(look.hidden);
        look.ignored = self.ignored.unwrap_or(look.ignored);
        look.icon_size = self.icon_size.unwrap_or(look.icon_size);
        if let Some((name_width, columns)) = self.columns {
            look.columns = columns;
            look.name_width = name_width.unwrap_or(look.name_width);
        }
    }
}

/// The name, the session and the view of what a folder follows.
pub(super) fn follow_name(follow: &Follow) -> (&'static str, Option<u64>) {
    match follow {
        Follow::Fixed => ("fixed", None),
        Follow::Auto => ("auto", None),
        Follow::Files(view) => ("files", Some(*view)),
        Follow::Active => ("active", None),
        Follow::Session { id, .. } => ("session", Some(*id)),
        Follow::Closed => ("closed", None),
    }
}

/// A change of files that a command asks for.
pub(crate) enum FileChange {
    Rename(String),
    Move(PathBuf),
    Copy(PathBuf),
    Duplicate,
    Trash,
}

/// What an agent must not change, because the settings with its permissions
/// are there. A user has no such limit.
#[derive(Clone)]
pub(crate) struct Guard(Option<PathBuf>);

impl Guard {
    /// The profile folder is off limits for an agent.
    pub(crate) fn new(agent: bool) -> Result<Self> {
        let config = agent.then(plugin_paths::config_dir).transpose()?;
        Ok(Self(config))
    }

    /// Change what is at this path. Runs in the background.
    pub(crate) fn check(&self, path: &Path) -> Result<(), Failure> {
        match &self.0 {
            Some(config) if permission::protects(config, path) => Err(Failure::denied(format!(
                "{} belongs to the settings of GladTerm. Ask the user to change it.",
                path.display()
            ))),
            _ => Ok(()),
        }
    }

    /// Put something else at this path, or take it away with all it contains.
    pub(crate) fn check_whole(&self, path: &Path) -> Result<(), Failure> {
        self.check(path)?;
        let Some(config) = &self.0 else { return Ok(()) };
        let holds = config.ancestors().any(|folder| {
            // A link above the profile folder has a name and a target.
            folder == path
                || files::entry_path(folder).is_ok_and(|named| named == path)
                || files::canonicalize(folder).is_ok_and(|real| real.starts_with(path))
        });
        if holds {
            return Err(Failure::denied(format!(
                "{} contains the settings of GladTerm. Ask the user to change it.",
                path.display()
            )));
        }
        Ok(())
    }
}

impl Planned {
    /// Check every source and destination. Runs in the background.
    pub(crate) fn check(&self, guard: &Guard) -> Result<(), Failure> {
        for entry in &self.entries {
            let path = &entry.path;
            match &self.change {
                Change::Rename(to) => {
                    guard.check_whole(path)?;
                    guard.check_whole(to)?;
                }
                Change::Transfer(kind, folder) => {
                    if matches!(kind, Transfer::Move) {
                        guard.check_whole(path)?;
                    } else {
                        guard.check(path)?;
                    }
                    guard.check_whole(&folder.join(path.file_name().unwrap_or_default()))?;
                }
                Change::Duplicate => guard.check(path)?,
                Change::Back(old) => {
                    guard.check_whole(path)?;
                    guard.check_whole(&old[path])?;
                }
                Change::Trash => guard.check_whole(path)?,
            }
        }
        Ok(())
    }
}

/// Entries as they are now, and the change. Runs in the background.
pub(crate) struct Planned {
    entries: Vec<Entry>,
    change: Change,
}

/// The same limits as for a copy. The work checks every destination.
pub(crate) fn plan_extract(
    path: &Path,
    to: Option<&Path>,
    here: bool,
    password: Option<String>,
    guard: &Guard,
) -> Result<Work, Failure> {
    let archive = listed(path)?;
    guard.check(&archive)?;
    if !existing(path)?.is_file() {
        return Err(Failure::usage(format!("{} is not a file.", path.display())));
    }
    let to = match to {
        Some(folder) => Some(existing_folder(folder)?),
        None if here => archive.parent().map(Path::to_owned),
        None => None,
    };
    Ok(Work::Extract {
        archive,
        to,
        password,
        seen: Default::default(),
    })
}

pub(crate) fn plan_compress(
    paths: &[PathBuf],
    name: Option<String>,
    format: ArchiveFormat,
    level: CompressionLevel,
    password: Option<String>,
    hide_names: bool,
    guard: &Guard,
) -> Result<Work, Failure> {
    let format = match format {
        ArchiveFormat::Zip => Format::Zip,
        ArchiveFormat::SevenZip => Format::SevenZip,
        ArchiveFormat::TarGz => Format::TarGz,
        ArchiveFormat::TarXz => Format::TarXz,
        ArchiveFormat::TarZst => Format::TarZst,
    };
    let level = match level {
        CompressionLevel::Fast => Level::Fast,
        CompressionLevel::Normal => Level::Normal,
        CompressionLevel::Smallest => Level::Smallest,
    };
    if password.is_some() && !format.encrypts() {
        return Err(Failure::usage("Only zip and 7z archives have a password."));
    }
    if hide_names && (format != Format::SevenZip || password.is_none()) {
        return Err(Failure::usage(
            "--hide-names needs --format 7z and --password-stdin.",
        ));
    }
    if !Format::available().contains(&format) {
        return Err(failure("Install zstd to make a tar.zst archive."));
    }
    let mut paths = paths
        .iter()
        .map(|path| listed(path))
        .collect::<Result<Vec<_>, _>>()?;
    if paths.is_empty() {
        return Err(Failure::usage("Name a file or folder."));
    }
    // A folder comes right before its contents, so that nothing is added twice.
    paths.sort();
    paths.dedup_by(|path, folder| path.starts_with(folder));
    let mut entries = Vec::new();
    for path in &paths {
        if path.file_name().is_none() {
            return Err(Failure::usage("Choose something inside the root folder."));
        }
        entries.push(Entry::read(path).map_err(|e| unavailable(path, &e))?);
        guard.check(path)?;
    }
    let work = Work::Compress {
        name: name.unwrap_or_else(|| archive::default_name(&paths)),
        entries,
        format,
        level,
        password,
        hide_names,
    };
    work.check().map_err(Failure::usage)?;
    Ok(work)
}

pub(crate) fn made(result: Result<archive::Done, archive::Failure>) -> Result<Made, Failure> {
    let done = result.map_err(|error| match error {
        archive::Failure::Refused(error) => error,
        archive::Failure::Password { wrong: true } => failure("Wrong password."),
        archive::Failure::Password { wrong: false } => {
            failure("This archive needs a password. Pass it with --password-stdin.")
        }
        other => failure(other.text().unwrap_or("Canceled in the window.".into())),
    })?;
    Ok(Made {
        paths: done.paths.iter().map(|path| text(path)).collect(),
        left_out: done.removed.all().map(|path| text(path)).collect(),
    })
}

/// `standard` allows folders that programs look for by path.
pub(crate) fn plan(
    paths: &[PathBuf],
    change: FileChange,
    standard: bool,
) -> Result<Planned, Failure> {
    let mut entries = paths
        .iter()
        .map(|path| {
            let real = listed(path)?;
            if real.file_name().is_none() {
                return Err(Failure::usage("Choose something inside the root folder."));
            }
            Entry::read(&real).map_err(|e| unavailable(path, &e))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if entries.is_empty() {
        return Err(Failure::usage("Name a file or folder."));
    }
    // A folder comes right before its contents, so that nothing is changed twice.
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    entries.dedup_by(|a, b| a.path == b.path);
    let keeps = matches!(change, FileChange::Copy(_) | FileChange::Duplicate);
    if !keeps && !standard {
        let folders = files::standard_folders();
        check_standard(&entries, &folders)?;
    }
    let change = match change {
        FileChange::Rename(name) => {
            let folder = entries[0].path.parent().unwrap();
            let path = super::navigation::named_path(folder, &name).map_err(Failure::usage)?;
            Change::Rename(path)
        }
        FileChange::Move(folder) => Change::Transfer(Transfer::Move, existing_folder(&folder)?),
        FileChange::Copy(folder) => Change::Transfer(Transfer::Copy, existing_folder(&folder)?),
        FileChange::Duplicate => Change::Duplicate,
        FileChange::Trash => Change::Trash,
    };
    Ok(Planned {
        entries: multi::roots(&entries),
        change,
    })
}

/// None of the entries is a standard folder or contains one.
fn check_standard(entries: &[Entry], folders: &[PathBuf]) -> Result<(), Failure> {
    let holds = |entry: &Entry, folder: &Path| {
        let real = files::canonicalize(folder);
        folder.starts_with(&entry.path) || real.is_ok_and(|real| real.starts_with(&entry.path))
    };
    let mut entries = entries.iter();
    let found = entries.find(|entry| folders.iter().any(|folder| holds(entry, folder)));
    found.map_or(Ok(()), |entry| {
        Err(Failure::usage(format!(
            "Programs look for files and settings in {}. Add --standard-folders if the user wants this change.",
            entry.path.display()
        )))
    })
}

/// The answer to a change. Finished items count, even if a later one failed.
pub(crate) fn outcome(report: Report) -> Result<Changes> {
    let changes: Vec<_> = report
        .completed
        .iter()
        .map(|(path, to)| Changed {
            path: text(path),
            to: to.as_deref().map(text),
        })
        .collect();
    if let Some(error) = report.error {
        let done = match changes.len() {
            0 => String::new(),
            n => format!(
                " {n} finished before that, the last one was {}.",
                changes[n - 1].path
            ),
        };
        return Err(failed(error + &done));
    }
    Ok(Changes {
        changes,
        warning: report.warning,
    })
}

pub(crate) fn describe(path: &Path, total: bool, checksum: bool) -> Result<Properties, Failure> {
    let real = listed(path)?;
    let gone = || Failure::missing(format!("{} is gone.", path.display()));
    let mut rows = properties::read(&real).ok_or_else(gone)?;
    if total && real.is_dir() {
        // Files shows the number of direct items. The sum replaces it.
        let size = Column::Size.title();
        rows.retain(|row| row.title != size);
        rows.push(properties::Row {
            section: properties::GENERAL,
            title: size,
            text: properties::total(&real),
            path: None,
        });
    }
    if checksum {
        if !real.symlink_metadata().is_ok_and(|info| info.is_file()) {
            return Err(failure("Only regular files have a checksum."));
        }
        rows.push(properties::Row {
            section: properties::GENERAL,
            title: checksums::Algorithm::Sha256.name(),
            text: checksums::of_file(&real, &[checksums::Algorithm::Sha256], &Default::default())
                .map_err(|e| failure(e.to_string()))?
                .remove(0),
            path: None,
        });
    }
    rows.extend(properties::details(&real));
    let properties = rows
        .into_iter()
        .map(|row| Property {
            section: row.section.into(),
            column: property_name(row.title),
            title: row.title.into(),
            value: row.text,
        })
        .collect();
    Ok(Properties {
        path: text(&real),
        properties,
    })
}

impl Views {
    pub(crate) fn is_visible(&self) -> bool {
        self.visible
    }

    /// Somebody writes a folder or a filter in this view.
    pub(crate) fn check_writing(&self, w: &Window, cx: &App) -> Result<()> {
        let editing =
            self.address_focused(w, cx) && self.address_text(cx) != self.root.to_string_lossy();
        ensure!(
            !editing && !self.address_composing(cx),
            failed("Somebody is writing in this view. Try again later.")
        );
        Ok(())
    }

    /// The last request for a folder is answered.
    pub(crate) fn arrived(&self) -> bool {
        self.nav.pending.is_none()
    }

    pub(crate) fn files_ready(&self) -> bool {
        self.arrived() && !(self.visible && self.listing())
    }

    /// The item that `show_file` looks for is on the screen or not listed.
    pub(crate) fn revealed(&self) -> bool {
        !self.visible || !self.revealing
    }

    pub(crate) fn files_info(&self, place: &Place) -> FilesView {
        let (follow, source) = follow_name(&self.follow);
        let look = &self.look;
        let mut expanded: Vec<_> = self
            .dirs
            .keys()
            .filter(|dir| **dir != self.root)
            .map(|dir| text(dir))
            .collect();
        expanded.sort_unstable();
        FilesView {
            view: place.view,
            tab: place.tab,
            dock: place.dock.clone(),
            visible: place.visible,
            loading: !self.files_ready(),
            folder: text(&self.root),
            follow: follow.into(),
            session: source,
            mode: match look.mode {
                Mode::Icons => "icons",
                Mode::List => "list",
                Mode::Details => "details",
            }
            .into(),
            sort: column_name(look.sort),
            order: if look.descending {
                "descending"
            } else {
                "ascending"
            }
            .into(),
            folders_first: look.folders_first,
            hidden: look.hidden,
            ignored: look.ignored,
            icon_size: look.icon_size,
            columns: std::iter::once((Column::Name, look.name_width))
                .chain(look.columns.iter().copied())
                .map(|(column, width)| ColumnWidth {
                    column: column_name(column),
                    width,
                })
                .collect(),
            filter: self.filter_text().into(),
            selected: self
                .selected_paths()
                .iter()
                .map(|path| text(path))
                .collect(),
            expanded,
            editor: self.editor_target,
            notice: self.notice.clone(),
        }
    }

    fn selected_paths(&self) -> Vec<PathBuf> {
        if self.multi.active() {
            return self
                .tree
                .iter()
                .filter(|(_, entry)| self.multi.contains(entry))
                .map(|(_, entry)| entry.path.clone())
                .collect();
        }
        self.selection.iter().cloned().collect()
    }

    pub(crate) fn entries_info(&self, view: u64, from: usize, limit: usize) -> Entries {
        let selected: HashSet<_> = self.selected_paths().into_iter().collect();
        let total = self.tree.len();
        let entries: Vec<_> = self
            .tree
            .iter()
            .skip(from)
            .take(limit)
            .map(|(depth, entry)| EntryInfo {
                path: text(&entry.path),
                kind: if entry.is_dir {
                    "folder"
                } else if entry.link {
                    "link"
                } else {
                    "file"
                }
                .into(),
                depth: *depth,
                expanded: self.dirs.contains_key(&entry.path),
                selected: selected.contains(&entry.path),
            })
            .collect();
        let end = from.saturating_add(entries.len());
        Entries {
            view,
            folder: text(&self.root),
            total,
            entries,
            next: (end < total).then_some(end),
        }
    }

    pub(crate) fn go(&mut self, step: Step, cx: &mut Context<Self>) -> Result<()> {
        let (key, nowhere) = match step {
            Step::Back => ("left", "There is no folder to go back to."),
            Step::Forward => ("right", "There is no folder to go forward to."),
            Step::Up => ("up", "This folder has no parent."),
        };
        self.step(key, cx);
        ensure!(!self.arrived(), failed(nowhere));
        Ok(())
    }

    /// Follow something else, as the folder menu does.
    pub(crate) fn follow_source(&mut self, follow: Follow, cx: &mut Context<Self>) {
        self.notice = None;
        self.cancel_navigation();
        self.line._task = None;
        self.follow = follow;
        self.follow_asked = true;
        self.restore_address(cx);
        cx.notify();
    }

    pub(crate) fn set_look(&mut self, change: LookChange, cx: &mut Context<Self>) {
        self.change_look(|look| change.apply(look), cx);
        cx.notify();
    }

    pub(crate) fn filter_names(&mut self, text: &str, w: &Window, cx: &mut Context<Self>) {
        self.set_filter(text, w, cx);
    }

    pub(crate) fn expand_folder(&mut self, path: &Path, cx: &mut Context<Self>) -> Result<()> {
        ensure!(
            path.starts_with(&self.root),
            Failure::missing(format!(
                "{} is not below {}. Use file folder first.",
                path.display(),
                self.root.display()
            ))
        );
        ensure!(
            self.look.mode != Mode::Icons,
            failed("Icons show one folder. Use file folder, or file set --mode list first.")
        );
        for folder in path.ancestors() {
            if !folder.starts_with(&self.root) {
                break;
            }
            // A folder that is open stays as it is.
            if !self.dirs.contains_key(folder) {
                self.expand(folder.to_owned(), cx);
            }
        }
        cx.notify();
        Ok(())
    }

    pub(crate) fn collapse_folder(&mut self, path: Option<&Path>, cx: &mut Context<Self>) {
        let Some(path) = path.filter(|path| **path != self.root) else {
            return self.collapse_folders(cx);
        };
        if self.dirs.contains_key(path) {
            self.close_folder(path, cx);
        }
    }

    pub(crate) fn select_paths(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) -> Result<()> {
        if paths.is_empty() {
            self.select_nothing();
            cx.notify();
            return Ok(());
        }
        let wanted: HashSet<_> = paths.iter().collect();
        let rows: Vec<_> = self
            .tree
            .iter()
            .filter(|(_, entry)| wanted.contains(&entry.path))
            .map(|(_, entry)| entry.as_ref().clone())
            .collect();
        if let Some(path) = paths
            .iter()
            .find(|path| rows.iter().all(|row| row.path != **path))
        {
            return Err(Failure::missing(format!(
                "Files does not list {}. See file entries.",
                path.display()
            ))
            .into());
        }
        self.set_selection(rows, paths[0].clone(), None, cx);
        self.show_selection();
        Ok(())
    }

    pub(crate) fn select_all(&mut self, cx: &mut Context<Self>) {
        self.select_all_rows(cx);
    }

    pub(crate) fn refresh_view(&mut self, cx: &mut Context<Self>) {
        self.notice = None;
        if self.kind == Kind::Files {
            // Keeps the open folders and the selection.
            if self.visible {
                self.reload_directories(cx);
            }
            cx.notify();
        } else {
            self.refresh_git(cx);
        }
    }

    /// Start a change of files. The result arrives in the receiver, and in the
    /// view as after a click. It goes on if the caller ends.
    pub(crate) fn start_change(
        &mut self,
        planned: Planned,
        cx: &mut Context<Self>,
    ) -> Result<async_channel::Receiver<Report>> {
        let Planned { entries, change } = planned;
        ensure!(
            !self.updating(),
            failed("Files is busy with another change.")
        );
        let rename = matches!(change, Change::Rename(_));
        if !matches!(
            change,
            Change::Duplicate | Change::Transfer(Transfer::Copy, _)
        ) && Self::unsaved(&entries, rename, cx).is_some()
        {
            return Err(failed(
                "An open document has unsaved edits. Save it with editor save first.",
            ));
        }
        self.change_entries(entries, change, None, cx);
        let (tx, rx) = async_channel::bounded(1);
        let Some(running) = &mut self.changing else {
            return Err(failed("The change did not start."));
        };
        running.report = Some(tx);
        Ok(rx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_have_the_names_and_widths_of_the_settings() {
        let (name, columns) = parse_columns("name:200,size:90,line_count").unwrap();
        assert_eq!(name, Some(200));
        assert_eq!(
            columns,
            [
                (Column::Size, 90),
                (Column::LineCount, Column::LineCount.width())
            ]
        );
        assert_eq!(parse_columns("default").unwrap().1, Look::columns());
        for wrong in ["size:1", "nothing", "size,size", "size:x"] {
            assert_eq!(parse_columns(wrong).unwrap_err().code, Code::Usage);
        }
    }

    #[test]
    fn another_column_starts_ascending() {
        let mut look = Look {
            descending: true,
            ..Look::default()
        };
        let change = |sort, order| LookChange::new(None, Some(sort), order, None, None).unwrap();
        change("name", None).apply(&mut look);
        assert!(look.descending);
        change("size", None).apply(&mut look);
        assert!(!look.descending);
        change("type", Some(Order::Descending)).apply(&mut look);
        assert!(look.descending && look.sort == Column::Type);
        assert!(LookChange::new(None, None, None, Some(50), None).is_err());
    }

    #[test]
    fn a_plan_keeps_links_and_resolves_the_folders_above() {
        let dir = tempfile::tempdir().unwrap();
        let root = files::canonicalize(dir.path()).unwrap();
        std::fs::create_dir(root.join("real")).unwrap();
        std::fs::write(root.join("real/a"), "a").unwrap();
        crate::platform::files::symlink(root.join("real"), root.join("way")).unwrap();
        assert_eq!(listed(&root.join("way/a")).unwrap(), root.join("real/a"));
        assert_eq!(listed(&root.join("way")).unwrap(), root.join("way"));
        assert_eq!(listed(&root.join("no")).unwrap_err().code, Code::Missing);
        // A folder with another spelling is still the same one.
        #[cfg(windows)]
        assert_eq!(listed(&root.join("REAL")).unwrap(), root.join("real"));
        let rename = |name: &str| {
            plan(
                &[root.join("way/a")],
                FileChange::Rename(name.into()),
                false,
            )
        };
        assert_eq!(rename("../b").err().unwrap().code, Code::Usage);
        assert!(
            matches!(rename("b").ok().unwrap().change, Change::Rename(p) if p == root.join("real/b"))
        );
        let into = plan(
            &[root.join("way")],
            FileChange::Move(root.join("real/a")),
            false,
        );
        assert_eq!(into.err().unwrap().code, Code::Usage);
    }

    #[test]
    fn a_plan_names_each_item_once_in_any_order() {
        let dir = tempfile::tempdir().unwrap();
        let root = files::canonicalize(dir.path()).unwrap();
        std::fs::create_dir(root.join("a")).unwrap();
        for file in ["a/c", "b"] {
            std::fs::write(root.join(file), "").unwrap();
        }
        let paths = ["a/c", "b", "a", "b"].map(|name| root.join(name));
        let planned = plan(&paths, FileChange::Trash, true).ok().unwrap();
        let left: Vec<_> = planned.entries.iter().map(|e| e.path.clone()).collect();
        assert_eq!(left, [root.join("a"), root.join("b")]);
    }

    #[test]
    fn an_agent_cannot_reach_its_settings_through_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = files::canonicalize(dir.path()).unwrap();
        for folder in ["real/gladterm", "home", "other/gladterm"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        std::fs::write(root.join("real/gladterm/settings.json"), "{}").unwrap();
        crate::platform::files::symlink(root.join("real"), root.join("home/config")).unwrap();
        let guard = Guard(Some(root.join("home/config/gladterm")));
        let denied = |path: &str, change: FileChange| {
            let planned = plan(&[root.join(path)], change, true).ok().unwrap();
            match planned.check(&guard) {
                Ok(()) => false,
                Err(error) => {
                    assert_eq!(error.code, Code::Denied);
                    true
                }
            }
        };
        let to = |path: &str| root.join(path);
        assert!(denied("real/gladterm/settings.json", FileChange::Trash));
        assert!(denied("real/gladterm/settings.json", FileChange::Duplicate));
        assert!(denied("home/config", FileChange::Rename("x".into())));
        assert!(denied("home", FileChange::Move(to("other"))));
        assert!(denied("real", FileChange::Trash));
        assert!(denied("other/gladterm", FileChange::Copy(to("real"))));
        assert!(!denied("real", FileChange::Copy(to("other"))));
        assert!(!denied("other/gladterm", FileChange::Trash));
        // A person can do all of this.
        let planned = plan(&[root.join("real")], FileChange::Trash, true);
        assert!(planned.ok().unwrap().check(&Guard(None)).is_ok());
    }

    #[test]
    fn an_agent_cannot_put_an_archive_into_its_settings() {
        let dir = files::tempdir().unwrap();
        let root = files::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join("config/gladterm")).unwrap();
        std::fs::create_dir_all(root.join("work")).unwrap();
        files::symlink(root.join("config"), root.join("work/link")).unwrap();
        let settings = root.join("config/gladterm/settings.json");
        std::fs::write(&settings, "{}").unwrap();
        std::fs::create_dir_all(root.join("new/gladterm")).unwrap();
        std::fs::write(root.join("new/gladterm/init.lua"), "").unwrap();
        std::fs::write(root.join("new/init.lua"), "").unwrap();
        let pack = |path: &str, member: &str| {
            let mut zip = zip::ZipWriter::new(std::fs::File::create(root.join(path)).unwrap());
            zip.start_file(member, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.finish().unwrap();
        };
        pack("config/gladterm.zip", "init.lua");
        pack("work/other.zip", "gladterm/init.lua");
        pack("config/gladterm/own.zip", "init.lua");
        let guard = Guard(Some(root.join("config/gladterm")));
        let names = |folder: &str| {
            let entries = std::fs::read_dir(root.join(folder)).unwrap();
            let mut names: Vec<_> = entries.map(|e| e.unwrap().file_name()).collect();
            names.sort();
            names
        };
        let folders = ["config", "config/gladterm", "work"];
        let before = folders.map(names);
        let extract = |path: &str, to: Option<&str>, here| {
            let to = to.map(|to| root.join(to));
            let work = plan_extract(&root.join(path), to.as_deref(), here, None, &guard)?;
            let result = work.run(&Default::default(), &|path| guard.check_whole(path));
            made(result)
        };
        for (path, to, here) in [
            ("config/gladterm.zip", None, false),
            ("work/other.zip", Some("config"), false),
            ("work/other.zip", Some("work/link"), false),
            ("work/other.zip", Some("config/gladterm"), false),
            ("work/other.zip", Some("work/link/gladterm"), false),
            ("config/gladterm/own.zip", Some("work"), false),
            ("config/gladterm/own.zip", None, true),
        ] {
            let error = extract(path, to, here).unwrap_err();
            assert_eq!(error.code, Code::Denied, "{path} {to:?}: {error}");
        }
        let compress = |path: &str| {
            let paths = [root.join(path)];
            {
                let (format, level) = (ArchiveFormat::Zip, CompressionLevel::Normal);
                plan_compress(&paths, None, format, level, None, false, &guard)
            }
        };
        assert_eq!(
            compress("config/gladterm/settings.json")
                .err()
                .unwrap()
                .code,
            Code::Denied
        );
        assert_eq!(folders.map(names), before);
        let done = extract("work/other.zip", None, false).unwrap();
        assert_eq!(done.paths, [text(&root.join("work").join("other"))]);
    }

    #[test]
    fn standard_folders_and_their_parents_need_an_option() {
        let dir = tempfile::tempdir().unwrap();
        let root = files::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join("home/Documents/project")).unwrap();
        crate::platform::files::symlink(root.join("home"), root.join("link")).unwrap();
        // The settings can name the folder through a link.
        let folders = [root.join("link/Documents")];
        let check =
            |path: &str| check_standard(&[Entry::read(&root.join(path)).unwrap()], &folders);
        for path in ["home", "home/Documents", "link"] {
            assert_eq!(check(path).unwrap_err().code, Code::Usage, "{path}");
        }
        assert!(check("home/Documents/project").is_ok());
    }
}
