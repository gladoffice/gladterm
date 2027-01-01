use super::*;
use crate::platform::files::symlink;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

#[test]
fn tree_opens_multilingual_source_and_binary_files_without_following_links() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let src = root.join("项目 源码");
    fs::create_dir(&src).unwrap();
    let source = src.join("示例.rs");
    fs::write(&source, "fn 示例() -> u8 { 42 }\r\n\t// 保留缩进\r\n").unwrap();
    let bin = root.join("字节");
    fs::write(&bin, b"\0ABC\xff1234").unwrap();
    symlink(root, root.join("loop")).unwrap();
    let entries = load_dir(root).unwrap();
    assert_eq!(entries.len(), 3);
    assert!(entries[0].is_dir);
    assert!(entries[1].link && !entries[1].is_dir);
    let entry = &load_dir(&entries[0].path).unwrap()[0];
    let code = load_view(root, Some(&entry.path), View::Code).unwrap();
    let bytes = code
        .source
        .unwrap()
        .chunks()
        .flatten()
        .copied()
        .collect::<Vec<_>>();
    let text = std::str::from_utf8(&bytes).unwrap();
    assert_eq!(text, "fn 示例() -> u8 { 42 }\r\n\t// 保留缩进\r\n");
    let spans = syntax::spans("示例.rs", text);
    assert!(spans.iter().any(|(r, _)| &text[r.clone()] == "42"));
    let hex = load_view(root, Some(&entries[2].path), View::Code).unwrap();
    assert!(hex.binary);
    assert_eq!(hex.source.unwrap().bytes, b"\0ABC\xff1234");
}

#[cfg(unix)]
#[test]
fn listing_a_mount_point_records_the_inode_used_by_transfers() {
    let entries = load_dir(Path::new("/")).unwrap();
    let devices = entries
        .iter()
        .find(|e| e.path == Path::new("/dev"))
        .unwrap();
    assert_eq!(devices.inode, fs::symlink_metadata("/dev").unwrap().ino());
}

#[test]
fn saving_a_hex_edit_keeps_the_audio_player() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sound.wav");
    let mut bytes = include_bytes!("../../../../assets/sounds/drop.wav").to_vec();
    fs::write(&path, &bytes).unwrap();
    let doc = load_view(dir.path(), Some(&path), View::Code).unwrap();
    assert!(matches!(doc.inspection, Some(Inspection::Sound(_))));
    *bytes.last_mut().unwrap() ^= 1;
    let (saved, inspection) = save_hex(dir.path(), &path, &doc.source.unwrap(), &bytes).unwrap();
    assert_eq!(saved.bytes, fs::read(&path).unwrap());
    assert!(matches!(inspection.as_deref(), Some(Inspection::Sound(_))));
}

#[test]
fn large_previews_keep_utf8_boundaries_and_limit_rows() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("large");
    fs::write(&path, vec![0; BYTES + 1]).unwrap();
    let hex = load_view(dir.path(), Some(&path), View::Code).unwrap();
    assert!(hex.truncated && hex.source.is_none());
    assert_eq!(hex.rows.len(), ROWS);
    fs::write(&path, "中\n".repeat(ROWS + 1)).unwrap();
    let code = load_view(dir.path(), Some(&path), View::Code).unwrap();
    assert!(!code.truncated);
    assert!(code.rows.is_empty());
    assert_eq!(
        code.source.unwrap().text.unwrap().to_string(),
        fs::read_to_string(path).unwrap()
    );
}

pub(in crate::views) fn run_git(root: &Path, args: &[&str]) {
    run_git_at(root, "@1700000000 +0000", args);
}

fn run_git_at(root: &Path, date: &str, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(root)
        .env_clear()
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_COMMITTER_DATE", date)
        .args([
            "-c",
            "user.name=作者",
            "-c",
            "user.email=example@example.test",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(unix)]
#[test]
fn files_status_scopes_changes_and_keeps_raw_names_and_deleted_counts() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    let temp = tempfile::tempdir().unwrap();
    let top = temp.path();
    let root = top.join("nested");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    run_git(top, &["init", "-q"]);
    for name in ["unchanged", "renamed", "deleted", "also deleted"] {
        fs::write(src.join(name), name).unwrap();
    }
    run_git(top, &["add", "--all"]);
    run_git(top, &["commit", "-qm", "base"]);
    run_git(&src, &["mv", "renamed", "new name"]);
    fs::remove_file(src.join("deleted")).unwrap();
    fs::remove_file(src.join("also deleted")).unwrap();
    fs::write(src.join("unchanged"), "edited after commit").unwrap();
    fs::write(top.join("outside"), "outside the tree").unwrap();
    // Disks of macOS only accept names in UTF-8.
    let name: &[u8] = if cfg!(target_os = "macos") {
        b" \n"
    } else {
        b" \xff\n"
    };
    let raw = src.join(OsStr::from_bytes(name));
    fs::write(&raw, "raw filename").unwrap();
    let snapshot = git::status::load(&root).unwrap();
    assert_eq!(snapshot.watch.as_deref(), Some(top.join(".git").as_path()));
    let changes = snapshot.paths;
    assert!(changes[&src.join("new name")].modified);
    assert!(changes[&src.join("unchanged")].modified);
    assert!(changes[&raw].added);
    assert!(changes[&src].added && changes[&src].modified);
    assert_eq!(changes[&src].deleted, 2);
    assert_eq!(changes[&root].deleted, 2);
    assert!(!changes.contains_key(&src.join("deleted")));
    assert!(!changes.contains_key(&top.join("outside")));

    // One file alone, whatever its name means to Git.
    let star = src.join("*");
    assert_eq!(git::status::of(&star), None);
    fs::write(&star, "new").unwrap();
    assert!(git::status::of(&star).unwrap().added);
    assert_eq!(git::status::of(&raw), Some(changes[&raw].clone()));
    assert!(git::status::of(&src.join("unchanged")).unwrap().modified);
    run_git(top, &["add", "--all"]);
    run_git(top, &["commit", "-qm", "more"]);
    assert_eq!(git::status::of(&star), None);
}

#[test]
fn automatic_files_status_skips_git_clean_filters() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    run_git(root, &["init", "-q"]);
    run_git(root, &["config", "filter.local.clean", "cat"]);
    assert!(git::status::load(root).is_none());
}

