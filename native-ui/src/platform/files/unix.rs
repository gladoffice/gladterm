//! Files on Linux and macOS.
use super::system;
use crate::i18n::tr;
use std::{
    env,
    ffi::{CStr, CString},
    fs::{self, File},
    io,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub use std::{fs::Metadata, os::unix::fs::MetadataExt};

/// Read what identifies a file. Windows needs more than the standard library.
pub trait Inspect {
    fn info(&self) -> io::Result<Metadata>;
}

impl Inspect for File {
    fn info(&self) -> io::Result<Metadata> {
        self.metadata()
    }
}

impl Inspect for Path {
    fn info(&self) -> io::Result<Metadata> {
        self.metadata()
    }
}

impl Inspect for fs::DirEntry {
    fn info(&self) -> io::Result<Metadata> {
        self.metadata()
    }
}

/// The same for an entry of a folder without following it.
pub fn link_info(path: &Path) -> io::Result<Metadata> {
    path.symlink_metadata()
}

/// The path without links.
pub fn canonicalize(path: &Path) -> io::Result<PathBuf> {
    // The folders above a pinned path do not exist, and realpath wants them.
    #[cfg(target_os = "macos")]
    if path.starts_with("/.vol") {
        let entry = File::options()
            .read(true)
            .custom_flags(libc::O_EVTONLY | libc::O_NONBLOCK)
            .open(path)?;
        return system::real_path(&entry);
    }
    path.canonicalize()
}

/// A path that other programs accept as their folder.
pub fn for_programs(path: &Path) -> &Path {
    path
}

/// Only Windows has paths that name another computer.
pub fn same_computer(_: &Path, _: &Path) -> bool {
    true
}

/// Every name of an existing entry is fine here. Windows has exceptions.
pub fn special(_: &std::ffi::OsStr) -> bool {
    false
}

/// The entry without links in the folders above it.
pub fn entry_path(path: &Path) -> io::Result<PathBuf> {
    let real = match (path.parent(), path.file_name()) {
        (Some(folder), Some(name)) => canonicalize(folder)?.join(name),
        _ => canonicalize(path)?,
    };
    real.symlink_metadata()?;
    Ok(real)
}

/// Whether a path is this folder or below it.
pub fn within(path: &Path, folder: &Path) -> bool {
    path.starts_with(folder)
}

/// The Pictures folder of the user, if the desktop knows it.
pub fn pictures() -> Option<PathBuf> {
    Command::new("xdg-user-dir")
        .arg("PICTURES")
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map(|s| PathBuf::from(s.trim_end_matches('\n')))
        .filter(|p| p.is_absolute() && env::home_dir().as_ref() != Some(p))
}

/// Where programs keep state when XDG_STATE_HOME is unset.
pub fn state_home() -> Option<PathBuf> {
    env::home_dir()
        .filter(|p| p.is_absolute())
        .map(|p| p.join(".local/state"))
}

/// A file whose lock protects a private directory.
pub fn lock_file(dir: &Path) -> io::Result<File> {
    open_no_follow(dir)
}

/// The numbers of the files in a directory.
pub struct Inodes;

impl Inodes {
    pub fn read(_: &Path) -> Self {
        Self
    }

    pub fn of(&self, entry: &fs::DirEntry) -> u64 {
        use std::os::unix::fs::DirEntryExt;
        entry.ino()
    }
}

/// Lock a file while it is saved. Keep the result as long, because it can hold
/// the lock instead of `file`.
pub fn lock_to_save(file: &File) -> Result<Option<File>, fs::TryLockError> {
    let error = fs::TryLockError::Error;
    let lock = match file.try_lock() {
        // NFS refuses an exclusive lock on a file opened for reading. A shared
        // one would let two windows save at the same time.
        Err(fs::TryLockError::Error(e)) if e.raw_os_error() == Some(libc::EBADF) => {
            let path = system::pinned_path(file).map_err(error)?;
            let writable = File::options().write(true).open(path).map_err(error)?;
            writable.try_lock().map(|()| Some(writable))
        }
        result => result.map(|()| None),
    };
    gladterm_control::no_locks::or_local(lock)
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn a_file_that_refuses_the_lock_is_still_saved_by_one_window() -> io::Result<()> {
    let file = tempfile::NamedTempFile::new()?;
    // Like NFS, this kind of descriptor answers a lock with EBADF.
    let (one, two) = (
        system::pin_entry(file.path())?,
        system::pin_entry(file.path())?,
    );
    assert!(one.try_lock().is_err());
    let lock = lock_to_save(&one).unwrap();
    let refused = lock_to_save(&two);
    assert!(matches!(refused, Err(fs::TryLockError::WouldBlock)));
    drop(lock);
    lock_to_save(&two).unwrap();
    Ok(())
}

/// Whether a file system lacks the full sync of macOS. Any other error means
/// that the contents may be lost.
#[cfg(any(target_os = "macos", test))]
pub(super) fn sync_unsupported(error: &io::Error) -> bool {
    matches!(
        error.raw_os_error(),
        Some(libc::ENOTSUP | libc::ENOTTY | libc::EINVAL)
    )
}

#[cfg(test)]
#[test]
fn only_a_missing_full_sync_allows_the_plain_one() {
    let unsupported = |code| sync_unsupported(&io::Error::from_raw_os_error(code));
    assert!([libc::ENOTSUP, libc::ENOTTY, libc::EINVAL].map(unsupported) == [true; 3]);
    let lost = [libc::EIO, libc::ENOSPC, libc::EDQUOT, libc::ENOTCONN];
    assert!(lost.map(unsupported) == [false; 4]);
}

/// Put a finished file in the place of one that may be open.
pub fn publish(file: tempfile::NamedTempFile, target: &Path) -> io::Result<()> {
    publish_if(file, target, || Ok(()))
}

/// The same after a check, which runs right before it.
pub fn publish_if(
    file: tempfile::NamedTempFile,
    target: &Path,
    mut check: impl FnMut() -> io::Result<()>,
) -> io::Result<()> {
    check()?;
    file.persist(target)?;
    Ok(())
}

/// The text that `OsStr::as_encoded_bytes` returned.
pub fn os_str(bytes: &[u8]) -> io::Result<&std::ffi::OsStr> {
    use std::os::unix::ffi::OsStrExt;
    Ok(std::ffi::OsStr::from_bytes(bytes))
}

/// Put a saved file in the place of its older version.
pub fn replace(file: tempfile::NamedTempFile, target: &Path) -> io::Result<File> {
    Ok(file.persist(target)?)
}

pub fn private_dir(path: &Path) -> bool {
    let Ok(meta) = path.symlink_metadata() else {
        return false;
    };
    // SAFETY: geteuid has no preconditions.
    meta.is_dir() && meta.uid() == unsafe { libc::geteuid() } && meta.mode() & 0o077 == 0
}

/// The name of a user or group. The directory service may be slow or remote.
fn account<T>(
    id: u32,
    lookup: unsafe extern "C" fn(u32, *mut T, *mut libc::c_char, usize, *mut *mut T) -> libc::c_int,
    name: fn(&T) -> *mut libc::c_char,
) -> Option<String> {
    let mut entry = std::mem::MaybeUninit::<T>::uninit();
    // Large groups list their members here too.
    let mut buffer = vec![0; 64 * 1024];
    let mut found = std::ptr::null_mut();
    // SAFETY: every pointer is valid for the call. A found entry is initialized
    // and points into the buffer, which outlives the copy of its name.
    unsafe {
        lookup(
            id,
            entry.as_mut_ptr(),
            buffer.as_mut_ptr(),
            buffer.len(),
            &mut found,
        );
        if found.is_null() {
            return None;
        }
        CStr::from_ptr(name(&*found))
            .to_str()
            .ok()
            .map(String::from)
    }
}

pub fn user_name(id: u32) -> Option<String> {
    account(id, libc::getpwuid_r, |entry: &libc::passwd| entry.pw_name)
}

pub fn group_name(id: u32) -> Option<String> {
    account(id, libc::getgrgid_r, |entry: &libc::group| entry.gr_name)
}

/// The space on a file system that this user can still fill.
pub fn free_space(path: &Path) -> io::Result<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes())?;
    let mut info = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: The path ends with a zero byte and the call fills the structure.
    let info = unsafe {
        if libc::statvfs(path.as_ptr(), info.as_mut_ptr()) != 0 {
            return Err(io::Error::last_os_error());
        }
        info.assume_init()
    };
    #[allow(clippy::unnecessary_cast)] // The types differ between systems.
    Ok(info.f_bavail as u64 * info.f_frsize as u64)
}

