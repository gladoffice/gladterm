//! File system calls and desktop handlers on macOS.
use super::{DirectoryInfo, unix::run};
use crate::platform::archive::walk;
use objc2_foundation::{
    NSArray, NSData, NSFileManager, NSPropertyListMutabilityOptions, NSPropertyListSerialization,
    NSString, NSURL,
};
use rustix::{
    fs::{Mode, OFlags, XattrFlags, fgetxattr, getpath, lsetxattr, openat},
    io::Errno,
};
use std::{
    collections::BTreeMap,
    ffi::{CStr, CString, OsStr, OsString},
    fs::{self, File},
    io,
    os::{
        fd::AsRawFd,
        unix::{
            ffi::{OsStrExt, OsStringExt},
            fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
        },
    },
    path::{Component, Path, PathBuf},
    process::Command,
};

/// Open a directory only to look up names in it. Since macOS 13 this needs no
/// right to list it. Older systems ignore the part of O_SEARCH they do not know.
pub const PIN_DIRECTORY: OFlags = OFlags::DIRECTORY
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC)
    .union(OFlags::from_bits_retain(libc::O_EVTONLY as u32))
    .union(OFlags::from_bits_retain(libc::O_SEARCH as u32));

/// Refuse a symlink in any component. The libc crate does not define it yet.
const O_NOFOLLOW_ANY: u32 = 0x2000_0000;

/// Hold a file, directory or symlink. Unlike Linux, macOS has no way to hold
/// another entry without opening it, so refuse devices, FIFOs and sockets.
pub fn pin_entry(path: &Path) -> io::Result<File> {
    let found = path.symlink_metadata()?;
    if !(found.is_file() || found.is_dir() || found.is_symlink()) {
        return Err(io::ErrorKind::Unsupported.into());
    }
    let entry = File::options()
        .read(true)
        .custom_flags(libc::O_SYMLINK | libc::O_NONBLOCK)
        .open(path)?;
    same(&found, &entry.metadata()?)?;
    Ok(entry)
}

fn same(a: &std::fs::Metadata, b: &std::fs::Metadata) -> io::Result<()> {
    if (a.dev(), a.ino()) == (b.dev(), b.ino()) {
        Ok(())
    } else {
        Err(io::ErrorKind::NotFound.into())
    }
}

/// A path that leads to the open file or directory even after a rename.
/// The system resolves it by inode, which stays in use while the file is open.
/// A file system without such paths gets its current path after a check.
pub fn pinned_path(file: &File) -> io::Result<PathBuf> {
    let own = file.metadata()?;
    let by_inode = PathBuf::from(format!("/.vol/{}/{}", own.dev(), own.ino()));
    if by_inode
        .symlink_metadata()
        .is_ok_and(|found| same(&own, &found).is_ok())
    {
        return Ok(by_inode);
    }
    let path = real_path(file)?;
    same(&own, &path.symlink_metadata()?)?;
    Ok(path)
}

pub fn real_path(file: &File) -> io::Result<PathBuf> {
    Ok(OsString::from_vec(getpath(file)?.into_bytes()).into())
}

/// Refuse symlinks, other file systems and paths that leave the directory.
pub fn open_beneath(directory: &File, relative: &Path) -> io::Result<File> {
    if !relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        return Err(io::Error::from_raw_os_error(libc::EXDEV));
    }
    let flags = OFlags::RDONLY
        | OFlags::CLOEXEC
        | OFlags::NONBLOCK
        | OFlags::from_bits_retain(O_NOFOLLOW_ANY);
    let file = File::from(openat(directory, relative, flags, Mode::empty())?);
    let info = file.metadata()?;
    if info.dev() != directory.metadata()?.dev() {
        return Err(io::Error::from_raw_os_error(libc::EXDEV));
    }
    // A search or an index must not download every file of iCloud Drive.
    if dataless(&info) {
        return Err(io::ErrorKind::WouldBlock.into());
    }
    Ok(file)
}

pub fn rename_new(from: &CStr, to: &CStr) -> io::Result<()> {
    // SAFETY: Both NUL-terminated paths remain alive for the system call.
    let result = unsafe {
        libc::renameatx_np(
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_EXCL,
        )
    };
    if result == 0 {
        return Ok(());
    }
    // macOS has two numbers for an unsupported operation.
    Err(match io::Error::last_os_error() {
        e if e.raw_os_error() == Some(libc::ENOTSUP) => {
            io::Error::from_raw_os_error(libc::EOPNOTSUPP)
        }
        e => e,
    })
}