#[test]
fn files_status_honors_the_global_ignore_file_unless_the_repository_has_its_own() {
    // The ignore file belongs to the user, so pin HOME in a child process.
    let Some(home) = std::env::var_os("GLADTERM_STATUS_TEST_HOME") else {
        let home = tempfile::tempdir().unwrap();
        let status = Command::new(std::env::current_exe().unwrap())
            .env_clear()
            .envs(crate::platform::process::needed())
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .env("GLADTERM_STATUS_TEST_HOME", home.path())
            .args([
                "--exact",
                "views::data::tests::files_status_honors_the_global_ignore_file_unless_the_repository_has_its_own",
            ])
            .status()
            .unwrap();
        assert!(status.success());
        assert!(home.path().join("project/kept").is_file());
        return;
    };
    let home = Path::new(&home);
    let root = home.join("project");
    fs::create_dir_all(root.join(".idea")).unwrap();
    fs::create_dir_all(home.join(".config/git")).unwrap();
    fs::write(home.join(".config/git/ignore"), ".idea/\n").unwrap();
    fs::write(root.join(".idea/workspace"), "").unwrap();
    fs::write(root.join("kept"), "").unwrap();
    run_git(&root, &["init", "-q"]);
    let paths = git::status::load(&root).unwrap().paths;
    assert!(paths[&root.join("kept")].added);
    assert_eq!(paths.len(), 1);
    // Skip every other global setting, such as this filter.
    fs::write(
        home.join(".gitconfig"),
        "[filter \"x\"]\n\tclean = false\n[core]\n\texcludesFile = ~/own\n",
    )
    .unwrap();
    fs::write(home.join("own"), "kept\n").unwrap();
    let paths = git::status::load(&root).unwrap().paths;
    assert!(!paths.contains_key(&root.join("kept")));
    assert!(paths[&root.join(".idea/workspace")].added);
    run_git(&root, &["config", "core.excludesFile", "/dev/null"]);
    assert_eq!(git::status::load(&root).unwrap().paths.len(), 3);
}

#[cfg(unix)]
#[test]
fn a_repository_of_another_account_opens_only_if_the_user_declared_it_safe() {
    // The settings and the owner belong to a process of their own.
    let Some(home) = std::env::var_os("GLADTERM_TEST_OTHER_OWNER") else {
        let home = tempfile::tempdir().unwrap();
        let home = crate::platform::files::canonicalize(home.path()).unwrap();
        fs::create_dir(home.join("project")).unwrap();
        let status = Command::new(std::env::current_exe().unwrap())
            .env_clear()
            .envs(crate::platform::process::needed())
            .env("HOME", &home)
            .env("GLADTERM_TEST_OTHER_OWNER", &home)
            .args([
                "--exact",
                "views::data::tests::a_repository_of_another_account_opens_only_if_the_user_declared_it_safe",
            ])
            .status()
            .unwrap();
        assert!(status.success());
        assert!(home.join(".gitconfig").is_file());
        return;
    };
    let home = Path::new(&home);
    let root = home.join("project");
    run_git(&root, &["init", "-q"]);
    fs::write(root.join("file"), "text\n").unwrap();
    run_git(&root, &["add", "--all"]);
    run_git(&root, &["commit", "-qm", "first"]);
    fs::write(root.join("file"), "changed\n").unwrap();
    let error = |view| load_view(&root, None, view).err().unwrap();
    // A repository cannot declare itself safe.
    run_git(&root, &["config", "safe.directory", "*"]);
    assert!(error(View::History).contains("dubious ownership"));
    assert!(error(View::Diff(None)).contains("dubious ownership"));
    assert!(git::status::load(&root).is_none());
    // The user follows the advice while the window is open.
    let settings = "[safe]\n\tdirectory = /other\n\tdirectory = ~/project\n";
    fs::write(home.join(".gitconfig"), settings).unwrap();
    assert_eq!(load_view(&root, None, View::History).unwrap().rows.len(), 1);
    let changes = load_view(&root, None, View::Diff(None)).unwrap();
    assert!(changes.rows.iter().any(|row| row.text == "+changed"));
    assert_eq!(git::status::load(&root).unwrap().paths.len(), 1);
    // Its filters are still refused.
    run_git(&root, &["config", "filter.local.clean", "cat"]);
    assert!(error(View::Diff(None)).contains("clean filter"));
    assert!(git::status::load(&root).is_none());
    // Git also works without settings of the repository.
    fs::write(root.join(".git/config"), "").unwrap();
    assert_eq!(git::status::load(&root).unwrap().paths.len(), 1);
    fs::remove_file(root.join(".git/config")).unwrap();
    assert_eq!(git::status::load(&root).unwrap().paths.len(), 1);
    // The user takes the folder back. Source Control reads the settings itself.
    let source = || git::source::Repo::load(&root);
    assert!(source().is_ok());
    fs::write(home.join(".gitconfig"), "").unwrap();
    assert!(source().err().unwrap().contains("dubious ownership"));
    fs::write(home.join(".gitconfig"), settings).unwrap();
    load_view(&root, None, View::History).unwrap();
    fs::write(home.join(".gitconfig"), "").unwrap();
    let mut folders = gladterm_control::git::SAFE_FOLDERS.lock().unwrap();
    folders.as_mut().unwrap().0 -= gladterm_control::git::SAFE_AGE;
    drop(folders);
    assert!(error(View::History).contains("dubious ownership"));
}

#[test]
fn files_status_watches_the_index_of_a_linked_worktree() {
    let dir = tempfile::tempdir().unwrap();
    let base = crate::platform::files::canonicalize(dir.path()).unwrap();
    let main = base.join("main");
    let linked = base.join("linked");
    fs::create_dir(&main).unwrap();
    run_git(&main, &["init", "-q"]);
    run_git(&main, &["commit", "-qm", "base", "--allow-empty"]);
    run_git(
        &main,
        &["worktree", "add", "-q", "-b", "topic", "../linked"],
    );
    let snapshot = git::status::load(&linked).unwrap();
    assert_eq!(snapshot.watch.unwrap(), main.join(".git/worktrees/linked"));
    assert_eq!(snapshot.repo, linked);
}

#[test]
fn history_opens_exact_commit_and_diff_uses_literal_paths_without_external_tools() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert!(load_view(root, None, View::History).is_err());
    run_git(root, &["init", "-q"]);
    let path = root.join(if cfg!(windows) {
        "中文 [1].rs"
    } else {
        ":(glob)*中文 [1].rs"
    });
    fs::write(&path, "原文\n").unwrap();
    fs::write(root.join("other"), "old\n").unwrap();
    run_git(root, &["add", "--all"]);
    run_git(root, &["commit", "-qm", "首个版本"]);
    run_git(root, &["config", "diff.external", "false"]);
    let history = load_view(root, Some(&path), View::History).unwrap();
    let commit = &history.rows[0];
    assert_eq!(commit.text, "首个版本");
    assert!(commit.metadata[20..].contains("作者"));
    let patch = load_view(root, Some(&path), View::Diff(commit.commit.clone())).unwrap();
    assert!(patch.rows.iter().any(|r| r.text == "+原文"));
    fs::write(&path, "修改\n").unwrap();
    run_git(root, &["add", "--all"]);
    fs::write(root.join("other"), "new\n").unwrap();
    let single = load_view(root, Some(&path), View::Diff(None)).unwrap();
    assert!(
        single
            .rows
            .iter()
            .any(|r| r.text == "+修改" && !r.spans.is_empty())
    );
    assert!(!single.rows.iter().any(|r| r.text == "+new"));
    let all = load_view(root, None, View::Diff(None)).unwrap();
    assert!(all.rows.iter().any(|r| r.text == "+new"));
    fs::write(&path, "一二三\n".repeat(BYTES / 8)).unwrap();
    assert!(load_view(root, None, View::Diff(None)).unwrap().truncated);
    run_git(root, &["config", "filter.local.clean", "false"]);
    assert!(
        load_view(root, None, View::Diff(None))
            .unwrap_err()
            .contains("clean filter")
    );
    assert!(load_view(root, None, View::Diff(Some("--help".into()))).is_err());
}

