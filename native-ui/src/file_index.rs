//! Local, opt-in name and content indexes. A worker validates the name
//! directory tree and refreshes changed branches on demand. Invalid snapshots
//! fall back to ordinary live search, without appending duplicate results.
use crate::platform::files::{self, Inspect, MetadataExt, directory_info};
use ignore::WalkBuilder;
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, BufWriter, Seek, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc,
    },
};

pub(crate) mod content;
pub(crate) mod manager;
mod storage;
pub(crate) use storage::path_key;
use storage::{Entry, Snapshot, Source};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stats {
    pub entries: u64,
    pub bytes: u64,
    pub skipped: usize,
}

#[cfg(test)]
pub(crate) fn build(root: &Path, cancelled: &AtomicBool) -> io::Result<Stats> {
    build_excluding(root, &[], cancelled)
}

pub(crate) fn build_excluding(
    root: &Path,
    excluded: &[PathBuf],
    cancelled: &AtomicBool,
) -> io::Result<Stats> {
    Snapshot::new(root, storage::NAMES)?.build(excluded, cancelled)
}

pub(crate) fn refresh(
    root: &Path,
    excluded: &[PathBuf],
    cancelled: &AtomicBool,
) -> io::Result<Stats> {
    Snapshot::new(root, storage::NAMES)?.refresh(excluded, cancelled)
}

pub(crate) fn list() -> io::Result<Vec<(PathBuf, bool, Stats)>> {
    storage::list_in(&files::state_dir()?)
}

pub(crate) fn remove(root: &Path) -> io::Result<()> {
    Snapshot::new(root, storage::NAMES)?.remove()
}

pub(crate) fn visit(
    root: &Path,
    cancelled: &AtomicBool,
    emit: impl FnMut(&Path, bool) -> bool,
) -> io::Result<Option<Stats>> {
    Snapshot::new(root, storage::NAMES)?.visit(cancelled, &manager::excluded()?, emit)
}

fn cancelled_or_continue(cancelled: &AtomicBool) -> io::Result<()> {
    if cancelled.load(Relaxed) {
        Err(io::ErrorKind::Interrupted.into())
    } else {
        Ok(())
    }
}

pub(crate) fn sensitive(path: &Path) -> bool {
    // Apps on macOS keep keys, cookies and messages in ~/Library.
    let library = || {
        let mut parts = path.components().skip(1).map(|part| part.as_os_str());
        parts.next().is_some_and(|dir| dir == "Users")
            && parts.nth(1).is_some_and(|dir| dir == "Library")
    };
    if cfg!(target_os = "macos")
        && (library() || path.starts_with("/System/Volumes") || path.starts_with("/private/var/db"))
    {
        return true;
    }
    #[cfg(windows)]
    if files::system_folder(path) {
        return true;
    }
    // Many distributions mount removable drives below /run/media.
    (path.starts_with("/run") && !path.starts_with("/run/media"))
        || ["/proc", "/dev", "/sys", "/etc/ssl/private"]
            .iter()
            .any(|base| path.starts_with(base))
        || path.components().any(|part| {
            matches!(
                part.as_os_str().as_encoded_bytes(),
                b".git"
                    | b".ssh"
                    | b".gnupg"
                    | b".aws"
                    | b".kube"
                    | b".docker"
                    | b".config"
                    | b".password-store"
                    | b".claude"
                    | b".codex"
                    | b".mozilla"
                    | b"keyrings"
                    | b"credentials"
            )
        })
}

