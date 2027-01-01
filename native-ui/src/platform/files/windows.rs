//! File system calls and desktop handlers on Windows.
use super::DirectoryInfo;
use crate::i18n::{msg, tr};
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    fs::{self, File},
    io,
    ops::Deref,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::{MetadataExt as _, OpenOptionsExt},
        io::{AsRawHandle, FromRawHandle},
    },
    path::{Component, Path, PathBuf, Prefix},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::{
            ERROR_ACCESS_DENIED, ERROR_CANT_ACCESS_FILE, ERROR_REQUEST_ABORTED,
            ERROR_SHARING_VIOLATION, ERROR_UNABLE_TO_MOVE_REPLACEMENT,
            ERROR_UNABLE_TO_MOVE_REPLACEMENT_2, ERROR_UNABLE_TO_REMOVE_REPLACED, GENERIC_READ,
            HANDLE, WIN32_ERROR,
        },
        Storage::FileSystem::*,
        System::{
            Com::{
                CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoTaskMemFree, CoUninitialize,
            },
            IO::DeviceIoControl,
            Ioctl::{FSCTL_GET_REPARSE_POINT, FSCTL_SET_REPARSE_POINT},
        },
        UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::{HRESULT, PCWSTR, implement},
};

// Contents that the system would fetch from a server or another device.
const REMOTE: u32 = FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0
    | FILE_ATTRIBUTE_RECALL_ON_OPEN.0
    | FILE_ATTRIBUTE_OFFLINE.0;
/// Open the entry itself, also a folder or a link.
const ENTRY: u32 = FILE_FLAG_OPEN_REPARSE_POINT.0 | FILE_FLAG_BACKUP_SEMANTICS.0;

fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

fn handle(file: &File) -> HANDLE {
    HANDLE(file.as_raw_handle())
}

fn system<T>(result: windows::core::Result<T>) -> io::Result<T> {
    result.map_err(|e| match e.code().0 as u32 {
        // An error of Win32 in the form of COM. Keep its number and kind.
        code if code >> 16 == 0x8007 => io::Error::from_raw_os_error(code as i32 & 0xffff),
        _ => io::Error::other(e.message()),
    })
}

/// What the file system knows about an entry. The standard library has no
/// stable access to the number of a file and its links.
#[derive(Clone, Debug)]
pub struct Metadata {
    plain: fs::Metadata,
    volume: u64,
    number: u64,
    links: u64,
    allocated: u64,
    changed: i64,
}

impl Deref for Metadata {
    type Target = fs::Metadata;

    fn deref(&self) -> &fs::Metadata {
        &self.plain
    }
}

/// Seconds and nanoseconds since 1970 from intervals of 100 ns since 1601.
fn since_1970(time: i64) -> (i64, i64) {
    let time = time - 116_444_736_000_000_000;
    (
        time.div_euclid(10_000_000),
        time.rem_euclid(10_000_000) * 100,
    )
}

/// The names of Unix, so that the callers are the same on every system.
pub trait MetadataExt {
    fn dev(&self) -> u64;
    fn ino(&self) -> u64;
    fn nlink(&self) -> u64;
    fn uid(&self) -> u32;
    fn gid(&self) -> u32;
    fn mode(&self) -> u32;
    fn blocks(&self) -> u64;
    fn ctime(&self) -> i64;
    fn ctime_nsec(&self) -> i64;
    fn mtime(&self) -> i64;
    fn mtime_nsec(&self) -> i64;
}

impl MetadataExt for Metadata {
    fn dev(&self) -> u64 {
        self.volume
    }

    fn ino(&self) -> u64 {
        self.number
    }

    fn nlink(&self) -> u64 {
        self.links
    }

    fn uid(&self) -> u32 {
        0
    }

    fn gid(&self) -> u32 {
        0
    }

    /// The kind of the entry and whether it can be written. The system checks
    /// the rights of each user by itself.
    fn mode(&self) -> u32 {
        let kind = if self.plain.is_symlink() {
            0o120000
        } else if self.plain.is_dir() {
            0o040000
        } else {
            0o100000
        };
        kind | if self.plain.permissions().readonly() {
            0o400
        } else {
            0o600
        }
    }

    fn blocks(&self) -> u64 {
        self.allocated.div_ceil(512)
    }

    fn ctime(&self) -> i64 {
        since_1970(self.changed).0
    }

    fn ctime_nsec(&self) -> i64 {
        since_1970(self.changed).1
    }

    fn mtime(&self) -> i64 {
        since_1970(self.plain.last_write_time() as i64).0
    }

    fn mtime_nsec(&self) -> i64 {
        since_1970(self.plain.last_write_time() as i64).1
    }
}

pub trait Inspect {
    fn info(&self) -> io::Result<Metadata>;
}

/// Ask an open file. `class` must name the structure T.
fn ask<T: Default>(file: &File, class: FILE_INFO_BY_HANDLE_CLASS) -> io::Result<T> {
    let mut info = T::default();
    // SAFETY: the system writes at most this many bytes of a plain structure.
    system(unsafe {
        GetFileInformationByHandleEx(
            handle(file),
            class,
            (&raw mut info).cast(),
            size_of::<T>() as u32,
        )
    })?;
    Ok(info)
}

impl Inspect for File {
    fn info(&self) -> io::Result<Metadata> {
        let plain = self.metadata()?;
        let mut id = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the handle is open and the call fills the structure.
        system(unsafe { GetFileInformationByHandle(handle(self), &mut id) })?;
        let basic: FILE_BASIC_INFO = ask(self, FileBasicInfo)?;
        let size: FILE_STANDARD_INFO = ask(self, FileStandardInfo)?;
        // FAT has no time of the last change. A program can set the time of the
        // last write to any other one.
        let changed = match basic.ChangeTime {
            0 => basic.LastWriteTime,
            time => time,
        };
        Ok(Metadata {
            plain,
            volume: id.dwVolumeSerialNumber.into(),
            number: u64::from(id.nFileIndexHigh) << 32 | u64::from(id.nFileIndexLow),
            links: id.nNumberOfLinks.into(),
            allocated: size.AllocationSize as u64,
            changed,
        })
    }
}

fn inspect(path: &Path, flags: u32) -> io::Result<Metadata> {
    File::options()
        .access_mode(FILE_READ_ATTRIBUTES.0)
        .custom_flags(flags)
        .open(path)?
        .info()
}

impl Inspect for Path {
    fn info(&self) -> io::Result<Metadata> {
        inspect(self, FILE_FLAG_BACKUP_SEMANTICS.0)
    }
}