#[test]
fn history_follows_merge_tracks_across_pages_and_picks_the_first_parent_diff() {
    use std::process::Stdio;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    run_git(root, &["init", "-qb", "main"]);
    // Put the merge at the bottom of the first page. Fast-import creates the
    // real object graph with a single subprocess, even on a slow test host.
    let mut import = Command::new("git")
        .current_dir(root)
        .env_clear()
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(["fast-import", "--quiet"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = import.stdin.take().unwrap();
    for i in 1..=203 {
        let branch = if i == 3 { "topic" } else { "main" };
        writeln!(input, "commit refs/heads/{branch}\nmark :{i}\ncommitter Demo <demo@example.org> 1700000000 +0000\ndata 4\n{i:04}").unwrap();
        match i {
            3 => writeln!(input, "from :1\nM 100644 inline topic.txt\ndata 4\nword").unwrap(),
            4 => writeln!(
                input,
                "from :2\nmerge :3\nM 100644 inline topic.txt\ndata 4\nword"
            )
            .unwrap(),
            _ => {}
        }
        writeln!(input).unwrap();
    }
    drop(input);
    assert!(import.wait().unwrap().success());
    run_git(root, &["tag", "test-release"]);
    run_git(root, &["config", "log.diffMerges", "combined"]);
    let first = load_view(root, None, View::History).unwrap();
    assert_eq!(first.rows.len(), 200);
    let history = first.history.unwrap();
    assert!(history.graph[0].refs.contains("HEAD"));
    assert!(history.graph[0].refs.contains("refs/tags/test-release"));
    assert_eq!(history.graph[199].parents, 3);
    let merge = &first.rows[199];
    assert_eq!(merge.text, "0004");
    let patch = load_view(root, None, View::Diff(merge.commit.clone())).unwrap();
    let info = patch.patch.unwrap();
    assert!(info.message.iter().any(|row| row.text == "0004"));
    assert_eq!(info.files[0].path, "topic.txt");
    assert_eq!(info.files[0].status, 'A');
    assert!(
        patch.rows[info.files[0].row]
            .text
            .starts_with("diff --git ")
    );
    assert!(patch.rows.iter().any(|row| row.text == "+word"));
    let cursor = history.next.unwrap();
    let next = git::next_page(root, None, cursor.clone()).unwrap();
    assert_eq!(next.rows.len(), 3);
    let graph = next.history.unwrap();
    assert_eq!(graph.graph[0].incoming, 3);
    assert_eq!(graph.graph[2].parents, 0);
    assert!(graph.next.is_none());

    // A new commit moves the page break, which is no damage.
    run_git(root, &["commit", "--allow-empty", "-qm", "new"]);
    let changed = tr("The repository changed. Refresh and review your changes.");
    assert_eq!(git::next_page(root, None, cursor).unwrap_err(), changed);
}

#[test]
fn a_repository_without_commits_has_an_empty_history_and_its_staged_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert_eq!(git::branch(root), None);
    run_git(root, &["init", "-qb", "main"]);
    assert_eq!(git::branch(root).as_deref(), Some("main"));
    let history = load_view(root, None, View::History).unwrap();
    assert!(history.rows.is_empty() && history.history.is_some());
    let changes = load_view(root, None, View::Diff(None)).unwrap();
    assert!(changes.rows.is_empty());
    fs::write(root.join("first"), "text\n").unwrap();
    run_git(root, &["add", "--all"]);
    let changes = load_view(root, None, View::Diff(None)).unwrap();
    assert!(changes.rows.iter().any(|row| row.text == "+text"));

    // The other branches stay visible from a new one.
    run_git(root, &["commit", "-qm", "original"]);
    run_git(root, &["checkout", "-q", "--detach"]);
    assert_eq!(git::branch(root).as_deref(), Some("(detached)"));
    run_git(root, &["symbolic-ref", "HEAD", "refs/heads/new"]);
    let history = load_view(root, None, View::History).unwrap();
    assert_eq!(history.rows[0].text, "original");

    // A damaged branch is not a new one.
    fs::write(root.join(".git/refs/heads/new"), "damaged\n").unwrap();
    assert!(load_view(root, None, View::History).is_err());
    assert!(load_view(root, None, View::Diff(None)).is_err());
}

#[test]
fn changes_keep_renames_and_patch_offsets_for_paths_with_spaces() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    run_git(root, &["init", "-q"]);
    fs::write(root.join("a file"), "before\n").unwrap();
    fs::write(root.join("another"), "original\n").unwrap();
    run_git(root, &["add", "--all"]);
    run_git(root, &["commit", "-qm", "original"]);
    run_git(root, &["mv", "a file", "renamed file"]);
    fs::write(root.join("another"), "edited\n").unwrap();
    let doc = load_view(root, None, View::Diff(None)).unwrap();
    let files = doc.patch.unwrap().files;
    assert_eq!(files.len(), 2);
    let rename = files.iter().find(|f| f.status == 'R').unwrap();
    assert!(rename.path.contains("renamed file"));
    assert!(doc.rows[rename.row].text.ends_with("b/renamed file"));
}

#[test]
fn a_type_change_does_not_shift_the_files_after_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    run_git(root, &["init", "-q"]);
    for name in ["one", "two", "zed"] {
        fs::write(root.join(name), "before\n").unwrap();
    }
    run_git(root, &["add", "--all"]);
    run_git(root, &["commit", "-qm", "original"]);
    fs::remove_file(root.join("one")).unwrap();
    symlink("two", root.join("one")).unwrap();
    for name in ["two", "zed"] {
        fs::write(root.join(name), "after\n").unwrap();
    }
    let doc = load_view(root, None, View::Diff(None)).unwrap();
    let files = doc.patch.unwrap().files;
    assert_eq!(files.iter().map(|f| f.status).collect::<String>(), "TMM");
    for (file, name) in files.iter().zip(["one", "two", "zed"]) {
        assert_eq!(file.path, name);
        assert!(doc.rows[file.row].text.ends_with(&format!("b/{name}")));
    }
}

#[test]
fn a_change_of_too_many_files_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    run_git(root, &["init", "-q"]);
    // Their list alone is longer than the limit.
    let folder = "a folder with a long name ".repeat(4);
    fs::create_dir(root.join(folder.trim())).unwrap();
    let write = |text: &str| {
        for n in 0..BYTES / 128 {
            fs::write(root.join(folder.trim()).join(n.to_string()), text).unwrap();
        }
    };
    write("first\n");
    run_git(root, &["add", "--all"]);
    run_git(root, &["commit", "-qm", "Import"]);
    write("second\n");
    let history = load_view(root, None, View::History).unwrap();
    let first = history.rows[0].commit.clone().unwrap();
    let worktree = load_view(root, None, View::Diff(None)).unwrap();
    run_git(root, &["commit", "-qam", "Format"]);
    let history = load_view(root, None, View::History).unwrap();
    let second = history.rows[0].commit.clone().unwrap();
    let commit = load_view(root, None, View::Diff(Some(first.clone()))).unwrap();
    let message = &commit.patch.as_ref().unwrap().message;
    assert!(message.iter().any(|row| row.text == "Import"));
    let compare = load_view(root, None, View::Compare(first, second)).unwrap();
    for doc in [worktree, commit, compare] {
        assert!(doc.truncated);
        assert_eq!(doc.rows.len(), 1);
        assert!(doc.rows[0].text.contains("too many changes"));
        assert!(doc.patch.unwrap().unlisted.is_some());
    }
    // A message alone can be too long too.
    let message = format!("Long\n\n{}", "word\n".repeat(BYTES / 4));
    fs::write(root.join("message"), message).unwrap();
    run_git(root, &["commit", "--allow-empty", "-qF", "message"]);
    let history = load_view(root, None, View::History).unwrap();
    let id = history.rows[0].commit.clone();
    let doc = load_view(root, None, View::Diff(id)).unwrap();
    assert!(doc.truncated && doc.rows.is_empty());
    assert!(doc.patch.unwrap().unlisted.is_none());
}

