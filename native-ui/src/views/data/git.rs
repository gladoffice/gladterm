//! Use Git's own history and patch generation, with literal pathspecs.
use super::{BYTES, Document, Row, display, lines};
use crate::{
    i18n::{msg, tr},
    platform::process,
};
use std::{
    io,
    path::Path,
    process::{Command, Stdio},
};

fn git(root: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(root)
        .env_clear()
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", process::NULL_DEVICE)
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .args([
            "--no-pager",
            "--no-optional-locks",
            "--literal-pathspecs",
            "-c",
            "core.fsmonitor=false",
            "-c",
            &format!("core.hooksPath={}", process::NULL_DEVICE),
            "-c",
            "core.quotePath=false",
            "-c",
            "core.bigFileThreshold=8m",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

fn run(cmd: &mut Command) -> Result<(String, bool), String> {
    let mut child = cmd.spawn().map_err(|e| {
        msg(
            "Cannot start Git. Check the folder and Git installation. {}",
            &[&e],
        )
    })?;
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let result = process::output(&mut child, &mut out, &mut err, BYTES);
    let truncated = out.len() > BYTES;
    if !truncated {
        match result {
            Ok(status) if status.success() => {}
            Err(e) if e.kind() == io::ErrorKind::TimedOut => {
                return Err(
                    tr("Git timed out. Select a single file or try a smaller repository.").into(),
                );
            }
            _ if !err.is_empty() => return Err(String::from_utf8_lossy(&err).trim().to_owned()),
            Ok(status) => return Err(msg("Git failed ({}). Check the repository.", &[&status])),
            Err(e) => return Err(msg("Cannot read Git output. {}", &[&e])),
        }
    }
    out.truncate(BYTES);
    Ok((String::from_utf8_lossy(&out).into_owned(), truncated))
}

fn full_id(id: &str) -> bool {
    matches!(id.len(), 40 | 64) && id.bytes().all(|c| c.is_ascii_hexdigit())
}

fn pathspec<'a>(root: &Path, file: Option<&'a Path>) -> Option<&'a Path> {
    // Restrict nested projects to their launch directory. At the worktree root,
    // even a "." pathspec would hide some merges and empty commits from log.
    file.or_else(|| (!root.join(".git").exists()).then_some(Path::new(".")))
}

pub(super) fn history(root: &Path, file: Option<&Path>) -> Result<Document, String> {
    let mut cmd = git(root);
    cmd.args([
        "log",
        "-201",
        "--no-show-signature",
        "--no-notes",
        "--no-decorate",
        "--encoding=UTF-8",
        "--format=%H%x00%cs%x00%an%x00%s",
        "--",
    ])
    .args(pathspec(root, file));
    let (mut log, truncated) = run(&mut cmd)?;
    if truncated {
        log.truncate(log.rfind('\n').unwrap_or(0));
    }
    let mut doc = Document {
        truncated,
        ..Default::default()
    };
    for line in log.lines() {
        if doc.rows.len() == 200 {
            doc.truncated = true;
            break;
        }
        let mut fields = line.splitn(4, '\0');
        let (Some(id), Some(date), Some(author), Some(subject)) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            return Err(tr("Cannot read the Git commit fields.").into());
        };
        // Years past 9999 are valid, and Git leaves a malformed date empty.
        if !full_id(id) || !date.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
            return Err(tr("Invalid commit ID or date returned by Git.").into());
        }
        doc.rows.push(Row {
            text: display(subject, &mut doc.truncated),
            metadata: format!(
                "{}  {date}  {}",
                &id[..8],
                display(author, &mut doc.truncated)
            ),
            commit: Some(id.to_owned()),
            ..Default::default()
        });
    }
    Ok(doc)
}

pub(super) fn diff(
    root: &Path,
    file: Option<&Path>,
    revision: Option<&str>,
) -> Result<Document, String> {
    let mut cmd = git(root);
    if let Some(id) = revision {
        if !full_id(id) {
            return Err(tr("Select a commit from Git history.").into());
        }
        cmd.args([
            "show",
            "--format=",
            "--no-show-signature",
            "--no-notes",
            "--diff-merges=first-parent",
        ]);
    } else {
        // --no-ext-diff and --no-textconv do not disable clean filters.
        let (keys, truncated) = run(git(root).args(["config", "-z", "--list", "--name-only"]))?;
        if truncated
            || keys.split('\0').any(|k| {
                k.starts_with("filter.") && (k.ends_with(".clean") || k.ends_with(".process"))
            })
        {
            return Err(tr("Cannot rule out a Git clean filter. Inspect working changes in a trusted Git client.").into());
        }
        cmd.arg("diff");
    }
    cmd.args([
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--no-renames",
        "--ignore-submodules=all",
        revision.unwrap_or("HEAD"),
        "--",
    ])
    .args(pathspec(root, file));
    let (text, truncated) = run(&mut cmd)?;
    let mut doc = lines(&text, truncated);
    for row in &mut doc.rows {
        let color = match row.text.as_bytes().first() {
            Some(b'+') => 0xb9df91,
            Some(b'-') => 0xff9797,
            Some(b'@') => 0x88c8ff,
            _ if row.text.starts_with("diff --git ") => 0xd4adff,
            _ => continue,
        };
        row.spans
            .push((0..row.text.len(), crate::theme::syntax::Ink::Fixed(color)));
    }
    Ok(doc)
}
