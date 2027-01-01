//! File access for UI features. A path can become a FIFO or a symlink
//! between listing and opening it. Inspect the opened file before reading.
#[cfg_attr(target_os = "macos", path = "files/macos.rs")]
#[cfg_attr(target_os = "linux", path = "files/linux.rs")]
#[cfg_attr(windows, path = "files/windows.rs")]
mod system;
#[cfg(unix)]
mod unix;
pub mod watch;
use std::{
    env, fs, io,
    path::{Component, Path, PathBuf, Prefix},
    sync::{LazyLock, mpsc},
    time::{Duration, Instant, SystemTime},
};
#[cfg(windows)]
pub use system::*;
#[cfg(target_os = "macos")]
pub use system::{copy_mark, mounts};
#[cfg(unix)]
pub use system::{
    directory_info, keep_extended_attributes, labels, mount_points, open_default, trash,
};
#[cfg(unix)]
pub use unix::*;

/// Keep the exact original before replacing unreadable profile data. Earlier
/// backups stay. Only when all names are taken, the last one is used again.
pub fn backup(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use io::Write;
    if bytes.is_empty() {
        return Ok(());
    }
    let name = |n| match n {
        1 => path.with_added_extension("backup"),
        _ => path.with_added_extension(format!("backup-{n}")),
    };
    let free = |copy: &PathBuf| match fs::read(copy) {
        Ok(old) => old == bytes,
        Err(e) => e.kind() == io::ErrorKind::NotFound,
    };
    let copy = (1..5).map(name).find(free).unwrap_or_else(|| name(5));
    let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    file.write_all(bytes)?;
    publish(file, &copy)
}

pub const RULE_FILE_LIMIT: u64 = 1024 * 1024;

/// Refuse a folder whose rule files could block the walker or fill the memory.
/// The walker opens them itself, so a file can still change after this check.
pub fn check_rules(folder: &Path, parents: bool, dot_ignore: bool) -> io::Result<()> {
    use io::{BufRead, Read};

    fn check_file(path: &Path, pointer: bool) -> io::Result<Option<String>> {
        let Ok(m) = fs::metadata(path) else {
            return Ok(None);
        };
        if m.is_dir() {
            return Ok(None);
        }
        let kind = io::ErrorKind::InvalidData;
        let invalid = || io::Error::new(kind, format!("{}: {kind}", path.display()));
        if !m.is_file() || m.len() > RULE_FILE_LIMIT {
            return Err(invalid());
        }
        if !pointer && m.len() != 0 {
            return Ok(None);
        }
        let Ok(mut file) = open_source(path) else {
            return Ok(None);
        };
        // A virtual file can report zero bytes even when it produces data.
        if m.len() == 0 {
            return match file.read(&mut [0])? {
                0 => Ok(None),
                _ => Err(invalid()),
            };
        }
        let mut lines = io::BufReader::new(file.take(RULE_FILE_LIMIT)).lines();
        Ok(lines.next().and_then(Result::ok))
    }

    let check = |dir: &Path| {
        check_file(&dir.join(".gitignore"), false)?;
        if dot_ignore {
            check_file(&dir.join(".ignore"), false)?;
        }
        // Match ignore's resolve_git_commondir, including its relative paths.
        let mut git = dir.join(".git");
        if let Some(line) = check_file(&git, true)?
            && let Some(real) = line.strip_prefix("gitdir: ").map(Path::new)
            && let Some(common) = check_file(&real.join("commondir"), true)?
        {
            git = if common.starts_with('.') {
                real.join(common)
            } else {
                common.into()
            };
        }
        check_file(&git.join("info/exclude"), false)?;
        Ok(())
    };
    if parents {
        folder.canonicalize()?.ancestors().try_for_each(check)
    } else {
        check(folder)
    }
}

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
    let pictures = pictures()
        .or_else(|| env::home_dir().map(|p| p.join("Pictures")))
        .ok_or_else(|| io::Error::other("Pictures folder unavailable."))?;
    let dir = pictures.join("GladTerm");
    create_private_dir(&dir)?;
    Ok(dir)
}