// A newly created ignore file changes the parent. Check for edits in place
// only where rules already existed. Parent and global rules affect all rows.
// Rules in a directory that cannot be entered apply to nothing. Granting access
// changes the directory.
fn rule(path: &Path, hash: &mut DefaultHasher) -> io::Result<bool> {
    match files::link_info(path) {
        Ok(m) => {
            (path, m.ino(), m.len(), m.ctime(), m.ctime_nsec()).hash(hash);
            Ok(true)
        }
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound
                    | io::ErrorKind::NotADirectory
                    | io::ErrorKind::PermissionDenied
            ) =>
        {
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

fn stamp(path: &Path, check_rules: bool, root: bool) -> io::Result<(u64, bool)> {
    let m = directory_info(path)?;
    let mut hash = DefaultHasher::new();
    (m.mount, m.inode, m.changed.0, m.changed.1).hash(&mut hash);
    let mut rules = false;
    if check_rules {
        for parent in path.ancestors().take(if root { usize::MAX } else { 1 }) {
            for name in [".ignore", ".gitignore", ".git/info/exclude"] {
                rules |= rule(&parent.join(name), &mut hash)?;
            }
        }
        // An existing .git directory may gain an exclude file later.
        rules |= path.join(".git").exists();
        if root && let Some(global) = ignore::gitignore::gitconfig_excludes_path() {
            rule(&global, &mut hash)?;
        }
    }
    Ok((hash.finish(), rules))
}

fn scope_stamp(root: &Path, excluded: &[PathBuf]) -> io::Result<u64> {
    let mut hash = DefaultHasher::new();
    (stamp(root, true, true)?.0, excluded).hash(&mut hash);
    Ok(hash.finish())
}

// Renaming a different tree over this path does not opt it in to storage.
fn root_digest(root: &Path, root_stamp: u64) -> io::Result<DefaultHasher> {
    let m = directory_info(root)?;
    let mut hash = DefaultHasher::new();
    (root, m.device.0, m.device.1, m.inode, root_stamp).hash(&mut hash);
    Ok(hash)
}

fn digest(entry: &Entry<'_>, hash: &mut DefaultHasher) {
    (
        entry.path.as_os_str().as_encoded_bytes(),
        entry.stamp,
        entry.rules,
    )
        .hash(hash);
}

// Do not copy exclusions for unrelated projects into this folder's snapshot.
fn scope_exclusions(root: &Path, excluded: &[PathBuf]) -> io::Result<Vec<PathBuf>> {
    let mut scoped = Vec::new();
    for path in excluded {
        if !path.is_absolute()
            || path
                .components()
                .any(|part| part == std::path::Component::ParentDir)
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if root.starts_with(path) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        if path.starts_with(root) {
            scoped.push(path.clone());
        }
    }
    scoped.sort_unstable();
    scoped.dedup();
    Ok(scoped)
}

pub(crate) fn walk_excluding(
    start: &Path,
    mount_id: u64,
    cache: PathBuf,
    excluded: &[PathBuf],
) -> (ignore::Walk, mpsc::Receiver<PathBuf>) {
    let (reject, skipped) = mpsc::channel();
    if files::check_rules(start, true, true).is_err() {
        let _ = reject.send(start.to_owned());
        return (WalkBuilder::empty().build(), skipped);
    }
    let excluded = excluded.to_owned();
    let walk = WalkBuilder::new(start)
        .require_git(false)
        .same_file_system(true)
        .filter_entry(move |entry| {
            let path = entry.path();
            if path == cache
                || sensitive(path)
                || excluded.iter().any(|prefix| path.starts_with(prefix))
            {
                return false;
            }
            if !entry.file_type().is_some_and(|kind| kind.is_dir()) {
                return true;
            }
            if !directory_info(path).is_ok_and(|info| info.mount == mount_id) {
                return false;
            }
            if files::check_rules(path, false, true).is_err() {
                let _ = reject.send(path.to_owned());
                return false;
            }
            true
        })
        .build();
    (walk, skipped)
}

struct Builder<'a> {
    root: &'a Path,
    excluded: &'a [PathBuf],
    cache: PathBuf,
    cancelled: &'a AtomicBool,
    stats: Stats,
    out: BufWriter<&'a mut std::fs::File>,
    hash: DefaultHasher,
}

impl Builder<'_> {
    fn append(&mut self, entry: Entry<'_>) -> io::Result<()> {
        self.stats.bytes += entry.write(&mut self.out, self.stats.bytes)?;
        self.stats.entries += 1;
        digest(&entry, &mut self.hash);
        Ok(())
    }

    fn scan(&mut self, start: &Path) -> io::Result<()> {
        let mount_id = directory_info(self.root)?.mount;
        let cache = self.cache.clone();
        let (walk, skipped) = walk_excluding(start, mount_id, cache, self.excluded);
        for entry in walk {
            cancelled_or_continue(self.cancelled)?;
            let Ok(entry) = entry else {
                self.stats.skipped += 1;
                continue;
            };
            let Some(kind) = entry.file_type() else {
                continue;
            };
            if entry.path() == self.root || !(kind.is_dir() || kind.is_file()) {
                continue;
            }
            let path = entry.path().strip_prefix(self.root).unwrap();
            let (stamp, rules) = if kind.is_dir() {
                match stamp(entry.path(), true, false) {
                    Ok((value, rules)) => (Some(value), rules),
                    // It can disappear or be replaced right after it is listed.
                    Err(error)
                        if matches!(
                            error.kind(),
                            io::ErrorKind::NotFound
                                | io::ErrorKind::NotADirectory
                                | io::ErrorKind::PermissionDenied
                        ) =>
                    {
                        self.stats.skipped += 1;
                        continue;
                    }
                    Err(error) => return Err(error),
                }
            } else {
                (None, false)
            };
            self.append(Entry { path, stamp, rules })?;
        }
        // Keep unreadable folders in the snapshot so repairs invalidate it.
        // A snapshot with skips always gets a full rebuild on change.
        for folder in skipped.try_iter() {
            cancelled_or_continue(self.cancelled)?;
            self.stats.skipped += 1;
            if folder != self.root {
                let path = folder.strip_prefix(self.root).unwrap();
                if let Ok((value, rules)) = stamp(&folder, true, false) {
                    self.append(Entry {
                        path,
                        stamp: Some(value),
                        rules,
                    })?;
                }
            }
        }
        Ok(())
    }

    // WalkBuilder yields a directory before its descendants. On a changed
    // branch, replace that contiguous run and copy all other entries verbatim.
    fn refresh(&mut self, old: &mut Source) -> io::Result<()> {
        let mut buf = vec![0; storage::MAX_PATH];
        let mut replaced: Option<PathBuf> = None;
        for _ in 0..old.stats.entries {
            cancelled_or_continue(self.cancelled)?;
            let entry = Entry::read(&mut old.input, &mut buf)?;
            if replaced
                .as_ref()
                .is_some_and(|dir| entry.path.starts_with(dir))
            {
                continue;
            }
            replaced = None;
            if let Some(saved) = entry.stamp {
                let path = self.root.join(entry.path);
                if stamp(&path, entry.rules, false)?.0 != saved {
                    // A mounted subtree is outside the scope of this index.
                    if directory_info(&path)?.mount != directory_info(self.root)?.mount {
                        return Err(io::ErrorKind::CrossesDevices.into());
                    }
                    self.scan(&path)?;
                    replaced = Some(entry.path.to_owned());
                    continue;
                }
            }
            self.append(entry)?;
        }
        Ok(())
    }
}

