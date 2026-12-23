//! The local disks that Settings offers for a file index.
use std::{
    collections::HashSet,
    io,
    path::{Path, PathBuf},
};

/// Leave out what the given rule calls sensitive.
pub fn local(sensitive: fn(&Path) -> bool) -> io::Result<Vec<PathBuf>> {
    let table = std::fs::read("/proc/self/mountinfo")?;
    Ok(disks(&String::from_utf8_lossy(&table), sensitive))
}

// Advertise block-backed filesystems only. A bind of a subdirectory is not a
// new disk. Btrfs mounts can have distinct, independently searchable subvolumes.
fn disks(table: &str, sensitive: fn(&Path) -> bool) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut paths = Vec::new();
    for line in table.lines() {
        let Some((left, right)) = line.split_once(" - ") else {
            continue;
        };
        let mut fields = left.split_whitespace();
        let (Some(device), Some(root), Some(point)) = (fields.nth(2), fields.next(), fields.next())
        else {
            continue;
        };
        let mut fields = right.split_whitespace();
        let (Some(kind), Some(source)) = (fields.next(), fields.next()) else {
            continue;
        };
        if !matches!(
            kind,
            "ext2"
                | "ext3"
                | "ext4"
                | "xfs"
                | "btrfs"
                | "f2fs"
                | "bcachefs"
                | "jfs"
                | "vfat"
                | "exfat"
                | "ntfs"
                | "ntfs3"
                | "fuseblk"
        ) || !source.starts_with("/dev/")
            || ["/dev/loop", "/dev/ram", "/dev/zram", "/dev/nbd", "/dev/rbd"]
                .iter()
                .any(|x| source.starts_with(x))
            || (root != "/" && kind != "btrfs")
            || !point.starts_with('/')
            || point.contains("\\011")
            || point.contains("\\012")
        {
            continue;
        }
        let path = PathBuf::from(point.replace("\\040", " ").replace("\\134", "\\"));
        if !sensitive(&path) && seen.insert((device, root)) {
            paths.push(path);
        }
    }
    paths.sort_unstable();
    paths.dedup();
    paths
}

#[cfg(test)]
#[test]
fn disk_choices_skip_network_virtual_bind_and_duplicate_mounts() {
    let table = r"36 0 8:3 / / rw shared:1 - ext4 /dev/sda3 rw
44 36 8:3 / /mnt/copy rw - ext4 /dev/sda3 rw
45 36 8:3 /project /work rw - ext4 /dev/sda3 rw
46 36 8:4 / /media/Big\040Drive rw - exfat /dev/sda4 rw
47 36 0:23 /@home /home rw - btrfs /dev/mapper/crypt rw
48 36 0:27 / /mnt/network ro - nfs host:/export ro
49 36 0:28 / /mnt/team rw - fuse.sshfs example:/ rw
50 36 0:29 / /mnt/virt rw - tmpfs tmpfs rw
51 36 7:0 / /snap/pkg ro - ext4 /dev/loop0 ro
52 36 43:0 / /mnt/block rw - ext4 /dev/nbd0 rw
53 36 8:5 / /run/media/me/USB rw - exfat /dev/sdb1 rw
54 36 8:6 / /run/other rw - ext4 /dev/sdc1 rw";
    assert_eq!(
        disks(table, crate::file_index::sensitive),
        [
            Path::new("/"),
            Path::new("/home"),
            Path::new("/media/Big Drive"),
            Path::new("/run/media/me/USB")
        ]
    );
}