#[test]
fn a_file_in_git_lfs_is_not_compared_with_its_pointer() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let pointer = |id: u8| format!("{}\noid sha256:{id:064}\nsize 4\n", git::LFS_POINTER);
    run_git(root, &["init", "-q"]);
    // As after `git lfs install`, only the user's settings name the filter.
    fs::write(root.join(".gitattributes"), "*.csv filter=lfs -text\n").unwrap();
    for name in ["a.csv", "b.csv", "c.csv"] {
        fs::write(root.join(name), pointer(1)).unwrap();
    }
    fs::write(root.join("zed"), "old\n").unwrap();
    run_git(root, &["add", "--all"]);
    run_git(root, &["commit", "-qm", "first"]);
    fs::write(root.join("a.csv"), "1,2\n3,4\n").unwrap();
    // Not downloaded, and gone.
    fs::write(root.join("b.csv"), pointer(2)).unwrap();
    fs::remove_file(root.join("c.csv")).unwrap();
    fs::write(root.join("zed"), "new\n").unwrap();
    let doc = load_view(root, None, View::Diff(None)).unwrap();
    let has = |text: &str| doc.rows.iter().any(|row| row.text == text);
    assert!(has(tr(
        "Stored with Git LFS. Its lines cannot be compared here."
    )));
    let other = format!("+oid sha256:{:064}", 2);
    assert!(!has("+1,2") && has(&other) && has("+new"));
    let files = &doc.patch.as_ref().unwrap().files;
    let found: Vec<_> = files.iter().map(|f| (f.status, &*f.path)).collect();
    let expected = [('M', "a.csv"), ('M', "b.csv"), ('D', "c.csv"), ('M', "zed")];
    assert_eq!(found, expected);
    for file in files {
        assert!(
            doc.rows[file.row]
                .text
                .ends_with(&format!("b/{}", file.path))
        );
    }
}

#[test]
fn only_a_whole_pointer_of_git_lfs_hides_a_comparison() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let id = "0".repeat(64);
    let version = git::LFS_POINTER;
    let pointer = format!("{version}\noid sha256:{id}\nsize 4\n");
    let extended = format!("{version}\next-0-x sha256:{id}\noid sha256:{id}\nsize 4\n");
    let long = format!("{pointer}one\ntwo\n");
    let short = pointer.replace(&id, "1");
    let notes = format!("{version}\none\ntwo\n");
    let files = [
        ("extended", &extended, true),
        ("long", &long, false),
        ("notes", &notes, false),
        ("pointer", &pointer, true),
        ("short", &short, false),
    ];
    run_git(root, &["init", "-q"]);
    for (name, text, _) in files {
        fs::write(root.join(name), text).unwrap();
    }
    run_git(root, &["add", "--all"]);
    run_git(root, &["commit", "-qm", "first"]);
    for (name, text, _) in files {
        let rest = text.strip_prefix(&pointer).unwrap_or_default();
        let rest = if name == "notes" { "one\ntwo\n" } else { rest };
        fs::write(root.join(name), format!("{rest}new {name}\n")).unwrap();
    }
    let doc = load_view(root, None, View::Diff(None)).unwrap();
    for (name, _, hidden) in files {
        let added = format!("+new {name}");
        let shown = doc.rows.iter().any(|row| row.text == *added);
        assert_eq!(shown, !hidden, "{name}");
    }
}

#[test]
fn another_commit_of_a_submodule_is_a_change() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let inner = root.join("module");
    fs::create_dir(&inner).unwrap();
    run_git(root, &["init", "-q"]);
    run_git(root, &["config", "diff.submodule", "log"]);
    run_git(&inner, &["init", "-q"]);
    let update = |text: &str| {
        run_git(&inner, &["commit", "-qm", text, "--allow-empty"]);
        fs::write(root.join("zed"), text).unwrap();
    };
    update("one");
    run_git(root, &["add", "--all"]);
    run_git(root, &["commit", "-qm", "one"]);
    update("two");
    let check = |view: View| {
        let doc = load_view(root, None, view).unwrap();
        let files = doc.patch.unwrap().files;
        assert_eq!(files.len(), 2);
        for (file, name) in files.iter().zip(["module", "zed"]) {
            assert_eq!((file.status, &*file.path), ('M', name));
            assert!(doc.rows[file.row].text.ends_with(&format!("b/{name}")));
        }
    };
    check(View::Diff(None));
    run_git(root, &["commit", "-qam", "two"]);
    let history = load_view(root, None, View::History).unwrap().rows;
    let id = |row: usize| history[row].commit.clone().unwrap();
    check(View::Diff(Some(id(0))));
    check(View::Compare(id(1), id(0)));
    // Files in the submodule are not changes of this repository.
    fs::write(inner.join("untracked"), "").unwrap();
    let doc = load_view(root, None, View::Diff(None)).unwrap();
    assert!(doc.patch.unwrap().files.is_empty());
}

// Git for Windows does not know these years.
#[cfg(unix)]
#[test]
fn history_lists_commits_dated_after_the_year_9999() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    run_git(root, &["init", "-q"]);
    run_git(root, &["commit", "-qm", "first", "--allow-empty"]);
    let commit = ["commit", "-qm", "far future", "--allow-empty"];
    run_git_at(root, "@253402300800 +0000", &commit);
    let history = load_view(root, None, View::History).unwrap();
    assert_eq!(history.rows.len(), 2);
    assert!(history.rows[0].metadata.contains("10000-01-01"));
}

