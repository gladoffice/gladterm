//! File access for UI features. A path can become a FIFO or a symlink
//! between listing and opening it. Inspect the opened file before reading.
use crate::i18n::tr;
use std::{
    collections::BTreeMap,
    env,
    ffi::{CStr, CString},
    fs::{self, File, Metadata},
    io,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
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

type Attributes = BTreeMap<CString, Vec<u8>>;

/// Whether replacing a file keeps its ACLs, capabilities and user metadata.
pub fn same_extended_attributes(original: &File, replacement: &File) -> io::Result<bool> {
    Ok(interchangeable(
        &extended_attributes(original)?,
        &extended_attributes(replacement)?,
    ))
}

// The kernel labels every file on SELinux systems, so a matching label is fine.
// An extra attribute matters too: an inherited ACL can grant new access.
fn interchangeable(original: &Attributes, replacement: &Attributes) -> bool {
    original == replacement
}

fn extended_attributes(file: &File) -> io::Result<Attributes> {
    use std::os::fd::AsRawFd;
    let fd = file.as_raw_fd();
    // SAFETY: the pointer and length describe a live, writable buffer.
    let list =
        read_attribute(|buf| unsafe { libc::flistxattr(fd, buf.as_mut_ptr().cast(), buf.len()) });
    let names = match list {
        Err(e) if e.raw_os_error() == Some(libc::EOPNOTSUPP) => return Ok(Attributes::new()),
        list => list?,
    };
    let mut attributes = Attributes::new();
    for name in names.split_inclusive(|&b| b == 0) {
        let name = CStr::from_bytes_with_nul(name).map_err(io::Error::other)?;
        // SAFETY: the name is NUL-terminated and the buffer is live and writable.
        let value = read_attribute(|buf| unsafe {
            libc::fgetxattr(fd, name.as_ptr(), buf.as_mut_ptr().cast(), buf.len())
        });
        match value {
            Ok(value) => drop(attributes.insert(name.to_owned(), value)),
            // Removed after listing.
            Err(e) if e.raw_os_error() == Some(libc::ENODATA) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(attributes)
}

fn read_attribute(read: impl FnOnce(&mut [u8]) -> isize) -> io::Result<Vec<u8>> {
    // Linux limits a name list or a value to 64 KiB. A buffer of that size
    // cannot become too small between a size query and the read.
    let mut buf = vec![0; 64 * 1024];
    let size = usize::try_from(read(&mut buf)).map_err(|_| io::Error::last_os_error())?;
    buf.truncate(size);
    Ok(buf)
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
    run(Command::new("gio").arg("open").arg(path))
}

fn run(command: &mut Command) -> io::Result<()> {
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

mod copy;
pub use copy::copy_into;

// Unlike std::fs::rename, this fails atomically if a file, folder or link
// already occupies the destination, even if it appeared during a copy.
pub fn rename_new(source: &Path, destination: &Path) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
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
        return Ok(());
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(libc::EINVAL) {
        rename_new_in_steps(source, destination)
    } else {
        Err(error)
    }
}

// NFS and some FUSE filesystems reject RENAME_NOREPLACE with EINVAL. Each step
// here also refuses to replace data at the destination. link() fails if the name
// exists, and rename() replaces a folder only while it is empty. One race
// remains: a file saved over the source between link() and unlink() is removed.
// An interrupted move can leave both names of a file or an empty folder.
fn rename_new_in_steps(source: &Path, destination: &Path) -> io::Result<()> {
    if source.symlink_metadata()?.is_dir() {
        fs::create_dir(destination)?;
        return fs::rename(source, destination).inspect_err(|_| {
            let _ = fs::remove_dir(destination);
        });
    }
    fs::hard_link(source, destination).map_err(|error| match error.raw_os_error() {
        Some(libc::EPERM | libc::EOPNOTSUPP | libc::ENOSYS) => io::Error::other(tr(
            "This filesystem cannot guarantee that existing files are kept. Use your file manager instead.",
        )),
        _ => error,
    })?;
    fs::remove_file(source)
}

/// Run the desktop trash handler from the verified parent. The child cannot
/// use our /proc/self/fd paths after exec. Never fall back to unlink.
pub fn trash(source: &Path) -> io::Result<()> {
    run(Command::new("gio")
        .current_dir(source.parent().unwrap())
        .args(["trash", "--"])
        .arg(Path::new(".").join(source.file_name().unwrap())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stepwise_rename_moves_entries_and_never_replaces_one() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let path = |name: &str| root.path().join(name);
        let (file, folder, link) = (path("file"), path("folder"), path("link"));
        let (empty, full) = (path("empty"), path("full"));
        fs::write(&file, "file")?;
        fs::create_dir(&folder)?;
        fs::write(folder.join("notes"), "notes")?;
        std::os::unix::fs::symlink("missing", &link)?;
        fs::create_dir(&empty)?;
        fs::create_dir(&full)?;
        fs::write(full.join("keep"), "keep")?;

        for source in [&file, &folder] {
            for taken in [&file, &folder, &link, &empty, &full] {
                let error = rename_new_in_steps(source, taken).unwrap_err();
                assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
            }
        }
        assert_eq!(fs::read(&file)?, b"file");
        assert_eq!(fs::read(full.join("keep"))?, b"keep");
        assert_eq!(fs::read_link(&link)?, Path::new("missing"));
        assert!(empty.is_dir());

        rename_new_in_steps(&file, &path("moved file"))?;
        rename_new_in_steps(&folder, &path("moved folder"))?;
        assert_eq!(fs::read(path("moved file"))?, b"file");
        assert_eq!(fs::read(path("moved folder/notes"))?, b"notes");
        assert!(!file.exists() && !folder.exists());
        Ok(())
    }

    #[test]
    fn failed_stepwise_rename_removes_its_empty_folder() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let folder = root.path().join("folder");
        fs::create_dir(&folder)?;
        // A folder cannot move into itself.
        assert!(rename_new_in_steps(&folder, &folder.join("inside")).is_err());
        assert_eq!(folder.read_dir()?.count(), 0);
        Ok(())
    }

    #[test]
    fn replacement_requires_identical_extended_attributes() {
        let attributes = |pairs: &[(&CStr, &str)]| -> Attributes {
            pairs
                .iter()
                .map(|&(name, value)| (name.to_owned(), value.into()))
                .collect()
        };
        let plain = attributes(&[]);
        let label = (c"security.selinux", "user_home_t");
        let labeled = attributes(&[label]);
        assert!(interchangeable(&plain, &plain));
        assert!(interchangeable(&labeled, &attributes(&[label])));
        let relabeled = attributes(&[(c"security.selinux", "etc_t")]);
        assert!(!interchangeable(&labeled, &relabeled));
        for name in [
            c"security.capability",
            c"system.posix_acl_access",
            c"user.review",
        ] {
            let special = attributes(&[label, (name, "value")]);
            assert!(!interchangeable(&special, &labeled), "lost {name:?}");
            assert!(!interchangeable(&labeled, &special), "gained {name:?}");
        }
    }
}
