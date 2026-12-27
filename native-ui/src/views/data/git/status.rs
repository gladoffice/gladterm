//! Git's NUL-delimited paths are relative to the worktree, even for nested roots.
use super::{check_filters, git, run_bytes, run_limited, run_output};
use crate::platform::files;
use std::{
    collections::{HashMap, HashSet},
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

/// The folder that holds what linked worktrees share.
fn common(admin: PathBuf) -> PathBuf {
    let shared = fs::read_to_string(admin.join("commondir"));
    let shared = shared.and_then(|path| files::canonicalize(&admin.join(path.trim())));
    shared.unwrap_or(admin)
}

/// Files with ignore rules for the whole worktree, the strongest first.
pub(in crate::views) fn excludes(top: &Path) -> Vec<PathBuf> {
    let Some(common) = admin(top).map(common) else {
        return Vec::new();
    };
    // Start Git only if the repository can name a file of its own.
    let config = fs::read(common.join("config")).unwrap_or_default();
    let config = String::from_utf8_lossy(&config).to_lowercase();
    let own = ["excludesfile", "include", "worktreeconfig"]
        .iter()
        .any(|name| config.contains(name))
        .then(|| {
            let mut query = git(top);
            query.args(["config", "-z", "--path", "--get", "core.excludesFile"]);
            let (path, _) = run_bytes(&mut query, true).ok()?;
            let path = path.strip_suffix(b"\0")?;
            Some(top.join(files::os_str(path).ok()?))
        })
        .flatten();
    let global = own.or_else(ignore::gitignore::gitconfig_excludes_path);
    let private = common.join("info/exclude");
    [private].into_iter().chain(global).collect()
}

/// Folders of the repository where its index and private rules change.
pub(in crate::views) fn rule_folders(top: &Path) -> impl Iterator<Item = PathBuf> {
    let admin = admin(top);
    let rules = admin.clone().map(|admin| common(admin).join("info"));
    admin.into_iter().chain(rules)
}

/// The tracked files at or below these paths, with all folders above them.
/// Git reads only its index for this. Empty if it fails.
pub(in crate::views) fn tracked(top: &Path, paths: &[&Path]) -> HashSet<PathBuf> {
    // Enough for a million files. A longer answer helps nobody.
    const LIMIT: usize = 64 * 1024 * 1024;
    let mut found = HashSet::new();
    // A command line has a limited length, on Windows 32,767 characters.
    for paths in paths.chunks(100) {
        let mut cmd = git(top);
        cmd.args(["ls-files", "-z", "--"]);
        for path in paths {
            let path = path.strip_prefix(top).unwrap_or(path);
            let whole = path.as_os_str().is_empty();
            cmd.arg(if whole { Path::new(".") } else { path });
        }
        let Ok((list, false)) = run_limited(&mut cmd, false, LIMIT) else {
            continue;
        };
        for name in list.split(|&b| b == 0).filter(|name| !name.is_empty()) {
            let Some(file) = file(top, name) else {
                continue;
            };
            for path in file.ancestors().take_while(|path| path.starts_with(top)) {
                if !found.insert(path.to_owned()) {
                    break;
                }
            }
        }
    }
    found
}

/// Whether a worktree starts at this folder. None without any `.git` in it.
pub(in crate::views) fn starts(folder: &Path) -> Option<bool> {
    let found = folder.join(".git").symlink_metadata().ok()?;
    Some(found.is_dir() || found.is_file())
}

/// The worktree of a folder, without starting Git.
pub(in crate::views) fn top(root: &Path) -> Option<&Path> {
    let mut found = root.ancestors().filter_map(|dir| Some((dir, starts(dir)?)));
    found.next().filter(|(_, valid)| *valid).map(|(dir, _)| dir)
}

pub(in crate::views) fn load_in(top: &Path, root: &Path) -> Option<Snapshot> {
    query(top, root, OsStr::new("."))
}

#[cfg(test)]
pub(in crate::views) fn load(root: &Path) -> Option<Snapshot> {
    load_in(top(root)?, root)
}

/// The changes of one file. Git looks at nothing else in its folder.
pub(in crate::views) fn of(file: &Path) -> Option<Marks> {
    // `git` takes every path as it is written.
    let folder = file.parent()?;
    query(top(folder)?, folder, file.file_name()?)?
        .paths
        .remove(file)
}

fn query(top: &Path, root: &Path, scope: &OsStr) -> Option<Snapshot> {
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

fn file(top: &Path, name: &[u8]) -> Option<PathBuf> {
    let file = top.join(files::os_str(name).ok()?);
    // Git writes slashes on Windows too.
    Some(if cfg!(windows) {
        file.components().collect()
    } else {
        file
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
        let file = file(top, name)?;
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