impl Inspect for fs::DirEntry {
    fn info(&self) -> io::Result<Metadata> {
        link_info(&self.path())
    }
}

pub fn link_info(path: &Path) -> io::Result<Metadata> {
    inspect(path, ENTRY)
}

/// The numbers of the files in a directory. The system can list them all, so
/// nothing has to be opened.
pub struct Inodes(HashMap<OsString, u64>);

impl Inodes {
    pub fn read(path: &Path) -> Self {
        Self(Self::list(path).unwrap_or_default())
    }

    fn list(path: &Path) -> io::Result<HashMap<OsString, u64>> {
        let directory = File::options()
            .access_mode(FILE_LIST_DIRECTORY.0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
            .open(path)?;
        let mut found = HashMap::new();
        // The entries need an alignment of eight bytes.
        let mut buffer = vec![0u64; 8 * 1024];
        loop {
            // SAFETY: the system writes at most the size of the buffer.
            let read = system(unsafe {
                GetFileInformationByHandleEx(
                    handle(&directory),
                    FileIdBothDirectoryInfo,
                    buffer.as_mut_ptr().cast(),
                    (buffer.len() * 8) as u32,
                )
            });
            if read.is_err() {
                // Usually this is the end. A missing number is read later.
                return Ok(found);
            }
            let mut at = buffer.as_ptr().cast::<u8>();
            loop {
                // SAFETY: the system wrote a chain of entries into the buffer.
                // Each offset leads to the next and the last one is zero.
                unsafe {
                    let entry = at.cast::<FILE_ID_BOTH_DIR_INFO>();
                    let name = std::slice::from_raw_parts(
                        (&raw const (*entry).FileName).cast::<u16>(),
                        (*entry).FileNameLength as usize / 2,
                    );
                    found.insert(OsString::from_wide(name), (*entry).FileId as u64);
                    match (*entry).NextEntryOffset {
                        0 => break,
                        next => at = at.add(next as usize),
                    }
                }
            }
        }
    }

    pub fn of(&self, entry: &fs::DirEntry) -> u64 {
        self.0
            .get(&entry.file_name())
            .copied()
            .unwrap_or_else(|| entry.info().map_or(0, |info| info.ino()))
    }
}

/// A path without links, in the form that other programs understand too.
pub fn canonicalize(path: &Path) -> io::Result<PathBuf> {
    path.canonicalize().map(plain)
}

/// A path that other programs accept as their folder.
pub fn for_programs(path: &Path) -> PathBuf {
    plain(path.to_owned())
}

/// The entry with its name as stored and without links in the folders above.
pub fn entry_path(entry: &Path) -> io::Result<PathBuf> {
    let entry = File::options()
        .access_mode(FILE_READ_ATTRIBUTES.0)
        .custom_flags(ENTRY)
        .open(entry)?;
    path(&entry)
}

/// Whether a path is this folder or below it.
pub fn within(path: &Path, folder: &Path) -> bool {
    let fold = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
    fold(path).starts_with(fold(folder))
}

/// Whether a path is on a drive of this computer or on the network share that
/// holds the folder. Only reads the names and the list of drives.
pub fn same_computer(path: &Path, folder: &Path) -> bool {
    same_share(path, folder, |letter| {
        drive_type(&format!("{}:\\", letter as char)) == DRIVE_REMOTE
    })
}

fn same_share(path: &Path, folder: &Path, mapped: impl Fn(u8) -> bool) -> bool {
    let drive = |path: &Path| match path.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                Some(letter.to_ascii_uppercase())
            }
            _ => None,
        },
        _ => None,
    };
    if let Some(letter) = drive(path) {
        return drive(folder) == Some(letter) || !mapped(letter);
    }
    let share = |path: &Path| match path.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
                Some([server, share].map(|name| name.to_string_lossy().to_lowercase()))
            }
            _ => None,
        },
        _ => None,
    };
    share(path).is_some_and(|name| share(folder) == Some(name))
}

/// The usual form of a \\?\ path. Keep names that only that form can hold.
fn plain(path: PathBuf) -> PathBuf {
    let mut parts = path.components();
    let start = match parts.next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::VerbatimDisk(letter) => OsString::from(format!("{}:", letter as char)),
            Prefix::VerbatimUNC(server, share) => {
                let mut start = OsString::from(r"\\");
                start.push(server);
                start.push(r"\");
                start.push(share);
                start
            }
            _ => return path,
        },
        _ => return path,
    };
    if !parts
        .clone()
        .all(|part| matches!(part, Component::RootDir) || !special(part.as_os_str()))
    {
        return path;
    }
    let mut plain = PathBuf::from(start);
    plain.push(parts.as_path());
    plain
}

/// A name that Windows changes or takes for a device, unless the path has the
/// \\?\ form. A colon would select another stream of a file.
pub fn special(name: &OsStr) -> bool {
    let name = name.to_string_lossy();
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let device = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"]
        .iter()
        .any(|device| stem.eq_ignore_ascii_case(device))
        || stem.get(..3).is_some_and(|start| {
            let digit = &stem[3..];
            (start.eq_ignore_ascii_case("COM") || start.eq_ignore_ascii_case("LPT"))
                && matches!(
                    digit,
                    "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
        });
    device
        || name.ends_with(['.', ' '])
        || name.contains(|c: char| c < ' ' || r#"<>:"/\|?*"#.contains(c))
}

/// The \\?\ form of an absolute path, which allows every name and length.
fn verbatim(path: &Path) -> io::Result<PathBuf> {
    let path = std::path::absolute(path)?;
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    let mut start = match prefix.kind() {
        Prefix::Disk(_) => OsString::from(r"\\?\"),
        Prefix::UNC(..) => OsString::from(r"\\?\UNC"),
        Prefix::Verbatim(_) | Prefix::VerbatimUNC(..) | Prefix::VerbatimDisk(_) => return Ok(path),
        Prefix::DeviceNS(_) => return Err(io::ErrorKind::PermissionDenied.into()),
    };
    let text = path.as_os_str();
    if let Prefix::UNC(..) = prefix.kind() {
        let rest: Vec<u16> = text.encode_wide().skip(1).collect();
        start.push(OsString::from_wide(&rest));
    } else {
        start.push(text);
    }
    Ok(start.into())
}

fn known(folder: &windows::core::GUID) -> Option<PathBuf> {
    // SAFETY: the system returns a string that ends with zero and that the
    // caller frees.
    unsafe {
        let text = SHGetKnownFolderPath(folder, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let path = OsString::from_wide(text.as_wide());
        CoTaskMemFree(Some(text.as_ptr().cast()));
        Some(path.into())
    }
}

pub fn pictures() -> Option<PathBuf> {
    known(&FOLDERID_Pictures)
}

/// The user can move these folders, for example into OneDrive.
pub fn known_folders() -> Vec<PathBuf> {
    [
        FOLDERID_Desktop,
        FOLDERID_Documents,
        FOLDERID_Downloads,
        FOLDERID_Music,
        FOLDERID_Pictures,
        FOLDERID_Videos,
        FOLDERID_RoamingAppData,
        FOLDERID_LocalAppData,
        FOLDERID_ProgramFiles,
        FOLDERID_Windows,
    ]
    .iter()
    .filter_map(known)
    .collect()
}

/// Where programs keep state when XDG_STATE_HOME is unset.
pub fn state_home() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| known(&FOLDERID_LocalAppData))
}

/// The profile of the user is private. A link could lead out of it.
pub fn private_dir(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|info| info.is_dir())
}

pub fn create_private_dir(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)
}

