//! Put a text of a window in the place of a file, if that is still the one the
//! window has read. The parts wait in memory, so a window that leaves too early
//! leaves nothing behind. The rules are those of Save in the desktop's Editor.
use super::{Root, descend, id, look, names, regular, step};
use gladterm_control::{
    files::{TEXT, Version, Written},
    no_locks, save,
};
use rustix::{
    fs::{AtFlags, Mode, OFlags, Stat, fchmod, fstat, openat, renameat, unlinkat},
    process::geteuid,
};
use sha2::{Digest, Sha256};
use std::{
    fs::{File, TryLockError},
    io::{self, Read, Seek, Write},
    os::fd::OwnedFd,
    sync::Mutex,
    time::SystemTime,
};

// The desktop translates these.
const OWN: &str = "Save a writable file you own without hard links or special permissions.";
const GONE: &str = "This file was moved or deleted. Copy your edits before discarding them.";
const BUSY: &str = "This file is still being saved. Try again in a moment.";
// Another program took or changed the new file.
const SPOILED: &str = "Your text was not saved. Save it again.";
const ATTRIBUTES: &str = "This file has extended attributes. Use an editor that preserves them.";

/// Held from the start of the staged file until it has the name of the target or
/// is gone again.
static SAVING: Mutex<()> = Mutex::new(());

/// End this process and its Git, but never in the middle of a save.
pub(super) fn leave() {
    let _wait = SAVING.lock();
    super::leave();
}

/// Another owner, other names or special permissions would not survive a save.
pub(super) fn allowed(found: &Stat) -> bool {
    found.st_nlink == 1 && found.st_mode & 0o7200 == 0o200 && found.st_uid == geteuid().as_raw()
}

/// Say that a lock was not free. Without file locks, all saves on this computer share
/// one, and waiting for it ends after two seconds. The file did not change then.
fn busy(error: TryLockError) -> io::Error {
    match error {
        TryLockError::Error(error) if error.kind() != io::ErrorKind::TimedOut => error,
        _ => io::Error::other(BUSY),
    }
}

/// Refuse while another window saves this file. A helper locks it from the start of
/// the text until it has saved or ended.
pub(super) fn settled(file: &File) -> io::Result<()> {
    // On a file system without locks this waits up to two seconds for any save.
    match no_locks::or_local(file.try_lock_shared().map(|()| None)).map_err(busy)? {
        None => file.unlock(),
        Some(_) => Ok(()),
    }
}

/// Whether nothing at all has happened to the file. Any write also changes the
/// time of its last change, and nobody can set that one.
fn untouched(before: &Stat, now: &Stat) -> bool {
    let state = |s: &Stat| {
        let times = (s.st_mtime, s.st_mtime_nsec, s.st_ctime, s.st_ctime_nsec);
        let owner = (s.st_uid, s.st_gid, s.st_mode, s.st_nlink);
        (id(s), s.st_size, times, owner)
    };
    state(before) == state(now)
}

/// Whether the file has these contents. It must be at its start.
fn holds(file: &mut File, sha256: &str) -> io::Result<bool> {
    let mut hash = Sha256::new();
    let mut part = vec![0; 64 * 1024];
    // No version that a window can expect is longer.
    let mut file = file.take(TEXT as u64 + 1);
    loop {
        match file.read(&mut part) {
            Ok(0) => break,
            Ok(read) => hash.update(&part[..read]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    let digits = hash
        .finalize()
        .into_iter()
        .map(|byte| format!("{byte:02x}"));
    Ok(digits.collect::<String>() == sha256)
}

/// Open the target again. Also returns its folder and its name there.
fn target<'a>(root: &Root, path: &'a str) -> io::Result<(OwnedFd, &'a str, File, Stat)> {
    let names = names(path)?;
    let (name, folders) = names.split_last().unwrap();
    let open = || {
        let folder = descend(&root.folder, folders)?;
        let (file, found) = regular(&folder, name)?;
        Ok((folder, *name, file, found))
    };
    open().map_err(|error: io::Error| match error.kind() {
        io::ErrorKind::NotFound => io::Error::other(GONE),
        _ => error,
    })
}

/// Whether the path on screen still leads to the same root, the same folder and the
/// untouched file.
fn in_place(root: &Root, path: &str, folder: &OwnedFd, before: &Stat) -> io::Result<bool> {
    let names = names(path)?;
    let (name, folders) = names.split_last().unwrap();
    let now = super::root(&root.path)?;
    let same = |a: &OwnedFd, b: &OwnedFd| io::Result::Ok(id(&fstat(a)?) == id(&fstat(b)?));
    Ok(same(&now, &root.folder)? && {
        let now = descend(&now, folders)?;
        same(&now, folder)? && untouched(before, &look(&now, name)?)
    })
}

/// A file beside the target that goes with this, unless it has taken its place.
struct Staged<'a> {
    folder: &'a OwnedFd,
    name: Option<String>,
    file: File,
}

impl<'a> Staged<'a> {
    fn new(folder: &'a OwnedFd) -> io::Result<Self> {
        let now = SystemTime::UNIX_EPOCH.elapsed().unwrap_or_default();
        let name = format!(".gladterm-{}-{}", std::process::id(), now.as_nanos());
        let flags = OFlags::RDWR | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW;
        let mode = Mode::RUSR | Mode::WUSR;
        let file = openat(folder, &name, flags | OFlags::CLOEXEC, mode)?;
        Ok(Self {
            folder,
            name: Some(name),
            file: file.into(),
        })
    }

    /// The name in the folder, if it still leads to this file.
    fn entry(&self) -> io::Result<Option<Stat>> {
        let Some(name) = &self.name else {
            return Ok(None);
        };
        let entry = look(self.folder, name)?;
        Ok((id(&entry) == id(&fstat(&self.file)?)).then_some(entry))
    }

    /// Whether the file is complete and nobody has put another one in its place.
    fn is_ready(&self, size: usize, like: &Stat) -> bool {
        self.entry().is_ok_and(|entry| {
            entry.is_some_and(|e| e.st_size as u64 == size as u64 && e.st_mode == like.st_mode)
        })
    }

    fn replace(mut self, target: &str) -> io::Result<()> {
        let name = self.name.as_ref().unwrap();
        renameat(self.folder, name, self.folder, target)?;
        self.name = None;
        Ok(())
    }
}

impl Drop for Staged<'_> {
    fn drop(&mut self) {
        // Another file with this name is not ours.
        if let (Ok(Some(_)), Some(name)) = (self.entry(), &self.name) {
            let _ = unlinkat(self.folder, name, AtFlags::empty());
        }
    }
}

