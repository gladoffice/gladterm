//! A single private file per folder. Raw Unix paths preserve non-UTF-8
//! filenames. The header verifies the selected folder and snapshot size.
use super::{Stats, cancelled_or_continue, files};
use crate::platform::files::{Inspect, MetadataExt};
use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, Read, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::AtomicBool,
};

#[derive(Clone, Copy)]
pub(super) struct Format {
    pub dir: &'static str,
    pub magic: &'static [u8; 8],
    pub max_size: u64,
}
pub(super) const NAMES: Format = Format {
    dir: "name-index",
    magic: b"GTnames3",
    max_size: 256 * 1024 * 1024,
};
pub(super) const MAX_PATH: usize = 4096;

const FOLDER: u16 = 1 << 15;
const RULES: u16 = 1 << 14;

// A child forked by another thread can briefly retain this descriptor.
// Release the lock at the end of our write, even before that child execs.
pub(super) struct WriterLock(File);

impl Drop for WriterLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

/// Stable FNV-1a filename across launches. Two paths can share one, so an index
/// also stores its path, and a reader checks it before any records.
pub(crate) fn path_key(path: &Path) -> String {
    let bytes = path.as_os_str().as_encoded_bytes();
    let key = bytes.iter().fold(0xcbf29ce484222325_u64, |n, &b| {
        (n ^ u64::from(b)).wrapping_mul(0x100000001b3)
    });
    format!("{key:016x}")
}

pub(super) struct Snapshot {
    pub root: PathBuf,
    pub format: Format,
    pub dir: PathBuf,
}

impl Snapshot {
    pub fn new(root: &Path, format: Format) -> io::Result<Self> {
        if !root.is_absolute() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(Self {
            dir: files::state_dir()?.join(format.dir),
            format,
            root: root.components().collect(),
        })
    }

    pub fn path(&self) -> PathBuf {
        self.dir.join(format!("{}.paths", path_key(&self.root)))
    }

    // One writer per profile. Readers continue using the previous version
    // while a refresh is in progress. A cancelled build drops its temporary file.
    pub fn lock(&self) -> io::Result<WriterLock> {
        files::create_private_dir(&self.dir)?;
        if !files::private_dir(&self.dir) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let lock = files::lock_file(&self.dir)?;
        lock.try_lock()?;
        let lock = WriterLock(lock);
        for entry in fs::read_dir(&self.dir)? {
            let path = entry?.path();
            if path
                .file_name()
                .unwrap()
                .as_encoded_bytes()
                .starts_with(b"names-")
                && path.extension().is_some_and(|ext| ext == "building")
            {
                fs::remove_file(path)?;
            }
        }
        Ok(lock)
    }

    pub fn staging(&self) -> io::Result<tempfile::NamedTempFile> {
        tempfile::Builder::new()
            .prefix("names-")
            .suffix(".building")
            .tempfile_in(&self.dir)
    }

    pub fn remove(&self) -> io::Result<()> {
        if !self.dir.try_exists()? {
            return Ok(());
        }
        let _lock = self.lock()?;
        match fs::remove_file(self.path()) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }

    pub fn write_header(
        &self,
        out: &mut impl Write,
        stats: &Stats,
        root_stamp: u64,
        digest: u64,
    ) -> io::Result<u64> {
        out.write_all(self.format.magic)?;
        for value in [
            stats.entries,
            stats.bytes,
            stats.skipped as u64,
            root_stamp,
            digest,
        ] {
            out.write_all(&value.to_le_bytes())?;
        }
        let root = self.root.as_os_str().as_encoded_bytes();
        out.write_all(root)?;
        out.write_all(&[0])?;
        Ok((self.format.magic.len() + 40 + root.len() + 1) as u64)
    }