#[test]
fn nested_project_limits_history_and_both_patches_to_the_launch_folder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = root.join("项目");
    let inside = project.join("source");
    let outside = root.join("other");
    run_git(root, &["init", "-q", "-b", "main"]);
    fs::write(&outside, "initial\n").unwrap();
    run_git(root, &["add", "--all"]);
    run_git(root, &["commit", "-qm", "outside only"]);
    run_git(root, &["switch", "-qc", "topic"]);
    fs::create_dir(&project).unwrap();
    fs::write(&inside, "inside\n").unwrap();
    fs::write(&outside, "outside\n").unwrap();
    run_git(root, &["add", "--all"]);
    run_git(root, &["commit", "-qm", "修改源码"]);
    run_git(root, &["switch", "-q", "main"]);
    run_git(root, &["merge", "--no-ff", "-qm", "merge topic", "topic"]);
    run_git(root, &["config", "i18n.logOutputEncoding", "GBK"]);

    let all = load_view(root, None, View::History).unwrap();
    assert_eq!(all.rows[0].text, "merge topic");
    let history = load_view(&project, None, View::History).unwrap();
    assert_eq!(history.rows.len(), 1);
    let commit = &history.rows[0];
    assert_eq!(commit.text, "修改源码");
    assert!(commit.metadata.contains("作者"));
    let patch = load_view(&project, None, View::Diff(commit.commit.clone())).unwrap();
    assert!(patch.rows.iter().any(|r| r.text == "+inside"));
    assert!(!patch.rows.iter().any(|r| r.text == "+outside"));

    fs::write(&inside, "edited inside\n").unwrap();
    fs::write(&outside, "edited outside\n").unwrap();
    let worktree = load_view(&project, None, View::Diff(None)).unwrap();
    assert!(worktree.rows.iter().any(|r| r.text == "+edited inside"));
    assert!(!worktree.rows.iter().any(|r| r.text == "+edited outside"));
}

#[test]
fn git_dock_switches_from_a_scoped_commit_to_current_changes_and_back() {
    use crate::views::git::Mode;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let selected = root.join("notes");
    let other = root.join("other");
    run_git(root, &["init", "-q"]);
    fs::write(&selected, "selected version\n").unwrap();
    fs::write(&other, "other version\n").unwrap();
    run_git(root, &["add", "--all"]);
    run_git(root, &["commit", "-qm", "Write notes"]);
    fs::write(&selected, "local edit\n").unwrap();
    fs::write(&other, "another edit\n").unwrap();

    let show = |mode: &Mode, path: Option<&Path>| load_view(root, path, mode.view()).unwrap().rows;
    let history = show(&Mode::History, Some(&selected));
    let commit = Mode::Commit(history[0].commit.clone().unwrap());
    let additions = |mode: &Mode, file| {
        show(mode, file)
            .into_iter()
            .filter(|r| r.text.starts_with('+') && !r.text.starts_with("+++"))
            .map(|r| r.copy_text())
            .collect::<Vec<_>>()
    };
    assert_eq!(additions(&commit, Some(&selected)), ["+selected version"]);
    assert_eq!(
        additions(&commit, None),
        ["+selected version", "+other version"]
    );
    assert_eq!(additions(&Mode::Worktree, Some(&selected)), ["+local edit"]);
    assert_eq!(show(&Mode::History, Some(&selected))[0].text, "Write notes");
}

#[cfg(unix)]
#[test]
fn code_and_hex_edits_preserve_exact_bytes_and_file_mode() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("script.py");
    let before = "\u{feff}def f():\r\n\treturn '你好'\r\n";
    fs::write(&path, before).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o750)).unwrap();
    let read = |view| load_view(root, Some(&path), view).unwrap().source.unwrap();
    let text = read(View::Code);
    assert_eq!(
        text.chunks().collect::<Vec<_>>().concat(),
        before.as_bytes()
    );
    let after = before.replace("你好", "世界");
    let draft = text.text.as_ref().unwrap().to_string();
    assert!(draft.starts_with("def"));
    let updated = save_text(
        root,
        &path,
        &text,
        draft.replace("你好", "世界").into(),
        text.encoding,
    )
    .unwrap();
    assert_eq!(fs::read(&path).unwrap(), after.as_bytes());
    assert_eq!(path.metadata().unwrap().mode() & 0o777, 0o750);
    assert_eq!(updated.inode(), load_dir(root).unwrap()[0].inode);
    save(root, &path, &updated, &[0, 0xff, 0x7f]).unwrap();
    let hex = read(View::Code);
    assert_eq!(hex.bytes, [0, 0xff, 0x7f]);
    let mut edited = hex.bytes.clone();
    edited[1] = 0xc3;
    save(root, &path, &hex, &edited).unwrap();
    assert_eq!(fs::read(path).unwrap(), [0, 0xc3, 0x7f]);
}

#[test]
fn utf16_edits_keep_byte_order_line_endings_and_signature() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("notes");
    for (name, signature, encode) in [
        (
            "UTF-16LE BOM",
            b"\xff\xfe".as_slice(),
            u16::to_le_bytes as fn(u16) -> [u8; 2],
        ),
        ("UTF-16BE BOM", b"\xfe\xff".as_slice(), u16::to_be_bytes),
        ("UTF-16LE", b"".as_slice(), u16::to_le_bytes),
        ("UTF-16BE", b"".as_slice(), u16::to_be_bytes),
    ] {
        let bytes = |s: &str| {
            let mut out = signature.to_vec();
            out.extend(s.encode_utf16().flat_map(encode));
            out
        };
        let before = "Hello, 世界🌎\r\n";
        let after = "Hello, 中文🌎!\r\n";
        fs::write(&path, bytes(before)).unwrap();
        let source = load_view(root, Some(&path), View::Code)
            .unwrap()
            .source
            .unwrap();
        assert_eq!(source.encoding.label(), name);
        assert_eq!(
            source.text.as_ref().map(ToString::to_string).as_deref(),
            Some(before)
        );
        save_text(root, &path, &source, after.into(), source.encoding).unwrap();
        assert_eq!(fs::read(&path).unwrap(), bytes(after));
    }
}

#[test]
fn a_save_never_changes_other_bytes_without_consent() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("notes.txt");
    for (label, bytes, text, rewritten) in [
        // Encoders write these characters as 0x80 and 0x81e0.
        (
            "GBK",
            b"\xa2\xe3\n".as_slice(),
            "€\n",
            b"\x80\n!".as_slice(),
        ),
        ("Shift_JIS", b"\x87\x90\n", "≒\n", b"\x81\xe0\n!"),
    ] {
        fs::write(&path, bytes).unwrap();
        let encoding = *Encoding::ALL.iter().find(|e| e.label() == label).unwrap();
        let source = load_view(root, Some(&path), View::Encoded(encoding))
            .unwrap()
            .source
            .unwrap();
        assert_eq!(source.text.as_ref().unwrap().to_string(), text);
        let edited = || Rope::from(format!("{text}!"));
        let error = save_text(root, &path, &source, edited(), encoding).unwrap_err();
        assert_eq!(error, rewrite_warning(encoding));
        assert!(error.contains(label) && error.contains("UTF-8"), "{error}");
        assert_eq!(fs::read(&path).unwrap(), bytes);
        // The saved bytes are the usual ones, so the next save asks nothing.
        let saved = convert_text(root, &path, &source, edited(), encoding, true).unwrap();
        assert_eq!(fs::read(&path).unwrap(), rewritten);
        save_text(root, &path, &saved, edited(), encoding).unwrap();

        fs::write(&path, bytes).unwrap();
        let source = load_view(root, Some(&path), View::Encoded(encoding))
            .unwrap()
            .source
            .unwrap();
        save_text(root, &path, &source, edited(), Encoding::UTF8).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), format!("{text}!"));
    }
}