// macOS has no bind mounts, so the device identifies the mount.
pub fn directory_info(path: &Path) -> io::Result<DirectoryInfo> {
    let info = path.symlink_metadata()?;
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

// Launch Services resolves the handler. Never interpret a selected path as
// shell text or as an option.
pub fn open_default(path: &Path) -> io::Result<()> {
    run(Command::new("/usr/bin/open").arg(std::path::absolute(path)?))
}

/// Move an entry to the Trash by its current path. Never fall back to unlink.
pub fn trash(source: &Path) -> io::Result<()> {
    let parent = File::options()
        .read(true)
        .custom_flags(PIN_DIRECTORY.bits() as i32)
        .open(source.parent().unwrap())?;
    let path = real_path(&parent)?.join(source.file_name().unwrap());
    same(&source.symlink_metadata()?, &path.symlink_metadata()?)?;
    let path = path
        .to_str()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidFilename))?;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(
            &NSURL::fileURLWithPath(&NSString::from_str(path)),
            None,
        )
        .map_err(|error| io::Error::other(error.localizedDescription().to_string()))
}

fn copy_metadata(original: &File, copy: &File, what: libc::copyfile_flags_t) -> bool {
    let (from, to) = (original.as_raw_fd(), copy.as_raw_fd());
    // SAFETY: both descriptors stay open and a null state is allowed.
    unsafe { libc::fcopyfile(from, to, std::ptr::null_mut(), what) == 0 }
}

/// Copy Finder tags, resource forks and other extended attributes. This copies
/// the others when the system or the drive refuses one. False means that some
/// are missing.
pub fn copy_extended_attributes(original: &File, copy: &File) -> io::Result<bool> {
    copy_metadata(original, copy, libc::COPYFILE_XATTR);
    Ok(extended_attributes(original)? == extended_attributes(copy)?)
}

/// Copy ACLs and extended attributes such as Finder tags to the replacement.
/// False means that some of them would be lost.
pub fn keep_extended_attributes(original: &File, replacement: &File) -> io::Result<bool> {
    if !copy_metadata(original, replacement, libc::COPYFILE_ACL) {
        return Err(io::Error::last_os_error());
    }
    copy_extended_attributes(original, replacement)
}

