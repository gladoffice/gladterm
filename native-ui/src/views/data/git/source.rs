//! An explicit Git index workflow. Commands operate on one literal path or
//! the reviewed index, never on a directory selected by the file browser.
mod operations;
use super::{
    Document, about, check_filters, git, git_base, patch_document, process, run, run_limited,
    run_output, tr, without_hooks,
};
use crate::platform::files::{self, MetadataExt};
use gladterm_control::git::{STATUS, foreign_filter, with_own_settings as config};
pub use operations::{Blame, Branch, Hunks, blame};
use std::{
    io::{Seek, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    Conflicts,
    Staged,
    Changes,
    Untracked,
}

/// The inode, the size and both times. A program can set back the time of the last
/// change, but not the other one.
type Stamp = (u64, u64, (i64, i64), (i64, i64));

#[derive(Debug)]
pub struct Item {
    pub group: Group,
    pub status: char,
    pub path: String,
    /// A nested repository or another entry that only Git itself can handle.
    pub blocked: bool,
    stamp: Option<Stamp>,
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
    Hunk(usize, std::sync::Arc<Hunks>, usize),
    Switch(Branch),
    Create(String),
}

fn input(text: &str) -> Result<Stdio, String> {
    let mut file = tempfile::tempfile().map_err(|e| e.to_string())?;
    file.write_all(text.as_bytes())
        .and_then(|_| file.rewind())
        .map_err(|e| e.to_string())?;
    Ok(Stdio::from(file))
}

fn unsupported() -> String {
    tr("Use Git in the terminal for this repository.").into()
}

fn changed() -> String {
    tr("The repository changed. Refresh and review your changes.").into()
}

// Respect the user's author, ignore rules and line ending settings. The
// history viewer deliberately doesn't need these, so opt in here only.
fn command(root: &Path) -> Command {
    config(without_hooks(root))
}

fn too_many() -> String {
    tr("Git returned too many changes. Use Git in the terminal.").into()
}

fn read(cmd: &mut Command) -> Result<String, String> {
    let (output, truncated) = run(cmd)?;
    if truncated {
        return Err(too_many());
    }
    if output.contains(char::REPLACEMENT_CHARACTER) {
        return Err(unsupported());
    }
    Ok(output)
}

fn stamp(path: &Path) -> Result<Option<Stamp>, String> {
    match files::link_info(path) {
        Ok(m) if m.is_file() || m.is_symlink() => Ok(Some((
            m.ino(),
            m.len(),
            (m.mtime(), m.mtime_nsec()),
            (m.ctime(), m.ctime_nsec()),
        ))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        _ => Err(unsupported()),
    }
}

pub(in crate::views) fn location(folder: &Path) -> Result<(PathBuf, PathBuf), String> {
    let location =
        read(command(folder).args(["rev-parse", "--show-toplevel", "--absolute-git-dir"]))?;
    let mut paths = location.lines().map(PathBuf::from);
    let (Some(root), Some(dir), None) = (paths.next(), paths.next(), paths.next()) else {
        return Err(unsupported());
    };
    if !root.is_absolute()
        || !dir.is_absolute()
        || !crate::platform::files::canonicalize(folder).is_ok_and(|path| path.starts_with(&root))
    {
        return Err(unsupported());
    }
    Ok((root, dir))
}

fn status(root: &Path) -> Result<String, String> {
    check_filters(root, || command(root))?;
    read(command(root).args(STATUS))
}

/// The branch and the changes in the answer to [`STATUS`]. `accept` says which names
/// to list, or refuses them all. `stamp` looks at a file of
/// the working tree and has nothing for what only Git itself can handle.
fn parse(
    snapshot: &str,
    mut accept: impl FnMut(&str) -> Result<bool, String>,
    stamp: impl Fn(&str) -> Option<Option<Stamp>>,
) -> Result<(String, Vec<Item>), String> {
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
        let mut add = |group, status, path: &str, submodule: bool| -> Result<(), String> {
            if !accept(path)? {
                return Ok(());
            }
            let stamp = if submodule {
                None
            } else if matches!(group, Group::Changes | Group::Untracked) {
                stamp(path)
            } else {
                Some(None)
            };
            items.push(Item {
                group,
                status,
                path: path.into(),
                blocked: stamp.is_none(),
                stamp: stamp.flatten(),
            });
            Ok(())
        };
        if let Some(path) = row.strip_prefix("? ") {
            add(Group::Untracked, '?', path, false)?;
        } else if row.starts_with("u ") {
            add(
                Group::Conflicts,
                'U',
                row.splitn(11, ' ').nth(10).ok_or_else(unsupported)?,
                false,
            )?;
        } else if row.starts_with("1 ") {
            // -z plus splitn preserves leading spaces, quotes and pathspec characters.
            let mut parts = row.splitn(9, ' ').skip(1);
            let mut xy = parts.next().ok_or_else(unsupported)?.chars();
            let submodule = parts.next().ok_or_else(unsupported)? != "N...";
            let path = parts.nth(5).ok_or_else(unsupported)?;
            for group in [Group::Staged, Group::Changes] {
                let status = xy.next().ok_or_else(unsupported)?;
                if status != '.' {
                    add(group, status, path, submodule)?;
                }
            }
        } else {
            return Err(unsupported());
        }
    }
    items.sort_by_key(|item| item.group);
    Ok((branch, items))
}

fn plain_name(path: &str) -> Result<bool, String> {
    if path.is_empty()
        || path.chars().any(char::is_control)
        || !Path::new(path)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
    {
        return Err(unsupported());
    }
    Ok(true)
}

/// The changes on a host, whose files nobody can look at here, and whether some
/// names are missing.
pub(in crate::views) fn listed(text: &str, truncated: bool) -> Result<(Vec<Item>, bool), String> {
    if truncated {
        return Err(too_many());
    }
    let mut left_out = false;
    let accept = |path: &str| {
        let mut names = path.strip_suffix('/').unwrap_or(path).split('/');
        let usable = !path.contains(char::REPLACEMENT_CHARACTER)
            && names.all(|name| !matches!(name, "" | "." | ".."));
        left_out |= !usable;
        Ok(usable)
    };
    let (_, items) = parse(text, accept, |_| Some(None))?;
    Ok((items, left_out))
}

impl Repo {
    pub fn load(folder: &Path) -> Result<Self, String> {
        let (root, dir) = location(folder)?;
        let snapshot = status(&root)?;
        let (branch, items) = parse(&snapshot, plain_name, |path| stamp(&root.join(path)).ok())?;
        Ok(Self {
            root,
            dir,
            branch,
            items,
            snapshot,
        })
    }

    /// Whether Git lists the same changes. The files can have other content.
    pub fn same_changes(&self, other: &Self) -> bool {
        self.root == other.root && self.dir == other.dir && self.snapshot == other.snapshot
    }

    /// Whether also none of the listed files was written since.
    pub fn same_files(&self, other: &Self) -> bool {
        let state = |item: &Item| (item.blocked, item.stamp);
        self.same_changes(other) && (self.items.iter().map(state)).eq(other.items.iter().map(state))
    }

    fn review(&self, item: Option<&Item>) -> Result<(), String> {
        if item.is_some_and(|item| item.blocked) {
            return Err(unsupported());
        }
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

    pub fn conflicts(&self) -> bool {
        self.items
            .first()
            .is_some_and(|item| item.group == Group::Conflicts)
    }

    pub fn patch(&self, index: usize) -> Result<(Document, Option<Hunks>), String> {
        let (text, truncated) = self.diff_text(index)?;
        let doc = patch_document(&self.root, &text, truncated, false);
        let hunks = (!doc.truncated)
            .then(|| Hunks::parse(text, &self.items[index]))
            .flatten();
        Ok((doc, hunks))
    }

    fn diff_text(&self, index: usize) -> Result<(String, bool), String> {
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
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--unified=3",
            "--output-indicator-new=+",
            "--output-indicator-old=-",
            "--output-indicator-context= ",
            "--raw",
            "-z",
            "--patch",
            "--no-renames",
            "--",
        ]);
        if untracked {
            cmd.arg(crate::platform::process::NULL_DEVICE);
        }
        run_output(cmd.arg(&item.path), untracked)
    }

    fn check_operation(&self, commit: bool) -> Result<(), String> {
        // Never bypass signing, user hooks, or an ongoing sequencer operation.
        let setting = |args: &[&str]| {
            let (value, truncated) = run_output(config(git_base(&self.root)).args(args), true)?;
            if truncated {
                return Err(unsupported());
            }
            Ok(value)
        };
        if !setting(&["config", "--get", "core.hooksPath"])?.is_empty()
            || (commit
                && setting(&["config", "--bool", "--get", "commit.gpgSign"])?.trim_end() == "true")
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
        let git = || command(&self.root);
        let hooks = about(&self.root, &git, |git| git.shared_folder())?.join("hooks");
        let hook_names: &[&str] = if commit {
            &[
                "pre-commit",
                "prepare-commit-msg",
                "commit-msg",
                "post-commit",
                "reference-transaction",
            ]
        } else {
            &["post-checkout", "reference-transaction"]
        };
        // Each line has a key and an event. The key can contain spaces.
        let events = setting(&["config", "--get-regexp", r"^hook\..*\.event$"])?;
        if hook_names.iter().any(|name| hooks.join(name).exists())
            || events
                .lines()
                .filter_map(|line| line.rsplit(' ').next())
                .any(|event| hook_names.contains(&event))
        {
            return Err(unsupported());
        }
        Ok(())
    }

    pub fn apply(&self, action: &Action) -> Result<(), String> {
        if self.conflicts() {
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
                    // Without a commit, Git refuses to unstage a file edited since.
                    cmd.args(["rm", "--cached", "--force", "--quiet"]);
                } else {
                    cmd.args(["restore", "--staged"]);
                }
                cmd.arg("--").arg(&item.path);
            }
            Action::Hunk(index, hunks, row) => {
                let (text, truncated) = self.diff_text(*index)?;
                if truncated || text != hunks.raw {
                    return Err(changed());
                }
                cmd.args(["apply", "--cached", "--whitespace=nowarn"]);
                let reverse = self.items[*index].group == Group::Staged;
                if reverse {
                    cmd.arg("--reverse");
                }
                cmd.arg("-").stdin(input(&hunks.single(*row, reverse)?)?);
            }
            Action::Switch(_) | Action::Create(_) => self.switch_command(action, &mut cmd)?,
            Action::Commit(message) => {
                if message.trim().is_empty() {
                    return Err(tr("Enter a commit message.").into());
                }
                self.check_operation(true)?;
                self.review(None)?;
                // Avoid exposing the commit message in the process list.
                cmd.args([
                    "-c",
                    "user.useConfigOnly=true",
                    "commit",
                    "--no-gpg-sign",
                    "--quiet",
                    "-F",
                    "-",
                ])
                .stdin(input(message)?);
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
    use std::fs;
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
            .0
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
        let path = if cfg!(windows) { "[a]" } else { ":(glob)*" };
        fs::create_dir(&sub).unwrap();
        fs::write(root.join(path), "first\n").unwrap();
        fs::write(sub.join("untouched"), "untracked\n").unwrap();
        let repo = Repo::load(&sub).unwrap();
        assert_eq!(repo.branch, "main");
        let index = find(&repo, Group::Untracked, path);
        assert_eq!(added(&repo, index), "+first");
        repo.apply(&Action::Toggle(index)).unwrap();
        let repo = Repo::load(&sub).unwrap();
        let staged = find(&repo, Group::Staged, path);
        assert_eq!(added(&repo, staged), "+first");
        // Edits made since staging must not prevent unstaging.
        fs::write(root.join(path), "edited\n").unwrap();
        let repo = Repo::load(&sub).unwrap();
        assert_eq!(find(&repo, Group::Staged, path), staged);
        repo.apply(&Action::Toggle(staged)).unwrap();
        assert!(git_at(root, &["ls-files"]).is_empty());
        assert_eq!(fs::read_to_string(root.join(path)).unwrap(), "edited\n");
        fs::write(root.join(path), "first\n").unwrap();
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
        assert_eq!(git_at(root, &["ls-files"]), format!("{path}\n"));
        assert_eq!(git_at(root, &["show", &format!("HEAD:{path}")]), "first\n");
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
    fn hooks_from_repository_configuration_block_every_write() {
        let dir = repository();
        let root = dir.path();
        fs::write(root.join("new"), "text").unwrap();
        fs::write(root.join("staged"), "text").unwrap();
        git_at(root, &["add", "staged"]);
        let repo = Repo::load(root).unwrap();
        let toggle = Action::Toggle(find(&repo, Group::Untracked, "new"));
        git_at(root, &["config", "hook.a b.command", "touch ran"]);
        git_at(root, &["config", "hook.a b.event", "post-index-change"]);
        for action in [
            &toggle,
            &Action::Commit("Update".into()),
            &Action::Create("topic".into()),
        ] {
            assert!(repo.apply(action).is_err());
        }
        assert!(Repo::load(root).is_err());
        assert_eq!(git_at(root, &["ls-files"]), "staged\n");
        assert!(!root.join("ran").exists());
        git_at(root, &["config", "--remove-section", "hook.a b"]);
        repo.apply(&toggle).unwrap();
    }

    #[test]
    fn global_hooks_block_only_the_operations_they_apply_to() {
        // Global configuration belongs to the user, so pin HOME in a child.
        let Some(home) = std::env::var_os("GLADTERM_HOOK_TEST_HOME") else {
            let home = tempdir().unwrap();
            let status = Command::new(std::env::current_exe().unwrap())
                .env_clear()
                .envs(crate::platform::process::needed())
                .env("HOME", home.path())
                .env("GLADTERM_HOOK_TEST_HOME", home.path())
                .args([
                    "--exact",
                    "views::data::git::source::tests::global_hooks_block_only_the_operations_they_apply_to",
                ])
                .status()
                .unwrap();
            assert!(status.success());
            assert!(home.path().join(".gitconfig").is_file());
            return;
        };
        let hook = |event: &str| {
            let text = format!("[hook \"my check\"]\n\tcommand = true\n\tevent = {event}\n");
            fs::write(Path::new(&home).join(".gitconfig"), text).unwrap();
        };
        let dir = repository();
        let root = dir.path();
        fs::write(root.join("file"), "text").unwrap();
        hook("pre-commit");
        Repo::load(root).unwrap().apply(&Action::Toggle(0)).unwrap();
        let commit = Action::Commit("Update".into());
        assert!(Repo::load(root).unwrap().apply(&commit).is_err());
        hook("pre-push");
        Repo::load(root).unwrap().apply(&commit).unwrap();
        assert_eq!(git_at(root, &["log", "-1", "--format=%s"]), "Update\n");
    }

    #[cfg(unix)]
    #[test]
    fn an_old_git_never_skips_a_hook_and_shows_every_commit() {
        use std::os::unix::fs::PermissionsExt;
        let script = |path: &Path, text: &str| {
            fs::write(path, format!("#!/bin/sh\n{text}\n")).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        };
        // The PATH belongs to a process of its own.
        let Some(ancient) = std::env::var_os("GLADTERM_TEST_OLD_GIT") else {
            let bin = tempdir().unwrap();
            let ancient = bin.path().join("ancient");
            // What Git 2.30 answers, and Git 2.25 once that file exists.
            script(
                &bin.path().join("git"),
                &format!(
                    r#"case " $* " in
*" --path-format="*) echo --path-format=absolute; echo .git; exit ;;
*" --diff-merges=first-parent "*) echo "fatal: unknown value" >&2; exit 128 ;;
*" --show-scope "*) [ ! -e '{}' ] || {{ echo "error: unknown option \`show-scope'
usage: git config" >&2; exit 129; }} ;;
esac
exec '{}' "$@""#,
                    ancient.display(),
                    gladterm_control::git::program().display()
                ),
            );
            let path = std::env::var_os("PATH").unwrap();
            let path = [bin.path().to_owned()]
                .into_iter()
                .chain(std::env::split_paths(&path));
            let status = Command::new(std::env::current_exe().unwrap())
                .env("PATH", std::env::join_paths(path).unwrap())
                .env("GLADTERM_TEST_OLD_GIT", &ancient)
                .args([
                    "--exact",
                    "views::data::git::source::tests::an_old_git_never_skips_a_hook_and_shows_every_commit",
                ])
                .status()
                .unwrap();
            assert!(status.success());
            assert!(ancient.exists());
            return;
        };
        let dir = repository();
        let root = dir.path();
        fs::create_dir(root.join("sub")).unwrap();
        fs::write(root.join("sub/file"), "text\n").unwrap();
        git_at(root, &["add", "sub/file"]);
        let commit = Action::Commit("Update".into());
        let hook = root.join(".git/hooks/pre-commit");
        fs::create_dir_all(hook.parent().unwrap()).unwrap();
        script(&hook, "exit 1");
        assert_eq!(Repo::load(root).unwrap().apply(&commit), Err(unsupported()));
        fs::remove_file(&hook).unwrap();
        Repo::load(root).unwrap().apply(&commit).unwrap();
        script(&root.join(".git/hooks/post-checkout"), "exit 1");
        let create = Action::Create("topic".into());
        assert_eq!(Repo::load(root).unwrap().apply(&create), Err(unsupported()));
        let id = git_at(root, &["rev-parse", "HEAD"]);
        let shown = super::super::diff(root, None, Some(id.trim())).unwrap();
        assert!(shown.rows.iter().any(|row| row.text == "+text"));
        // A repository without settings of its own, from a folder inside.
        fs::write(root.join(".git/config"), "").unwrap();
        check_filters(&root.join("sub"), || command(&root.join("sub"))).unwrap();
        fs::write(&ancient, "").unwrap();
        let error = Repo::load(root).err().unwrap();
        assert!(
            error.contains("2.26") && !error.contains("usage"),
            "{error}"
        );
    }

    #[test]
    fn a_replaced_file_with_the_same_size_and_time_is_not_staged() {
        let dir = repository();
        let root = dir.path();
        let (file, other) = (root.join("file"), root.join(".git/other"));
        fs::write(&file, "one").unwrap();
        let time = fs::metadata(&file).unwrap().modified().unwrap();
        let repo = Repo::load(root).unwrap();
        assert_eq!(added(&repo, 0), "+one");
        fs::write(&other, "two").unwrap();
        let copy = fs::File::options().write(true).open(&other).unwrap();
        copy.set_modified(time).unwrap();
        drop(copy);
        fs::rename(&other, &file).unwrap();
        assert!(repo.apply(&Action::Toggle(0)).is_err());
        assert_eq!(git_at(root, &["ls-files"]), "");
        Repo::load(root).unwrap().apply(&Action::Toggle(0)).unwrap();
        assert_eq!(git_at(root, &["show", ":file"]), "two");
    }

    #[test]
    fn a_folder_in_place_of_a_deleted_file_is_a_change() {
        let dir = repository();
        let file = dir.path().join("file");
        fs::write(&file, "text").unwrap();
        git_at(dir.path(), &["add", "file"]);
        fs::remove_file(&file).unwrap();
        let load = || Repo::load(dir.path()).unwrap();
        let gone = load();
        assert!(gone.same_files(&load()));
        // Git reports the same, but the file cannot be staged now.
        fs::create_dir(&file).unwrap();
        let folder = load();
        assert!(gone.same_changes(&folder) && !gone.same_files(&folder));
    }

    #[test]
    fn a_folder_without_a_repository_and_a_missing_one_say_why() {
        let dir = tempdir().unwrap();
        let error = |folder: &Path| Repo::load(folder).err().unwrap();
        assert_eq!(
            error(dir.path()),
            tr("This folder is not in a Git repository. Choose another folder.")
        );
        let missing = dir.path().join("missing");
        assert!(error(&missing).contains(&missing.display().to_string()));
        assert!(!error(&missing).contains("Cannot start Git"));
    }

    #[test]
    fn a_folder_that_loses_its_repository_reports_the_outer_root() {
        let dir = repository();
        let root = crate::platform::files::canonicalize(dir.path()).unwrap();
        let nested = root.join("nested");
        fs::create_dir(&nested).unwrap();
        git_at(&nested, &["init", "-q"]);
        fs::write(nested.join("inner"), "text").unwrap();
        let repo = Repo::load(&nested).unwrap();
        assert_eq!(repo.root, nested);
        fs::rename(nested.join(".git"), root.join("moved")).unwrap();
        // A list from before never writes to the outer repository.
        assert!(repo.apply(&Action::Toggle(0)).is_err());
        assert_eq!(git_at(&root, &["ls-files"]), "");
        assert_eq!(Repo::load(&nested).unwrap().root, root);
    }

    #[test]
    fn a_nested_repository_is_listed_without_blocking_other_files() {
        let dir = repository();
        let root = dir.path();
        let nested = root.join("nested");
        fs::create_dir(&nested).unwrap();
        git_at(&nested, &["init", "-q"]);
        fs::write(nested.join("inner"), "text").unwrap();
        fs::write(root.join("file"), "text").unwrap();
        let repo = Repo::load(root).unwrap();
        let index = find(&repo, Group::Untracked, "nested/");
        assert!(repo.items[index].blocked);
        assert!(repo.patch(index).is_err());
        assert!(repo.apply(&Action::Toggle(index)).is_err());
        repo.apply(&Action::Toggle(find(&repo, Group::Untracked, "file")))
            .unwrap();
        assert_eq!(git_at(root, &["ls-files"]), "file\n");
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
    fn hunk(repo: &Repo, group: Group, n: usize) -> Action {
        let index = find(repo, group, "a b.txt");
        let (doc, hunks) = repo.patch(index).unwrap();
        let row = doc
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.text.starts_with("@@ "))
            .nth(n)
            .unwrap()
            .0;
        Action::Hunk(index, std::sync::Arc::new(hunks.unwrap()), row)
    }

    #[test]
    fn stage_and_reverse_one_hunk_with_an_earlier_insertion() {
        let dir = repository();
        let root = dir.path();
        let file = root.join("a b.txt");
        let base = (0..35).map(|i| format!("line {i}\n")).collect::<String>();
        fs::write(&file, &base).unwrap();
        git_at(root, &["add", "a b.txt"]);
        git_at(root, &["commit", "-qm", "base"]);
        let first = base.replace("line 0", "new line\nline 0");
        let last = base.replace("line 33", "changed");
        let both = first.replace("line 33", "changed");
        fs::write(&file, &both).unwrap();
        let repo = Repo::load(root).unwrap();
        let (doc, hunks) = repo.patch(0).unwrap();
        let hunks = hunks.unwrap();
        let headings: Vec<_> = (0..doc.rows.len())
            .filter(|&row| doc.rows[row].text.starts_with("@@ "))
            .collect();
        assert_eq!(hunks.first(), headings[0]);
        assert_eq!(hunks.at(headings[0] - 1), None);
        assert_eq!(hunks.at(headings[1] - 1), Some(headings[0]));
        assert_eq!(hunks.at(doc.rows.len() - 1), Some(headings[1]));
        let select = hunk(&repo, Group::Changes, 1);
        repo.apply(&select).unwrap();
        assert_eq!(git_at(root, &["show", ":a b.txt"]), last);
        assert!(repo.apply(&select).is_err());
        let repo = Repo::load(root).unwrap();
        repo.apply(&hunk(&repo, Group::Changes, 0)).unwrap();
        assert_eq!(git_at(root, &["show", ":a b.txt"]), both);
        let repo = Repo::load(root).unwrap();
        repo.apply(&hunk(&repo, Group::Staged, 1)).unwrap();
        assert_eq!(git_at(root, &["show", ":a b.txt"]), first);
        assert_eq!(fs::read_to_string(&file).unwrap(), both);
    }

    #[test]
    fn blame_tracks_committed_lines_across_revisions() {
        let dir = repository();
        let root = dir.path();
        let file = root.join("a b.txt");
        fs::write(&file, "one\ntwo\nthree\n").unwrap();
        git_at(root, &["add", "a b.txt"]);
        git_at(root, &["commit", "-qm", "base"]);
        fs::write(&file, "one\nsecond\nthree\n").unwrap();
        git_at(root, &["commit", "-qam", "updated"]);
        fs::write(&file, "draft").unwrap();
        let data = blame(root, &file).unwrap();
        assert_eq!(data.lines.len(), 3);
        assert_eq!(data.lines[0].0, data.lines[2].0);
        assert_eq!(data.lines[1].1, "second");
        assert_eq!(
            data.commits[&data.lines[1].0],
            ("Test".into(), "updated".into())
        );
        assert_eq!(data.commits[&data.lines[0].0].1, "base");
    }

    #[test]
    fn branch_switch_preserves_local_edits_and_ignored_files() {
        let dir = repository();
        let root = dir.path();
        let file = root.join("a b.txt");
        fs::write(&file, "one").unwrap();
        fs::write(root.join(".gitignore"), "secret\n").unwrap();
        git_at(root, &["add", "a b.txt", ".gitignore"]);
        git_at(root, &["commit", "-qm", "base"]);
        let repo = Repo::load(root).unwrap();
        assert!(repo.apply(&Action::Create("-f".into())).is_err());
        repo.apply(&Action::Create("feature/topic".into())).unwrap();
        assert_eq!(
            git_at(root, &["branch", "--show-current"]),
            "feature/topic\n"
        );
        fs::write(&file, "draft").unwrap();
        let repo = Repo::load(root).unwrap();
        let main = repo
            .branches()
            .unwrap()
            .into_iter()
            .find(|b| b.name == "main")
            .unwrap();
        assert!(repo.apply(&Action::Switch(main.clone())).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "draft");
        fs::write(root.join("secret"), "tracked").unwrap();
        git_at(root, &["add", "-f", "secret", "a b.txt"]);
        git_at(root, &["commit", "-qm", "topic"]);
        let repo = Repo::load(root).unwrap();
        let topic = repo
            .branches()
            .unwrap()
            .into_iter()
            .find(|b| b.name == "feature/topic")
            .unwrap();
        repo.apply(&Action::Switch(main)).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "one");
        fs::write(root.join("secret"), "existing").unwrap();
        let repo = Repo::load(root).unwrap();
        assert!(repo.apply(&Action::Switch(topic)).is_err());
        assert_eq!(fs::read_to_string(root.join("secret")).unwrap(), "existing");
        assert_eq!(git_at(root, &["branch", "--show-current"]), "main\n");
    }

    #[cfg(unix)]
    #[test]
    fn a_switch_that_lacks_contents_in_a_partial_clone_leaves_the_files() {
        use crate::views::data::tests::run_git;
        let dir = repository();
        let root = dir.path();
        fs::write(root.join("removed"), "old").unwrap();
        git_at(root, &["add", "removed"]);
        git_at(root, &["commit", "-qm", "base"]);
        git_at(root, &["switch", "-qc", "topic"]);
        git_at(root, &["rm", "-q", "removed"]);
        fs::write(root.join("new"), "new").unwrap();
        git_at(root, &["add", "new"]);
        git_at(root, &["commit", "-qm", "topic"]);
        git_at(root, &["switch", "-q", "main"]);
        git_at(root, &["config", "uploadpack.allowFilter", "true"]);
        git_at(root, &["config", "uploadpack.allowAnySHA1InWant", "true"]);

        let copies = tempdir().unwrap();
        let clone = copies.path().join("clone");
        let url = format!("file://{}", root.display());
        let args = ["clone", "-q", "--filter=blob:none", &url, "clone"];
        run_git(copies.path(), &args);
        run_git(&clone, &["branch", "-q", "topic", "origin/topic"]);
        let switch = || {
            let repo = Repo::load(&clone).unwrap();
            let mut branches = repo.branches().unwrap().into_iter();
            let topic = branches.find(|b| b.name == "topic").unwrap();
            repo.apply(&Action::Switch(topic))
        };
        assert!(switch().unwrap_err().starts_with(&unsupported()));
        assert_eq!(git_at(&clone, &["status", "--porcelain"]), "");
        assert_eq!(fs::read_to_string(clone.join("removed")).unwrap(), "old");
        // Git fetches what it lacks here.
        run_git(&clone, &["rev-list", "--quiet", "--objects", "topic"]);
        switch().unwrap();
        assert!(clone.join("new").exists() && !clone.join("removed").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_sparse_partial_clone_can_lack_contents_of_its_own_branch() {
        use crate::views::data::tests::run_git;
        let dir = repository();
        let root = dir.path();
        fs::create_dir(root.join("far")).unwrap();
        fs::write(root.join("far/text"), "far away").unwrap();
        fs::write(root.join("removed"), "old").unwrap();
        git_at(root, &["add", "far", "removed"]);
        git_at(root, &["commit", "-qm", "base"]);
        // The same contents move to a folder that is checked out.
        git_at(root, &["switch", "-qc", "topic"]);
        git_at(root, &["rm", "-q", "removed"]);
        git_at(root, &["mv", "far/text", "near"]);
        git_at(root, &["commit", "-qm", "topic"]);
        git_at(root, &["switch", "-q", "main"]);
        git_at(root, &["config", "uploadpack.allowFilter", "true"]);
        git_at(root, &["config", "uploadpack.allowAnySHA1InWant", "true"]);

        let copies = tempdir().unwrap();
        let clone = copies.path().join("clone");
        let url = format!("file://{}", root.display());
        let args = [
            "clone",
            "-q",
            "--filter=blob:none",
            "--sparse",
            &url,
            "clone",
        ];
        run_git(copies.path(), &args);
        run_git(&clone, &["branch", "-q", "topic", "origin/topic"]);
        assert!(!clone.join("far").exists());
        let repo = Repo::load(&clone).unwrap();
        let mut branches = repo.branches().unwrap().into_iter();
        let topic = branches.find(|b| b.name == "topic").unwrap();
        assert!(repo.apply(&Action::Switch(topic)).is_err());
        assert_eq!(fs::read_to_string(clone.join("removed")).unwrap(), "old");
        assert_eq!(git_at(&clone, &["branch", "--show-current"]), "main\n");
    }
}
