//! Git's NUL-delimited paths are relative to the worktree, even for nested roots.
use super::{check_filters, git, run_bytes, run_output};
use crate::platform::files;
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::views) struct Marks {
    pub added: bool,
    pub modified: bool,
    pub deleted: usize,
    pub conflict: bool,
}

#[derive(Default)]
pub(in crate::views) struct Snapshot {
    pub paths: HashMap<PathBuf, Marks>,
    pub repo: PathBuf,
    pub branch: String,
    pub watch: Option<PathBuf>,
}

// Automatic queries skip the user's configuration. Pass only the ignore file,
// unless the repository selects its own.
fn global_excludes(root: &Path) -> Option<OsString> {
    let path = ignore::gitignore::gitconfig_excludes_path().filter(|path| path.is_file())?;
    let mut query = git(root);
    query.args(["config", "--get", "core.excludesFile"]);
    let (own, _) = run_output(&mut query, true).ok()?;
    own.is_empty().then(|| {
        let mut setting = OsString::from("core.excludesFile=");
        setting.push(path);
        setting
    })
}

// A linked worktree has a file that names its administrative directory.
fn admin(top: &Path) -> Option<PathBuf> {
    let path = top.join(".git");
    if path.is_dir() {
        return Some(path);
    }
    let link = fs::read_to_string(path).ok()?;
    Some(top.join(link.strip_prefix("gitdir:")?.trim()))
}

pub(in crate::views) fn load(root: &Path) -> Option<Snapshot> {
    query(root, OsStr::new("."))
}

/// The changes of one file. Git looks at nothing else in its folder.
pub(in crate::views) fn of(file: &Path) -> Option<Marks> {
    let mut scope = OsString::from(":(literal)");
    scope.push(file.file_name()?);
    query(file.parent()?, &scope)?.paths.remove(file)
}

fn query(root: &Path, scope: &OsStr) -> Option<Snapshot> {
    // Don't spawn Git when browsing outside a working tree.
    let (top, metadata) = root
        .ancestors()
        .find_map(|dir| dir.join(".git").symlink_metadata().ok().map(|m| (dir, m)))?;
    if !(metadata.is_dir() || metadata.is_file()) {
        return None;
    }
    check_filters(&mut git(root)).ok()?;
    let mut cmd = git(root);
    if let Some(setting) = global_excludes(root) {
        cmd.arg("-c").arg(setting);
    }
    let (bytes, truncated) = run_bytes(
        cmd.args([
            "status",
            "--porcelain=v1",
            "--branch",
            "--no-ahead-behind",
            "-z",
            "--ignore-submodules=all",
            "--untracked-files=all",
            "--",
        ])
        .arg(scope),
        false,
    )
    .ok()?;
    if truncated {
        return None;
    }
    let (branch, records) = head(&bytes)?;
    Some(Snapshot {
        paths: parse(records, top, root)?,
        repo: top.to_owned(),
        branch,
        watch: admin(top),
    })
}

/// The branch comes first, as "## main...origin/main", and names it like the
/// second format of Git does.
fn head(bytes: &[u8]) -> Option<(String, &[u8])> {
    let end = bytes.iter().position(|&b| b == 0)?;
    let line = String::from_utf8_lossy(bytes[..end].strip_prefix(b"## ")?);
    let name = line.strip_prefix("No commits yet on ").unwrap_or(&line);
    let branch = if name == "HEAD (no branch)" {
        "(detached)"
    } else {
        // Two dots never occur in the name of a branch.
        name.split_once("...").map_or(name, |(branch, _)| branch)
    };
    Some((branch.to_owned(), &bytes[end + 1..]))
}

#[test]
fn the_status_names_the_branch_like_source_control() {
    for (line, branch) in [
        ("main", "main"),
        ("feature/x...origin/feature/x [gone]", "feature/x"),
        ("No commits yet on main...origin/main", "main"),
        ("HEAD (no branch)", "(detached)"),
    ] {
        let bytes = format!("## {line}\0 M a.txt\0");
        assert_eq!(
            head(bytes.as_bytes()).unwrap(),
            (branch.into(), &b" M a.txt\0"[..])
        );
    }
    assert!(head(b" M a.txt\0").is_none());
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
        let file = {
            let file = top.join(files::os_str(name).ok()?);
            // Git writes slashes on Windows too.
            if cfg!(windows) {
                file.components().collect()
            } else {
                file
            }
        };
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