/// Wait until the contents of a file are stored, and report late write errors.
pub fn sync(file: &fs::File) -> io::Result<()> {
    let result = file.sync_all();
    // On macOS sync_all asks the drive to empty its cache as well. Network
    // drives can lack that.
    #[cfg(target_os = "macos")]
    if result.as_ref().is_err_and(unix::sync_unsupported) {
        return Ok(rustix::fs::fsync(file)?);
    }
    result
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

/// The hidden file of a picture that is not finished. A crash can leave it
/// behind. Nothing tells later whose it is, so never clean up by its name.
pub fn partial_picture(dir: &Path) -> io::Result<tempfile::NamedTempFile> {
    tempfile::Builder::new()
        .prefix(".GladTerm-")
        .suffix(".part")
        .tempfile_in(dir)
}

pub fn screenshot_path(dir: &Path) -> anyhow::Result<PathBuf> {
    let mut time = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_millis();
    loop {
        let path = dir.join(format!("GladTerm-{time}.png"));
        if path.symlink_metadata().is_err() {
            return Ok(path);
        }
        // Two pictures can be ready in the same millisecond.
        time += 1;
    }
}

pub fn state_dir() -> io::Result<PathBuf> {
    let root = env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(state_home)
        .ok_or_else(|| io::Error::other("Set XDG_STATE_HOME to an absolute path."))?;
    Ok(root.join(gladterm_control::app_id()?))
}

/// Write a small file of the state folder. Only the user can read a temporary
/// file, and it keeps its permissions.
pub fn write_state(path: &Path, state: &impl serde::Serialize) -> io::Result<()> {
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    io::Write::write_all(&mut file, &serde_json::to_vec(state)?)?;
    publish(file, path)
}

/// Read such a file. Only a missing one is empty. A larger one is not ours.
pub fn read_state<T: serde::de::DeserializeOwned + Default>(path: &Path) -> io::Result<T> {
    let file = match open_no_follow(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(T::default()),
        file => file?,
    };
    if !file.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut data = Vec::new();
    io::Read::read_to_end(&mut io::Read::take(file, STATE_SIZE + 1), &mut data)?;
    if data.len() as u64 > STATE_SIZE {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    Ok(serde_json::from_slice(&data)?)
}

pub const STATE_SIZE: u64 = 1024 * 1024;

/// Read or change a small file of the state folder, after everything that was
/// asked before. A folder that does not answer keeps only this one thread.
pub fn with_state(name: &'static str, work: impl FnOnce(&Path) -> io::Result<()> + Send + 'static) {
    in_order(Box::new(move || {
        if let Err(e) = state_dir().and_then(|dir| work(&dir.join(name))) {
            eprintln!("Cannot save {name}. {e}");
        }
    }));
}

/// Ends when everything that was asked before is done.
pub fn state_settled() -> impl Future<Output = ()> + use<> {
    let last = after_others(|| ());
    async move {
        let _ = last.await;
    }
}

/// Do this work after everything that was asked before. Quitting waits for it.
pub fn after_others<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> impl Future<Output = Result<T, async_channel::RecvError>> {
    let (done, wait) = async_channel::bounded(1);
    in_order(Box::new(move || {
        let _ = done.send_blocking(work());
    }));
    async move { wait.recv().await }
}

type Work = Box<dyn FnOnce() + Send>;

fn in_order(work: Work) {
    static QUEUE: LazyLock<mpsc::Sender<Work>> = LazyLock::new(|| {
        let (tx, rx) = mpsc::channel::<Work>();
        std::thread::spawn(move || rx.into_iter().for_each(|work| work()));
        tx
    });
    let _ = QUEUE.send(work);
}

/// One process at a time reads and replaces such a file. A folder without locks,
/// as on some network drives, still remembers it.
pub fn lock_state(path: &Path) -> io::Result<fs::File> {
    let file = lock_of(path)?;
    let _ = file.lock();
    Ok(file)
}

/// The same with a limit, and without the lock only where `lock_to_save` allows it.
pub fn lock_state_within(path: &Path, limit: Duration) -> io::Result<fs::File> {
    let file = lock_of(path)?;
    let start = Instant::now();
    loop {
        match lock_to_save(&file) {
            Ok(other) => return Ok(other.unwrap_or(file)),
            Err(fs::TryLockError::WouldBlock) if start.elapsed() < limit => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(fs::TryLockError::WouldBlock) => return Err(io::ErrorKind::TimedOut.into()),
            Err(fs::TryLockError::Error(e)) => return Err(e),
        }
    }
}

fn lock_of(path: &Path) -> io::Result<fs::File> {
    fs::create_dir_all(path.parent().unwrap())?;
    let mut options = fs::File::options();
    let options = options.create(true).truncate(false).write(true);
    options.open(path.with_extension("lock"))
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
    #[allow(unused_mut)]
    let mut folders = standard_in(&home, &String::from_utf8_lossy(&dirs));
    #[cfg(windows)]
    folders.extend(system::known_folders());
    folders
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
    // macOS and Windows have no list of these. Their names are the same in
    // every language, but the user of Windows can move them.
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
    } else if cfg!(windows) {
        &[
            "AppData",
            "Desktop",
            "Documents",
            "Downloads",
            "Music",
            "Pictures",
            "Videos",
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
    let real = canonicalize(home).unwrap_or_else(|_| home.to_owned());
    let mounts = system::mount_points();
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
        folders.push(resolve_with(&mounts, &folder));
    }
    folders
}

/// Whether reading this file may wait for a network or a program. The table of
/// mounts answers this. Asking the file itself could already wait.
pub fn slow(path: &Path) -> bool {
    on_slow_mount(&system::mount_points(), path) || system::downloads(path)
}

/// Whether a path leads to a mount that can wait, by the table of `mount_points`.
pub fn on_slow_mount(mounts: &[(PathBuf, bool)], path: &Path) -> bool {
    slow_place(mounts, path).is_some()
}

/// The path without links and `..`, also if its end is gone. Nothing past a
/// mount that can wait is touched, so links there stay.
pub fn resolve(path: &Path) -> PathBuf {
    resolve_with(&system::mount_points(), path)
}

fn resolve_with(mounts: &[(PathBuf, bool)], path: &Path) -> PathBuf {
    if let Some(place) = slow_place(mounts, path) {
        // Only the mount knows where `..` after a link leads.
        let unknown = place.components().any(|part| part == Component::ParentDir);
        return if unknown { path.to_owned() } else { place };
    }
    let known = path.ancestors().find_map(|start| {
        let real = canonicalize(start).ok()?;
        Some((real, path.strip_prefix(start).ok()?))
    });
    let Some((mut real, rest)) = known else {
        return path.to_owned();
    };
    for part in rest.components() {
        if part == Component::ParentDir {
            real.pop();
        } else {
            real.push(part);
        }
    }
    real
}

/// Where a path reaches a mount that can wait, without the links before it.
fn slow_place(mounts: &[(PathBuf, bool)], path: &Path) -> Option<PathBuf> {
    // Follow links by hand, so that nothing touches a slow folder.
    let mut real = PathBuf::new();
    let mut rest = path.to_owned();
    let mut links = 0;
    loop {
        let mut parts = rest.components();
        let part = parts.next()?;
        // A server can be away.
        if matches!(part, Component::Prefix(prefix) if matches!(
            prefix.kind(),
            Prefix::UNC(..) | Prefix::VerbatimUNC(..)
        )) {
            return Some(rest);
        }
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
                return Some(next.join(after));
            }
            // Windows takes `C:` alone for the current folder on that drive, which
            // can be a link.
            if matches!(part, Component::Normal(_))
                && let Ok(target) = fs::read_link(&next)
            {
                links += 1;
                if links > 40 {
                    return Some(next.join(after));
                }
                rest = target.join(after);
                continue;
            }
            real = next;
        }
        rest = after;
    }
}