#[test]
fn reopen_legacy_text_convert_to_utf8_and_reject_lossy_saves() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("notes.bin");
    for (label, bytes, decoded, edited, expected) in [
        (
            "GBK",
            b"\xd6\xd0\xce\xc4\r\n".as_slice(),
            "中文\r\n",
            "你好\r\n",
            b"\xc4\xe3\xba\xc3\r\n".as_slice(),
        ),
        ("windows-1252", b"caf\xe9", "café", "5\u{20ac}", b"5\x80"),
    ] {
        fs::write(&path, bytes).unwrap();
        let read = |view| load_view(root, Some(&path), view);
        assert!(!read(View::Code).unwrap().binary);
        assert!(read(View::Encoded(Encoding::UTF8)).is_err());
        let encoding = *Encoding::ALL.iter().find(|e| e.label() == label).unwrap();
        let source = read(View::Encoded(encoding)).unwrap().source.unwrap();
        assert_eq!(
            source.text.as_ref().map(ToString::to_string).as_deref(),
            Some(decoded)
        );
        let updated = save_text(root, &path, &source, edited.into(), encoding).unwrap();
        assert_eq!(fs::read(&path).unwrap(), expected);
        let draft = format!("{edited}🌎");
        let err = save_text(root, &path, &updated, draft.as_str().into(), encoding).unwrap_err();
        assert!(err.contains("UTF-8"));
        assert_eq!(fs::read(&path).unwrap(), expected);
        save_text(root, &path, &updated, draft.as_str().into(), Encoding::UTF8).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), draft);
        assert_eq!(
            read(View::Code)
                .unwrap()
                .source
                .unwrap()
                .text
                .unwrap()
                .to_string(),
            draft
        );
    }
}

#[test]
fn large_utf8_backup_round_trips_boundaries_and_detects_external_edits() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("settings.json.backup.123");
    for signature in ["", "\u{feff}"] {
        let start = "x".repeat(BYTES - signature.len());
        let text = start + "中" + &"一二三\t🙂\r\n".repeat(300_000);
        fs::write(&path, format!("{signature}{text}")).unwrap();
        let read = || {
            load_view(root, Some(&path), View::Code)
                .unwrap()
                .source
                .unwrap()
        };
        let original = read();
        assert!(original.bytes.is_empty());
        let mut draft = original.text.clone().unwrap();
        assert_eq!(draft.to_string(), text);
        draft.insert(draft.byte_len(), "末");
        let updated = save_text(root, &path, &original, draft, original.encoding).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            format!("{signature}{text}末")
        );
        assert_eq!(read().text, updated.text);
        fs::write(&path, format!("{signature}{text}变")).unwrap();
        assert!(save_text(root, &path, &updated, Rope::from("new"), updated.encoding).is_err());
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            format!("{signature}{text}变")
        );
    }
}

#[test]
fn hex_edits_reach_the_end_of_a_full_binary_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("report.txt");
    let mut bytes = vec![0; BYTES];
    fs::write(&path, &bytes).unwrap();
    let doc = load_view(root, Some(&path), View::Code).unwrap();
    assert!(doc.binary && !doc.truncated);
    bytes[BYTES - 1] = 0xff;
    save(root, &path, &doc.source.unwrap(), &bytes).unwrap();
    assert_eq!(fs::read(&path).unwrap(), bytes);
}

#[test]
fn conflicting_save_keeps_external_edits_and_cleans_up() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("config");
    fs::write(&path, "old").unwrap();
    let source = load_view(root, Some(&path), View::Code)
        .unwrap()
        .source
        .unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"old");
    let writer = fs::File::open(&path).unwrap();
    writer.lock().unwrap();
    assert!(save(root, &path, &source, b"edited").is_err());
    drop(writer);
    assert_eq!(fs::read(&path).unwrap(), b"old");
    fs::write(&path, "new").unwrap();
    assert!(save(root, &path, &source, b"edited").is_err());
    assert_eq!(fs::read(&path).unwrap(), b"new");
    fs::rename(&path, root.join("previous")).unwrap();
    fs::write(&path, "old").unwrap();
    assert!(save(root, &path, &source, b"edited").is_err());
    assert_eq!(fs::read(&path).unwrap(), b"old");
    assert_eq!(fs::read_dir(root).unwrap().count(), 2);
    fs::remove_file(&path).unwrap();
    assert_eq!(save(root, &path, &source, b"edited").unwrap_err(), gone());
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
}

#[test]
fn save_replaces_only_plain_writable_files_of_the_same_user_and_group() {
    let ours = (1000, 100);
    for mode in [0o100644, 0o100600, 0o100755, 0o100200] {
        assert!(may_replace(mode, ours, ours), "{mode:o}");
    }
    for mode in [0o104755, 0o102755, 0o101644, 0o100444] {
        assert!(!may_replace(mode, ours, ours), "{mode:o}");
    }
    assert!(!may_replace(0o100666, (0, 100), ours));
    assert!(!may_replace(0o100666, (1000, 0), ours));
}

#[cfg(unix)]
#[test]
fn read_only_files_hard_links_and_redirected_parents_are_never_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    let sub = root.join("source");
    fs::create_dir_all(&sub).unwrap();
    let path = sub.join("file");
    fs::write(&path, "original").unwrap();
    let source = load_view(&root, Some(&path), View::Code)
        .unwrap()
        .source
        .unwrap();
    let edit = || save(&root, &path, &source, b"modified");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
    assert!(edit().is_err());
    for special in [0o4755, 0o2755, 0o1644] {
        fs::set_permissions(&path, fs::Permissions::from_mode(special)).unwrap();
        // Some systems drop a bit that they do not allow here.
        if path.metadata().unwrap().mode() & 0o7000 != 0 {
            assert!(edit().is_err(), "{special:o}");
            assert_eq!(path.metadata().unwrap().mode() & 0o7777, special);
        }
    }
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    // Without root, a file can only go to another group of this user.
    let own = path.metadata().unwrap().gid();
    let groups = Command::new("id").arg("-G").output().unwrap().stdout;
    let groups = String::from_utf8(groups).unwrap();
    let mut groups = groups.split_whitespace().map(|id| id.parse().unwrap());
    if let Some(other) = groups.find(|group| *group != own)
        && std::os::unix::fs::chown(&path, None, Some(other)).is_ok()
    {
        assert!(edit().is_err());
        std::os::unix::fs::chown(&path, None, Some(own)).unwrap();
    }
    let link = sub.join("link");
    fs::hard_link(&path, &link).unwrap();
    assert!(edit().is_err());
    fs::remove_file(link).unwrap();
    let outside = dir.path().join("outside");
    fs::rename(&sub, &outside).unwrap();
    symlink(&outside, &sub).unwrap();
    assert!(load_view(&root, Some(&path), View::Code).is_err());
    assert!(edit().is_err());
    assert!(save(&root, &outside.join("file"), &source, b"modified").is_err());
    assert_eq!(fs::read(path).unwrap(), b"original");
}

