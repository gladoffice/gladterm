//! A single private file per folder. Raw Unix paths preserve non-UTF-8
//! filenames. The header verifies the selected folder and snapshot size.
use super::{Stats, files};
use std::{
    ffi::OsStr,
    fs::{self, File},
    io::{self, BufReader, Read, Write},
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Copy)]
pub(super) struct Format {
    pub dir: &'static str,
    pub magic: &'static [u8; 8],
    pub max_size: u64,
}
pub(super) const NAMES: Format = Format {
    dir: "name-index",
    magic: b"GTnames2",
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
        // Stable FNV-1a filename across launches. The stored root is checked
        // separately before any records are read.
        let key = self
            .root
            .as_os_str()
            .as_bytes()
            .iter()
            .fold(0xcbf29ce484222325_u64, |n, &b| {
                (n ^ u64::from(b)).wrapping_mul(0x100000001b3)
            });
        self.dir.join(format!("{key:016x}.paths"))
    }

    // One writer per profile. Readers continue using the previous version
    // while a refresh is in progress. A cancelled build drops its temporary file.
    pub fn lock(&self) -> io::Result<WriterLock> {
        files::create_private_dir(&self.dir)?;
        if !files::private_dir(&self.dir) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let lock = files::open_no_follow(&self.dir)?;
        lock.try_lock()?;
        let lock = WriterLock(lock);
        for entry in fs::read_dir(&self.dir)? {
            let path = entry?.path();
            if path.file_name().unwrap().as_bytes().starts_with(b"names-")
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
        let root = self.root.as_os_str().as_bytes();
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
        let file = match files::open_no_follow(&self.path()) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let info = file.metadata()?;
        if !info.is_file() || info.len() > self.format.max_size || info.mode() & 0o077 != 0 {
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
        let root = self.root.as_os_str().as_bytes();
        let mut prefix = vec![0; root.len() + 1];
        input.read_exact(&mut prefix)?;
        if &magic != self.format.magic
            || bytes != info.len()
            || prefix.strip_suffix(&[0]) != Some(root)
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(Some(Source {
            input,
            stats: Stats {
                entries,
                bytes,
                skipped: skipped as usize,
            },
            root_stamp,
            digest,
        }))
    }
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
        let bytes = self.path.as_os_str().as_bytes();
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
        let path = Path::new(OsStr::from_bytes(bytes));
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