/// What tells whether a directory changed or another one took its place.
pub struct DirectoryInfo {
    pub mount: u64,
    pub device: (u32, u32),
    pub inode: u64,
    /// Seconds and nanoseconds of the last change.
    pub changed: (i64, u32),
}

/// A file whose copy may differ, and the message that says why.
pub type Flaw = (std::ffi::OsString, &'static str);
const CHANGED: &str =
    "{} changed during the copy. Check the copy, or copy again when no program is writing to it.";
#[cfg(target_os = "macos")]
const LOST_TAGS: &str =
    "The copy of {} lacks tags or other extended attributes. The destination did not accept them.";

fn flaw(source: &Path, message: &'static str) -> Option<Flaw> {
    Some((source.file_name()?.into(), message))
}

#[cfg(unix)]
mod copy;
#[cfg(unix)]
pub use copy::copy_into;

/// Replace a nonempty directory without a gap for readers.
#[cfg(target_os = "linux")]
pub fn exchange_dirs(a: &Path, b: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    Ok(renameat_with(CWD, a, CWD, b, RenameFlags::EXCHANGE)?)
}

#[cfg(target_os = "macos")]
pub fn exchange_dirs(a: &Path, b: &Path) -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let a = CString::new(a.as_os_str().as_bytes())?;
    let b = CString::new(b.as_os_str().as_bytes())?;
    // SAFETY: Both NUL-terminated paths live through the call.
    if unsafe {
        libc::renameatx_np(
            libc::AT_FDCWD,
            a.as_ptr(),
            libc::AT_FDCWD,
            b.as_ptr(),
            libc::RENAME_SWAP,
        )
    } == 0
    {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Windows has no exchange. A reader can miss `b` for a moment, but a failure
/// puts both back.
#[cfg(windows)]
pub fn exchange_dirs(a: &Path, b: &Path) -> io::Result<()> {
    exchange_by_moves(a, b, |from, to| std::fs::rename(from, to))
}

/// If it cannot put `b` back either, `b` stays in the temporary folder that the
/// error names.
#[cfg(any(windows, test))]
fn exchange_by_moves(
    a: &Path,
    b: &Path,
    mut rename: impl FnMut(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    let holder = tempfile::tempdir_in(b.parent().unwrap_or(b))?;
    let aside = holder.path().join("aside");
    rename(b, &aside)?;
    let (error, undone) = match rename(a, b) {
        Err(error) => (error, rename(&aside, b)),
        Ok(()) => match rename(&aside, a) {
            Ok(()) => return Ok(()),
            Err(error) => (error, rename(b, a).and_then(|()| rename(&aside, b))),
        },
    };
    match undone {
        Ok(()) => Err(error),
        Err(undo) => {
            let _ = holder.keep();
            let text = format!("{error}: {undo} ({})", aside.display());
            Err(io::Error::new(error.kind(), text))
        }
    }
}

/// A temporary directory whose path has no links. On macOS /var is one.
#[cfg(test)]
pub fn tempdir() -> io::Result<tempfile::TempDir> {
    tempfile::tempdir_in(canonicalize(&env::temp_dir())?)
}

#[cfg(test)]
pub fn test_rule_walk(run: impl FnOnce(&Path) + Send + 'static) {
    let dir = tempdir().unwrap();
    let root = dir.path().to_owned();
    for folder in ["good", "large/.git/info", "large/sub"] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    fs::write(root.join(".gitignore"), "*.txt\n").unwrap();
    fs::write(root.join("good/.gitignore"), "!keep.txt\n").unwrap();
    fs::create_dir(root.join("good/.ignore")).unwrap(); // Harmless.
    for name in ["good/keep.txt", "good/drop.txt", "large/sub/large.txt"] {
        fs::write(root.join(name), "").unwrap();
    }
    fs::File::create(root.join("large/.git/info/exclude"))
        .unwrap()
        .set_len(RULE_FILE_LIMIT + 1)
        .unwrap();
    #[cfg(unix)]
    {
        fs::create_dir(root.join("pipe")).unwrap();
        // rustix has no mkfifoat on macOS.
        let status = std::process::Command::new("mkfifo")
            .arg(root.join("pipe/.gitignore"))
            .status();
        assert!(status.unwrap().success());
        fs::write(root.join("pipe/pipe.txt"), "").unwrap();
    }
    // A regression that opens the FIFO must fail the test without waiting for a writer.
    let (send, recv) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        run(&root);
        send.send(()).unwrap();
    });
    recv.recv_timeout(std::time::Duration::from_secs(10))
        .unwrap();
}

/// The top of all folders, or of the drive with the system on Windows.
pub fn root() -> PathBuf {
    #[cfg(windows)]
    if let Some(mut drive) = std::env::var_os("SystemDrive") {
        drive.push("\\");
        return drive.into();
    }
    PathBuf::from("/")
}

#[cfg(unix)]
pub use std::os::unix::fs::symlink;

/// Windows needs to know what a link leads to.
#[cfg(windows)]
pub fn symlink(target: impl AsRef<Path>, link: impl AsRef<Path>) -> io::Result<()> {
    use std::os::windows::fs::{symlink_dir, symlink_file};
    // It cannot follow a link with / in its target. The parts of the path
    // would not do: one like C: replaces those before it.
    let target = &PathBuf::from(target.as_ref().to_string_lossy().replace('/', "\\"));
    let link = link.as_ref();
    if link.parent().unwrap().join(target).is_dir() {
        symlink_dir(target, link)
    } else {
        symlink_file(target, link)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs::File;

    #[test]
    fn a_failed_exchange_never_deletes_a_folder() {
        // Which moves fail, and whether both folders are back.
        for (failing, back) in [
            (&[1][..], true),
            (&[2], true),
            (&[3], true),
            (&[2, 3], false),
            (&[3, 4], false),
            (&[3, 5], false),
        ] {
            let dir = tempdir().unwrap();
            let (a, b) = (dir.path().join("a"), dir.path().join("b"));
            for folder in [&a, &b] {
                fs::create_dir(folder).unwrap();
                fs::write(folder.join(folder.file_name().unwrap()), "").unwrap();
            }
            let mut count = 0;
            let error = exchange_by_moves(&a, &b, |from, to| {
                count += 1;
                if failing.contains(&count) {
                    return Err(io::ErrorKind::ResourceBusy.into());
                }
                fs::rename(from, to)
            })
            .unwrap_err();
            let in_place = a.join("a").exists() && b.join("b").exists();
            assert_eq!(in_place, back, "{failing:?}");
            if !back {
                let text = error.to_string();
                let kept = text.split_once('(').unwrap().1.trim_end_matches(')');
                assert!(Path::new(kept).join("b").exists(), "{failing:?}: {text}");
            }
        }
    }

    #[test]
    fn rule_walk_checks_worktree_pointers_and_shared_excludes() {
        test_rule_walk(|root| {
            let tree = root.join("good");
            let git = tree.join(".git");
            let real = root.join("repo/worktrees/one");
            let common = real.join("commondir");
            let exclude = root.join("repo/info/exclude");
            fs::create_dir_all(&real).unwrap();
            fs::create_dir_all(exclude.parent().unwrap()).unwrap();
            let check = || check_rules(&tree, false, true);
            let large = |path: &Path| {
                File::create(path)
                    .unwrap()
                    .set_len(RULE_FILE_LIMIT + 1)
                    .unwrap();
            };
            large(&git);
            assert!(check().is_err());
            fs::write(&git, format!("gitdir: {}\r\n", real.display())).unwrap();
            check().unwrap(); // A submodule has no commondir.
            large(&common);
            assert!(check().is_err());
            fs::write(&common, "../..\n").unwrap();
            large(&exclude);
            assert!(check().is_err());
            fs::write(&exclude, "hidden.rs\n").unwrap();
            fs::write(tree.join("hidden.rs"), "").unwrap();
            check().unwrap();
            let names: Vec<_> = ignore::Walk::new(&tree)
                .map(|entry| entry.unwrap().into_path())
                .collect();
            assert!(names.contains(&tree.join("keep.txt")));
            assert!(!names.contains(&tree.join("hidden.rs")));
            fs::write(&common, root.join("repo").to_str().unwrap()).unwrap();
            large(&exclude);
            assert!(check().is_err());
        });
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn rule_walk_distinguishes_empty_rules_from_proc_files() {
        test_rule_walk(|root| {
            let tree = root.join("large/sub");
            fs::write(tree.join(".ignore"), "").unwrap();
            check_rules(&tree, false, true).unwrap();
            symlink("/proc/self/status", tree.join(".gitignore")).unwrap();
            assert!(check_rules(&tree, false, true).is_err());
        });
    }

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
        std::os::unix::fs::symlink(&real, root.join("alias"))?;
        let dirs = "# comment\nXDG_DESKTOP_DIR=\"$HOME/My \\$ Desktop\"\n\
                    XDG_MUSIC_DIR=\"$HOME/Music\"\nXDG_VIDEOS_DIR=\"/data/videos\"\n";
        let alias = root.join("alias/vault");
        let dirs = format!("{dirs}XDG_DOCUMENTS_DIR=\"{}\"\n", alias.display());
        let folders = standard_in(&home, &dirs);
        for path in [
            home.clone(),
            real.clone(),
            home.join(".ssh"),
            home.join("My $ Desktop"),
            real.join("My $ Desktop"),
            "/data/music".into(),
            "/data/videos".into(),
            real.join("vault"),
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
        // The name of a slow place is known without asking there.
        let resolved = |name| resolve_with(&mounts, &root.join(name));
        assert_eq!(resolved("link/b"), root.join("net work/a/b"));
        // Here b can be a link to another folder.
        assert_eq!(resolved("link/b/.."), root.join("link/b/.."));
        Ok(())
    }

    #[test]
    fn a_path_resolves_also_without_its_end() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let root = root.path().canonicalize()?;
        fs::create_dir_all(root.join("real/sub"))?;
        std::os::unix::fs::symlink("real/sub", root.join("link"))?;
        for (name, real) in [
            ("link", "real/sub"),
            ("link/..", "real"),
            ("link/gone/file", "real/sub/gone/file"),
            ("link/gone/../file", "real/sub/file"),
        ] {
            assert_eq!(resolve(&root.join(name)), root.join(real), "{name}");
        }
        Ok(())
    }

    #[test]
    fn a_new_export_removes_no_other_file() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let old = root.path().join(".GladTerm-backup.part");
        File::create(&old)?.set_modified(SystemTime::UNIX_EPOCH)?;
        partial_picture(root.path())?;
        assert!(old.exists());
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

        let twin = path("FILE");
        if !twin.exists() {
            fs::hard_link(&file, &twin)?;
        }
        for source in [&file, &folder] {
            for taken in [&file, &folder, &link, &empty, &full, &twin] {
                // macOS accepts a new name for the same file, for example in
                // other letter case. Nothing is replaced.
                if cfg!(target_os = "macos")
                    && (source == taken || *source == file && *taken == twin)
                {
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

    /// Runs itself again in a private tmpfs that can ignore case. Not every
    /// computer allows that.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_rename_can_change_only_upper_and_lower_case() -> io::Result<()> {
        const FOLDER: &str = "GLADTERM_TEST_CASE";
        let Some(folder) = std::env::var_os(FOLDER).map(PathBuf::from) else {
            let root = tempfile::tempdir()?;
            let script = r#"mount -t tmpfs -o casefold tmpfs "$1" && mkdir "$1/case" &&
                chattr +F "$1/case" || exit 77
                GLADTERM_TEST_CASE=$1/case exec "$0" --exact "$2""#;
            let name = std::thread::current().name().unwrap().to_owned();
            let status = std::process::Command::new("unshare")
                .args(["-rm", "sh", "-c", script])
                .arg(std::env::current_exe()?)
                .arg(root.path())
                .arg(name)
                .status();
            match status.map(|status| status.code()) {
                Ok(Some(0)) => {}
                // 1: no private namespace.
                Err(_) | Ok(Some(1 | 77)) => eprintln!("Skipped: no folder that ignores case"),
                Ok(code) => panic!("{code:?}"),
            }
            return Ok(());
        };
        let path = |name: &str| folder.join(name);
        let names = || -> io::Result<Vec<_>> {
            let mut names = folder
                .read_dir()?
                .map(|entry| Ok(entry?.file_name().into_string().unwrap()))
                .collect::<io::Result<Vec<_>>>()?;
            names.sort();
            Ok(names)
        };
        fs::write(path("a.txt"), "text")?;
        fs::create_dir(path("folder"))?;
        fs::write(path("folder/notes"), "notes")?;
        rename_new(&path("a.txt"), &path("A.txt"))?;
        rename_new(&path("folder"), &path("Folder"))?;
        assert_eq!(names()?, ["A.txt", "Folder"]);
        assert_eq!(fs::read(path("A.txt"))?, b"text");
        assert_eq!(fs::read(path("Folder/notes"))?, b"notes");

        // Another entry and another link to the same file keep their names.
        fs::hard_link(path("A.txt"), path("link"))?;
        let changed = || folder.metadata().unwrap().modified().unwrap();
        let before = changed();
        for (from, to) in [
            ("Folder", "a.txt"),
            ("link", "a.txt"),
            ("link", "LINK"),
            ("Folder", "Folder"),
        ] {
            let error = rename_new(&path(from), &path(to)).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        }
        // Nothing moved for a moment either.
        assert_eq!(changed(), before);
        assert_eq!(names()?, ["A.txt", "Folder", "link"]);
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