pub(super) struct Writing {
    path: String,
    expected: Version,
    size: usize,
    text: Vec<u8>,
    /// The expected file. It is locked for as long as its text can still come.
    file: File,
    _lock: Option<File>,
}

impl Writing {
    /// Nothing if the file has changed already. Then no text needs to come.
    pub(super) fn new(
        root: &Root,
        path: String,
        expected: Version,
        size: usize,
    ) -> io::Result<Option<Self>> {
        if size > TEXT {
            return Err(io::Error::other("Files over 4 MiB cannot be saved here."));
        }
        let (folder, name, mut file, found) = target(root, &path)?;
        if id(&found) != expected.id {
            return Ok(None);
        }
        let writable = || {
            let flags = OFlags::WRONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
            Ok(step(&folder, name, flags)?.into())
        };
        // GladTerm windows do not save the same file at the same time.
        let lock = no_locks::or_local(save::lock(&file, writable)).map_err(busy)?;
        if !holds(&mut file, &expected.sha256)? {
            return Ok(None);
        }
        Ok(Some(Self {
            path,
            expected,
            size,
            text: Vec::new(),
            file,
            _lock: lock,
        }))
    }

    /// Take a part, and save the file after the last one.
    pub(super) fn put(&mut self, root: &Root, part: Vec<u8>) -> io::Result<Written> {
        self.text.extend(&part);
        if self.text.len() > self.size || part.is_empty() && self.size > 0 {
            return Err(io::Error::other("The parts do not fit the size."));
        }
        if self.text.len() < self.size {
            return Ok(Written::More);
        }
        // After a panic there is no staged file either.
        let _busy = SAVING.lock().unwrap_or_else(|error| error.into_inner());
        self.save(root)
    }

    /// Only the last step touches the file, and nothing fails after it.
    fn save(&mut self, root: &Root) -> io::Result<Written> {
        let (folder, name, _, before) = target(root, &self.path)?;
        if id(&before) != self.expected.id {
            return Ok(Written::Changed);
        }
        let mut staged = Staged::new(&folder)?;
        let new = fstat(&staged.file)?;
        if !allowed(&before) || (before.st_uid, before.st_gid) != (new.st_uid, new.st_gid) {
            return Err(io::Error::other(OWN));
        }
        staged.file.write_all(&self.text)?;
        fchmod(&staged.file, Mode::from_raw_mode(before.st_mode as _))?;
        save::sync(&staged.file)?;
        self.file.rewind()?;
        if !holds(&mut self.file, &self.expected.sha256)? {
            return Ok(Written::Changed);
        }
        if !save::keep_extended_attributes(&self.file, &staged.file)? {
            return Err(io::Error::other(ATTRIBUTES));
        }
        if !staged.is_ready(self.text.len(), &before) {
            return Err(io::Error::other(SPOILED));
        }
        // Another program can still write, or move a folder, between these checks and
        // the rename. No system call compares and renames at once.
        if !in_place(root, &self.path, &folder, &before).unwrap_or(false) {
            return Ok(Written::Changed);
        }
        let saved = id(&new);
        staged.replace(name)?;
        Ok(Written::Saved(saved))
    }
}

#[cfg(test)]
#[path = "save/tests.rs"]
mod tests;
