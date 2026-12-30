//! Discover desktop mounts without dialing an SSH destination or reading
//! inside the remote folders. Only a user selection starts a folder load.
use std::path::PathBuf;

pub(crate) struct Mount {
    pub path: PathBuf,
    pub protocol: &'static str,
    pub label: String,
    pub host: String,
}

/// The host in a source like user@host:/folder. IPv6 addresses have brackets.
#[cfg(unix)]
fn source_host(source: &str) -> String {
    let colon = source.find(':').unwrap_or(source.len());
    let end = source[..colon]
        .find('[')
        .and_then(|open| Some(open + source[open..].find(']')? + 1))
        .unwrap_or(colon);
    let name = &source[..end];
    name.rsplit_once('@')
        .map_or(name, |(_, host)| host)
        .to_owned()
}

/// macOS tells only that a mount uses FUSE. SSHFS names a source
/// user@host:folder or alias:/folder, where rclone has remote:folder.
#[cfg(any(target_os = "macos", test))]
fn from_sshfs(source: &str) -> bool {
    source.split_once(':').is_some_and(|(host, folder)| {
        host.contains('@') || !host.is_empty() && !host.contains('/') && folder.starts_with('/')
    })
}

#[cfg(target_os = "macos")]
pub(crate) fn folders() -> Vec<Mount> {
    let table = crate::platform::files::mounts().unwrap_or_default();
    let mut mounts: Vec<_> = table
        .into_iter()
        .filter(|mount| mount.kind.contains("fuse") && from_sshfs(&mount.source))
        .filter_map(|mount| {
            let label = mount.path.to_str()?.to_owned();
            (!label.chars().any(char::is_control)).then(|| Mount {
                host: source_host(&mount.source),
                path: mount.path,
                protocol: "SSHFS",
                label,
            })
        })
        .collect();
    mounts.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    mounts
}

/// SSHFS-Win makes network drives, which stand among the other drives.
#[cfg(windows)]
pub(crate) fn folders() -> Vec<Mount> {
    Vec::new()
}

#[cfg(target_os = "linux")]
pub(crate) fn folders() -> Vec<Mount> {
    linux::folders()
}

#[cfg(target_os = "linux")]
mod linux {
    use super::{Mount, source_host};
    use std::{
        env, fs,
        path::{Path, PathBuf},
    };

    pub(super) fn folders() -> Vec<Mount> {
        let table = fs::read("/proc/self/mountinfo").unwrap_or_default();
        let mut mounts = sshfs(&table);
        if let Some(runtime) = env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from)
            && runtime.is_absolute()
        {
            mounts.extend(sftp(&runtime.join("gvfs")));
        }
        mounts
    }

    fn sshfs(table: &[u8]) -> Vec<Mount> {
        let mut mounts = Vec::new();
        for row in table.split(|byte| *byte == b'\n') {
            let Ok(line) = std::str::from_utf8(row) else {
                continue;
            };
            let Some((fields, filesystem)) = line.split_once(" - ") else {
                continue;
            };
            let mut filesystem = filesystem.split(' ');
            if !matches!(
                filesystem.next(),
                Some("fuse.sshfs" | "fuse3.sshfs" | "sshfs")
            ) {
                continue;
            }
            let Some(point) = fields.split(' ').nth(4) else {
                continue;
            };
            // Mountinfo escapes spaces, tabs, newlines and backslashes as octal.
            // Control characters are unsuitable for the single-line address field.
            if point.starts_with('/') && !point.contains("\\011") && !point.contains("\\012") {
                let label = point.replace("\\040", " ").replace("\\134", "\\");
                mounts.push(Mount {
                    path: PathBuf::from(&label),
                    protocol: "SSHFS",
                    label,
                    host: source_host(filesystem.next().unwrap_or_default()),
                });
            }
        }
        mounts.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        mounts.dedup_by(|a, b| a.path == b.path);
        mounts
    }

    fn sftp(gvfs: &Path) -> Vec<Mount> {
        let Ok(items) = fs::read_dir(gvfs) else {
            return Vec::new();
        };
        let mut mounts = items
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name();
                let name = name.to_str()?.strip_prefix("sftp:")?;
                let host = name.split(',').find_map(|kv| kv.strip_prefix("host="));
                let host = host.filter(|host| !host.is_empty())?;
                if name.chars().any(char::is_control) || !entry.file_type().ok()?.is_dir() {
                    return None;
                }
                Some(Mount {
                    path: entry.path(),
                    host: host.to_owned(),
                    protocol: "SFTP",
                    label: name.to_owned(),
                })
            })
            .collect::<Vec<_>>();
        mounts.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        mounts
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn sshfs_uses_mountpoints_not_ssh_destinations() {
            let table = br"41 24 0:40 / /mnt/team\040files rw,nosuid shared:45 - fuse.sshfs user@machine:/src rw
45 24 0:43 / /mnt/local rw - ext4 /dev/sda1 rw
46 24 0:45 / /mnt/cloud rw - fuse.rclone example: rw
47 24 0:46 / /mnt/back\134040slash ro - fuse.sshfs user@other:/ ro
48 24 0:47 / /mnt/multi\012line ro - fuse.sshfs test:/ ro
49 24 0:49 / /mnt/team\040files ro - fuse.sshfs user@other:/src ro";
            let mounts = sshfs(table);
            assert_eq!(mounts.len(), 2);
            assert_eq!(mounts[0].path, Path::new(r"/mnt/back\040slash"));
            assert_eq!(mounts[1].path, Path::new("/mnt/team files"));
            assert_eq!(mounts[0].host, "other");
            assert_eq!(source_host("me@[::1]:/src"), "[::1]");
            assert_eq!(source_host("box:"), "box");
            assert_eq!(source_host("box:/srv/@data"), "box");
            assert_eq!(source_host("me@work@box:/a[b]"), "box");
        }

        #[test]
        fn sftp_ignores_other_backends_files_and_symlinks() {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path();
            let target = path.join("sftp:user=user,host=workstation,port=2222");
            fs::create_dir(&target).unwrap();
            fs::create_dir(path.join("smb-share:server=other")).unwrap();
            fs::write(path.join("sftp:host=file"), "").unwrap();
            std::os::unix::fs::symlink(&target, path.join("sftp:host=link")).unwrap();
            let entries = sftp(path);
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0].path, target);
            assert_eq!(entries[0].host, "workstation");
            fs::remove_dir(target).unwrap();
            assert!(sftp(path).is_empty());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::from_sshfs;

    #[test]
    fn an_ssh_alias_needs_no_user() {
        for source in [
            "me@box:",
            "me@box:src",
            "myhost:/srv/project",
            "me@[::1]:/src",
        ] {
            assert!(from_sshfs(source), "{source}");
        }
        for source in ["cloud:", "cloud:photos", "/dev/disk4", ":/x", "/a:/b"] {
            assert!(!from_sshfs(source), "{source}");
        }
    }
}
