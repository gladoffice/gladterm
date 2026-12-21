//! Git's NUL-delimited paths are relative to the worktree, even for nested roots.
use super::{check_filters, git, run_bytes};
use std::{
    collections::HashMap,
    ffi::OsStr,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

#[derive(Debug, Default, PartialEq, Eq)]
pub(in crate::views) struct Marks {
    pub added: bool,
    pub modified: bool,
    pub deleted: usize,
    pub conflict: bool,
}

#[derive(Default)]
pub(in crate::views) struct Snapshot {
    pub paths: HashMap<PathBuf, Marks>,
    pub watch: Option<PathBuf>,
}

pub(in crate::views) fn load(root: &Path) -> Option<Snapshot> {
    // Don't spawn Git when browsing outside a working tree.
    let (top, metadata) = root
        .ancestors()
        .find_map(|dir| dir.join(".git").symlink_metadata().ok().map(|m| (dir, m)))?;
    if !(metadata.is_dir() || metadata.is_file()) {
        return None;
    }
    check_filters(&mut git(root)).ok()?;
    let (bytes, truncated) = run_bytes(
        git(root).args([
            "status",
            "--porcelain=v1",
            "-z",
            "--ignore-submodules=all",
            "--untracked-files=all",
            "--",
            ".",
        ]),
        false,
    )
    .ok()?;
    if truncated {
        return None;
    }
    Some(Snapshot {
        paths: parse(&bytes, top, root)?,
        watch: metadata.is_dir().then(|| top.join(".git")),
    })
}

fn parse(bytes: &[u8], top: &Path, root: &Path) -> Option<HashMap<PathBuf, Marks>> {
    let mut paths = HashMap::<PathBuf, Marks>::new();
    let mut entries = bytes.split(|&b| b == 0);
    while let Some(record) = entries.next() {
        if record.is_empty() {
            break;
        }
        let [x, y, b' ', name @ ..] = record else {
            return None;
        };
        let xy = [*x, *y];
        if xy.contains(&b'R') || xy.contains(&b'C') {
            // -z writes the new path first, followed by the old one.
            entries.next()?;
        }
        let file = top.join(OsStr::from_bytes(name));
        let conflict = xy.contains(&b'U') || matches!(&xy, b"DD" | b"AA");
        let deleted = !conflict && xy.contains(&b'D');
        let added = matches!(x, b'?' | b'A' | b'C');
        for path in file.ancestors().skip(usize::from(deleted)) {
            if !path.starts_with(root) || (path == root && !deleted) {
                break;
            }
            let mark = paths.entry(path.to_owned()).or_default();
            if conflict {
                mark.conflict = true;
            } else if deleted {
                mark.deleted += 1;
            } else if added {
                mark.added = true;
            } else {
                mark.modified = true;
            }
        }
    }
    Some(paths)
}
