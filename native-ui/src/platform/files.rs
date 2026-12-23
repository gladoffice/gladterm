//! File access for UI features. A path can become a FIFO or a symlink
//! between listing and opening it. Inspect the opened file before reading.
pub mod watch;
use crate::i18n::tr;
use std::{
    collections::BTreeMap,
    env,
    ffi::{CStr, CString},
    fs::{self, File},
    io,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, SystemTime},
};

/// Use the folder from Settings. An empty value means Pictures/GladTerm.
pub fn screenshot_dir(custom: &str) -> io::Result<PathBuf> {
    if !custom.is_empty() {
        if !Path::new(custom).is_absolute() {
            return Err(io::Error::other(
                "Use an absolute path for screenshot_folder or leave it empty.",
            ));
        }
        fs::create_dir_all(custom)?;
        return Ok(custom.into());
    }
    let pictures = Command::new("xdg-user-dir")
        .arg("PICTURES")
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map(|s| PathBuf::from(s.trim_end_matches('\n')))
        .filter(|p| p.is_absolute() && env::home_dir().as_ref() != Some(p))
        .or_else(|| env::home_dir().map(|p| p.join("Pictures")))
        .ok_or_else(|| io::Error::other("Pictures folder unavailable."))?;
    let dir = pictures.join("GladTerm");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    Ok(dir)
}

/// Where a new picture goes.
#[derive(Clone, Debug)]
pub enum Place {
    /// A new name in this folder. An empty path means the usual folder.
    Folder(String),
    /// Exactly this file. Replace an existing one only if asked to.
    File { path: PathBuf, replace: bool },
}

/// A picture that appears under its name only once it is complete.
pub struct NewPicture {
    pub file: tempfile::NamedTempFile,
    path: PathBuf,
    replace: bool,
}

fn exists(path: &Path) -> anyhow::Error {
    anyhow::anyhow!(
        "{} exists. Choose another name or add --replace.",
        path.display()
    )
}

impl NewPicture {
    pub fn create(place: &Place) -> anyhow::Result<Self> {
        let (dir, path, replace) = match place {
            Place::Folder(folder) => {
                let dir = screenshot_dir(folder)?;
                let path = screenshot_path(&dir)?;
                (dir, path, false)
            }
            Place::File { path, replace } => {
                let dir = path.parent().unwrap_or(path).to_owned();
                (dir, path.clone(), *replace)
            }
        };
        if !replace && path.symlink_metadata().is_ok() {
            return Err(exists(&path));
        }
        Ok(Self {
            file: partial_picture(&dir)?,
            path,
            replace,
        })
    }

    pub fn save(self) -> anyhow::Result<PathBuf> {
        if self.replace {
            self.file.persist(&self.path)?;
        } else {
            self.file.persist_noclobber(&self.path).map_err(|e| {
                if e.error.kind() == io::ErrorKind::AlreadyExists {
                    exists(&self.path)
                } else {
                    e.into()
                }
            })?;
        }
        Ok(self.path)
    }
}

const PARTIAL: (&str, &str) = (".GladTerm-", ".part");

/// A quit or a crash can interrupt an export and leave its hidden file behind.
/// Remove those before the next one. Every write renews the time of a live one.
pub fn partial_picture(dir: &Path) -> io::Result<tempfile::NamedTempFile> {
    let stale = |entry: &fs::DirEntry| {
        let name = entry.file_name();
        let ours = name
            .to_str()
            .is_some_and(|n| n.starts_with(PARTIAL.0) && n.ends_with(PARTIAL.1));
        ours && entry.metadata().is_ok_and(|info| {
            info.is_file()
                && info
                    .modified()
                    .is_ok_and(|t| t.elapsed().is_ok_and(|age| age > Duration::from_secs(600)))
        })
    };
    for entry in fs::read_dir(dir)?.flatten().filter(stale) {
        let _ = fs::remove_file(entry.path());
    }
    tempfile::Builder::new()
        .prefix(PARTIAL.0)
        .suffix(PARTIAL.1)
        .tempfile_in(dir)
}

pub fn screenshot_path(dir: &Path) -> anyhow::Result<PathBuf> {
    let time = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_millis();
    Ok(dir.join(format!("GladTerm-{time}.png")))
}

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

pub fn open_source(path: &str) -> io::Result<File> {
    File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
}

/// Keep the root pinned across the search. Linux can check every component
/// in one openat2 call, instead of reopening the same parents for each file.
pub struct SearchRoot<'a> {
    path: &'a Path,
    directory: File,
}

impl<'a> SearchRoot<'a> {
    pub fn new(path: &'a Path) -> io::Result<Self> {
        use std::os::fd::AsRawFd;
        let directory = File::options()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(path)?;
        // Inspect the opened root, even if a parent link or ".." masked it.
        let absolute = fs::read_link(format!("/proc/self/fd/{}", directory.as_raw_fd()))?;
        if ["/proc", "/sys", "/dev"]
            .iter()
            .any(|base| absolute.starts_with(base))
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(Self { path, directory })
    }

