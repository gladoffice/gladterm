//! An explicit Git index workflow. Commands operate on one literal path or
//! the reviewed index, never on a directory selected by the file browser.
use super::{Document, check_filters, git, git_base, patch_document, run, run_output, tr};
use std::{
    fs,
    io::{Seek, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::SystemTime,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Conflicts,
    Staged,
    Changes,
    Untracked,
}

#[derive(Debug)]
pub struct Item {
    pub group: Group,
    pub status: char,
    pub path: String,
    stamp: Option<(SystemTime, u64)>,
}

pub struct Repo {
    pub root: PathBuf,
    pub branch: String,
    pub items: Vec<Item>,
    dir: PathBuf,
    snapshot: String,
}

pub enum Action {
    Toggle(usize),
    Commit(String),
}

fn unsupported() -> String {
    tr("Use Git in the terminal for this repository.").into()
}

fn changed() -> String {
    tr("The repository changed. Refresh and review your changes.").into()
}

// Respect the user's author, ignore rules and line ending settings. The
// history viewer deliberately doesn't need these, so opt in here only.
fn config(mut cmd: Command) -> Command {
    cmd.env_remove("GIT_CONFIG_GLOBAL")
        .env_remove("GIT_CONFIG_NOSYSTEM");
    for key in ["HOME", "XDG_CONFIG_HOME"] {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
    cmd
}

fn command(root: &Path) -> Command {
    config(git(root))
}

fn read(cmd: &mut Command) -> Result<String, String> {
    let (output, truncated) = run(cmd)?;
    if truncated {
        return Err(tr("Git returned too many changes. Use Git in the terminal.").into());
    }
    if output.contains(char::REPLACEMENT_CHARACTER) {
        return Err(unsupported());
    }
    Ok(output)
}

fn stamp(path: &Path) -> Result<Option<(SystemTime, u64)>, String> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() || m.is_symlink() => {
            Ok(Some((m.modified().map_err(|_| changed())?, m.len())))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        _ => Err(unsupported()),
    }
}

fn location(folder: &Path) -> Result<(PathBuf, PathBuf), String> {
    let location =
        read(command(folder).args(["rev-parse", "--show-toplevel", "--absolute-git-dir"]))?;
    let mut paths = location.lines().map(PathBuf::from);
    let (Some(root), Some(dir), None) = (paths.next(), paths.next(), paths.next()) else {
        return Err(unsupported());
    };
    if !root.is_absolute()
        || !dir.is_absolute()
        || !folder
            .canonicalize()
            .is_ok_and(|path| path.starts_with(&root))
    {
        return Err(unsupported());
    }
    Ok((root, dir))
}

fn status(root: &Path) -> Result<String, String> {
    check_filters(&mut command(root))?;
    read(command(root).args([
        "status",
        "--porcelain=v2",
        "--branch",
        "-z",
        "--untracked-files=all",
        "--no-renames",
        "--ignore-submodules=dirty",
    ]))
}

impl Repo {
    pub fn load(folder: &Path) -> Result<Self, String> {
        let (root, dir) = location(folder)?;
        let snapshot = status(&root)?;
        let mut items = Vec::new();
        let mut branch = String::new();
        for row in snapshot.split_terminator('\0') {
            if let Some(name) = row.strip_prefix("# branch.head ") {
                branch = name.to_owned();
                continue;
            }
            if row.starts_with("# ") {
                continue;
            }
            let mut add = |group, status, path: &str| -> Result<(), String> {
                if path.is_empty()
                    || path.chars().any(char::is_control)
                    || !Path::new(path)
                        .components()
                        .all(|c| matches!(c, std::path::Component::Normal(_)))
                {
                    return Err(unsupported());
                }
                let stamp = if matches!(group, Group::Changes | Group::Untracked) {
                    stamp(&root.join(path))?
                } else {
                    None
                };
                items.push(Item {
                    group,
                    status,
                    path: path.into(),
                    stamp,
                });
                Ok(())
            };
            if let Some(path) = row.strip_prefix("? ") {
                add(Group::Untracked, '?', path)?;
            } else if row.starts_with("u ") {
                add(
                    Group::Conflicts,
                    'U',
                    row.splitn(11, ' ').nth(10).ok_or_else(unsupported)?,
                )?;
            } else if row.starts_with("1 ") {
                // -z plus splitn preserves leading spaces, quotes and pathspec characters.
                let mut parts = row.splitn(9, ' ').skip(1);
                let mut xy = parts.next().ok_or_else(unsupported)?.chars();
                if parts.next() != Some("N...") {
                    return Err(unsupported());
                }
                let path = parts.nth(5).ok_or_else(unsupported)?;
                for group in [Group::Staged, Group::Changes] {
                    let status = xy.next().ok_or_else(unsupported)?;
                    if status != '.' {
                        add(group, status, path)?;
                    }
                }
            } else {
                return Err(unsupported());
            }
        }
        items.sort_by_key(|item| item.group);
        Ok(Self {
            root,
            dir,
            branch,
            items,
            snapshot,
        })
    }

    fn review(&self, item: Option<&Item>) -> Result<(), String> {
        // Recheck the index IDs and branch without restatting every untracked file.
        let (root, dir) = location(&self.root)?;
        if self.root != root || self.dir != dir || self.snapshot != status(&root)? {
            return Err(changed());
        }
        if let Some(item) = item
            && matches!(item.group, Group::Changes | Group::Untracked)
            && stamp(&self.root.join(&item.path))? != item.stamp
        {
            return Err(changed());
        }
        Ok(())
    }

    pub fn patch(&self, index: usize) -> Result<Document, String> {
        let item = &self.items[index];
        self.review(Some(item))?;
        let mut cmd = command(&self.root);
        cmd.arg("diff");
        let untracked = item.group == Group::Untracked;
        match item.group {
            Group::Staged => {
                cmd.arg("--cached");
            }
            Group::Untracked => {
                cmd.arg("--no-index");
            }
            Group::Changes => {}
            Group::Conflicts => return Err(unsupported()),
        }
        cmd.args([
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--raw",
            "-z",
            "--patch",
            "--no-renames",
            "--",
        ]);
        if untracked {
            cmd.arg(crate::platform::process::NULL_DEVICE);
        }
        let (text, truncated) = run_output(cmd.arg(&item.path), untracked)?;
        Ok(patch_document(&self.root, &text, truncated, false))
    }

    fn check_commit(&self) -> Result<(), String> {
        // Never bypass signing, user hooks, or an ongoing sequencer operation.
        let setting = |args: &[&str]| {
            let (value, truncated) = run_output(config(git_base(&self.root)).args(args), true)?;
            if truncated {
                return Err(unsupported());
            }
            Ok(value)
        };
        if !setting(&["config", "--get", "core.hooksPath"])?.is_empty()
            || setting(&["config", "--bool", "--get", "commit.gpgSign"])?.trim_end() == "true"
        {
            return Err(unsupported());
        }
        if [
            "MERGE_HEAD",
            "CHERRY_PICK_HEAD",
            "REVERT_HEAD",
            "rebase-merge",
            "rebase-apply",
            "sequencer",
        ]
        .iter()
        .any(|name| self.dir.join(name).exists())
        {
            return Err(unsupported());
        }
        let common = read(command(&self.root).args([
            "rev-parse",
            "--path-format=absolute",
            "--git-common-dir",
        ]))?;
        let hooks = Path::new(common.trim_end_matches('\n')).join("hooks");
        if [
            "pre-commit",
            "prepare-commit-msg",
            "commit-msg",
            "post-commit",
            "reference-transaction",
        ]
        .iter()
        .any(|name| hooks.join(name).exists())
        {
            return Err(unsupported());
        }
        Ok(())
    }

    pub fn apply(&self, action: &Action) -> Result<(), String> {
        if self.items.iter().any(|i| i.group == Group::Conflicts) {
            return Err(unsupported());
        }
        let mut cmd = command(&self.root);
        cmd.args(["-c", "maintenance.auto=false", "-c", "gc.auto=0"]);
        match action {
            Action::Toggle(index) => {
                let item = &self.items[*index];
                self.review(Some(item))?;
                if item.group != Group::Staged {
                    cmd.arg("add");
                } else if self.snapshot.starts_with("# branch.oid (initial)\0") {
                    cmd.args(["rm", "--cached", "--quiet"]);
                } else {
                    cmd.args(["restore", "--staged"]);
                }
                cmd.arg("--").arg(&item.path);
            }
            Action::Commit(message) => {
                if message.trim().is_empty() {
                    return Err(tr("Enter a commit message.").into());
                }
                self.check_commit()?;
                self.review(None)?;
                // Avoid exposing the commit message in the process list.
                let mut file = tempfile::tempfile().map_err(|e| e.to_string())?;
                file.write_all(message.as_bytes())
                    .and_then(|_| file.rewind())
                    .map_err(|e| e.to_string())?;
                cmd.args([
                    "-c",
                    "user.useConfigOnly=true",
                    "commit",
                    "--no-gpg-sign",
                    "--quiet",
                    "-F",
                    "-",
                ])
                .stdin(Stdio::from(file));
            }
        }
        // Never kill a write halfway through replacing the index to meet a
        // preview deadline. This runs on a background executor.
        let result = cmd.output().map_err(|e| e.to_string())?;
        if !result.status.success() {
            let reason = if result.stderr.is_empty() {
                &result.stdout
            } else {
                &result.stderr
            };
            return Err(String::from_utf8_lossy(reason).trim().to_owned());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::{TempDir, tempdir};

    fn git_at(root: &Path, args: &[&str]) -> String {
        read(git(root).args(args)).unwrap()
    }

    fn repository() -> TempDir {
        let dir = tempdir().unwrap();
        git_at(dir.path(), &["init", "-qb", "main"]);
        git_at(dir.path(), &["config", "user.name", "Test"]);
        git_at(dir.path(), &["config", "user.email", "test@example.org"]);
        dir
    }

    fn find(repo: &Repo, group: Group, path: &str) -> usize {
        repo.items
            .iter()
            .position(|i| i.group == group && i.path == path)
            .unwrap()
    }

    fn added(repo: &Repo, index: usize) -> String {
        repo.patch(index)
            .unwrap()
            .rows
            .into_iter()
            .find(|r| r.text.starts_with('+') && !r.text.starts_with("+++"))
            .unwrap()
            .text
    }

    #[test]
    fn inspect_stage_unstage_and_commit_only_the_index_from_a_subfolder() {
        let dir = repository();
        let root = dir.path();
        let sub = root.join("src");
        fs::create_dir(&sub).unwrap();
        fs::write(root.join(":(glob)*"), "first\n").unwrap();
        fs::write(sub.join("untouched"), "untracked\n").unwrap();
        let path = ":(glob)*";
        let repo = Repo::load(&sub).unwrap();
        assert_eq!(repo.branch, "main");
        let index = find(&repo, Group::Untracked, path);
        assert_eq!(added(&repo, index), "+first");
        repo.apply(&Action::Toggle(index)).unwrap();
        let repo = Repo::load(&sub).unwrap();
        let staged = find(&repo, Group::Staged, path);
        assert_eq!(added(&repo, staged), "+first");
        repo.apply(&Action::Toggle(staged)).unwrap();
        assert!(git_at(root, &["ls-files"]).is_empty());
        assert_eq!(fs::read_to_string(root.join(path)).unwrap(), "first\n");
        let repo = Repo::load(&sub).unwrap();
        repo.apply(&Action::Toggle(find(&repo, Group::Untracked, path)))
            .unwrap();
        fs::write(root.join(path), "second\n").unwrap();
        let repo = Repo::load(&sub).unwrap();
        assert_eq!(added(&repo, find(&repo, Group::Staged, path)), "+first");
        assert_eq!(added(&repo, find(&repo, Group::Changes, path)), "+second");
        assert!(repo.apply(&Action::Commit("  ".into())).is_err());
        repo.apply(&Action::Commit("Initial message".into()))
            .unwrap();
        assert_eq!(
            git_at(root, &["log", "-1", "--format=%s"]),
            "Initial message\n"
        );
        assert_eq!(git_at(root, &["ls-files"]), ":(glob)*\n");
        assert_eq!(git_at(root, &["show", "HEAD::(glob)*"]), "first\n");
        assert_eq!(fs::read_to_string(root.join(path)).unwrap(), "second\n");
        let repo = Repo::load(root).unwrap();
        repo.apply(&Action::Toggle(find(&repo, Group::Changes, path)))
            .unwrap();
        let repo = Repo::load(root).unwrap();
        repo.apply(&Action::Toggle(find(&repo, Group::Staged, path)))
            .unwrap();
        assert!(git_at(root, &["diff", "--cached"]).is_empty());
        assert_eq!(fs::read_to_string(root.join(path)).unwrap(), "second\n");
    }

    #[test]
    fn reject_changed_file_index_and_hooks_without_discarding_changes() {
        let dir = repository();
        let root = dir.path();
        fs::write(root.join("tracked"), "draft").unwrap();
        let repo = Repo::load(root).unwrap();
        fs::write(root.join("tracked"), "new draft").unwrap();
        assert!(repo.apply(&Action::Toggle(0)).is_err());
        assert!(git_at(root, &["ls-files"]).is_empty());
        git_at(root, &["add", "tracked"]);
        let repo = Repo::load(root).unwrap();
        fs::write(root.join("tracked"), "changed again").unwrap();
        git_at(root, &["add", "tracked"]);
        let commit = Action::Commit("Update".into());
        assert!(repo.apply(&commit).is_err());
        let repo = Repo::load(root).unwrap();
        git_at(root, &["config", "core.hooksPath", ".hooks"]);
        assert!(repo.apply(&commit).is_err());
        git_at(root, &["config", "--unset", "core.hooksPath"]);
        git_at(root, &["config", "commit.gpgSign", "true"]);
        assert!(repo.apply(&commit).is_err());
        assert!(!root.join(".git/refs/heads/main").exists());
        assert_eq!(git_at(root, &["show", ":tracked"]), "changed again");
    }

    #[test]
    fn conflicts_are_visible_but_cannot_be_staged_or_committed() {
        let dir = repository();
        let root = dir.path();
        for (branch, text) in [("", "base"), ("topic", "topic"), ("main", "main")] {
            match branch {
                "topic" => {
                    git_at(root, &["switch", "-qc", "topic"]);
                }
                "main" => {
                    git_at(root, &["switch", "-q", "main"]);
                }
                _ => {}
            }
            fs::write(root.join("a b"), text).unwrap();
            git_at(root, &["add", "a b"]);
            git_at(root, &["commit", "-qm", text]);
        }
        assert!(run(git(root).args(["merge", "topic"])).is_err());
        let repo = Repo::load(root).unwrap();
        let index = find(&repo, Group::Conflicts, "a b");
        assert!(repo.apply(&Action::Toggle(index)).is_err());
        assert!(repo.apply(&Action::Commit("Resolve".into())).is_err());
        assert_eq!(
            git_at(root, &["diff", "--name-only", "--diff-filter=U"]),
            "a b\n"
        );
    }
}