    pub fn open(&self) -> io::Result<Option<Source>> {
        if !self.dir.try_exists()? {
            return Ok(None);
        }
        if !files::private_dir(&self.dir) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let (root, source) = match read_source(&self.path(), self.format) {
            Ok(data) => data,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        if root != self.root {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(Some(source))
    }
}

// Read only the header, so an unavailable or renamed root is still listed
// and can be removed without scanning the folder or opening its files.
fn read_source(path: &Path, format: Format) -> io::Result<(PathBuf, Source)> {
    let file = files::open_no_follow(path)?;
    let info = file.info()?;
    if !info.is_file() || info.len() > format.max_size || info.mode() & 0o077 != 0 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut input = BufReader::with_capacity(128 * 1024, file);
    let mut magic = [0; 8];
    input.read_exact(&mut magic)?;
    let mut values = [0; 5];
    for value in &mut values {
        let mut raw = [0; 8];
        input.read_exact(&mut raw)?;
        *value = u64::from_le_bytes(raw);
    }
    let [entries, bytes, skipped, root_stamp, digest] = values;
    let mut raw = Vec::new();
    input
        .by_ref()
        .take(MAX_PATH as u64 + 1)
        .read_until(0, &mut raw)?;
    if &magic != format.magic
        || bytes != info.len()
        || raw.pop() != Some(0)
        || !Path::new(files::os_str(&raw)?).is_absolute()
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let root = PathBuf::from(files::os_str(&raw)?);
    Ok((
        root,
        Source {
            input,
            stats: Stats {
                entries,
                bytes,
                skipped: skipped as usize,
            },
            root_stamp,
            digest,
        },
    ))
}

pub(super) fn list_in(state: &Path) -> io::Result<Vec<(PathBuf, bool, Stats)>> {
    let mut items = Vec::new();
    for (format, contents) in [(NAMES, false), (super::content::CONTENT, true)] {
        let dir = state.join(format.dir);
        if !dir.try_exists()? {
            continue;
        }
        if !files::private_dir(&dir) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        for item in fs::read_dir(&dir)? {
            let item = item?;
            let path = item.path();
            if path.extension().is_none_or(|ext| ext != "paths")
                || !item.file_type().is_ok_and(|kind| kind.is_file())
            {
                continue;
            }
            let Ok((root, source)) = read_source(&path, format) else {
                continue;
            };
            let snapshot = Snapshot {
                root,
                format,
                dir: dir.clone(),
            };
            if snapshot.path() == path {
                items.push((snapshot.root, contents, source.stats));
            }
        }
    }
    items.sort_unstable_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
    Ok(items)
}

// Only name snapshots carry a scope. A normal search may refresh the stored
// list after a rename, so it needs the original rules even after a restart.
pub(super) fn write_exclusions(
    out: &mut impl Write,
    root: &Path,
    excluded: &[PathBuf],
) -> io::Result<u64> {
    let count = u16::try_from(excluded.len()).map_err(|_| io::ErrorKind::FileTooLarge)?;
    out.write_all(&count.to_le_bytes())?;
    let mut bytes = 2;
    for path in excluded {
        let relative = path
            .strip_prefix(root)
            .map_err(|_| io::ErrorKind::InvalidInput)?;
        bytes += Entry {
            path: relative,
            stamp: None,
            rules: false,
        }
        .write(out, bytes)?;
    }
    Ok(bytes)
}

pub(super) fn read_exclusions(
    input: &mut impl Read,
    root: &Path,
    cancelled: &AtomicBool,
) -> io::Result<Vec<PathBuf>> {
    let mut raw = [0; 2];
    input.read_exact(&mut raw)?;
    let mut buf = [0; MAX_PATH];
    let mut excluded = Vec::new();
    for _ in 0..u16::from_le_bytes(raw) {
        cancelled_or_continue(cancelled)?;
        let entry = Entry::read(input, &mut buf)?;
        if entry.stamp.is_some()
            || entry.rules
            || entry
                .path
                .components()
                .any(|c| !matches!(c, Component::Normal(_)))
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        excluded.push(root.join(entry.path));
    }
    Ok(excluded)
}

pub(super) struct Source {
    pub input: BufReader<File>,
    pub stats: Stats,
    pub root_stamp: u64,
    pub digest: u64,
}

#[derive(Clone, Copy)]
pub(super) struct Entry<'a> {
    pub path: &'a Path,
    pub stamp: Option<u64>,
    pub rules: bool,
}

impl<'a> Entry<'a> {
    pub fn write(&self, out: &mut impl Write, offset: u64) -> io::Result<u64> {
        let bytes = self.path.as_os_str().as_encoded_bytes();
        let len = bytes.len() as u64 + 2 + if self.stamp.is_some() { 8 } else { 0 };
        if bytes.len() > MAX_PATH || offset + len > NAMES.max_size {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        let mut raw = bytes.len() as u16;
        if self.stamp.is_some() {
            raw |= FOLDER;
        }
        if self.rules {
            raw |= RULES;
        }
        out.write_all(&raw.to_le_bytes())?;
        out.write_all(bytes)?;
        if let Some(stamp) = self.stamp {
            out.write_all(&stamp.to_le_bytes())?;
        }
        Ok(len)
    }

    pub fn read(input: &mut impl Read, buf: &'a mut [u8]) -> io::Result<Self> {
        let mut tag = [0; 2];
        input.read_exact(&mut tag)?;
        let raw = u16::from_le_bytes(tag);
        let bytes = buf
            .get_mut(..usize::from(raw & !(FOLDER | RULES)))
            .ok_or(io::ErrorKind::InvalidData)?;
        input.read_exact(bytes)?;
        let path = Path::new(files::os_str(bytes)?);
        if bytes.is_empty() || bytes.contains(&0) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let stamp = if raw & FOLDER != 0 {
            if path
                .components()
                .any(|c| !matches!(c, Component::Normal(_)))
            {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let mut raw_stamp = [0; 8];
            input.read_exact(&mut raw_stamp)?;
            Some(u64::from_le_bytes(raw_stamp))
        } else {
            None
        };
        Ok(Self {
            path,
            stamp,
            rules: raw & RULES != 0,
        })
    }
}

#[test]
fn forked_handle_does_not_delay_the_next_index_operation() {
    let temp = tempfile::tempdir().unwrap();
    let snapshot = Snapshot {
        format: NAMES,
        root: temp.path().join("project"),
        dir: temp.path().join("state"),
    };
    let writing = snapshot.lock().unwrap();
    let inherited = writing.0.try_clone().unwrap();
    drop(writing);
    snapshot.remove().unwrap();
    drop(inherited);
}
