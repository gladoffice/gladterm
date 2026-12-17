//! File access for UI features. A path can become a FIFO or a symlink
//! between listing and opening it. Inspect the opened file before reading.
use std::{
    env,
    fs::{self, File, Metadata},
    io,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

pub fn state_dir() -> io::Result<PathBuf> {
    let root = env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            env::home_dir()
                .filter(|p| p.is_absolute())
                .map(|p| p.join(".local/state"))
        })
        .ok_or_else(|| io::Error::other("Set XDG_STATE_HOME to an absolute path."))?;
    Ok(root.join(gladterm_control::app_id()?))
}

pub fn private_dir(path: &Path) -> bool {
    let Ok(meta) = path.symlink_metadata() else {
        return false;
    };
    // SAFETY: geteuid has no preconditions.
    meta.is_dir() && meta.uid() == unsafe { libc::geteuid() } && meta.mode() & 0o077 == 0
}

pub fn create_private_dir(path: &Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
}

pub fn make_executable(file: &File) -> io::Result<()> {
    file.set_permissions(fs::Permissions::from_mode(0o700))
}

pub fn executable_source(metadata: &Metadata) -> bool {
    metadata.mode() & 0o111 != 0
}

pub fn owner_executable(metadata: &Metadata) -> bool {
    metadata.mode() & 0o100 != 0
}

/// User-selected plugin sources and rule files may be symlinks.
pub fn open_source(path: &str) -> io::Result<File> {
    File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
}

/// Installed files, event logs and file-tree previews must keep their identity.
pub fn open_no_follow(path: &Path) -> io::Result<File> {
    File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)
}

/// Replacing a file would silently discard extended attributes, including ACLs.
pub fn has_extended_attributes(file: &File) -> io::Result<bool> {
    use std::os::fd::AsRawFd;
    // SAFETY: a zero-length query returns the required size without writing a list.
    let size = unsafe { libc::flistxattr(file.as_raw_fd(), std::ptr::null_mut(), 0) };
    if size >= 0 {
        return Ok(size > 0);
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(libc::EOPNOTSUPP) {
        Ok(false)
    } else {
        Err(error)
    }
}

/// Keep the selected directory open across file checks, temporary file creation
/// and rename. Resolve each path component below the project without symlinks.
pub fn with_project_file<T>(
    root: &Path,
    relative: &Path,
    op: impl FnOnce(&Path) -> io::Result<T>,
) -> io::Result<T> {
    use std::os::fd::AsRawFd;
    let directory = |path: &Path| {
        File::options()
            .read(true)
            .custom_flags(libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(path)
    };
    let mut parent = directory(root)?;
    let mut names = relative.components().peekable();
    while let Some(std::path::Component::Normal(name)) = names.next() {
        let path = PathBuf::from(format!("/proc/self/fd/{}", parent.as_raw_fd())).join(name);
        if names.peek().is_none() {
            return op(&path);
        }
        parent = directory(&path)?;
    }
    Err(io::Error::from(io::ErrorKind::InvalidInput))
}

// GIO resolves the desktop handler. Never interpret a selected path as shell text.
pub fn open_default(path: &Path) -> io::Result<()> {
    use std::process::{Command, Stdio};
    let status = Command::new("gio")
        .arg("open")
        .arg(path)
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

mod copy;
pub use copy::copy_into;

// Unlike std::fs::rename, this fails atomically if a file, folder or link
// already occupies the destination, even if it appeared during a copy.
pub fn rename_new(source: &Path, destination: &Path) -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let from = CString::new(source.as_os_str().as_bytes())?;
    let to = CString::new(destination.as_os_str().as_bytes())?;
    // SAFETY: Both NUL-terminated paths remain alive for the system call.
    let result = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Run the desktop trash handler from the verified parent. The child cannot
/// use our /proc/self/fd paths after exec. Never fall back to unlink.
pub fn trash(source: &Path) -> io::Result<()> {
    use std::process::{Command, Stdio};
    let status = Command::new("gio")
        .current_dir(source.parent().unwrap())
        .args(["trash", "--"])
        .arg(Path::new(".").join(source.file_name().unwrap()))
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