pub fn create_private_dir(path: &Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
}

pub fn open_source(path: impl AsRef<Path>) -> io::Result<File> {
    File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
}

/// Keep the root pinned across the search. The system can check every component
/// in one call, instead of reopening the same parents for each file.
pub struct SearchRoot<'a> {
    path: &'a Path,
    directory: File,
}

impl<'a> SearchRoot<'a> {
    pub fn new(path: &'a Path) -> io::Result<Self> {
        let directory = File::options()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(path)?;
        // Inspect the opened root, even if a parent link or ".." masked it.
        let absolute = system::real_path(&directory)?;
        if gladterm_control::search::is_virtual(&absolute) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(Self { path, directory })
    }

    pub fn open(&self, relative: &Path) -> io::Result<File> {
        match system::open_beneath(&self.directory, relative) {
            Err(error) if error.raw_os_error() == Some(libc::ENOSYS) => {
                with_project_file(self.path, relative, open_no_follow)
            }
            result => result,
        }
    }
}

/// Installed files, event logs and file-tree previews must keep their identity.
pub fn open_no_follow(path: &Path) -> io::Result<File> {
    File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)
}

/// An extended attribute that a user program stored with a file.
pub fn attribute(path: &Path, name: &CStr) -> Option<Vec<u8>> {
    let mut buf = vec![0; 64 * 1024];
    let size = rustix::fs::lgetxattr(path, name, &mut buf[..]).ok()?;
    buf.truncate(size);
    Some(buf)
}

