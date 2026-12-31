//! A private folder beside the destination. Nothing leaves it before it is
//! complete and checked.
#[cfg(unix)]
use super::raw;
use super::{Ignored, walk};
use crate::platform::files::{self, MetadataExt as _};
use std::{
    collections::{HashMap, HashSet},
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

/// Let this user read and change every folder. Returns whether a name inside is
/// not UTF-8.
#[cfg(unix)]
pub fn unlock(root: &Path) -> io::Result<bool> {
    use std::os::unix::fs::PermissionsExt;
    let mut other = false;
    walk(root, |path, info, _| {
        let mode = info.permissions().mode();
        if info.is_dir() && mode & 0o700 != 0o700 {
            fs::set_permissions(path, fs::Permissions::from_mode(mode | 0o700))?;
        }
        let name = path.file_name().unwrap_or_default();
        other |= str::from_utf8(&raw(name.as_encoded_bytes())).is_err();
        Ok(true)
    })?;
    Ok(other)
}

#[cfg(windows)]
pub fn unlock(_: &Path) -> io::Result<bool> {
    Ok(false)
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

/// Make these links in place of the empty files that 7-Zip left. Returns the
/// names of the new links and of those that lead outside or to an impossible
/// name, or None if a file is not there or has other names.
pub fn make_links(
    root: &Path,
    mut links: Ignored,
) -> io::Result<Option<(Vec<PathBuf>, Vec<PathBuf>)>> {
    let (mut made, mut outside, mut waiting) = (Vec::new(), Vec::new(), HashMap::new());
    walk(root, |path, info, depth| {
        let name = path.strip_prefix(root).unwrap();
        if info.is_file()
            && info.len() == 0
            && links.contains_key(name)
            && files::link_info(path)?.nlink() == 1
            && let Some(target) = links.remove(name)
        {
            // Windows could look for others on the network.
            if let Some(target) = target.filter(|target| stays_inside(target, depth)) {
                waiting.insert(name.to_owned(), target);
            } else {
                fs::remove_file(path)?;
                outside.push(name.to_owned());
            }
        }
        Ok(true)
    })?;
    if !links.is_empty() {
        return Ok(None);
    }
    let real = files::canonicalize(root)?;
    while !waiting.is_empty() {
        // Windows needs to know what a link leads to, so its target comes first.
        let ready = |(name, target): &(&PathBuf, &PathBuf)| {
            files::canonicalize(&root.join(name).parent().unwrap().join(target)).is_ok_and(|path| {
                path.strip_prefix(&real)
                    .is_ok_and(|name| !waiting.contains_key(name))
            })
        };
        let mut next: Vec<_> = waiting
            .iter()
            .filter(ready)
            .map(|(n, _)| n.clone())
            .collect();
        if next.is_empty() {
            // The others lead to nothing or in a circle.
            next.extend(waiting.keys().cloned());
        }
        for name in next {
            let path = root.join(&name);
            fs::remove_file(&path)?;
            match files::symlink(waiting.remove(&name).unwrap(), path) {
                Ok(()) => made.push(name),
                // The system does not allow this target.
                Err(e) if e.kind() == io::ErrorKind::InvalidFilename => outside.push(name),
                Err(e) => return Err(e),
            }
        }
    }
    Ok(Some((made, outside)))
}

/// Remove those of these links that lead to nothing. 7-Zip hides that a target
/// was absolute. Removing one can leave another without a target.
pub fn remove_dangling(root: &Path, links: &[PathBuf]) -> io::Result<Vec<PathBuf>> {
    let mut removed = Vec::new();
    for name in links {
        let path = root.join(name);
        if let Ok(target) = fs::read_link(&path)
            && path
                .parent()
                .unwrap()
                .join(target)
                .symlink_metadata()
                .is_err()
        {
            remove_link(&path, &path.symlink_metadata()?)?;
            removed.push(name.clone());
        }
    }
    Ok(removed)
}

/// Remove links whose way leads to nothing here but to an entry of `older`, the
/// folder where all this goes, and the links to those.
pub fn remove_links_to(root: &Path, older: &Path) -> io::Result<HashSet<PathBuf>> {
    let real = files::canonicalize(root)?;
    let mut removed = HashSet::new();
    loop {
        let before = removed.len();
        walk(root, |path, info, _| {
            if info.is_symlink()
                && let Some(missing) = missing(path)?
                && let Ok(name) = missing.strip_prefix(&real)
                && (removed.contains(name)
                    || name.components().count() == 1
                        && older.join(name).symlink_metadata().is_ok())
            {
                remove_link(path, info)?;
                removed.insert(path.strip_prefix(root).unwrap().to_owned());
            }
            Ok(true)
        })?;
        if removed.len() == before {
            return Ok(removed);
        }
    }
}

/// The first place on the way of a link where nothing is. Another link on the way
/// that leads to nothing has a place of its own.
fn missing(link: &Path) -> io::Result<Option<PathBuf>> {
    let mut at = link.parent().unwrap().to_owned();
    for part in fs::read_link(link)?.components() {
        let Ok(folder) = files::canonicalize(&at) else {
            return Ok(None);
        };
        // Windows does not understand `..` in such a path.
        at = match part {
            Component::CurDir => folder,
            Component::ParentDir => folder.parent().unwrap_or(&folder).to_owned(),
            part => folder.join(part),
        };
        if at.symlink_metadata().is_err() {
            return Ok(Some(at));
        }
    }
    Ok(None)
}

/// What an archive contains but its folder does not.
#[derive(Debug, Default, PartialEq)]
pub struct LeftOut {
    /// Links that lead out of the folder, and devices.
    pub outside: Vec<PathBuf>,
    /// Names that Windows does not allow.
    pub names: Vec<PathBuf>,
}

impl LeftOut {
    pub fn all(&self) -> impl Iterator<Item = &PathBuf> {
        self.outside.iter().chain(&self.names)
    }
}

/// Remove links that lead out of the folder, devices and the like, names that
/// Windows cannot handle, and special rights of programs.
pub fn tidy(root: &Path) -> io::Result<LeftOut> {
    let mut removed = LeftOut::default();
    // Names of files that have several, by file.
    let mut shared = HashMap::<_, (u64, Vec<PathBuf>)>::new();
    walk(root, |path, info, depth| {
        let kind = info.file_type();
        if path != root && files::special(path.file_name().unwrap()) {
            if kind.is_dir() {
                fs::remove_dir_all(path)?;
            } else {
                remove_link(path, info)?;
            }
            removed
                .names
                .push(path.strip_prefix(root).unwrap().to_owned());
            return Ok(false);
        }
        let keep = if kind.is_symlink() {
            stays_inside(&fs::read_link(path)?, depth)
        } else {
            kind.is_dir() || kind.is_file()
        };
        if !keep {
            remove_link(path, info)?;
            removed
                .outside
                .push(path.strip_prefix(root).unwrap().to_owned());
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
        Ok(true)
    })?;
    // The other names are elsewhere.
    for (links, paths) in shared.into_values() {
        if links > paths.len() as u64 {
            for path in paths {
                fs::remove_file(&path)?;
                removed
                    .outside
                    .push(path.strip_prefix(root).unwrap().to_owned());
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
        let mut removed = tidy(&root).unwrap().outside;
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

    #[test]
    fn only_empty_files_go_in_place_of_links() {
        let dir = files::tempdir().unwrap();
        let root = dir.path().join("root");
        fs::create_dir_all(root.join("a")).unwrap();
        fs::write(root.join("a/link"), "").unwrap();
        fs::write(root.join("full"), "text").unwrap();
        fs::write(dir.path().join("outside"), "").unwrap();
        files::symlink("a", root.join("b")).unwrap();
        fs::write(root.join("two"), "").unwrap();
        fs::hard_link(root.join("two"), root.join("names")).unwrap();
        for name in ["full", "b/link", "../outside", "missing", "two"] {
            let links = Ignored::from([(name.into(), Some("a".into()))]);
            assert!(make_links(&root, links).unwrap().is_none(), "{name}");
        }
        assert!(root.join("a/link").exists() && root.join("full").exists());
        assert!(dir.path().join("outside").exists());
        fs::write(root.join("a/made"), "").unwrap();
        let links = Ignored::from([
            ("a/link".into(), None),
            ("a/made".into(), Some("../full".into())),
            ("a/out".into(), Some("../../outside".into())),
            // Circles end.
            ("a/x".into(), Some("y".into())),
            ("a/y".into(), Some("x".into())),
        ]);
        for name in ["out", "x", "y"] {
            fs::write(root.join("a").join(name), "").unwrap();
        }
        let (made, mut outside) = make_links(&root, links).unwrap().unwrap();
        outside.sort();
        assert_eq!(made.len(), 3);
        assert_eq!(outside, ["a/link", "a/out"].map(PathBuf::from));
        assert!(!root.join("a/link").exists());
        assert_eq!(fs::read_to_string(root.join("a/made")).unwrap(), "text");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_with_an_impossible_target_is_left_out() {
        let dir = files::tempdir().unwrap();
        let mut links = Ignored::new();
        for (name, target) in [("long", "x".repeat(5000)), ("fine", "x".into())] {
            fs::write(dir.path().join(name), "").unwrap();
            links.insert(name.into(), Some(target.into()));
        }
        let (made, outside) = make_links(dir.path(), links).unwrap().unwrap();
        assert_eq!(made, [PathBuf::from("fine")]);
        assert_eq!(outside, [PathBuf::from("long")]);
        assert!(!dir.path().join("long").is_symlink());
    }

    #[test]
    fn links_come_after_their_targets() {
        let dir = files::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("d")).unwrap();
        fs::write(root.join("d/file"), "text").unwrap();
        let names = ["a", "b", "c", "d"];
        let links = names.windows(2).map(|pair| {
            fs::write(root.join(pair[0]), "").unwrap();
            (pair[0].into(), Some(pair[1].into()))
        });
        let (made, _) = make_links(root, links.collect()).unwrap().unwrap();
        assert_eq!(made, ["c", "b", "a"].map(PathBuf::from));
        assert_eq!(fs::read_to_string(root.join("a/file")).unwrap(), "text");
    }

    #[cfg(windows)]
    #[test]
    fn names_that_explorer_cannot_handle_go() {
        let dir = files::tempdir().unwrap();
        let mut root = std::ffi::OsString::from(r"\\?\");
        root.push(std::path::absolute(dir.path()).unwrap());
        let root = PathBuf::from(root);
        for folder in ["fine", "bad ", r"bad \inner"] {
            fs::create_dir(root.join(folder)).unwrap();
        }
        for file in ["CON", r"fine\end.", r"fine\kept", r"bad \inner\x"] {
            fs::write(root.join(file), "").unwrap();
        }
        let LeftOut { outside, mut names } = tidy(&root).unwrap();
        assert!(outside.is_empty());
        names.sort();
        assert_eq!(names, ["CON", "bad ", r"fine\end."].map(PathBuf::from));
        assert!(root.join(r"fine\kept").exists());
    }

    #[cfg(unix)]
    #[test]
    fn special_files_and_rights_go_and_locked_folders_do_not_stay() {
        use std::os::unix::{fs::PermissionsExt, net::UnixListener};
        // The path of a socket must be short.
        let dir = tempfile::tempdir_in("/tmp").unwrap();
        let staging = Staging::new(dir.path()).unwrap();
        let root = staging.contents();
        let program = root.join("program");
        fs::write(&program, "").unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o6755)).unwrap();
        let _socket = UnixListener::bind(root.join("socket")).unwrap();
        assert_eq!(tidy(&root).unwrap().outside, [PathBuf::from("socket")]);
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