/// A file whose lock protects a private directory. Windows cannot lock the
/// directory itself.
pub fn lock_file(dir: &Path) -> io::Result<File> {
    File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(dir.join(".lock"))
}

/// Lock a file while it is saved.
pub fn lock_to_save(file: &File) -> Result<Option<File>, fs::TryLockError> {
    file.try_lock().map(|()| None)
}

pub fn user_name(_: u32) -> Option<String> {
    None
}

pub fn group_name(_: u32) -> Option<String> {
    None
}

/// The space on a drive that this user can still fill.
pub fn free_space(path: &Path) -> io::Result<u64> {
    let mut free = 0;
    let path = wide(path);
    // SAFETY: the path ends with zero and the call fills in the number.
    system(unsafe { GetDiskFreeSpaceExW(PCWSTR(path.as_ptr()), Some(&mut free), None, None) })?;
    Ok(free)
}

/// Read a regular file or folder. A device could wait forever, and a pipe of
/// another program could use the rights of this one.
fn open(path: &Path, flags: u32) -> io::Result<File> {
    if let Some(Component::Prefix(prefix)) = path.components().next()
        && matches!(prefix.kind(), Prefix::DeviceNS(_))
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let file = File::options()
        .read(true)
        .custom_flags(flags)
        .security_qos_flags(SECURITY_IDENTIFICATION.0)
        .open(path)?;
    // SAFETY: the handle is open.
    if unsafe { GetFileType(handle(&file)) } != FILE_TYPE_DISK {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(file)
}

pub fn open_source(path: impl AsRef<Path>) -> io::Result<File> {
    open(path.as_ref(), FILE_FLAG_BACKUP_SEMANTICS.0)
}

pub fn open_no_follow(path: &Path) -> io::Result<File> {
    let file = open(path, ENTRY)?;
    if file.metadata()?.is_symlink() {
        return Err(io::Error::from_raw_os_error(
            ERROR_CANT_ACCESS_FILE.0 as i32,
        ));
    }
    Ok(file)
}

/// The path of an open file without links, in the \\?\ form.
fn real_path(file: &File) -> io::Result<PathBuf> {
    let mut buffer = vec![0; 1024];
    loop {
        // SAFETY: the handle is open and the call knows the size of the buffer.
        let length =
            unsafe { GetFinalPathNameByHandleW(handle(file), &mut buffer, FILE_NAME_NORMALIZED) }
                as usize;
        if length == 0 {
            return Err(io::Error::last_os_error());
        }
        if length < buffer.len() {
            return Ok(OsString::from_wide(&buffer[..length]).into());
        }
        buffer.resize(length + 1, 0);
    }
}

/// The path of an open file for another program.
pub fn path(file: &File) -> io::Result<PathBuf> {
    real_path(file).map(plain)
}

/// Hold a directory in its place. Nobody can rename or delete it or a folder
/// above it while it is open without that right for others.
fn pin(path: &Path) -> io::Result<File> {
    let directory = File::options()
        .access_mode(FILE_TRAVERSE.0 | FILE_READ_ATTRIBUTES.0 | SYNCHRONIZE.0)
        .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0)
        .custom_flags(ENTRY)
        .open(path)?;
    if directory.metadata()?.is_dir() {
        Ok(directory)
    } else {
        Err(io::ErrorKind::NotADirectory.into())
    }
}

/// Keep the root pinned across the search.
pub struct SearchRoot<'a> {
    real: PathBuf,
    _directory: File,
    _path: std::marker::PhantomData<&'a Path>,
}

impl<'a> SearchRoot<'a> {
    pub fn new(path: &'a Path) -> io::Result<Self> {
        let directory = pin(path)?;
        Ok(Self {
            real: real_path(&directory)?,
            _directory: directory,
            _path: std::marker::PhantomData,
        })
    }

