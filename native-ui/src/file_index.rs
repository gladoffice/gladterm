//! Local, opt-in name and content indexes. A worker validates the name
//! directory tree and refreshes changed branches on demand. Invalid snapshots
//! fall back to ordinary live search, without appending duplicate results.
use crate::platform::files;
use ignore::WalkBuilder;
use rustix::fs::{AtFlags, CWD, Statx, StatxFlags, statx};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, BufWriter, Seek, Write},
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

pub(crate) mod content;
mod storage;
use storage::{Entry, Snapshot, Source};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stats {
    pub entries: u64,
    pub bytes: u64,
    pub skipped: usize,
}

pub(crate) fn build(root: &Path, cancelled: &AtomicBool) -> io::Result<Stats> {
    Snapshot::new(root, storage::NAMES)?.build(cancelled)
}

pub(crate) fn remove(root: &Path) -> io::Result<()> {
    Snapshot::new(root, storage::NAMES)?.remove()
}

pub(crate) fn visit(
    root: &Path,
    cancelled: &AtomicBool,
    emit: impl FnMut(&Path, bool) -> bool,
) -> io::Result<Option<Stats>> {
    Snapshot::new(root, storage::NAMES)?.visit(cancelled, emit)
}

fn cancelled_or_continue(cancelled: &AtomicBool) -> io::Result<()> {
    if cancelled.load(Relaxed) {
        Err(io::ErrorKind::Interrupted.into())
    } else {
        Ok(())
    }
}

fn sensitive(path: &Path) -> bool {
    ["/proc", "/dev", "/sys", "/run", "/etc/ssl/private"]
        .iter()
        .any(|base| path.starts_with(base))
        || path.components().any(|part| {
            matches!(
                part.as_os_str().as_bytes(),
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

// Linux reports a distinct mount ID even for a bind mount on the same device.
fn directory_info(path: &Path) -> io::Result<Statx> {
    let flags = StatxFlags::MNT_ID | StatxFlags::TYPE | StatxFlags::INO | StatxFlags::CTIME;
    let info = statx(CWD, path, AtFlags::SYMLINK_NOFOLLOW, flags)?;
    if info.stx_mask & flags.bits() != flags.bits() {
        return Err(io::ErrorKind::Unsupported.into());
    }
    if u32::from(info.stx_mode) & libc::S_IFMT != libc::S_IFDIR {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    Ok(info)
}

// A newly created ignore file changes the parent. Check for edits in place
// only where rules already existed. Parent and global rules affect all rows.
fn rule(path: &Path, hash: &mut DefaultHasher) -> io::Result<bool> {
    match path.symlink_metadata() {
        Ok(m) => {
            (path, m.ino(), m.len(), m.ctime(), m.ctime_nsec()).hash(hash);
            Ok(true)
        }
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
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
    (
        m.stx_mnt_id,
        m.stx_ino,
        m.stx_ctime.tv_sec,
        m.stx_ctime.tv_nsec,
    )
        .hash(&mut hash);
    let mut rules = false;
    if check_rules {
        for parent in path.ancestors().take(if root { usize::MAX } else { 1 }) {
            for name in [".ignore", ".gitignore", ".git/info/exclude"] {
                rules |= rule(&parent.join(name), &mut hash)?;
            }
        }
        // An existing .git directory may gain an exclude file later.
        rules |= path.join(".git").try_exists()?;
        if root && let Some(global) = ignore::gitignore::gitconfig_excludes_path() {
            rule(&global, &mut hash)?;
        }
    }
    Ok((hash.finish(), rules))
}

// Renaming a different tree over this path does not opt it in to storage.
fn root_digest(root: &Path, root_stamp: u64) -> io::Result<DefaultHasher> {
    let m = directory_info(root)?;
    let mut hash = DefaultHasher::new();
    (
        root,
        m.stx_dev_major,
        m.stx_dev_minor,
        m.stx_ino,
        root_stamp,
    )
        .hash(&mut hash);
    Ok(hash)
}

fn digest(entry: &Entry<'_>, hash: &mut DefaultHasher) {
    (entry.path.as_os_str().as_bytes(), entry.stamp, entry.rules).hash(hash);
}

fn walk(start: &Path, mount_id: u64, cache: PathBuf) -> ignore::Walk {
    WalkBuilder::new(start)
        .require_git(false)
        .same_file_system(true)
        .filter_entry(move |entry| {
            let path = entry.path();
            if path == cache || sensitive(path) {
                return false;
            }
            !entry.file_type().is_some_and(|kind| kind.is_dir())
                || directory_info(path).is_ok_and(|info| info.stx_mnt_id == mount_id)
        })
        .build()
}

struct Builder<'a> {
    root: &'a Path,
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
        let mount_id = directory_info(self.root)?.stx_mnt_id;
        let cache = self.cache.clone();
        let walk = walk(start, mount_id, cache);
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
                let (value, rules) = stamp(entry.path(), true, false)?;
                (Some(value), rules)
            } else {
                (None, false)
            };
            self.append(Entry { path, stamp, rules })?;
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
                    if directory_info(&path)?.stx_mnt_id != directory_info(self.root)?.stx_mnt_id {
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

impl Snapshot {
    fn build(&self, cancelled: &AtomicBool) -> io::Result<Stats> {
        cancelled_or_continue(cancelled)?;
        files::SearchRoot::new(&self.root)?;
        self.write(&self.root.canonicalize()?, cancelled, None)
    }

    fn write(
        &self,
        root: &Path,
        cancelled: &AtomicBool,
        old: Option<&mut Source>,
    ) -> io::Result<Stats> {
        if sensitive(root) || root.starts_with(&self.dir) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let _lock = self.lock()?;
        // Never recreate a list deleted during validation or overwrite a newer build.
        if let Some(source) = old.as_ref()
            && source.input.get_ref().metadata()?.ino() != self.path().symlink_metadata()?.ino()
        {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let root_stamp = stamp(root, true, true)?.0;
        let mut staging = self.staging()?;
        let mut builder = Builder {
            root,
            cancelled,
            cache: self.dir.canonicalize()?,
            stats: Stats::default(),
            out: BufWriter::with_capacity(128 * 1024, staging.as_file_mut()),
            hash: root_digest(root, root_stamp)?,
        };
        builder.stats.bytes = self.write_header(&mut builder.out, &builder.stats, root_stamp, 0)?;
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
        staging.persist(self.path()).map_err(|error| error.error)?;
        Ok(stats)
    }

    fn visit(
        &self,
        cancelled: &AtomicBool,
        mut emit: impl FnMut(&Path, bool) -> bool,
    ) -> io::Result<Option<Stats>> {
        cancelled_or_continue(cancelled)?;
        let Some(mut source) = self.open()? else {
            return Ok(None);
        };
        let canonical = self.root.canonicalize()?;
        if sensitive(&canonical) {
            return Ok(None);
        }
        let mut buf = vec![0; storage::MAX_PATH];
        // At most one refresh per search. A continuously changing tree gets
        // live results rather than another rebuild.
        for refreshed in [false, true] {
            let start = source.input.stream_position()?;
            let mut changed = stamp(&canonical, true, true)?.0 != source.root_stamp;
            let mut hash = root_digest(&canonical, source.root_stamp)?;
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
            self.write(&canonical, cancelled, Some(&mut source))?;
            let Some(updated) = self.open()? else {
                return Ok(None);
            };
            source = updated;
        }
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