    pub fn open(&self, relative: &Path) -> io::Result<File> {
        use rustix::fs::{Mode, OFlags, ResolveFlags, openat2};
        match openat2(
            &self.directory,
            relative,
            OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK,
            Mode::empty(),
            ResolveFlags::NO_SYMLINKS | ResolveFlags::BENEATH | ResolveFlags::NO_XDEV,
        ) {
            Ok(fd) => Ok(fd.into()),
            Err(rustix::io::Errno::NOSYS) => with_project_file(self.path, relative, open_no_follow),
            Err(error) => Err(error.into()),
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

/// Folders that programs look for by path. Moving one breaks these programs.
pub fn standard_folders() -> Vec<PathBuf> {
    let Some(home) = env::home_dir() else {
        return Vec::new();
    };
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    let dirs = fs::read(config.join("user-dirs.dirs")).unwrap_or_default();
    standard_in(&home, &String::from_utf8_lossy(&dirs))
}

fn standard_in(home: &Path, user_dirs: &str) -> Vec<PathBuf> {
    let user = user_dirs.lines().filter_map(|line| {
        let (_, value) = line.trim().strip_prefix("XDG_")?.split_once('=')?;
        let value = value.trim().trim_matches('"').replace('\\', "");
        match value.strip_prefix("$HOME") {
            Some(rest) => Some(home.join(rest.trim_start_matches('/'))),
            None => Some(PathBuf::from(value)).filter(|path| path.is_absolute()),
        }
    });
    let mut folders: Vec<_> = ["", ".config", ".local", ".ssh"]
        .map(|name| home.join(name))
        .into_iter()
        .chain(user)
        .collect();
    // Files can show the same folder at the target of a link.
    let real = home.canonicalize().unwrap_or_else(|_| home.to_owned());
    for i in 0..folders.len() {
        let folder = folders[i].clone();
        if let Ok(target) = fs::read_link(&folder)
            && let Some(parent) = folder.parent()
        {
            folders.push(parent.join(target));
        }
        if let Ok(inside) = folder.strip_prefix(home) {
            folders.push(real.join(inside));
        }
    }
    folders
}

/// Whether reading this file may wait for a network or a program. The table of
/// mounts answers this. Asking the file itself could already wait.
pub fn slow(path: &Path) -> bool {
    let table = fs::read("/proc/self/mountinfo").unwrap_or_default();
    slow_in(&String::from_utf8_lossy(&table), path)
}

fn slow_in(table: &str, path: &Path) -> bool {
    let mounts: Vec<_> = table
        .lines()
        .filter_map(|line| {
            let (fields, filesystem) = line.split_once(" - ")?;
            let point = fields.split(' ').nth(4)?;
            let point = [
                ("\\040", " "),
                ("\\011", "\t"),
                ("\\012", "\n"),
                ("\\134", "\\"),
            ]
            .into_iter()
            .fold(point.to_owned(), |text, (from, to)| text.replace(from, to));
            Some((
                PathBuf::from(point),
                slow_kind(filesystem.split(' ').next()?),
            ))
        })
        .collect();
    // Follow links by hand, so that nothing touches a slow folder.
    let mut real = PathBuf::new();
    let mut rest = path.to_owned();
    let mut links = 0;
    loop {
        let mut parts = rest.components();
        let Some(part) = parts.next() else {
            return false;
        };
        let after = parts.as_path().to_owned();
        if part == Component::ParentDir {
            real.pop();
        } else {
            let next = real.join(part);
            // The last mount at a place hides the ones below it.
            let mount = mounts
                .iter()
                .filter(|(point, _)| next.starts_with(point))
                .max_by_key(|(point, _)| point.components().count());
            if mount.is_some_and(|(_, slow)| *slow) {
                return true;
            }
            if let Ok(target) = fs::read_link(&next) {
                links += 1;
                if links > 40 {
                    return true;
                }
                rest = target.join(after);
                continue;
            }
            real = next;
        }
        rest = after;
    }
}

/// SSHFS and cloud folders use FUSE. NTFS on a local disk has its own kind.
fn slow_kind(kind: &str) -> bool {
    matches!(
        kind,
        "nfs" | "nfs4" | "cifs" | "smb3" | "smbfs" | "ceph" | "afs" | "coda" | "9p" | "autofs"
    ) || kind.starts_with("fuse") && kind != "fuseblk"
}

/// An extended attribute that a user program stored with a file.
pub fn attribute(path: &Path, name: &CStr) -> Option<Vec<u8>> {
    let mut buf = vec![0; 64 * 1024];
    let size = rustix::fs::lgetxattr(path, name, &mut buf[..]).ok()?;
    buf.truncate(size);
    Some(buf)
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
    // A link followed by unlink can delete a concurrent save at the old name.
    // Refuse the operation if we cannot publish it in one no-replace rename.
    match error.raw_os_error() {
        Some(libc::EINVAL | libc::EOPNOTSUPP | libc::ENOSYS) => Err(io::Error::other(tr(
            "This filesystem cannot guarantee that existing files are kept. Use your file manager instead.",
        ))),
        _ => Err(error),
    }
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
    fn a_picture_replaces_a_file_only_if_asked_to() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shot.png");
        let place = |replace| super::Place::File {
            path: path.clone(),
            replace,
        };
        let new = |replace| super::NewPicture::create(&place(replace));
        let late = new(false).unwrap();
        std::fs::write(&path, "mine").unwrap();
        for error in [new(false).err().unwrap(), late.save().unwrap_err()] {
            assert!(error.to_string().contains("--replace"), "{error}");
        }
        assert_eq!(std::fs::read(&path).unwrap(), b"mine");
        assert_eq!(new(true).unwrap().save().unwrap(), path);
        assert_eq!(std::fs::read(&path).unwrap(), b"");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_relative_screenshot_folder_is_refused() {
        for folder in ["~/x", "x"] {
            assert!(super::screenshot_dir(folder).is_err(), "{folder}");
        }
    }

    #[test]
    fn standard_folders_come_from_the_home_and_its_settings() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let root = root.path().canonicalize()?;
        let real = root.join("real");
        fs::create_dir(&real)?;
        let home = root.join("home");
        std::os::unix::fs::symlink(&real, &home)?;
        std::os::unix::fs::symlink("/data/music", real.join("Music"))?;
        let dirs = "# comment\nXDG_DESKTOP_DIR=\"$HOME/My \\$ Desktop\"\n\
                    XDG_MUSIC_DIR=\"$HOME/Music\"\nXDG_VIDEOS_DIR=\"/data/videos\"\n";
        let folders = standard_in(&home, dirs);
        for path in [
            home.clone(),
            real.clone(),
            home.join(".ssh"),
            home.join("My $ Desktop"),
            real.join("My $ Desktop"),
            "/data/music".into(),
            "/data/videos".into(),
        ] {
            assert!(folders.contains(&path), "{}", path.display());
        }
        assert!(!folders.contains(&home.join("src")));
        Ok(())
    }

    #[test]
    fn mounts_and_links_tell_which_files_are_slow() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let root = root.path().canonicalize()?;
        std::os::unix::fs::symlink("net work/a", root.join("link"))?;
        std::os::unix::fs::symlink("loop", root.join("loop"))?;
        let at = root.display();
        let table = format!(
            "1 0 8:1 / / rw - ext4 /dev/a rw\n\
             2 1 0:9 / {at}/net\\040work rw shared:1 - nfs4 host:/ rw\n\
             3 2 8:2 / {at}/net\\040work/disk rw - fuseblk /dev/b rw\n\
             4 1 0:8 / {at}/twice rw - autofs auto rw\n\
             5 4 8:3 / {at}/twice rw - ext4 /dev/c rw\n"
        );
        for (name, slow) in [
            ("file", false),
            ("net work", true),
            ("net work/a/b", true),
            ("net work/../file", true),
            ("net worker", false),
            ("net work/disk/b", true),
            ("link/b", true),
            ("loop", true),
            ("twice/b", false),
        ] {
            assert_eq!(slow_in(&table, &root.join(name)), slow, "{name}");
        }
        Ok(())
    }

    #[test]
    fn a_new_export_removes_only_abandoned_ones() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let old = SystemTime::now() - Duration::from_secs(3600);
        let make = |name: &str, time| -> io::Result<PathBuf> {
            let path = root.path().join(name);
            File::create(&path)?.set_modified(time)?;
            Ok(path)
        };
        let abandoned = make(".GladTerm-a1.part", old)?;
        let kept = [
            make(".GladTerm-a2.part", SystemTime::now())?,
            make("GladTerm-1.png", old)?,
            make(".notes.part", old)?,
        ];
        let current = partial_picture(root.path())?;
        assert!(!abandoned.exists());
        assert!(current.path().exists() && kept.iter().all(|path| path.exists()));
        Ok(())
    }

    #[test]
    fn atomic_rename_moves_entries_and_never_replaces_one() -> io::Result<()> {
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
                let error = rename_new(source, taken).unwrap_err();
                assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
            }
        }
        assert_eq!(fs::read(&file)?, b"file");
        assert_eq!(fs::read(full.join("keep"))?, b"keep");
        assert_eq!(fs::read_link(&link)?, Path::new("missing"));
        assert!(empty.is_dir());

        rename_new(&file, &path("moved file"))?;
        rename_new(&folder, &path("moved folder"))?;
        assert_eq!(fs::read(path("moved file"))?, b"file");
        assert_eq!(fs::read(path("moved folder/notes"))?, b"notes");
        assert!(!file.exists() && !folder.exists());
        Ok(())
    }

    #[test]
    fn rejected_atomic_rename_leaves_the_tree_untouched() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let folder = root.path().join("folder");
        fs::create_dir(&folder)?;
        fs::write(folder.join("keep"), "unchanged")?;
        // Moving into a descendant forces a real EINVAL from renameat2.
        let error = rename_new(&folder, &folder.join("inside")).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Other);
        assert_eq!(fs::read(folder.join("keep"))?, b"unchanged");
        assert_eq!(folder.read_dir()?.count(), 1);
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