    /// Refuse links, other drives and paths that leave the directory. A search
    /// must not download every file of a cloud folder either.
    pub fn open(&self, relative: &Path) -> io::Result<File> {
        if !relative
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
        {
            return Err(io::ErrorKind::CrossesDevices.into());
        }
        let path = self.real.join(relative);
        if downloads(&path) {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let file = open_no_follow(&path)?;
        let real = real_path(&file)?;
        if !real.as_os_str().eq_ignore_ascii_case(&path)
            && real.to_string_lossy().to_lowercase() != path.to_string_lossy().to_lowercase()
        {
            return Err(io::ErrorKind::CrossesDevices.into());
        }
        Ok(file)
    }
}

/// Keep the parent folders in their places across file checks, temporary file
/// creation and rename. None of them below the root may be a link.
pub fn with_project_file<T>(
    root: &Path,
    relative: &Path,
    op: impl FnOnce(&Path) -> io::Result<T>,
) -> io::Result<T> {
    let mut path = verbatim(root)?;
    let mut pinned = vec![pin(&path)?];
    let mut names = relative.components().peekable();
    while let Some(Component::Normal(name)) = names.next() {
        path.push(name);
        if names.peek().is_none() {
            let result = op(&path);
            drop(pinned);
            return result;
        }
        pinned.push(pin(&path)?);
    }
    Err(io::ErrorKind::InvalidInput.into())
}

/// Open the same file again with its own position.
pub fn reopen(file: &File) -> io::Result<File> {
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    // SAFETY: the handle is open and the new one belongs to the result.
    unsafe {
        let copy = system(ReOpenFile(
            handle(file),
            GENERIC_READ.0,
            share,
            FILE_FLAGS_AND_ATTRIBUTES(0),
        ))?;
        Ok(File::from_raw_handle(copy.0))
    }
}

pub fn directory_info(path: &Path) -> io::Result<DirectoryInfo> {
    let info = link_info(path)?;
    if !info.is_dir() {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    Ok(DirectoryInfo {
        mount: info.dev(),
        device: (info.dev() as u32, 0),
        inode: info.ino(),
        changed: (info.ctime(), info.ctime_nsec() as u32),
    })
}

/// A virus scanner or a program that synchronizes opens new files for a moment.
/// Nothing has changed after these errors.
fn retry<T>(change: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    retry_after(
        &[ERROR_SHARING_VIOLATION, ERROR_UNABLE_TO_REMOVE_REPLACED],
        change,
    )
}

fn retry_after<T>(
    errors: &[WIN32_ERROR],
    mut change: impl FnMut() -> io::Result<T>,
) -> io::Result<T> {
    for _ in 0..5 {
        match change() {
            Err(e) if errors.iter().any(|code| is(&e, *code)) => {
                std::thread::sleep(Duration::from_millis(40));
            }
            result => return result,
        }
    }
    change()
}

/// Fail if a file, folder or link already has the new name.
pub fn rename_new(source: &Path, destination: &Path) -> io::Result<()> {
    let (from, to) = (wide(source), wide(destination));
    // SAFETY: both paths end with zero. Without flags nothing is replaced and
    // nothing moves to another drive.
    retry(|| {
        system(unsafe {
            MoveFileExW(
                PCWSTR(from.as_ptr()),
                PCWSTR(to.as_ptr()),
                MOVE_FILE_FLAGS(0),
            )
        })
    })
}

fn is(error: &io::Error, code: WIN32_ERROR) -> bool {
    error.raw_os_error() == Some(code.0 as i32)
}

/// Put a finished file in the place of another one. The new file receives the
/// rights, attributes, times of creation and other streams of the old one.
/// File systems without this operation fail and keep the old file.
pub fn replace(file: tempfile::NamedTempFile, target: &Path) -> io::Result<File> {
    let staged = file.into_temp_path();
    let (new, old) = (wide(&*staged), wide(target));
    // SAFETY: both paths end with zero and the other pointers may be null.
    let swap = || {
        system(unsafe {
            ReplaceFileW(
                PCWSTR(old.as_ptr()),
                PCWSTR(new.as_ptr()),
                PCWSTR::null(),
                REPLACE_FILE_FLAGS(0),
                None,
                None,
            )
        })
    };
    replace_by(staged, target, swap)?;
    retry(|| File::open(target))
}

/// Windows can fail after it has removed or renamed the old file. The staged
/// file is then the only one with a known name, so never delete it.
fn replace_by(
    mut staged: tempfile::TempPath,
    target: &Path,
    mut swap: impl FnMut() -> io::Result<()>,
) -> io::Result<()> {
    let number = || link_info(target).map(|info| (info.dev(), info.ino()));
    let old = number()?;
    let swap = || {
        // Another program can replace the file between two attempts.
        if number()? != old {
            return Err(io::Error::other(tr(
                "File changed on disk. Copy your edits before reloading.",
            )));
        }
        swap()
    };
    let removed = match retry(swap) {
        Ok(()) => {
            // The staged name is free now. It must not be deleted if somebody
            // takes it.
            staged.disable_cleanup(true);
            return Ok(());
        }
        Err(e) if is(&e, ERROR_UNABLE_TO_MOVE_REPLACEMENT) => true,
        Err(e) if is(&e, ERROR_UNABLE_TO_MOVE_REPLACEMENT_2) => false,
        Err(e) => return Err(e),
    };
    let path = staged.to_path_buf();
    if let Err(mut error) = staged.keep() {
        error.path.disable_cleanup(true);
    }
    if removed && rename_new(&path, target).is_ok() {
        return Ok(());
    }
    Err(io::Error::other(msg(
        "Windows could not finish replacing the file. Your version is in {}.",
        &[&plain(path).display()],
    )))
}

/// Put a finished file in the place of one that may be open.
pub fn publish(file: tempfile::NamedTempFile, target: &Path) -> io::Result<()> {
    publish_if(file, target, || Ok(()))
}

/// The same after a check, which runs right before each attempt.
pub fn publish_if(
    file: tempfile::NamedTempFile,
    target: &Path,
    mut check: impl FnMut() -> io::Result<()>,
) -> io::Result<()> {
    let mut staged = file.into_temp_path();
    let name = wide(&*staged);
    // SAFETY: the path ends with zero.
    system(unsafe { SetFileAttributesW(PCWSTR(name.as_ptr()), FILE_ATTRIBUTE_NORMAL) })?;
    // Another program that reads the old file can also deny its replacement.
    retry_after(&[ERROR_SHARING_VIOLATION, ERROR_ACCESS_DENIED], || {
        check()?;
        fs::rename(&*staged, target)
    })?;
    // The staged name is free now, as above.
    staged.disable_cleanup(true);
    Ok(())
}

/// The text that `OsStr::as_encoded_bytes` returned. Names that are not valid
/// UTF-16 cannot be restored.
pub fn os_str(bytes: &[u8]) -> io::Result<&OsStr> {
    std::str::from_utf8(bytes)
        .map(OsStr::new)
        .map_err(|_| io::ErrorKind::InvalidData.into())
}

/// Folders where programs and the system keep their own files.
pub fn system_folder(path: &Path) -> bool {
    let mut parts = path.components().filter_map(|part| match part {
        Component::Normal(name) => Some(name.to_string_lossy().to_lowercase()),
        _ => None,
    });
    match parts.next().as_deref() {
        // People unpack and look at things in the folder for temporary files.
        Some("users") => {
            parts.nth(1).as_deref() == Some("appdata")
                && !(parts.next().as_deref() == Some("local")
                    && parts.next().as_deref() == Some("temp"))
        }
        Some("$recycle.bin" | "system volume information" | "$winreagent" | "recovery") => true,
        Some("windows") => {
            let below = parts.next();
            below.as_deref() == Some("system32")
                && matches!(parts.next().as_deref(), Some("config" | "logfiles"))
        }
        _ => false,
    }
}

/// `replace` keeps them.
pub fn keep_extended_attributes(_: &File, _: &File) -> io::Result<bool> {
    Ok(true)
}

/// Open with the default program, as Explorer does. Never interpret the path
/// as a command line.
pub fn open_default(path: &Path) -> io::Result<()> {
    let path = plain(std::path::absolute(path)?);
    let folder = path.parent().map(wide);
    let file = wide(&path);
    let _com = Com::new();
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(file.as_ptr()),
        lpDirectory: folder
            .as_ref()
            .map_or(PCWSTR::null(), |folder| PCWSTR(folder.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: the texts end with zero and live until the call returns.
    system(unsafe { ShellExecuteExW(&mut info) })
}

struct Com(bool);

impl Com {
    fn new() -> Self {
        // SAFETY: this thread undoes only a successful call.
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: the matching call succeeded on this thread.
            unsafe { CoUninitialize() };
        }
    }
}

/// Refuse to delete an entry that cannot go to the Recycle Bin.
#[implement(IFileOperationProgressSink)]
struct OnlyRecycle;

type Done = windows::core::Result<()>;

#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for OnlyRecycle_Impl {
    fn PreDeleteItem(&self, flags: u32, _: windows::core::Ref<'_, IShellItem>) -> Done {
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 != 0 {
            Ok(())
        } else {
            Err(HRESULT::from_win32(ERROR_REQUEST_ABORTED.0).into())
        }
    }

    fn PostDeleteItem(
        &self,
        _: u32,
        _: windows::core::Ref<'_, IShellItem>,
        result: HRESULT,
        _: windows::core::Ref<'_, IShellItem>,
    ) -> Done {
        result.ok()
    }

    fn StartOperations(&self) -> Done {
        Ok(())
    }

    fn FinishOperations(&self, _: HRESULT) -> Done {
        Ok(())
    }

    fn PreRenameItem(&self, _: u32, _: windows::core::Ref<'_, IShellItem>, _: &PCWSTR) -> Done {
        Ok(())
    }

    fn PostRenameItem(
        &self,
        _: u32,
        _: windows::core::Ref<'_, IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: windows::core::Ref<'_, IShellItem>,
    ) -> Done {
        Ok(())
    }

    fn PreMoveItem(
        &self,
        _: u32,
        _: windows::core::Ref<'_, IShellItem>,
        _: windows::core::Ref<'_, IShellItem>,
        _: &PCWSTR,
    ) -> Done {
        Ok(())
    }

    fn PostMoveItem(
        &self,
        _: u32,
        _: windows::core::Ref<'_, IShellItem>,
        _: windows::core::Ref<'_, IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: windows::core::Ref<'_, IShellItem>,
    ) -> Done {
        Ok(())
    }

    fn PreCopyItem(
        &self,
        _: u32,
        _: windows::core::Ref<'_, IShellItem>,
        _: windows::core::Ref<'_, IShellItem>,
        _: &PCWSTR,
    ) -> Done {
        Ok(())
    }

    fn PostCopyItem(
        &self,
        _: u32,
        _: windows::core::Ref<'_, IShellItem>,
        _: windows::core::Ref<'_, IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: windows::core::Ref<'_, IShellItem>,
    ) -> Done {
        Ok(())
    }

    fn PreNewItem(&self, _: u32, _: windows::core::Ref<'_, IShellItem>, _: &PCWSTR) -> Done {
        Ok(())
    }

    fn PostNewItem(
        &self,
        _: u32,
        _: windows::core::Ref<'_, IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: windows::core::Ref<'_, IShellItem>,
    ) -> Done {
        Ok(())
    }

    fn UpdateProgress(&self, _: u32, _: u32) -> Done {
        Ok(())
    }

    fn ResetTimer(&self) -> Done {
        Ok(())
    }

    fn PauseTimer(&self) -> Done {
        Ok(())
    }

    fn ResumeTimer(&self) -> Done {
        Ok(())
    }
}

/// Move an entry to the Recycle Bin. Never delete it instead, for example on a
/// network drive, which has none.
pub fn trash(source: &Path) -> io::Result<()> {
    let path = plain(source.to_owned());
    let name = wide(&path);
    let _com = Com::new();
    // SAFETY: the interfaces stay on this thread and the path ends with zero.
    let result: windows::core::Result<bool> = unsafe {
        (|| {
            let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            operation.SetOperationFlags(
                FOF_NOCONFIRMATION
                    | FOF_NOERRORUI
                    | FOF_SILENT
                    | FOF_NO_CONNECTED_ELEMENTS
                    | FOFX_EARLYFAILURE
                    | FOFX_RECYCLEONDELETE,
            )?;
            let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None)?;
            let sink: IFileOperationProgressSink = OnlyRecycle.into();
            operation.DeleteItem(&item, &sink)?;
            operation.PerformOperations()?;
            Ok(!operation.GetAnyOperationsAborted()?.as_bool())
        })()
    };
    if system(result)? && source.symlink_metadata().is_err() {
        Ok(())
    } else {
        Err(io::Error::other(crate::i18n::tr(
            "This drive has no Recycle Bin. Delete the item in Explorer instead.",
        )))
    }
}

/// Every drive and whether it can wait for a network.
pub fn mount_points() -> Vec<(PathBuf, bool)> {
    drives()
        .map(|(path, kind)| (path, kind == DRIVE_REMOTE))
        .collect()
}

// The windows crate has these numbers in another module.
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_REMOTE: u32 = 4;

fn drives() -> impl Iterator<Item = (PathBuf, u32)> {
    // SAFETY: the call takes no arguments.
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8).filter(move |i| mask & 1 << i != 0).map(|i| {
        let root = format!("{}:\\", (b'A' + i) as char);
        let kind = drive_type(&root);
        (root.into(), kind)
    })
}