fn extended_attributes(file: &File) -> io::Result<BTreeMap<CString, Vec<u8>>> {
    let fd = file.as_raw_fd();
    // SAFETY: the pointer and length describe a live, writable buffer or null.
    let names = read_attribute(|buf, size| unsafe { libc::flistxattr(fd, buf.cast(), size, 0) })?;
    let mut attributes = BTreeMap::new();
    for name in names.split_inclusive(|&b| b == 0) {
        let name = CStr::from_bytes_with_nul(name).map_err(io::Error::other)?;
        // The system records which app wrote a file and which apps the user
        // opened it with. It can refuse changes to both, and neither is user data.
        if name == c"com.apple.provenance" || name == c"com.apple.macl" {
            continue;
        }
        // SAFETY: the name is NUL-terminated and the buffer is live or null.
        let value = read_attribute(|buf, size| unsafe {
            libc::fgetxattr(fd, name.as_ptr(), buf, size, 0, 0)
        });
        match value {
            Ok(value) => drop(attributes.insert(name.to_owned(), value)),
            // Removed after listing.
            Err(e) if e.raw_os_error() == Some(libc::ENOATTR) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(attributes)
}

// A resource fork can be large, so ask for the size first. Growth between the
// two calls is an error.
fn read_attribute(read: impl Fn(*mut libc::c_void, usize) -> isize) -> io::Result<Vec<u8>> {
    let size = |n| usize::try_from(n).map_err(|_| io::Error::last_os_error());
    let mut buf = vec![0; size(read(std::ptr::null_mut(), 0))?];
    if !buf.is_empty() {
        let read = size(read(buf.as_mut_ptr().cast(), buf.len()))?;
        buf.truncate(read);
    }
    Ok(buf)
}

pub struct Mounted {
    pub kind: String,
    pub source: String,
    pub path: PathBuf,
    /// Finder shows it and it is not a network volume.
    pub local: bool,
    pub network: bool,
}

/// Every mount and whether it can wait for a network or a program.
pub fn mount_points() -> Vec<(PathBuf, bool)> {
    let mounts = mounts().unwrap_or_default().into_iter();
    mounts
        .map(|mount| {
            let program = mount.kind.contains("fuse") || mount.kind == "autofs";
            (mount.path, mount.network || program)
        })
        .collect()
}

/// Whether iCloud or another provider has the contents and would fetch them.
pub fn downloads(path: &Path) -> bool {
    path.metadata().is_ok_and(|info| dataless(&info))
}

fn dataless(info: &std::fs::Metadata) -> bool {
    use std::os::macos::fs::MetadataExt;
    const SF_DATALESS: u32 = 0x4000_0000;
    info.st_flags() & SF_DATALESS != 0
}

/// The tags of a file and the address it came from, as Finder shows them.
pub fn labels(path: &Path) -> (Vec<String>, Option<String>) {
    let list = |name| property_list(&super::attribute(path, name)?);
    let tags = list(c"com.apple.metadata:_kMDItemUserTags").unwrap_or_default();
    let sources = list(c"com.apple.metadata:kMDItemWhereFroms").unwrap_or_default();
    // A line break and the number of a color can follow the name.
    let name = |tag: String| tag.split('\n').next().unwrap_or_default().to_owned();
    (
        tags.into_iter().map(name).collect(),
        sources.into_iter().next(),
    )
}

/// Give all files and folders of a tree the mark of a downloaded archive, so
/// that macOS checks programs from it before they open.
pub fn copy_mark(archive: &File, root: &Path) -> io::Result<()> {
    let name = c"com.apple.quarantine";
    let mut mark = [0; 4096];
    let size = match fgetxattr(archive, name, &mut mark) {
        Err(Errno::NOATTR | Errno::NOTSUP) => return Ok(()),
        size => size?,
    };
    // Some file systems keep the mark in another file, so list all of them first.
    let mut entries = Vec::new();
    walk(root, |path, info, _| {
        if !info.is_symlink() {
            entries.push((path.to_owned(), info.permissions()));
        }
        Ok(true)
    })?;
    for (path, rights) in entries {
        // Not even the owner can mark a file without the right to write.
        let locked = rights.mode() & 0o200 == 0;
        if locked {
            fs::set_permissions(&path, fs::Permissions::from_mode(rights.mode() | 0o200))?;
        }
        lsetxattr(&path, name, &mark[..size], XattrFlags::empty())?;
        if locked {
            fs::set_permissions(&path, rights)?;
        }
    }
    Ok(())
}

/// The texts of a list. Other values are left out.
fn property_list(bytes: &[u8]) -> Option<Vec<String>> {
    // SAFETY: a null format is allowed.
    let list = unsafe {
        NSPropertyListSerialization::propertyListWithData_options_format_error(
            &NSData::with_bytes(bytes),
            NSPropertyListMutabilityOptions::empty(),
            std::ptr::null_mut(),
        )
    };
    let list = list.ok()?.downcast::<NSArray>().ok()?;
    let texts = list.iter().filter_map(|text| {
        let text = text.downcast::<NSString>().ok()?;
        Some(text.to_string())
    });
    Some(texts.collect())
}

/// Every mounted file system, without waiting for a network server.
pub fn mounts() -> io::Result<Vec<Mounted>> {
    let mut table = Vec::<libc::statfs>::new();
    loop {
        let bytes = i32::try_from(size_of::<libc::statfs>() * table.capacity());
        let bytes = bytes.map_err(io::Error::other)?;
        let buffer = if bytes == 0 {
            std::ptr::null_mut()
        } else {
            table.as_mut_ptr()
        };
        // SAFETY: the kernel writes at most the given number of bytes.
        let found = unsafe { libc::getfsstat(buffer, bytes, libc::MNT_NOWAIT) };
        let found = usize::try_from(found).map_err(|_| io::Error::last_os_error())?;
        // A full table can miss a volume mounted since the last count.
        if found < table.capacity() {
            // SAFETY: the kernel initialized this many entries.
            unsafe { table.set_len(found) };
            break;
        }
        table.reserve(found + 8);
    }
    let text = |field: &[libc::c_char]| -> Vec<u8> {
        let bytes = field.iter().map(|c| *c as u8);
        bytes.take_while(|c| *c != 0).collect()
    };
    Ok(table
        .iter()
        .map(|entry| Mounted {
            kind: String::from_utf8_lossy(&text(&entry.f_fstypename)).into_owned(),
            source: String::from_utf8_lossy(&text(&entry.f_mntfromname)).into_owned(),
            path: OsStr::from_bytes(&text(&entry.f_mntonname)).into(),
            local: entry.f_flags & libc::MNT_LOCAL as u32 != 0
                && entry.f_flags & libc::MNT_DONTBROWSE as u32 == 0,
            network: entry.f_flags & libc::MNT_LOCAL as u32 == 0,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pinned_path_follows_a_renamed_directory() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let old = root.path().join("old");
        fs::create_dir(&old)?;
        let pinned = File::open(&old)?;
        let path = pinned_path(&pinned)?;
        assert!(path.starts_with("/.vol"), "{path:?}");
        fs::rename(&old, root.path().join("new"))?;
        fs::create_dir(&old)?;
        fs::write(path.join("file"), "text")?;
        assert_eq!(fs::read(root.path().join("new/file"))?, b"text");
        let real = super::super::canonicalize(&path.join("file"))?;
        assert_eq!(real, root.path().canonicalize()?.join("new/file"));
        assert!(super::super::canonicalize(&path.join("missing")).is_err());
        assert_eq!(old.read_dir()?.count(), 0);
        Ok(())
    }

    #[test]
    fn a_search_never_follows_links_or_leaves_its_root() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let inside = root.path().join("inside");
        fs::create_dir_all(inside.join("folder"))?;
        fs::write(inside.join("folder/file"), "text")?;
        fs::write(root.path().join("secret"), "secret")?;
        std::os::unix::fs::symlink("folder", inside.join("link"))?;
        std::os::unix::fs::symlink("folder/file", inside.join("direct"))?;
        let directory = File::open(&inside)?;
        let open = |path: &str| open_beneath(&directory, Path::new(path));
        open("folder/file")?;
        for path in ["link/file", "direct", "../secret", "/etc/hosts"] {
            assert!(open(path).is_err(), "{path}");
        }
        Ok(())
    }

    #[test]
    fn a_replacement_receives_extended_attributes() -> io::Result<()> {
        let (original, replacement) = (tempfile::NamedTempFile::new()?, tempfile::tempfile()?);
        let status = Command::new("/usr/bin/xattr")
            .args(["-w", "user.review", "kept"])
            .arg(original.path())
            .status()?;
        assert!(status.success());
        assert!(keep_extended_attributes(original.as_file(), &replacement)?);
        let kept = extended_attributes(&replacement)?;
        assert_eq!(kept.get(c"user.review").unwrap(), b"kept");
        Ok(())
    }

    #[test]
    fn tags_and_the_download_address_come_from_property_lists() -> io::Result<()> {
        let file = tempfile::NamedTempFile::new()?;
        let set = |name: &str, texts: &[&str]| {
            let texts: String = texts
                .iter()
                .map(|t| format!("<string>{t}</string>"))
                .collect();
            let status = Command::new("/usr/bin/xattr")
                .args(["-w", name])
                .arg(format!(
                    "<plist version=\"1.0\"><array>{texts}</array></plist>"
                ))
                .arg(file.path())
                .status()?;
            assert!(status.success());
            io::Result::Ok(())
        };
        assert_eq!(labels(file.path()), (vec![], None));
        set(
            "com.apple.metadata:_kMDItemUserTags",
            &["work", "blue sky\n4"],
        )?;
        let address = "https://example.com/file.zip";
        set("com.apple.metadata:kMDItemWhereFroms", &[address, "page"])?;
        let tags = vec!["work".to_owned(), "blue sky".to_owned()];
        assert_eq!(labels(file.path()), (tags, Some(address.to_owned())));
        Ok(())
    }

    #[test]
    fn the_system_volume_is_mounted() -> io::Result<()> {
        assert!(mounts()?.iter().any(|m| m.path == Path::new("/")));
        assert!(!super::super::slow(&std::env::current_exe()?));
        Ok(())
    }
}
