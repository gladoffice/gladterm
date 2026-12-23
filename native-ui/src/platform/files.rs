//! File access for UI features. A path can become a FIFO or a symlink
//! between listing and opening it. Inspect the opened file before reading.
#[cfg_attr(target_os = "macos", path = "files/macos.rs")]
#[cfg_attr(not(target_os = "macos"), path = "files/linux.rs")]
mod system;
pub mod watch;
use crate::i18n::tr;
use std::{
    env,
    ffi::{CStr, CString},
    fs::{self, File},
    io,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, SystemTime},
};
#[cfg(target_os = "macos")]
pub use system::mounts;
pub use system::{directory_info, keep_extended_attributes, labels, open_default, trash};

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
        if ["/proc", "/sys", "/dev"]
            .iter()
            .any(|base| absolute.starts_with(base))
        {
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
    // macOS has no list of these. Their names are the same in every language.
    let system: &[&str] = if cfg!(target_os = "macos") {
        &[
            "Applications",
            "Desktop",
            "Documents",
            "Downloads",
            "Library",
            "Movies",
            "Music",
            "Pictures",
            "Public",
        ]
    } else {
        &[]
    };
    let mut folders: Vec<_> = ["", ".config", ".local", ".ssh"]
        .iter()
        .chain(system)
        .map(|name| home.join(name))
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
    on_slow_mount(&system::mount_points(), path) || system::downloads(path)
}

fn on_slow_mount(mounts: &[(PathBuf, bool)], path: &Path) -> bool {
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

/// What tells whether a directory changed or another one took its place.
pub struct DirectoryInfo {
    pub mount: u64,
    pub device: (u32, u32),
    pub inode: u64,
    /// Seconds and nanoseconds of the last change.
    pub changed: (i64, u32),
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
    let Err(error) = system::rename_new(&from, &to) else {
        return Ok(());
    };
    // A link followed by unlink can delete a concurrent save at the old name.
    // Refuse the operation if we cannot publish it in one no-replace rename.
    match error.raw_os_error() {
        Some(libc::EINVAL | libc::EOPNOTSUPP | libc::ENOSYS) => Err(io::Error::other(tr(
            "This filesystem cannot guarantee that existing files are kept. Use your file manager instead.",
        ))),
        _ => Err(error),
    }
}

/// A temporary directory whose path has no links. On macOS /var is one.
#[cfg(test)]
pub fn tempdir() -> io::Result<tempfile::TempDir> {
    tempfile::tempdir_in(env::temp_dir().canonicalize()?)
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
        let mounts = [
            ("/", false),
            (&format!("{at}/net work"), true),
            (&format!("{at}/net work/disk"), false),
            (&format!("{at}/twice"), true),
            (&format!("{at}/twice"), false),
        ]
        .map(|(point, slow)| (point.into(), slow));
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
            assert_eq!(on_slow_mount(&mounts, &root.join(name)), slow, "{name}");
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
                // macOS accepts a new name for the same file, for example in
                // other letter case. Nothing is replaced.
                if cfg!(target_os = "macos") && source == taken {
                    continue;
                }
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
}