enum Policy<'a> {
    Search(&'a [PathBuf]),
    Refresh(&'a [PathBuf]),
}

impl Snapshot {
    fn build(&self, excluded: &[PathBuf], cancelled: &AtomicBool) -> io::Result<Stats> {
        cancelled_or_continue(cancelled)?;
        files::SearchRoot::new(&self.root)?;
        let root = files::canonicalize(&self.root)?;
        let scoped = scope_exclusions(&root, excluded)?;
        self.write(&root, &scoped, cancelled, None)
    }

    fn refresh(&self, excluded: &[PathBuf], cancelled: &AtomicBool) -> io::Result<Stats> {
        self.checked(cancelled, Policy::Refresh(excluded))?
            .map(|s| s.stats)
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    }

    fn write(
        &self,
        root: &Path,
        excluded: &[PathBuf],
        cancelled: &AtomicBool,
        old: Option<&mut Source>,
    ) -> io::Result<Stats> {
        if sensitive(root) || root.starts_with(&self.dir) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let _lock = self.lock()?;
        // Never recreate a list deleted during validation or overwrite a newer build.
        if let Some(source) = old.as_ref()
            && source.input.get_ref().info()?.ino() != files::link_info(&self.path())?.ino()
        {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let root_stamp = scope_stamp(root, excluded)?;
        let mut staging = self.staging()?;
        let mut builder = Builder {
            root,
            excluded,
            cancelled,
            cache: files::canonicalize(&self.dir)?,
            stats: Stats::default(),
            out: BufWriter::with_capacity(128 * 1024, staging.as_file_mut()),
            hash: root_digest(root, root_stamp)?,
        };
        builder.stats.bytes = self.write_header(&mut builder.out, &builder.stats, root_stamp, 0)?;
        builder.stats.bytes += storage::write_exclusions(&mut builder.out, root, excluded)?;
        excluded.hash(&mut builder.hash);
        if let Some(source) = old
            && source.root_stamp == root_stamp
            && source.stats.skipped == 0
        {
            builder.refresh(source)?;
        } else {
            builder.scan(root)?;
        }
        cancelled_or_continue(cancelled)?;
        let stats = builder.stats;
        builder.out.rewind()?;
        self.write_header(&mut builder.out, &stats, root_stamp, builder.hash.finish())?;
        builder.out.flush()?;
        drop(builder);
        cancelled_or_continue(cancelled)?;
        files::publish(staging, &self.path())?;
        Ok(stats)
    }

    // Searches may add new exclusions. Only an explicit policy update may
    // remove a saved one. A scope change invalidates every cached branch.
    fn checked(&self, cancelled: &AtomicBool, policy: Policy<'_>) -> io::Result<Option<Source>> {
        cancelled_or_continue(cancelled)?;
        let Some(mut source) = self.open()? else {
            return Ok(None);
        };
        let canonical = files::canonicalize(&self.root)?;
        if sensitive(&canonical) {
            return Ok(None);
        }
        let mut buf = vec![0; storage::MAX_PATH];
        // At most one refresh per search. A continuously changing tree gets
        // live results rather than another rebuild.
        for refreshed in [false, true] {
            let mut saved = storage::read_exclusions(&mut source.input, &canonical, cancelled)?;
            let mut hash = root_digest(&canonical, source.root_stamp)?;
            saved.hash(&mut hash);
            let excluded = match policy {
                Policy::Refresh(paths) => scope_exclusions(&canonical, paths)?,
                Policy::Search([]) => saved,
                Policy::Search(paths) => {
                    saved.extend_from_slice(paths);
                    scope_exclusions(&canonical, &saved)?
                }
            };
            let start = source.input.stream_position()?;
            let mut changed = scope_stamp(&canonical, &excluded)? != source.root_stamp;
            for _ in 0..source.stats.entries {
                cancelled_or_continue(cancelled)?;
                let entry = Entry::read(&mut source.input, &mut buf)?;
                digest(&entry, &mut hash);
                if !changed && let Some(saved) = entry.stamp {
                    changed = stamp(&canonical.join(entry.path), entry.rules, false)?.0 != saved;
                }
            }
            if hash.finish() != source.digest
                || source.input.stream_position()? != source.stats.bytes
            {
                return Ok(None);
            }
            source.input.seek(io::SeekFrom::Start(start))?;
            if !changed {
                break;
            }
            if refreshed {
                return Ok(None);
            }
            self.write(&canonical, &excluded, cancelled, Some(&mut source))?;
            let Some(updated) = self.open()? else {
                return Ok(None);
            };
            source = updated;
        }
        Ok(Some(source))
    }

    fn visit(
        &self,
        cancelled: &AtomicBool,
        current: &[PathBuf],
        mut emit: impl FnMut(&Path, bool) -> bool,
    ) -> io::Result<Option<Stats>> {
        let Some(mut source) = self.checked(cancelled, Policy::Search(current))? else {
            return Ok(None);
        };
        let mut buf = vec![0; storage::MAX_PATH];
        for _ in 0..source.stats.entries {
            cancelled_or_continue(cancelled)?;
            let entry = Entry::read(&mut source.input, &mut buf)?;
            if !emit(entry.path, entry.stamp.is_some()) {
                break;
            }
        }
        Ok(Some(source.stats))
    }
}

#[cfg(test)]
mod tests;
