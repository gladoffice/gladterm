//! File system calls and desktop handlers on Linux.
use super::{DirectoryInfo, unix::run};
use rustix::fs::{AtFlags, CWD, Mode, OFlags, ResolveFlags, Statx, StatxFlags, openat2, statx};
use std::{
    collections::BTreeMap,
    ffi::{CStr, CString},
    fs::{self, File},
    io,
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    path::{Path, PathBuf},
    process::Command,
};

/// Open a directory only to look up names in it.
pub const PIN_DIRECTORY: OFlags = OFlags::PATH
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

/// Hold any kind of entry without opening a device or waiting on a FIFO.
pub fn pin_entry(path: &Path) -> io::Result<File> {
    File::options()
        .read(true)
        .custom_flags(libc::O_PATH | libc::O_NOFOLLOW)
        .open(path)
}

/// A path that leads to the open file or directory even after a rename.
pub fn pinned_path(file: &File) -> io::Result<PathBuf> {
    Ok(format!("/proc/self/fd/{}", file.as_raw_fd()).into())
}

pub fn real_path(file: &File) -> io::Result<PathBuf> {
    fs::read_link(pinned_path(file)?)
}

/// Refuse symlinks, other file systems and paths that leave the directory.
pub fn open_beneath(directory: &File, relative: &Path) -> io::Result<File> {
    Ok(openat2(
        directory,
        relative,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK,
        Mode::empty(),
        ResolveFlags::NO_SYMLINKS | ResolveFlags::BENEATH | ResolveFlags::NO_XDEV,
    )?
    .into())
}

pub fn rename_new(from: &CStr, to: &CStr) -> io::Result<()> {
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

// Linux reports a distinct mount ID even for a bind mount on the same device.
pub fn directory_info(path: &Path) -> io::Result<DirectoryInfo> {
    let flags = StatxFlags::MNT_ID | StatxFlags::TYPE | StatxFlags::INO | StatxFlags::CTIME;
    let info = statx(CWD, path, AtFlags::SYMLINK_NOFOLLOW, flags)?;
    let needed = flags.difference(StatxFlags::MNT_ID).bits();
    if info.stx_mask & needed != needed {
        return Err(io::ErrorKind::Unsupported.into());
    }
    if u32::from(info.stx_mode) & libc::S_IFMT != libc::S_IFDIR {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    Ok(DirectoryInfo {
        mount: mount(path, &info)?,
        device: (info.stx_dev_major, info.stx_dev_minor),
        inode: info.stx_ino,
        changed: (info.stx_ctime.tv_sec, info.stx_ctime.tv_nsec),
    })
}

/// Kernels before 5.8 tell the mount only for an open entry.
fn mount(path: &Path, info: &Statx) -> io::Result<u64> {
    if info.stx_mask & StatxFlags::MNT_ID.bits() != 0 {
        return Ok(info.stx_mnt_id);
    }
    let entry = pin_entry(path)?;
    let info = fs::read_to_string(format!("/proc/self/fdinfo/{}", entry.as_raw_fd()))?;
    info.lines()
        .find_map(|line| line.strip_prefix("mnt_id:")?.trim().parse().ok())
        .ok_or_else(|| io::ErrorKind::Unsupported.into())
}

// GIO resolves the desktop handler. Never interpret a selected path as shell text.
pub fn open_default(path: &Path) -> io::Result<()> {
    run(Command::new("gio").arg("open").arg(path))
}

/// Run the desktop trash handler from the verified parent. The child cannot
/// use our /proc/self/fd paths after exec. Never fall back to unlink.
pub fn trash(source: &Path) -> io::Result<()> {
    run(Command::new("gio")
        .current_dir(source.parent().unwrap())
        .args(["trash", "--"])
        .arg(Path::new(".").join(source.file_name().unwrap())))
}

/// Every mount and whether it can wait for a network or a program.
pub fn mount_points() -> Vec<(PathBuf, bool)> {
    let table = fs::read("/proc/self/mountinfo").unwrap_or_default();
    parse_mounts(&String::from_utf8_lossy(&table))
}

fn parse_mounts(table: &str) -> Vec<(PathBuf, bool)> {
    table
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
            Some((point.into(), slow_kind(filesystem.split(' ').next()?)))
        })
        .collect()
}

/// SSHFS and cloud folders use FUSE. NTFS on a local disk has its own kind.
fn slow_kind(kind: &str) -> bool {
    matches!(
        kind,
        "nfs"
            | "nfs4"
            | "cifs"
            | "smb3"
            | "smbfs"
            | "ceph"
            | "afs"
            | "coda"
            | "9p"
            | "autofs"
            | "lustre"
            | "beegfs"
            | "gpfs"
            | "virtiofs"
    ) || kind.starts_with("fuse") && kind != "fuseblk"
}

/// Cloud folders are mounts of their own here.
pub fn downloads(_: &Path) -> bool {
    false
}

/// The tags of a file and the address it came from.
pub fn labels(path: &Path) -> (Vec<String>, Option<String>) {
    let value = |name| String::from_utf8(super::attribute(path, name)?).ok();
    let tags = value(c"user.xdg.tags").unwrap_or_default();
    (
        tags.split(',').map(str::to_owned).collect(),
        value(c"user.xdg.origin.url"),
    )
}

type Attributes = BTreeMap<CString, Vec<u8>>;

/// Whether replacing a file keeps its ACLs, capabilities and user metadata.
pub fn keep_extended_attributes(original: &File, replacement: &File) -> io::Result<bool> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_kernels_name_the_same_mount() -> io::Result<()> {
        for path in ["/", "/proc"] {
            let path = Path::new(path);
            let expected = directory_info(path)?.mount;
            let mut old = statx(CWD, path, AtFlags::empty(), StatxFlags::INO)?;
            old.stx_mask = StatxFlags::INO.bits();
            old.stx_mnt_id = 0;
            assert_eq!(mount(path, &old)?, expected, "{path:?}");
        }
        Ok(())
    }

    #[test]
    fn the_mount_table_names_network_and_program_mounts() {
        let table = "1 0 8:1 / / rw - ext4 /dev/a rw\n\
            2 1 0:9 / /net\\040work rw shared:1 - nfs4 host:/ rw\n\
            3 2 8:2 / /net\\040work/disk rw - fuseblk /dev/b rw\n\
            4 1 0:8 / /auto rw - autofs auto rw\n";
        let expected = [
            ("/", false),
            ("/net work", true),
            ("/net work/disk", false),
            ("/auto", true),
        ];
        assert_eq!(
            parse_mounts(table),
            expected.map(|(point, slow)| (point.into(), slow))
        );
        assert!(
            ["lustre", "beegfs", "gpfs", "virtiofs"]
                .into_iter()
                .all(slow_kind)
        );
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
