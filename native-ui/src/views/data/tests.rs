use super::*;
use std::{os::unix::fs::symlink, process::Command};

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
    assert_eq!(entries.len(), 2);
    assert!(entries[0].is_dir);
    let entry = &load_dir(&entries[0].path).unwrap()[0];
    let code = load_view(root, Some(&entry.path), View::Code).unwrap();
    assert_eq!(code.rows[0].text, "fn 示例() -> u8 { 42 }");
    assert_eq!(code.rows[1].text, "    // 保留缩进");
    assert_eq!(code.rows[1].copy_text(), "\t// 保留缩进");
    let row = &code.rows[0];
    assert!(row.spans.iter().any(|(r, _)| &row.text[r.clone()] == "42"));
    let hex = load_view(root, Some(&entries[1].path), View::Code).unwrap();
    assert!(hex.binary);
    assert!(hex.rows[0].text.contains("00 41 42 43 ff 31 32 33"));
    assert!(hex.rows[1].text.starts_with("00000008  34"));
}

#[test]
fn large_previews_keep_utf8_boundaries_and_limit_rows() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("large");
    fs::write(&path, "x".repeat(BYTES - 1) + "中").unwrap();
    let code = load_view(dir.path(), Some(&path), View::Code).unwrap();
    assert!(code.truncated && !code.binary);
    assert!(code.rows[0].text.ends_with('…'));
    let hex = load_view(dir.path(), Some(&path), View::Hex).unwrap();
    assert!(hex.truncated);
    assert_eq!(hex.rows.len(), ROWS);
    fs::write(&path, "中\n".repeat(ROWS + 1)).unwrap();
    let code = load_view(dir.path(), Some(&path), View::Code).unwrap();
    assert!(code.truncated);
    assert_eq!(code.rows.len(), ROWS);
}

fn run_git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(root)
        .env_clear()
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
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

#[test]
fn history_opens_exact_commit_and_diff_uses_literal_paths_without_external_tools() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert!(load_view(root, None, View::History).is_err());
    run_git(root, &["init", "-q"]);
    let path = root.join(":(glob)*中文 [1].rs");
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