#[test]
fn language_families_highlight_edited_source_beyond_the_reader_budget() {
    for (name, text, key) in [
        ("main.rs", "fn demo() {}", "fn"),
        ("setup", "#!/usr/bin/env python3\ndef greet(): pass", "def"),
        ("page.tsx", "export const message = '你好';", "const"),
        ("app.go", "func main() {}", "func"),
        ("core.CPP", "int main() {}", "int"),
        ("Makefile", "check:\n\techo ready", "check:"),
        ("Dockerfile.dev", "FROM ubuntu", "FROM"),
        ("build.sh", r#"echo "$LANG""#, "echo"),
        (".env.local", "KEY=abc", "KEY="),
        ("config.yaml", "项目: true", "项目:"),
        ("Cargo.toml", "[package]\nname = 'ok'", "[package]"),
        ("page.html", "<a id='你好'>", "<a"),
        ("page.css", ".main { color: red }", "color:"),
        ("query.sql", "SELECT 42", "SELECT"),
        ("init.lua", "local n = 1", "local"),
        ("README.md", "# 文档", "# 文档"),
        ("fix.diff", "+new", "+new"),
    ] {
        let spans = syntax::spans(name, text);
        assert!(
            spans.iter().any(|(range, _)| &text[range.clone()] == key),
            "{name}: {spans:?}"
        );
        assert!(spans.windows(2).all(|a| a[0].0.end <= a[1].0.start));
    }
    for name in ["main.rs", "main.ts"] {
        let source = "// 遍历\n".repeat(4096) + "const VALUE = 92;";
        let spans = syntax::spans(name, &source);
        assert!(
            spans
                .iter()
                .any(|(r, _)| r.start > 32768 && &source[r.clone()] == "92")
        );
    }
    assert!(syntax::spans("notes.txt", "const value = 'ok';").is_empty());
}

#[cfg(unix)]
#[test]
fn files_footer_shows_permissions_and_sizes_without_counting_directory_contents() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("folder");
    let file = dir.path().join("sample");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("nested"), b"inside").unwrap();
    fs::set_permissions(folder, fs::Permissions::from_mode(0o1750)).unwrap();
    fs::write(&file, vec![b'a'; 1536]).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
    let rows = load_dir(dir.path()).unwrap();
    let folder = rows[0].details.unwrap();
    assert!(rows[1].details.is_none());
    let sample = rows[1].fetch_details().unwrap();
    assert_eq!(folder.permissions(), "drwxr-x--T  1750");
    assert_eq!(folder.size(), None);
    assert_eq!(sample.permissions(), "-rw-r-----  0640");
    assert_eq!(sample.size().as_deref(), Some("1.5 KiB"));
    let source = load_view(dir.path(), Some(&file), View::Code)
        .unwrap()
        .source
        .unwrap();
    let saved = save(dir.path(), &file, &source, b"saved").unwrap();
    assert_eq!(saved.details().size().as_deref(), Some("5 B"));
}

#[test]
fn directory_preview_is_followed_by_all_files_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for number in (0..2200).rev() {
        fs::File::create(root.join(format!("{number:04}"))).unwrap();
    }
    let mut shown = false;
    let entries = list_directory(root, |first| {
        assert!(!first.is_empty() && first.len() < 2200);
        assert!(first.windows(2).all(|pair| pair[0].path < pair[1].path));
        shown = true;
    })
    .unwrap();
    assert!(shown);
    assert_eq!(entries.len(), 2200);
    for (number, entry) in entries.iter().enumerate() {
        assert_eq!(entry.path, root.join(format!("{number:04}")));
        assert!(entry.details.is_none());
    }
    let last = entries.last().unwrap();
    fs::write(&last.path, b"updated").unwrap();
    assert_eq!(last.fetch_details().unwrap().bytes, Some(7));
}

#[test]
fn an_open_document_tracks_renames_and_detects_same_size_replacements() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("original.txt");
    let renamed = root.join("renamed.txt");
    fs::write(&path, "original").unwrap();
    let source = load_view(root, Some(&path), View::Code)
        .unwrap()
        .source
        .unwrap();
    fs::rename(&path, &renamed).unwrap();
    assert!(!changed_on_disk(source.metadata(), root, &renamed));
    fs::write(&path, "external").unwrap();
    fs::rename(&path, &renamed).unwrap();
    assert!(changed_on_disk(source.metadata(), root, &renamed));
    assert!(
        save_text(
            root,
            &renamed,
            &source,
            Rope::from("edited"),
            source.encoding
        )
        .is_err()
    );
    assert_eq!(fs::read_to_string(&renamed).unwrap(), "external");
}

#[test]
fn a_touched_file_keeps_its_document_and_a_changed_page_stays_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("notes.txt");
    let open = || {
        load_view(root, Some(&path), View::Code)
            .unwrap()
            .source
            .unwrap()
    };
    fs::write(&path, "one\ntwo\n").unwrap();
    let source = open();
    assert!(matches!(reread(&source, root, &path, false), Reread::Same));
    let file = fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(std::time::UNIX_EPOCH).unwrap();
    let Reread::Touched(touched) = reread(&source, root, &path, true) else {
        panic!("the content is the same");
    };
    assert!(matches!(reread(&touched, root, &path, false), Reread::Same));

    fs::write(&path, "one\n2\n").unwrap();
    assert!(matches!(reread(&touched, root, &path, true), Reread::Other));
    let Reread::Text(next, _) = reread(&touched, root, &path, false) else {
        panic!("the text changed");
    };
    assert_eq!(next.text.as_ref().unwrap(), "one\n2\n");
    // Without its file, a document keeps its text, but cannot bring the file back.
    fs::remove_file(&path).unwrap();
    for edited in [false, true] {
        assert!(matches!(reread(&next, root, &path, edited), Reread::Same));
    }
    assert!(save_text(root, &path, &next, "3".into(), next.encoding).is_err());
    assert!(!path.exists());
    fs::write(&path, "again\n").unwrap();
    assert!(matches!(
        reread(&next, root, &path, false),
        Reread::Text(..)
    ));

    let line = "0123456789abcde\n";
    fs::write(&path, line.repeat(5 * 1024 * 1024)).unwrap();
    let middle = load_segment(root, &path, &open(), Segment::At(40 * 1024 * 1024)).unwrap();
    let mut log = fs::File::options().append(true).open(&path).unwrap();
    io::Write::write_all(&mut log, b"appended\n").unwrap();
    let Reread::Text(next, _) = reread(&middle, root, &path, false) else {
        panic!("the log grew");
    };
    let (old, new) = (middle.page.unwrap(), next.page.unwrap());
    assert_eq!((new.start, new.end), (old.start, old.end));
    assert_eq!(new.total, old.total + 9);
}

#[test]
fn a_document_stays_while_its_folder_is_something_else() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (folder, away) = (root.join("notes"), root.join("away"));
    let path = folder.join("a.txt");
    fs::create_dir(&folder).unwrap();
    fs::write(&path, "one").unwrap();
    let doc = load_view(root, Some(&path), View::Code).unwrap();
    let source = doc.source.unwrap();
    let kept = || matches!(reread(&source, root, &path, false), Reread::Same);
    fs::rename(&folder, &away).unwrap();
    fs::write(&folder, "a file").unwrap();
    assert!(kept());
    fs::remove_file(&folder).unwrap();
    fs::write(away.join("a.txt"), "other").unwrap();
    #[cfg(unix)]
    {
        symlink(&away, &folder).unwrap();
        assert!(kept());
        fs::remove_file(&folder).unwrap();
    }
    fs::rename(&away, &folder).unwrap();
    assert!(!kept());
}

