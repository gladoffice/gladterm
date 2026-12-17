use super::*;
use std::{
    os::unix::fs::{PermissionsExt, symlink},
    process::Command,
};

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
    let bytes = code.source.unwrap().bytes;
    let text = std::str::from_utf8(&bytes).unwrap();
    assert_eq!(text, "fn 示例() -> u8 { 42 }\r\n\t// 保留缩进\r\n");
    let spans = syntax::spans("示例.rs", text);
    assert!(spans.iter().any(|(r, _)| &text[r.clone()] == "42"));
    let hex = load_view(root, Some(&entries[1].path), View::Code).unwrap();
    assert!(hex.binary);
    assert_eq!(hex.source.unwrap().bytes, b"\0ABC\xff1234");
}

#[test]
fn large_previews_keep_utf8_boundaries_and_limit_rows() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("large");
    fs::write(&path, "x".repeat(BYTES - 1) + "中").unwrap();
    let code = load_view(dir.path(), Some(&path), View::Code).unwrap();
    assert!(code.truncated && !code.binary && code.source.is_none());
    assert!(code.rows[0].text.ends_with('…'));
    let hex = load_view(dir.path(), Some(&path), View::Hex).unwrap();
    assert!(hex.truncated && hex.source.is_none());
    assert_eq!(hex.rows.len(), ROWS);
    fs::write(&path, "中\n".repeat(ROWS + 1)).unwrap();
    let code = load_view(dir.path(), Some(&path), View::Code).unwrap();
    assert!(!code.truncated);
    assert!(code.rows.is_empty());
    assert_eq!(code.source.unwrap().bytes, fs::read(path).unwrap());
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
    assert_eq!(text.bytes, before.as_bytes());
    let after = before.replace("你好", "世界");
    let updated = save(root, &path, &text, after.as_bytes()).unwrap();
    assert_eq!(fs::read(&path).unwrap(), after.as_bytes());
    assert_eq!(path.metadata().unwrap().mode() & 0o777, 0o750);
    save(root, &path, &updated, &[0, 0xff, 0x7f]).unwrap();
    let hex = read(View::Hex);
    assert_eq!(hex.bytes, [0, 0xff, 0x7f]);
    let mut edited = hex.bytes.clone();
    edited[1] = 0xc3;
    save(root, &path, &hex, &edited).unwrap();
    assert_eq!(fs::read(path).unwrap(), [0, 0xc3, 0x7f]);
}

#[test]
fn conflict_or_oversize_save_keeps_external_edits_and_cleans_up() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("config");
    fs::write(&path, "old").unwrap();
    let source = load_view(root, Some(&path), View::Code)
        .unwrap()
        .source
        .unwrap();
    assert!(save(root, &path, &source, &vec![b'a'; BYTES + 1]).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"old");
    fs::write(&path, "new").unwrap();
    assert!(save(root, &path, &source, b"edited").is_err());
    assert_eq!(fs::read(&path).unwrap(), b"new");
    fs::rename(&path, root.join("previous")).unwrap();
    fs::write(&path, "old").unwrap();
    assert!(save(root, &path, &source, b"edited").is_err());
    assert_eq!(fs::read(&path).unwrap(), b"old");
    assert_eq!(fs::read_dir(root).unwrap().count(), 2);
}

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
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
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
fn preview_highlights_multiline_comments_and_copies_original_indentation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.ts");
    let text = "/* first\r\n\tsecond */ const n = 1;\r\n".to_owned() + &" ".repeat(BYTES);
    fs::write(&path, text).unwrap();
    let doc = load_view(dir.path(), Some(&path), View::Code).unwrap();
    assert!(doc.truncated && doc.source.is_none());
    let row = &doc.rows[1];
    assert_eq!(row.copy_text(), "\tsecond */ const n = 1;");
    assert_eq!(&row.text[row.spans[0].0.clone()], "    second */");
    assert_eq!(&row.text[row.spans[1].0.clone()], "const");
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