/// Also of a mapped drive without asking its server.
fn drive_type(root: &str) -> u32 {
    let text = wide(root);
    // SAFETY: the text ends with zero.
    unsafe { GetDriveTypeW(PCWSTR(text.as_ptr())) }
}

/// Drives in this computer that have a disk.
pub fn local_drives() -> Vec<PathBuf> {
    drives()
        .filter(|(path, kind)| {
            matches!(*kind, DRIVE_FIXED | DRIVE_REMOVABLE) && path.metadata().is_ok()
        })
        .map(|(path, _)| path)
        .collect()
}

/// Whether OneDrive or another provider has the contents and would fetch them.
pub fn downloads(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|info| info.file_attributes() & REMOTE != 0)
}

/// Where Windows notes that a file is from the Internet.
fn mark(path: &Path) -> OsString {
    let mut stream = path.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    stream
}

/// Some file systems cannot store it.
pub fn copy_mark(from: &Path, to: &Path) {
    if let Ok(zone) = fs::read(mark(from)) {
        let _ = fs::write(mark(to), zone);
    }
}

/// The address that a file came from, as browsers store it.
pub fn labels(path: &Path) -> (Vec<String>, Option<String>) {
    let zone = fs::read(mark(path)).unwrap_or_default();
    let zone = String::from_utf8_lossy(&zone);
    let address = zone
        .lines()
        .find_map(|line| line.strip_prefix("HostUrl="))
        .filter(|address| address.starts_with("http"));
    (Vec::new(), address.map(str::to_owned))
}