#[test]
fn a_changed_file_keeps_the_chosen_encoding_while_it_still_fits() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("notes.txt");
    let encoding = *Encoding::ALL
        .iter()
        .find(|e| e.label() == "Shift_JIS")
        .unwrap();
    fs::write(&path, "one").unwrap();
    let source = load_view(root, Some(&path), View::Encoded(encoding))
        .unwrap()
        .source
        .unwrap();
    let source = save_text(root, &path, &source, "two".into(), encoding).unwrap();
    for (text, expected) in [("three", encoding), ("中文", Encoding::UTF8)] {
        fs::write(&path, text).unwrap();
        let Reread::Text(next, _) = reread(&source, root, &path, false) else {
            panic!("the text changed");
        };
        assert_eq!(next.encoding, expected);
        assert_eq!(next.text.as_ref().unwrap(), text);
    }
}

#[test]
fn a_log_that_grows_during_the_read_still_opens() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("build.log");
    fs::write(&path, "one\n").unwrap();
    let before = path.info().unwrap();
    let read = || {
        let mut file = fs::File::open(&path).unwrap();
        read_utf8(&mut file, String::new(), &[], &before)
    };
    fs::write(&path, "one\ntwo\n").unwrap();
    assert_eq!(read().unwrap(), "one\n");
    fs::write(&path, "1\n").unwrap();
    assert!(read().is_err());
}

#[test]
fn text_with_a_late_control_or_legacy_byte_opens_as_partial_hex() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("build.log");
    for tail in [&b"\x1b[0m"[..], b"\0", b"\xe9 legacy"] {
        let mut bytes = vec![b'a'; BYTES + 10];
        bytes.extend_from_slice(tail);
        fs::write(&path, bytes).unwrap();
        let doc = load_view(dir.path(), Some(&path), View::Code).unwrap();
        assert!(doc.binary && doc.truncated && doc.source.is_none());
        assert_eq!(doc.rows.len(), ROWS);
        assert!(!changed_on_disk(
            doc.metadata.as_ref().unwrap(),
            dir.path(),
            &path
        ));
        let explicit = View::Encoded(Encoding::UTF8);
        assert!(load_view(dir.path(), Some(&path), explicit).is_err());
    }
}

#[test]
fn a_new_document_never_replaces_a_file() {
    let project = tempfile::tempdir().unwrap();
    let (root, path) = (project.path(), project.path().join("new.txt"));
    let blank = Source::blank();
    let save = |text: &str| save_text(root, &path, &blank, Rope::from(text), Encoding::UTF8);
    let saved = save("first").unwrap();
    assert!(!saved.is_new());
    assert!(save("second").is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "first");
    save_text(root, &path, &saved, Rope::from("edited"), Encoding::UTF8).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "edited");
}

#[test]
fn hidden_directions_show_in_a_diff_and_copy_as_they_are() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    run_git(root, &["init", "-q"]);
    let name = "photo\u{202e}gpj.sh";
    let line = "if (admin\u{2066}) // שלום";
    fs::write(root.join(name), line).unwrap();
    run_git(root, &["add", "--all"]);
    run_git(root, &["commit", "-qm", "Fix\u{202e} it\n\nمرحبا\u{2069}"]);

    let history = load_view(root, None, View::History).unwrap().rows;
    assert_eq!(history[0].text, "Fix⇄ it");
    let commit = View::Diff(history[0].commit.clone());
    let doc = load_view(root, None, commit).unwrap();
    let row = doc.rows.iter().find(|r| r.text.starts_with("+if"));
    let row = row.unwrap();
    assert_eq!(row.text, "+if (admin⇄) // שלום");
    assert_eq!(row.copy_text(), format!("+{line}"));
    let patch = doc.patch.unwrap();
    let fields: Vec<_> = patch.message.iter().map(|r| &*r.text).collect();
    let id = history[0].commit.as_ref().unwrap();
    assert_eq!(fields[0], format!("Commit: {id}"));
    // The first commit names no parents.
    assert!(fields[1].starts_with("Author: ") && fields[1].ends_with('>'));
    assert!(fields[2].starts_with("Author Date: ") && fields[2].contains(" UTC"));
    assert!(fields[4].starts_with("Committer Date: ") && fields[4].contains(" UTC"));
    assert_eq!(fields[5..], ["", "Fix⇄ it", "", "مرحبا⇄"]);
    assert_eq!(patch.message[6].copy_text(), "Fix\u{202e} it");
    assert_eq!(patch.files[0].path, "photo⇄gpj.sh");
    let file = patch.files[0].path_in_project.as_deref();
    assert_eq!(file, Some(root.join(name).as_path()));
}

#[test]
fn an_office_document_shows_its_pages_and_rich_text_opens_as_text() {
    let dir = tempfile::tempdir().unwrap();
    let odt = dir.path().join("a.bin");
    let mut document = office::tests::text_document("Pictures/none.png");
    document.rewind().unwrap();
    std::io::copy(&mut document, &mut fs::File::create(&odt).unwrap()).unwrap();
    let rtf = dir.path().join("a.rtf");
    fs::write(&rtf, r"{\rtf1 One\page Two}").unwrap();
    let load = |path: &Path, view| load_view(dir.path(), Some(path), view).unwrap();
    if !office::installed() {
        // Nothing hints at a program that is missing.
        let description = load(&odt, View::Code).inspection;
        let mime = "application/vnd.oasis.opendocument.text";
        assert!(matches!(
            description,
            Some(Inspection::Description { facts, error: None }) if facts == [mime]
        ));
        assert!(load(&rtf, View::Code).inspection.is_none());
        return;
    }
    let text = load(&rtf, View::Code);
    let choice = text.inspection.unwrap();
    assert!(choice.mode().is_some() && !choice.first());
    assert!(text.source.unwrap().text.is_some());
    let marked = dir.path().join("b.rtf");
    fs::write(&marked, "\u{feff}{\\rtf1 One}").unwrap();
    assert!(load(&marked, View::Code).inspection.is_none());
    if !office::poppler() {
        return;
    }
    assert!(load(&odt, View::Code).inspection.unwrap().first());
    let second = load(&rtf, View::Pdf(2));
    assert!(second.source.unwrap().text.is_some());
    let pages = second.inspection.unwrap();
    assert!(
        matches!(
            pages,
            Inspection::Media {
                page: 2,
                total: 2,
                ..
            }
        ),
        "{pages:?}"
    );
}

#[test]
fn a_new_file_appears_whole_and_replaces_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("new.txt");
    let text = "0123456789abcdef".repeat(1 << 20);
    let save = || save(dir.path(), &path, &Source::blank(), text.as_bytes());
    let seen = std::thread::scope(|scope| {
        let watcher = scope.spawn(|| {
            loop {
                if let Ok(info) = fs::metadata(&path) {
                    return info.len();
                }
            }
        });
        let saved = save().unwrap();
        assert_eq!(saved.inode(), path.info().unwrap().ino());
        watcher.join().unwrap()
    });
    assert_eq!(seen, text.len() as u64);
    fs::write(&path, "other").unwrap();
    assert!(save().is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "other");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}