/// Keep the selected directory open across file checks, temporary file creation
/// and rename. Resolve each path component below the project without symlinks.
pub fn with_project_file<T>(
    root: &Path,
    relative: &Path,
    op: impl FnOnce(&Path) -> io::Result<T>,
) -> io::Result<T> {
    use rustix::fs::{CWD, Mode, openat};
    let mut parent: File = openat(CWD, root, system::PIN_DIRECTORY, Mode::empty())?.into();
    let mut names = relative.components().peekable();
    while let Some(std::path::Component::Normal(name)) = names.next() {
        if names.peek().is_none() {
            return op(&system::pinned_path(&parent)?.join(name));
        }
        parent = openat(&parent, name, system::PIN_DIRECTORY, Mode::empty())?.into();
    }
    Err(io::Error::from(io::ErrorKind::InvalidInput))
}

/// Open the same file again with its own position.
pub fn reopen(file: &File) -> io::Result<File> {
    let own = file.metadata()?;
    let copy = File::open(system::pinned_path(file)?)?;
    let found = copy.metadata()?;
    if (own.dev(), own.ino()) != (found.dev(), found.ino()) {
        return Err(io::ErrorKind::NotFound.into());
    }
    Ok(copy)
}

pub(super) fn run(command: &mut Command) -> io::Result<()> {
    let status = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(status.to_string()))
    }
}

// Unlike std::fs::rename, this fails atomically if a file, folder or link
// already occupies the destination, even if it appeared during a copy.
pub fn rename_new(source: &Path, destination: &Path) -> io::Result<()> {
    let Err(error) = rename_step(source, destination) else {
        return Ok(());
    };
    // A link followed by unlink can delete a concurrent save at the old name.
    // Refuse the operation if we cannot publish it in one no-replace rename.
    match error.raw_os_error() {
        Some(libc::EINVAL | libc::EOPNOTSUPP | libc::ENOSYS) => Err(io::Error::other(tr(
            "This filesystem cannot guarantee that existing files are kept. Use your file manager instead.",
        ))),
        Some(libc::EEXIST)
            if cfg!(target_os = "linux") && finds_itself(source, destination).unwrap_or(false) =>
        {
            rename_twice(source, destination)
        }
        _ => Err(error),
    }
}

fn rename_step(source: &Path, destination: &Path) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let from = CString::new(source.as_os_str().as_bytes())?;
    let to = CString::new(destination.as_os_str().as_bytes())?;
    system::rename_new(&from, &to)
}

fn identity(path: &Path) -> io::Result<(u64, u64)> {
    let info = path.symlink_metadata()?;
    Ok((info.dev(), info.ino()))
}

/// Whether the new name leads to the same entry only because the folder ignores
/// upper and lower case. A file with a second name anywhere is never certain.
fn finds_itself(source: &Path, destination: &Path) -> io::Result<bool> {
    let folder = |path: &Path| {
        let info = path.parent().unwrap().metadata()?;
        io::Result::Ok((info.dev(), info.ino()))
    };
    let info = source.symlink_metadata()?;
    Ok(source.file_name() != destination.file_name()
        && folder(source)? == folder(destination)?
        && (info.is_dir() || info.nlink() == 1)
        && (info.dev(), info.ino()) == identity(destination)?)
}

/// Linux refuses such a name in one step.
fn rename_twice(source: &Path, destination: &Path) -> io::Result<()> {
    let number = u64::from_ne_bytes(gladterm_control::random()?);
    let name = format!(".gladterm-rename-{number:016x}");
    let between = source.with_file_name(&name);
    let wanted = identity(source)?;
    rename_step(source, &between)?;
    // Another program can have saved a new file under the old name just before.
    let moved = if identity(&between).is_ok_and(|found| found == wanted) {
        rename_step(&between, destination)
    } else {
        Err(io::Error::other(tr(
            "This item changed. Refresh Files and select it again.",
        )))
    };
    moved.map_err(|error| match rename_step(&between, source) {
        Ok(()) => error,
        // Say where the file is now.
        Err(back) => io::Error::other(format!("{name}: {back}")),
    })
}
