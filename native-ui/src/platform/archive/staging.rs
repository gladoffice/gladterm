//! A private folder beside the destination. Nothing leaves it before it is
//! complete and checked.
use super::walk;
use crate::platform::files::{self, MetadataExt as _};
use std::{
    collections::HashMap,
    fs, io,
    path::{Component, Path, PathBuf},
};

/// Removes itself with all it contains.
pub struct Staging(tempfile::TempDir);

impl Staging {
    /// Fails before any work if this file system cannot keep existing files.
    pub fn new(folder: &Path) -> io::Result<Self> {
        let mut builder = tempfile::Builder::new();
        builder.prefix(".gladterm-archive-");
        #[cfg(unix)]
        builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
        let staging = Self(builder.tempdir_in(folder)?);
        let probe = staging.path().join("probe");
        fs::create_dir(&probe)?;
        files::rename_new(&probe, &staging.contents())?;
        Ok(staging)
    }

    pub fn path(&self) -> &Path {
        self.0.path()
    }

    /// An empty folder inside.
    pub fn contents(&self) -> PathBuf {
        self.path().join("contents")
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        // An archive can contain folders that nobody may change.
        let _ = unlock(self.path());
    }
}

/// Let this user read and change every folder.
#[cfg(unix)]
pub fn unlock(root: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    walk(root, |path, info, _| {
        let mode = info.permissions().mode();
        if info.is_dir() && mode & 0o700 != 0o700 {
            fs::set_permissions(path, fs::Permissions::from_mode(mode | 0o700))?;
        }
        Ok(())
    })
}

#[cfg(windows)]
pub fn unlock(_: &Path) -> io::Result<()> {
    Ok(())
}

/// Whether a link `depth` folders below the root leads to a place inside. Only
/// its first steps may go up. After a name, which can be another link, nobody
/// knows where up is.
fn stays_inside(target: &Path, depth: usize) -> bool {
    let mut parts = target.components().peekable();
    let mut up = 0;
    while parts
        .next_if(|part| matches!(part, Component::ParentDir | Component::CurDir))
        .map(|part| up += usize::from(part == Component::ParentDir))
        .is_some()
    {}
    up <= depth && parts.all(|part| matches!(part, Component::Normal(_)))
}

fn remove_link(path: &Path, _info: &fs::Metadata) -> io::Result<()> {
    #[cfg(windows)]
    if std::os::windows::fs::FileTypeExt::is_symlink_dir(&_info.file_type()) {
        return fs::remove_dir(path);
    }
    fs::remove_file(path)
}

/// Remove links that lead out of the folder, devices and the like, and special
/// rights of programs. Returns the names of what is gone.
pub fn tidy(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut removed = Vec::new();
    // Names of files that have several, by file.
    let mut shared = HashMap::<_, (u64, Vec<PathBuf>)>::new();
    walk(root, |path, info, depth| {
        let kind = info.file_type();
        let keep = if kind.is_symlink() {
            stays_inside(&fs::read_link(path)?, depth)
        } else {
            kind.is_dir() || kind.is_file()
        };
        if !keep {
            remove_link(path, info)?;
            removed.push(path.strip_prefix(root).unwrap().to_owned());
        }
        if kind.is_file() {
            let info = files::link_info(path)?;
            let links = info.nlink();
            if links > 1 {
                let file = shared.entry((info.dev(), info.ino())).or_default();
                file.0 = links;
                file.1.push(path.to_owned());
            }
        }
        #[cfg(unix)]
        if kind.is_file() {
            use std::os::unix::fs::PermissionsExt;
            let mode = info.permissions().mode() & 0o7777;
            if mode & 0o7000 != 0 {
                fs::set_permissions(path, fs::Permissions::from_mode(mode & 0o777))?;
            }
        }
        Ok(())
    })?;
    // The other names are elsewhere.
    for (links, paths) in shared.into_values() {
        if links > paths.len() as u64 {
            for path in paths {
                fs::remove_file(&path)?;
                removed.push(path.strip_prefix(root).unwrap().to_owned());
            }
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_may_go_up_only_inside_the_folder() {
        for (target, depth, inside) in [
            ("file", 0, true),
            ("./a/b", 0, true),
            ("..", 0, false),
            ("../file", 0, false),
            ("../file", 1, true),
            ("../../file", 1, false),
            ("../../a/b", 2, true),
            // The name can be a link to the root.
            ("a/../file", 3, false),
            ("/etc/passwd", 9, false),
        ] {
            assert_eq!(stays_inside(Path::new(target), depth), inside, "{target}");
        }
        #[cfg(windows)]
        for target in [
            r"C:\\file",
            r"\\?\C:\file",
            r"\\server\share",
            r"\file",
            "C:file",
        ] {
            assert!(!stays_inside(Path::new(target), 9), "{target}");
        }
    }

    #[test]
    fn unpacked_links_stay_only_if_they_lead_inside() {
        let dir = files::tempdir().unwrap();
        let root = dir.path().join("root");
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::write(root.join("file"), "kept").unwrap();
        for (target, name) in [
            ("../../file", "a/b/up"),
            ("file", "beside"),
            ("../../../file", "a/b/out"),
            ("missing/../..", "tricky"),
        ] {
            files::symlink(target, root.join(name)).unwrap();
        }
        files::symlink(dir.path(), root.join("a/absolute")).unwrap();
        fs::write(dir.path().join("secret"), "").unwrap();
        fs::hard_link(dir.path().join("secret"), root.join("same")).unwrap();
        fs::hard_link(root.join("file"), root.join("a/same")).unwrap();
        let mut removed = tidy(&root).unwrap();
        removed.sort();
        assert_eq!(
            removed,
            ["a/absolute", "a/b/out", "same", "tricky"].map(PathBuf::from)
        );
        assert!(root.join("a/same").exists() && dir.path().join("secret").exists());
        assert!(root.join("a/b/up").is_symlink() && root.join("beside").is_symlink());
        assert_eq!(
            fs::read_to_string(dir.path().join("root/file")).unwrap(),
            "kept"
        );
    }

    #[cfg(unix)]
    #[test]
    fn special_files_and_rights_go_and_locked_folders_do_not_stay() {
        use std::os::unix::{fs::PermissionsExt, net::UnixListener};
        let dir = files::tempdir().unwrap();
        let staging = Staging::new(dir.path()).unwrap();
        let root = staging.contents();
        let program = root.join("program");
        fs::write(&program, "").unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o6755)).unwrap();
        let _socket = UnixListener::bind(root.join("socket")).unwrap();
        assert_eq!(tidy(&root).unwrap(), [PathBuf::from("socket")]);
        let mode = program.metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o7777, 0o755);
        fs::create_dir_all(root.join("locked/inner")).unwrap();
        files::symlink(dir.path(), root.join("locked/back")).unwrap();
        let kept = dir.path().join("kept");
        fs::write(&kept, "").unwrap();
        for name in ["locked/inner", "locked"] {
            fs::set_permissions(root.join(name), fs::Permissions::from_mode(0o0)).unwrap();
        }
        drop(staging);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        assert!(kept.exists());
    }
}