/// Publish the whole copy at once, even when another program creates the
/// destination during a long paste. A failed or canceled copy leaves nothing.
/// Returns the last file whose copy may differ.
pub fn copy_into(
    source: &Path,
    destination: &Path,
    canceled: &AtomicBool,
) -> io::Result<Option<super::Flaw>> {
    let parent = destination.parent().unwrap();
    let staging = tempfile::Builder::new()
        .prefix(".gladterm-copy-")
        .tempdir_in(parent)?;
    let staged = staging.path().join("item");
    let mut flaw = None;
    copy_entry(source, &staged, canceled, &mut flaw)?;
    rename_new(&staged, destination)?;
    Ok(flaw)
}

fn check(canceled: &AtomicBool) -> io::Result<()> {
    if canceled.load(Ordering::Relaxed) {
        return Err(io::ErrorKind::Interrupted.into());
    }
    Ok(())
}

/// Copy with other streams, attributes and times, as Explorer does.
fn copy_file(source: &Path, destination: &Path, canceled: &AtomicBool) -> io::Result<()> {
    unsafe extern "system" fn progress(
        _: i64,
        _: i64,
        _: i64,
        _: i64,
        _: u32,
        _: LPPROGRESS_ROUTINE_CALLBACK_REASON,
        _: HANDLE,
        _: HANDLE,
        canceled: *const core::ffi::c_void,
    ) -> COPYPROGRESSROUTINE_PROGRESS {
        // SAFETY: the caller keeps the flag alive during the copy.
        let canceled = unsafe { &*canceled.cast::<AtomicBool>() };
        if canceled.load(Ordering::Relaxed) {
            PROGRESS_CANCEL
        } else {
            PROGRESS_CONTINUE
        }
    }
    let (from, to) = (wide(source), wide(destination));
    // SAFETY: both paths end with zero and the flag outlives the call.
    let result = system(unsafe {
        CopyFileExW(
            PCWSTR(from.as_ptr()),
            PCWSTR(to.as_ptr()),
            Some(progress),
            Some(std::ptr::from_ref(canceled).cast()),
            None,
            COPYFILE_FLAGS(COPY_FILE_FAIL_IF_EXISTS.0 | COPY_FILE_COPY_SYMLINK.0),
        )
    });
    check(canceled)?;
    result
}

