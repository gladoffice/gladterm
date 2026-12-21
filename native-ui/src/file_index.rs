//! A user-requested, local snapshot of names only. A worker validates the
//! directory tree before delivering results. Unavailable or stale snapshots
//! fall back to ordinary live search, without appending duplicate results.
use crate::platform::files;
use ignore::WalkBuilder;
use rustix::fs::{AtFlags, CWD, Statx, StatxFlags, statx};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, BufWriter, Seek, Write},
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::Path,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

mod storage;
use storage::Snapshot;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stats {
    pub entries: u64,
    pub bytes: u64,
    pub skipped: usize,
}

pub(crate) fn build(root: &Path, cancelled: &AtomicBool) -> io::Result<Stats> {
    Snapshot::new(root)?.build(cancelled)
}

pub(crate) fn remove(root: &Path) -> io::Result<()> {
    Snapshot::new(root)?.remove()
}

pub(crate) fn visit(
    root: &Path,
    cancelled: &AtomicBool,
    emit: impl FnMut(&Path, bool) -> bool,
) -> io::Result<Option<Stats>> {
    Snapshot::new(root)?.visit(cancelled, emit)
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

// Changes to a file's contents leave the name index valid. Changes to a
// directory's entries, identity or local ignore rules invalidate that scope.
fn stamp(path: &Path, hash: &mut DefaultHasher, check_rules: bool) -> io::Result<bool> {
    let m = directory_info(path)?;
    (
        m.stx_mnt_id,
        m.stx_ino,
        m.stx_ctime.tv_sec,
        m.stx_ctime.tv_nsec,
    )
        .hash(hash);
    // A newly created ignore file also changes its parent. Only recheck file
    // metadata for directories where ignore rules existed when we built the index.
    let mut has_rules = false;
    if check_rules {
        for name in [".ignore", ".gitignore"] {
            match path.join(name).symlink_metadata() {
                Ok(m) => {
                    has_rules = true;
                    (name, m.ino(), m.len(), m.ctime(), m.ctime_nsec()).hash(hash);
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
    }
    Ok(has_rules)
}

impl Snapshot {
    fn build(&self, cancelled: &AtomicBool) -> io::Result<Stats> {
        cancelled_or_continue(cancelled)?;
        files::SearchRoot::new(&self.root)?;
        let canonical = self.root.canonicalize()?;
        if sensitive(&canonical) || canonical.starts_with(&self.dir) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let mount_id = directory_info(&canonical)?.stx_mnt_id;
        let _lock = self.lock()?;
        let cache = self.dir.canonicalize()?;
        let walk = WalkBuilder::new(&canonical)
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
            .build();

        let mut staging = self.staging()?;
        let mut out = BufWriter::with_capacity(128 * 1024, staging.as_file_mut());
        let mut stats = Stats::default();
        stats.bytes = self.write_header(&mut out, &stats, 0)?;
        let mut hash = DefaultHasher::new();
        stamp(&canonical, &mut hash, true)?;
        for entry in walk {
            cancelled_or_continue(cancelled)?;
            let Ok(entry) = entry else {
                stats.skipped += 1;
                continue;
            };
            let Some(kind) = entry.file_type() else {
                continue;
            };
            if entry.depth() == 0 || !(kind.is_dir() || kind.is_file()) {
                continue;
            }
            let relative = entry.path().strip_prefix(&canonical).unwrap();
            let bytes = relative.as_os_str().as_bytes();
            (kind.is_dir(), bytes).hash(&mut hash);
            let rules = kind.is_dir() && stamp(entry.path(), &mut hash, true)?;
            stats.bytes += storage::write_path(&mut out, kind.is_dir(), rules, bytes, stats.bytes)?;
            stats.entries += 1;
        }
        cancelled_or_continue(cancelled)?;
        out.rewind()?;
        self.write_header(&mut out, &stats, hash.finish())?;
        out.flush()?;
        drop(out);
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
        let Some((mut input, stats, expected)) = self.open()? else {
            return Ok(None);
        };
        let canonical = self.root.canonicalize()?;
        if sensitive(&canonical) {
            return Ok(None);
        }
        let mut hash = DefaultHasher::new();
        stamp(&canonical, &mut hash, true)?;
        let start = input.stream_position()?;
        let mut buf = vec![0; storage::MAX_PATH];
        for _ in 0..stats.entries {
            cancelled_or_continue(cancelled)?;
            let (path, dir, rules) = storage::read_path(&mut input, &mut buf)?;
            (dir, path.as_os_str().as_bytes()).hash(&mut hash);
            if dir {
                stamp(&canonical.join(path), &mut hash, rules)?;
            }
        }
        if hash.finish() != expected || input.stream_position()? != stats.bytes {
            return Ok(None);
        }
        input.seek(io::SeekFrom::Start(start))?;
        for _ in 0..stats.entries {
            cancelled_or_continue(cancelled)?;
            let (path, dir, _) = storage::read_path(&mut input, &mut buf)?;
            if !emit(path, dir) {
                break;
            }
        }
        Ok(Some(stats))
    }
}

#[cfg(test)]
mod tests;
