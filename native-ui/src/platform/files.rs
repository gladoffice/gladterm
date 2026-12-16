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