fn copy_entry(
    source: &Path,
    destination: &Path,
    canceled: &AtomicBool,
    flaw: &mut Option<super::Flaw>,
) -> io::Result<()> {
    check(canceled)?;
    let before = source.symlink_metadata()?;
    let kind = before.file_type();
    use std::os::windows::fs::FileTypeExt;
    if kind.is_symlink_dir() {
        return copy_link(source, destination);
    }
    if !before.is_dir() {
        copy_file(source, destination, canceled)?;
        let after = source.symlink_metadata()?;
        if after.len() != before.len() || after.modified()? != before.modified()? {
            *flaw = super::flaw(source, super::CHANGED);
        }
        return Ok(());
    }
    // Nobody can replace the folder with a link while its files are copied.
    let _pinned = pin(source)?;
    fs::create_dir(destination)?;
    for child in fs::read_dir(source)? {
        let child = child?;
        let target = destination.join(child.file_name());
        copy_entry(&child.path(), &target, canceled, flaw)?;
    }
    if let Ok(time) = before.modified()
        && let Ok(copy) = File::options()
            .access_mode(FILE_WRITE_ATTRIBUTES.0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
            .open(destination)
    {
        let _ = copy.set_modified(time);
    }
    Ok(())
}

/// Copy a junction or a link to a folder without following it. Only a junction
/// needs no special right.
fn copy_link(source: &Path, destination: &Path) -> io::Result<()> {
    let link = File::options()
        .access_mode(FILE_READ_ATTRIBUTES.0)
        .custom_flags(ENTRY)
        .open(source)?;
    let mut data = vec![0u8; 16 * 1024];
    let mut size = 0;
    // SAFETY: the system writes at most the size of the buffer.
    system(unsafe {
        DeviceIoControl(
            handle(&link),
            FSCTL_GET_REPARSE_POINT,
            None,
            0,
            Some(data.as_mut_ptr().cast()),
            data.len() as u32,
            Some(&mut size),
            None,
        )
    })?;
    fs::create_dir(destination)?;
    let copy = File::options()
        .write(true)
        .custom_flags(ENTRY)
        .open(destination)?;
    // SAFETY: the system reads the bytes that it wrote above.
    let result = system(unsafe {
        DeviceIoControl(
            handle(&copy),
            FSCTL_SET_REPARSE_POINT,
            Some(data.as_ptr().cast()),
            size,
            None,
            0,
            Some(&mut 0),
            None,
        )
    });
    drop(copy);
    if result.is_err() {
        let _ = fs::remove_dir(destination);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;
    use windows::Win32::Foundation::ERROR_NOT_SUPPORTED;

    static RUN: AtomicBool = AtomicBool::new(false);

    #[test]
    fn only_the_share_of_the_folder_counts_as_this_computer() {
        let drive = r"C:\work";
        let share = r"\\files\team\work";
        for (folder, name, same) in [
            (drive, r"src\main.rs", true),
            (drive, r"\src\main.rs", true),
            (drive, r"D:\src\main.rs", true),
            (drive, r"\\?\D:\src\main.rs", true),
            (drive, r"\\files\team\main.rs", false),
            (drive, "//files/team/main.rs", false),
            (drive, r"\\?\UNC\files\team\main.rs", false),
            (drive, r"\\.\UNC\files\team\main.rs", false),
            (
                drive,
                r"\\?\GLOBALROOT\Device\Mup\files\team\main.rs",
                false,
            ),
            (share, r"src\main.rs", true),
            (share, r"\\FILES\Team\main.rs", true),
            (share, r"\\?\UNC\files\team\main.rs", true),
            (share, r"C:\main.rs", true),
            (drive, r"Z:\main.rs", false),
            (drive, r"\\?\z:\main.rs", false),
            (share, r"Z:\main.rs", false),
            (r"Z:\work", r"src\main.rs", true),
            (r"Z:\work", r"z:\main.rs", true),
            (share, r"\\files\other\main.rs", false),
            (share, r"\\other\team\main.rs", false),
        ] {
            let folder = Path::new(folder);
            let found = same_share(&folder.join(name), folder, |letter| letter == b'Z');
            assert_eq!(found, same, "{name}");
        }
    }

    /// A junction needs no special right, unlike a symbolic link.
    fn junction(link: &Path, target: &Path) {
        let done = std::process::Command::new("cmd")
            .args(["/d", "/c", "mklink", "/j"])
            .args([link, target])
            .output()
            .unwrap();
        assert!(done.status.success(), "{done:?}");
    }

    #[test]
    fn a_write_changes_a_file_whose_time_is_set_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a");
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);
        let look = |text| {
            fs::write(&path, text).unwrap();
            let file = File::options().write(true).open(&path).unwrap();
            file.set_modified(later).unwrap();
            let info = file.info().unwrap();
            (info.ctime(), info.ctime_nsec())
        };
        let first = look("one");
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert_ne!(first, look("two"));
    }

    #[test]
    fn paths_have_their_usual_form() {
        for (long, short) in [
            (r"\\?\C:\Users\me", r"C:\Users\me"),
            (r"\\?\UNC\server\share\a b", r"\\server\share\a b"),
            (r"\\?\C:\", r"C:\"),
            (r"C:\x", r"C:\x"),
            // Only this form can name them.
            (r"\\?\C:\x\nul.txt", r"\\?\C:\x\nul.txt"),
            (r"\\?\C:\x\end.", r"\\?\C:\x\end."),
        ] {
            assert_eq!(plain(long.into()), Path::new(short));
        }
        for path in [r"C:\Users\me", r"\\server\share\a b"] {
            assert_eq!(plain(verbatim(Path::new(path)).unwrap()), Path::new(path));
        }
        assert!(verbatim(Path::new(r"\\.\pipe\x")).is_err());
    }

    #[test]
    fn special_names_are_recognized() {
        for name in [
            "CON", "nul.txt", "com1", "LPT9.log", "a.", "a ", "a:b", "x*",
        ] {
            assert!(special(OsStr::new(name)), "{name}");
        }
        for name in ["console", "com", "com10", "null", ".git", "a b", "中文.txt"] {
            assert!(!special(OsStr::new(name)), "{name}");
        }
    }

    #[test]
    fn a_file_has_a_number_and_its_links() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("file");
        fs::write(&path, "text")?;
        fs::hard_link(&path, root.path().join("other"))?;
        let info = link_info(&path)?;
        assert_eq!(info.nlink(), 2);
        assert_eq!(info.len(), 4);
        assert_eq!(info.mode() & 0o7200, 0o200);
        assert_eq!(info.ino(), root.path().join("other").info()?.ino());
        let listed = Inodes::read(root.path());
        for entry in fs::read_dir(root.path())? {
            assert_eq!(listed.of(&entry?), info.ino());
        }
        assert!(info.ctime() > 1_600_000_000);
        Ok(())
    }

    #[test]
    fn a_pinned_folder_stays_in_its_place() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let folder = root.path().join("folder");
        fs::create_dir(&folder)?;
        fs::write(folder.join("file"), "text")?;
        with_project_file(root.path(), Path::new(r"folder\file"), |path| {
            assert!(fs::rename(&folder, root.path().join("moved")).is_err());
            assert_eq!(fs::read(path)?, b"text");
            rename_new(path, &path.with_file_name("new"))
        })?;
        assert_eq!(fs::read(folder.join("new"))?, b"text");
        junction(&root.path().join("link"), &folder);
        assert!(with_project_file(root.path(), Path::new(r"link\new"), |_| Ok(())).is_err());
        Ok(())
    }

    #[test]
    fn a_working_folder_behind_a_junction_makes_nothing_slow() -> io::Result<()> {
        // The working folder belongs to a process of its own.
        let Some(file) = std::env::var_os("GLADTERM_TEST_JUNCTION") else {
            let root = tempfile::tempdir()?;
            let root = canonicalize(root.path())?;
            let (folder, link) = (root.join("folder"), root.join("link"));
            fs::create_dir(&folder)?;
            fs::write(folder.join("file"), "text")?;
            junction(&link, &folder);
            let status = std::process::Command::new(std::env::current_exe()?)
                .current_dir(&link)
                .env("GLADTERM_TEST_JUNCTION", folder.join("file"))
                .args([
                    "--exact",
                    "platform::files::system::tests::a_working_folder_behind_a_junction_makes_nothing_slow",
                ])
                .status()?;
            assert!(status.success() && folder.join("done").exists());
            return Ok(());
        };
        let file = Path::new(&file);
        let link = std::env::current_dir()?;
        assert!(link.ends_with("link"), "{}", link.display());
        assert!(!super::super::on_slow_mount(&[], file));
        // The link itself still leads to the folder.
        assert_eq!(super::super::resolve(&link.join("file")), file);
        fs::write(file.with_file_name("done"), "")
    }

    #[test]
    fn a_search_never_follows_junctions() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let inside = root.path().join("inside");
        fs::create_dir_all(inside.join("folder"))?;
        fs::write(inside.join(r"folder\file"), "text")?;
        junction(&inside.join("link"), &inside.join("folder"));
        let search = SearchRoot::new(&inside)?;
        search.open(Path::new(r"folder\file"))?;
        search.open(Path::new(r"FOLDER\File"))?;
        for path in [r"link\file", r"..\x", r"C:\Windows\win.ini"] {
            assert!(search.open(Path::new(path)).is_err(), "{path}");
        }
        Ok(())
    }

    #[test]
    fn a_rename_never_replaces_an_entry() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let path = |name: &str| root.path().join(name);
        fs::write(path("file"), "file")?;
        fs::write(path("other"), "other")?;
        fs::create_dir(path("folder"))?;
        for taken in ["other", "OTHER", "folder"] {
            let error = rename_new(&path("file"), &path(taken)).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::AlreadyExists, "{taken}");
        }
        rename_new(&path("file"), &path("FILE"))?;
        let names: Vec<_> = fs::read_dir(root.path())?
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert!(names.contains(&"FILE".into()), "{names:?}");
        Ok(())
    }

    #[test]
    fn a_copy_keeps_junctions_and_streams() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("source");
        fs::create_dir_all(source.join(r"nested\empty"))?;
        fs::write(source.join("file"), "text")?;
        fs::write(
            source.join("file:Zone.Identifier"),
            "HostUrl=https://example.com/a\r\n",
        )?;
        junction(&source.join("link"), &source.join("nested"));
        let target = root.path().join("target");
        assert_eq!(copy_into(&source, &target, &RUN)?, None);
        assert_eq!(fs::read(target.join("file"))?, b"text");
        assert_eq!(
            labels(&target.join("file")).1.as_deref(),
            Some("https://example.com/a")
        );
        assert!(target.join(r"nested\empty").is_dir());
        assert!(target.join("link").symlink_metadata()?.is_symlink());
        let error = copy_into(&source, &target, &RUN).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(root.path().read_dir()?.count(), 2);
        let canceled = AtomicBool::new(true);
        let error = copy_into(&source, &root.path().join("no"), &canceled).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
        Ok(())
    }

    #[test]
    fn a_saved_file_keeps_its_streams() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("file");
        fs::write(&path, "old")?;
        fs::write(root.path().join("file:note"), "kept")?;
        let new = tempfile::NamedTempFile::new_in(root.path())?;
        fs::write(new.path(), "new")?;
        let current = File::open(&path)?;
        lock_to_save(&current).unwrap();
        replace(new, &path)?;
        assert_eq!(fs::read(&path)?, b"new");
        assert_eq!(fs::read(root.path().join("file:note"))?, b"kept");
        assert_eq!(root.path().read_dir()?.count(), 1);
        Ok(())
    }

    #[test]
    fn a_change_between_two_attempts_to_publish_stays() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("file");
        fs::write(&path, "old")?;
        // An editor that lets nobody replace the file while it saves.
        let mut editor = File::options()
            .write(true)
            .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0)
            .open(&path)?;
        let staged = tempfile::NamedTempFile::new_in(root.path())?;
        let mut attempts = 0;
        publish_if(staged, &path, || {
            attempts += 1;
            if fs::read(&path)? != b"old" {
                return Err(io::Error::other("changed"));
            }
            if attempts == 2 {
                editor.write_all(b"new")?;
            }
            Ok(())
        })
        .unwrap_err();
        assert_eq!((attempts, fs::read(&path)?), (3, b"new".to_vec()));
        Ok(())
    }

    /// The answers of ReplaceFileW and what it has done until then.
    #[test]
    fn a_failed_replacement_keeps_the_new_version() -> io::Result<()> {
        let error = |code: WIN32_ERROR| io::Error::from_raw_os_error(code.0 as i32);
        let root = tempfile::tempdir()?;
        let path = root.path().join("file");
        let staged = || {
            fs::write(&path, "old").unwrap();
            let new = tempfile::NamedTempFile::new_in(root.path()).unwrap();
            fs::write(new.path(), "new").unwrap();
            new.into_temp_path()
        };
        let files = || root.path().read_dir().unwrap().count();

        // The old file is gone. The new one takes its place.
        replace_by(staged(), &path, || {
            fs::remove_file(&path)?;
            Err(error(ERROR_UNABLE_TO_MOVE_REPLACEMENT))
        })?;
        assert_eq!(fs::read(&path)?, b"new");
        assert_eq!(files(), 1);

        // Somebody else took the name, or the old file has another one.
        for code in [
            ERROR_UNABLE_TO_MOVE_REPLACEMENT,
            ERROR_UNABLE_TO_MOVE_REPLACEMENT_2,
        ] {
            let new = staged();
            let kept = new.to_path_buf();
            let failure = replace_by(new, &path, || Err(error(code))).unwrap_err();
            assert!(failure.to_string().contains(kept.to_str().unwrap()));
            assert_eq!(fs::read(&path)?, b"old");
            assert_eq!(fs::read(&kept)?, b"new");
            fs::remove_file(kept)?;
        }

        // A file that is busy for a moment, and a system without this call.
        let mut busy = 3;
        let new = staged();
        let from = new.to_path_buf();
        replace_by(new, &path, || {
            busy -= 1;
            match busy {
                0 => fs::rename(&from, &path),
                _ => Err(error(ERROR_SHARING_VIOLATION)),
            }
        })?;
        assert_eq!(fs::read(&path)?, b"new");
        replace_by(staged(), &path, || Err(error(ERROR_NOT_SUPPORTED))).unwrap_err();
        assert_eq!(fs::read(&path)?, b"old");
        assert_eq!(files(), 1);

        // Another program replaces the busy file before the second attempt.
        let other = root.path().join("other");
        fs::write(&other, "other")?;
        let failure = replace_by(staged(), &path, || {
            fs::rename(&other, &path)?;
            Err(error(ERROR_SHARING_VIOLATION))
        })
        .unwrap_err();
        assert_eq!(failure.raw_os_error(), None);
        assert_eq!(fs::read(&path)?, b"other");
        assert_eq!(files(), 1);
        Ok(())
    }

    #[test]
    fn a_file_in_a_network_folder_is_saved() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let path = canonicalize(root.path())?.join("file");
        fs::write(&path, "old")?;
        let name = path.to_str().unwrap().replacen(':', "$", 1);
        let shared = PathBuf::from(format!(r"\\localhost\{name}"));
        // Only an administrator reaches the drive this way.
        let Ok(current) = File::open(&shared) else {
            return Ok(());
        };
        let new = tempfile::NamedTempFile::new_in(shared.parent().unwrap())?;
        fs::write(new.path(), "new")?;
        lock_to_save(&current).unwrap();
        replace(new, &shared)?;
        assert_eq!(fs::read(&path)?, b"new");
        // A server keeps the old file under another name while it is open.
        drop(current);
        let names: Vec<_> = root.path().read_dir()?.flatten().collect();
        assert_eq!(names.len(), 1, "{names:?}");
        Ok(())
    }

    #[test]
    fn an_entry_goes_to_the_recycle_bin() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("GladTerm test.txt");
        fs::write(&path, "text")?;
        with_project_file(root.path(), Path::new("GladTerm test.txt"), trash)?;
        assert!(!path.exists());
        Ok(())
    }

    #[test]
    fn long_paths_work() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let deep: PathBuf = std::iter::repeat_n("a folder with a long name", 14).collect();
        fs::create_dir_all(root.path().join(&deep))?;
        with_project_file(root.path(), &deep.join("file"), |path| fs::write(path, "x"))?;
        assert!(link_info(&root.path().join(deep).join("file"))?.is_file());
        Ok(())
    }

    #[test]
    fn system_folders_stay_out_of_searches() {
        for path in [
            r"C:\Users\me\AppData\Local",
            r"D:\$Recycle.Bin\x",
            r"\\?\C:\windows\System32\config",
        ] {
            assert!(system_folder(Path::new(path)), "{path}");
        }
        for path in [
            r"C:\Users\me\src",
            r"D:\work\appdata",
            r"C:\Users\me\AppData\Local\Temp\x",
            r"C:\Windows\win.ini",
        ] {
            assert!(!system_folder(Path::new(path)), "{path}");
        }
    }

    #[test]
    fn devices_are_refused() {
        for path in [r"\\.\pipe\gladterm-test", r"\\.\C:", "NUL", r"\\.\NUL"] {
            assert!(open_source(path).is_err(), "{path}");
        }
    }
}
