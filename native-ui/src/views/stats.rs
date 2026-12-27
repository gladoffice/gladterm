//! Metadata for columns, sorting and previews. A plain list never loads it.
//! Everything here runs off the UI thread.
use super::{
    Entry, data,
    directory::{Rules, untracked},
};
use crate::platform::{
    files::{self, Metadata, MetadataExt},
    process,
};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Clone)]
pub(super) struct Stat {
    pub details: data::Details,
    pub on_disk: u64,
    pub links: u64,
    pub uid: u32,
    pub gid: u32,
    pub modified: SystemTime,
    pub accessed: SystemTime,
    pub changed: SystemTime,
    pub created: Option<SystemTime>,
}

impl Stat {
    fn new(meta: &Metadata) -> Self {
        let time = |t: std::io::Result<SystemTime>| t.unwrap_or(UNIX_EPOCH);
        let changed = u64::try_from(meta.ctime()).unwrap_or(0);
        Self {
            details: data::Details::new(meta),
            on_disk: meta.blocks() * 512,
            links: meta.nlink(),
            uid: meta.uid(),
            gid: meta.gid(),
            modified: time(meta.modified()),
            accessed: time(meta.accessed()),
            changed: UNIX_EPOCH + Duration::new(changed, meta.ctime_nsec() as u32),
            created: meta.created().ok(),
        }
    }
}

/// One row for each entry of a listing. Users and link targets are rare or
/// repeat, so they stay out of the rows.
#[derive(Clone, Default)]
pub(super) struct Stats {
    pub rows: Vec<Option<Stat>>,
    pub users: HashMap<u32, String>,
    pub groups: HashMap<u32, String>,
    pub targets: HashMap<usize, PathBuf>,
}

impl Stats {
    /// None if the listing was canceled. `step` runs between two entries.
    pub fn read(entries: &[Arc<Entry>], mut step: impl FnMut()) -> Option<Self> {
        let mut stats = Self::default();
        stats.rows.reserve_exact(entries.len());
        for (i, entry) in entries.iter().enumerate() {
            if process::load_canceled() {
                return None;
            }
            stats.add(i, entry);
            step();
        }
        Some(stats)
    }

    /// Take over what was read for a single entry after its file changed.
    pub fn replace(&mut self, i: usize, new: Self) {
        self.rows[i] = new.rows.into_iter().next().flatten();
        self.users.extend(new.users);
        self.groups.extend(new.groups);
        if let Some(target) = new.targets.into_values().next() {
            self.targets.insert(i, target);
        }
    }

    fn add(&mut self, i: usize, entry: &Entry) {
        let meta = files::link_info(&entry.path).ok();
        self.rows.push(meta.as_ref().map(Stat::new));
        let Some(meta) = meta else { return };
        self.users
            .entry(meta.uid())
            .or_insert_with_key(|id| files::user_name(*id).unwrap_or_else(|| id.to_string()));
        self.groups
            .entry(meta.gid())
            .or_insert_with_key(|id| files::group_name(*id).unwrap_or_else(|| id.to_string()));
        if entry.link
            && let Ok(target) = fs::read_link(&entry.path)
        {
            self.targets.insert(i, target);
        }
    }
}

/// Count what these folders show. Git answers once for all of them. A `quick`
/// count leaves out the folders that it cannot answer.
pub(super) fn count_all(
    folders: Vec<PathBuf>,
    hidden: bool,
    ignored: bool,
    quick: bool,
) -> Vec<(PathBuf, Option<u64>)> {
    let folders = folders
        .into_iter()
        .take_while(|_| !process::load_canceled());
    if ignored {
        return folders
            .map(|path| {
                let items = count_items(&path, hidden);
                (path, items)
            })
            .collect();
    }
    let mut rules = if quick {
        Rules::quick()
    } else {
        Rules::default()
    };
    let (counts, found): (Vec<_>, Vec<_>) = folders
        .map(|path| {
            let mut entries = Vec::new();
            let items = count_each(&path, hidden, |entry, is_dir| {
                entries.push((entry.path(), is_dir));
            });
            let listed = entries
                .iter()
                .map(|(path, is_dir)| (path.as_path(), *is_dir));
            let found = rules.matches(&path, listed);
            ((path, items), found)
        })
        .unzip();
    let ignored = untracked(&found, rules.patience);
    let counts = counts.into_iter().zip(ignored);
    counts
        .filter(|(_, ignored)| !quick || ignored.is_some())
        .map(|((path, items), ignored)| {
            let ignored = ignored.map_or(0, |ignored| ignored.len() as u64);
            (path, items.map(|items| items - ignored))
        })
        .collect()
}

/// How many entries a folder shows. None if it cannot be read.
pub(super) fn count_items(folder: &Path, hidden: bool) -> Option<u64> {
    count_each(folder, hidden, |_, _| ())
}

fn count_each(
    folder: &Path,
    hidden: bool,
    mut each: impl FnMut(&fs::DirEntry, bool),
) -> Option<u64> {
    let mut count = 0;
    for entry in fs::read_dir(folder).ok()? {
        if process::load_canceled() {
            return None;
        }
        let entry = entry.ok()?;
        if let Some(kind) = data::listed(&entry).ok()?
            && (hidden || !super::order::is_hidden(&entry.file_name()))
        {
            each(&entry, kind.is_dir());
            count += 1;
        }
    }
    Some(count)
}

/// A count stays on screen while a newer one loads.
#[derive(Clone, Copy)]
pub(super) struct Count {
    pub items: Option<u64>,
    pub fresh: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::files::symlink;

    #[test]
    fn rows_have_names_targets_and_counts_of_direct_children() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        fs::create_dir_all(folder.join("nested/deep")).unwrap();
        fs::create_dir(folder.join(".git")).unwrap();
        fs::write(folder.join(".hidden"), "x").unwrap();
        symlink("folder/nested", dir.path().join("link")).unwrap();
        fs::write(dir.path().join("sample"), [b'x'; 5000]).unwrap();
        assert_eq!(count_items(&folder, true), Some(2));
        assert_eq!(count_items(&folder, false), Some(1));
        assert_eq!(count_items(&dir.path().join("sample"), true), None);

        let entries = data::list_directory(dir.path(), |_| {}).unwrap();
        let mut steps = 0;
        let stats = Stats::read(&entries, || steps += 1).unwrap();
        assert_eq!((entries.len(), stats.rows.len(), steps), (3, 3, 3));
        let link = entries.iter().position(|e| e.link).unwrap();
        assert_eq!(stats.targets[&link], Path::new("folder/nested"));
        let file = entries.iter().position(|e| !e.link && !e.is_dir).unwrap();
        let row = stats.rows[file].as_ref().unwrap();
        assert_eq!(row.details.bytes, Some(5000));
        assert!(row.on_disk >= 5000 && row.links == 1);
        assert!(!stats.users[&row.uid].is_empty() && !stats.groups[&row.gid].is_empty());
    }
}
