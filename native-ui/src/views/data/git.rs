//! Use Git's own history and patch generation, with literal pathspecs.
use super::{BYTES, Document, Row, display, lines};
use crate::{
    i18n::{msg, tr},
    platform::{files, process},
};
use gladterm_control::git::{self as command, Answer, Failure, PAGE, Repository, full_id};
#[cfg(windows)]
use std::process::Stdio;
use std::{
    fmt::Display,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

pub(in crate::views) mod source;
pub(in crate::views) mod status;

/// Git without the hooks of the repository.
fn without_hooks(root: &Path) -> Command {
    command::without_hooks(git_base(root))
}

/// Git for queries that skip the user's settings.
pub(in crate::views) fn git(root: &Path) -> Command {
    let outside = || git_base(Path::new("/"));
    command::automatic(git_base(root), outside, |cmd| ask(cmd, true))
}

/// Automatic queries skip the user's settings, because these can run programs.
#[cfg(not(windows))]
fn safe_settings() -> &'static Path {
    Path::new(process::NULL_DEVICE)
}

/// Git for Windows converts line ends for every user. Without this setting all
/// text files would look changed. A file, unlike an option, leaves the last
/// word to the repository.
#[cfg(windows)]
fn safe_settings() -> &'static Path {
    use std::io::Write as _;
    static FILE: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    let file = FILE.get_or_init(|| {
        let folder = gladterm_control::runtime_dir().ok()?;
        gladterm_control::private_dir(&folder).ok()?;
        let mut cmd = Command::new(command::program());
        gladterm_control::without_console(&mut cmd);
        cmd.current_dir(&folder)
            .env_clear()
            .envs(process::needed())
            .envs(command::home())
            .args(["config", "--get", "core.autocrlf"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let (value, _) = run_output(&mut cmd, true).ok()?;
        let value = value.trim().to_lowercase();
        if !matches!(&*value, "true" | "input") {
            return None;
        }
        let mut file = tempfile::NamedTempFile::new_in(&folder).ok()?;
        writeln!(file, "[core]\n\tautocrlf = {value}").ok()?;
        let path = folder.join("git-settings");
        file.persist(&path).ok()?;
        Some(path)
    });
    file.as_deref().unwrap_or(Path::new(process::NULL_DEVICE))
}

fn git_base(root: &Path) -> Command {
    let cmd = command::base(root, safe_settings());
    #[cfg(test)]
    let cmd = with_other_owner(cmd);
    cmd
}

#[cfg(test)]
fn with_other_owner(mut cmd: Command) -> Command {
    if std::env::var_os("GLADTERM_TEST_OTHER_OWNER").is_some() {
        cmd.env("GIT_TEST_ASSUME_DIFFERENT_OWNER", "1");
        // The system can trust every folder, as on the computers of GitHub.
        cmd.env("GIT_CONFIG_SYSTEM", process::NULL_DEVICE);
    }
    cmd
}

fn explain(failure: Failure) -> String {
    match failure {
        Failure::Late => {
            tr("Git timed out. Select a single file or try a smaller repository.").into()
        }
        Failure::Missing(e) => msg(
            "Cannot start Git. Check the folder and Git installation. {}",
            &[&e],
        ),
        Failure::Git(words) => words,
        Failure::Other(text, args) => {
            let args: Vec<_> = args.iter().map(|arg| arg as &dyn Display).collect();
            msg(text, &args)
        }
    }
}

fn run(cmd: &mut Command) -> Result<(String, bool), String> {
    run_output(cmd, false)
}

fn run_output(cmd: &mut Command, diff_exit: bool) -> Result<(String, bool), String> {
    Ok(text(run_bytes(cmd, diff_exit)?))
}

fn text((out, truncated): Answer) -> (String, bool) {
    (String::from_utf8_lossy(&out).into_owned(), truncated)
}

fn run_bytes(cmd: &mut Command, diff_exit: bool) -> Result<Answer, String> {
    ask(cmd, diff_exit).map_err(explain)
}

fn ask(cmd: &mut Command, diff_exit: bool) -> Result<Answer, Failure> {
    ask_limited(cmd, diff_exit, BYTES, process::PATIENCE)
}

pub(in crate::views) fn run_limited(
    cmd: &mut Command,
    diff_exit: bool,
    limit: usize,
    patience: Duration,
) -> Result<Answer, String> {
    ask_limited(cmd, diff_exit, limit, patience).map_err(explain)
}

fn ask_limited(
    cmd: &mut Command,
    diff_exit: bool,
    limit: usize,
    patience: Duration,
) -> Result<Answer, Failure> {
    command::run(cmd, diff_exit, limit, |child, out, err| {
        process::output(child, out, err, limit, patience)
    })
}

/// Ask about a repository, with the same answers as on a host.
fn about<T>(
    root: &Path,
    command: &dyn Fn() -> Command,
    question: impl FnOnce(Repository) -> Result<T, Failure>,
) -> Result<T, String> {
    let run = |cmd: &mut Command| ask(cmd, false);
    question(Repository {
        root,
        resolve: files::canonicalize,
        command,
        run: &run,
    })
    .map_err(explain)
}

fn check_filters(root: &Path, command: impl Fn() -> Command) -> Result<(), String> {
    about(root, &command, |repository| repository.check_filters())
}

fn pathspec<'a>(root: &Path, file: Option<&'a Path>) -> Option<&'a Path> {
    // Restrict nested projects to their launch directory. At the worktree root,
    // even a "." pathspec would hide some merges and empty commits from log.
    file.or_else(|| (!root.join(".git").exists()).then_some(Path::new(".")))
}

#[derive(Debug, Default)]
pub(in crate::views) struct History {
    pub graph: Vec<Node>,
    pub columns: usize,
    pub next: Option<Cursor>,
    /// Why older commits did not load.
    pub failure: Option<String>,
}

#[derive(Debug, PartialEq)]
pub(in crate::views) struct Node {
    pub lane: usize,
    pub incoming: u8,
    pub parents: u8,
    pub refs: String,
}

/// The branch at HEAD, named like in `git status`. None without a repository.
pub(in crate::views) fn branch(root: &Path) -> Option<String> {
    let mut cmd = git(root);
    // A detached HEAD ends with 1 and prints nothing.
    let (head, _) = run_output(cmd.args(["symbolic-ref", "-q", "HEAD"]), true).ok()?;
    let head = head.trim_end();
    let name = head.strip_prefix("refs/heads/").unwrap_or(head);
    Some(if name.is_empty() { "(detached)" } else { name }.to_owned())
}

#[derive(Debug, Clone, Default)]
pub(in crate::views) struct Cursor {
    // At a page break we only need destinations of unfinished edges.
    lanes: Vec<Option<String>>,
    /// How many commits are known.
    pub offset: usize,
    last: String,
}

impl Cursor {
    fn locate(&self, id: &str) -> Option<usize> {
        self.lanes.iter().position(|v| v.as_deref() == Some(id))
    }

    fn vacancy(&self) -> usize {
        self.lanes
            .iter()
            .position(Option::is_none)
            .unwrap_or(self.lanes.len())
    }

    fn node(&mut self, id: &str, parents: &str, refs: String) -> Node {
        let incoming = self
            .lanes
            .iter()
            .take(8)
            .enumerate()
            .fold(0, |mask, (i, entry)| {
                mask | (u8::from(entry.is_some()) << i)
            });
        let lane = self.locate(id).unwrap_or_else(|| self.vacancy());
        if let Some(slot) = self.lanes.get_mut(lane) {
            *slot = None;
        }
        let mut branches = 0;
        for (i, parent) in parents.split_ascii_whitespace().enumerate() {
            let column = self.locate(parent).unwrap_or_else(|| {
                // Keep the first parent on the same rail. Other tips occupy holes,
                // leaving unrelated rails in place until their own commit arrives.
                let column = if i == 0 { lane } else { self.vacancy() };
                if column == self.lanes.len() {
                    self.lanes.push(None);
                }
                self.lanes[column] = Some(parent.into());
                column
            });
            if column < 8 {
                branches |= 1 << column;
            }
        }
        while self.lanes.last().is_some_and(Option::is_none) {
            self.lanes.pop();
        }
        self.offset += 1;
        self.last.clear();
        self.last.push_str(id);
        Node {
            lane,
            incoming,
            parents: branches,
            refs,
        }
    }
}

pub(super) fn history(root: &Path, file: Option<&Path>) -> Result<Document, String> {
    history_page(root, file, Cursor::default())
}

pub(in crate::views) fn next_page(
    root: &Path,
    file: Option<&Path>,
    cursor: Cursor,
) -> Result<Document, String> {
    history_page(
        root,
        file.map(|p| super::relative_file(root, p)).transpose()?,
        cursor,
    )
}

fn history_page(root: &Path, file: Option<&Path>, cursor: Cursor) -> Result<Document, String> {
    let scope = pathspec(root, file);
    let output = about(root, &|| git(root), |repository| {
        repository.history(scope, cursor.offset)
    })?;
    read_log(text(output), cursor)
}

pub(in crate::views) fn read_log(
    (mut log, truncated): (String, bool),
    mut cursor: Cursor,
) -> Result<Document, String> {
    let overlap = cursor.offset > 0;
    if truncated {
        log.truncate(log.rfind('\n').unwrap_or(0));
    }
    let mut doc = Document::default();
    let mut history = History::default();
    let mut records = log.lines();
    if overlap
        && records
            .next()
            .and_then(|r| r.split_once('\0'))
            .map(|(id, _)| id)
            != Some(cursor.last.as_str())
    {
        // New commits moved the older ones.
        return Err(tr("The repository changed. Refresh and review your changes.").into());
    }
    let mut more = truncated;
    for line in records {
        if doc.rows.len() == PAGE {
            more = true;
            break;
        }
        let mut fields = line.splitn(6, '\0');
        let (Some(id), Some(parents), Some(date), Some(author), Some(refs), Some(subject)) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            return Err(tr("Cannot read the Git commit fields.").into());
        };
        if !full_id(id)
            || !parents.split_ascii_whitespace().all(full_id)
            || !date
                .bytes()
                .all(|b| b.is_ascii_digit() || b"-: ".contains(&b))
        {
            return Err(tr("Invalid commit ID or date returned by Git.").into());
        }
        let node = cursor.node(id, parents, display(refs, &mut doc.truncated));
        history.columns = history.columns.max(node.lane + 1).max(cursor.lanes.len());
        history.graph.push(node);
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
    if more {
        if doc.rows.is_empty() {
            return Err(tr("Cannot read the Git commit fields.").into());
        }
        history.next = Some(cursor);
    }
    doc.history = Some(Box::new(history));
    Ok(doc)
}

#[derive(Debug, Default)]
pub(in crate::views) struct Patch {
    pub split: Vec<SplitLine>,
    pub highlights: Vec<Option<std::ops::Range<usize>>>,
    pub message: Vec<Row>,
    /// Why the files are missing. Their list alone can exceed the limit.
    pub unlisted: Option<&'static str>,
    pub files: Vec<Change>,
}

#[derive(Debug)]
pub(in crate::views) struct Change {
    pub status: char,
    pub path: String,
    pub previous_path: Option<String>,
    pub path_in_project: Option<PathBuf>,
    pub row: usize,
}

/// Each line of the details is an element of its own.
const DETAIL_ROWS: usize = 200;

/// Rewrite the end of a date from Git, such as `+0200`, to `UTC+2`.
fn utc(date: &str) -> String {
    let Some((time, zone)) = date
        .rsplit_once(' ')
        .filter(|(_, zone)| zone.len() == 5 && zone.is_ascii())
    else {
        return date.to_owned();
    };
    let (sign, hours, minutes) = (&zone[..1], &zone[1..3], &zone[3..]);
    let hours = hours.strip_prefix('0').unwrap_or(hours);
    match (hours, minutes) {
        ("0", "00") => format!("{time} UTC"),
        (_, "00") => format!("{time} UTC{sign}{hours}"),
        _ => format!("{time} UTC{sign}{hours}:{minutes}"),
    }
}

pub(super) fn diff(
    root: &Path,
    file: Option<&Path>,
    revision: Option<&str>,
) -> Result<Document, String> {
    let scope = pathspec(root, file);
    let output = about(root, &|| git(root), |repository| match revision {
        Some(id) => repository.commit(scope, id),
        None => repository.changes(scope),
    })?;
    let (mut text, truncated) = text(output);
    if revision.is_none() {
        text = without_pointers(text);
    }
    Ok(patch_document(root, &text, truncated, revision.is_some()))
}

pub(super) fn compare(
    root: &Path,
    file: Option<&Path>,
    from: &str,
    to: &str,
) -> Result<Document, String> {
    let scope = pathspec(root, file);
    let output = about(root, &|| git(root), |repository| {
        repository.compare(scope, from, to)
    })?;
    let (text, truncated) = text(output);
    Ok(patch_document(root, &text, truncated, false))
}

/// The full ID of a commit, branch or tag.
pub(in crate::views) fn resolve(root: &Path, revision: &str) -> Result<String, String> {
    let unknown = || format!("Git finds no commit {revision:?} in {}.", root.display());
    if revision.is_empty() || revision.starts_with('-') || revision.contains(char::is_control) {
        return Err(unknown());
    }
    let name = format!("{revision}^{{commit}}");
    let (id, _) =
        run(git(root).args(["rev-parse", "--verify", "--quiet", &name])).map_err(|_| unknown())?;
    let id = id.trim();
    full_id(id).then(|| id.to_owned()).ok_or_else(unknown)
}

/// The first line of what Git LFS keeps in the repository in place of a file.
pub(in crate::views) const LFS_POINTER: &str = "version https://git-lfs.github.com/spec/v1";

/// Whether these lines are a whole pointer of Git LFS: the version, any
/// extensions, the ID and the size. Other text can start with the same line.
pub(in crate::views) fn is_pointer(lines: &[&str]) -> bool {
    let [LFS_POINTER, extensions @ .., id, size] = lines else {
        return false;
    };
    let hash = |text: &str| {
        let id = text.strip_prefix("sha256:");
        id.is_some_and(|id| id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit()))
    };
    let extension = |line: &&str| {
        let parts = line.split_once(' ');
        parts.is_some_and(|(name, id)| name.starts_with("ext-") && hash(id))
    };
    extensions.iter().all(extension)
        && id.strip_prefix("oid ").is_some_and(hash)
        && size
            .strip_prefix("size ")
            .is_some_and(|size| size.parse::<u64>().is_ok())
}

/// Without the filter of Git LFS, which never runs here, Git compares a file with
/// its pointer. Say so in place of a patch that replaces every line. Only files on
/// the disk have other contents than Git keeps.
fn without_pointers(text: String) -> String {
    if !text.contains(LFS_POINTER) {
        return text;
    }
    const FILE: &str = "\ndiff --git ";
    // The patch removes all lines of a pointer and keeps none. Those of any other
    // text, and further hunks, would be here too.
    let pointer = |hunk: &str| {
        let lines = hunk.lines().skip(1);
        let old: Option<Vec<_>> = lines
            .filter(|line| !line.starts_with(['+', '\\']))
            .map(|line| line.strip_prefix('-'))
            .collect();
        old.is_some_and(|old| is_pointer(&old))
    };
    let added = |line: &str| {
        line.strip_prefix('+')
            .map(|line| line.starts_with(LFS_POINTER))
    };
    let file = |patch: &str| match patch.split_once("\n@@ ") {
        Some((head, hunk))
            if pointer(hunk)
                && hunk.lines().any(|line| added(line).is_some())
                && !hunk.lines().any(|line| added(line) == Some(true)) =>
        {
            let note = tr("Stored with Git LFS. Its lines cannot be compared here.");
            format!("{head}\n{note}")
        }
        _ => patch.to_owned(),
    };
    text.split(FILE).map(file).collect::<Vec<_>>().join(FILE)
}

/// The details of a commit for people, and the rest of its output.
fn details(text: &str) -> (String, &str) {
    let (message, rest) = text.split_once('\0').unwrap_or((text, ""));
    let (fields, text) = message.split_once("\n\n").unwrap_or((message, ""));
    let fields = fields
        .lines()
        // The first commit has no parents.
        .filter(|line| *line != "Parents: ")
        .map(|line| match line.split_once(" Date: ") {
            Some((who @ ("Author" | "Committer"), date)) => {
                format!("{who} Date: {}", utc(date))
            }
            _ => line.to_owned(),
        })
        .collect::<Vec<_>>()
        .join("\n");
    let message = format!("{fields}\n\n{text}").trim_end().to_owned();
    (message, rest.trim_start_matches(['\0', '\n']))
}

/// What the answer of a host about a commit or a changed file has for people.
pub(in crate::views) fn readable(text: String, truncated: bool, commit: bool) -> String {
    if !commit {
        return raw_and_patch(&without_pointers(text), truncated)
            .1
            .to_owned();
    }
    let (message, rest) = details(&text);
    format!("{message}\n\n{}", raw_and_patch(rest, truncated).1)
}

/// The list of files, their patch, and why both are missing if the list alone
/// exceeded the limit. After a message that did, nobody knows the files.
fn raw_and_patch(changes: &str, truncated: bool) -> (&str, &str, Option<&'static str>) {
    if let Some((raw, patch)) = changes.split_once("\0\0") {
        return (raw, patch, None);
    }
    let text = (truncated && !changes.is_empty())
        .then(|| tr("Git returned too many changes. Use Git in the terminal."));
    ("", text.unwrap_or(""), text)
}

fn patch_document(root: &Path, text: &str, truncated: bool, commit: bool) -> Document {
    let mut patch = Patch::default();
    let mut clipped = truncated;
    let changes = if commit {
        let (message, rest) = details(text);
        let mut details = lines(&message, false);
        clipped |= details.truncated || details.rows.len() > DETAIL_ROWS;
        details.rows.truncate(DETAIL_ROWS);
        patch.message = details.rows;
        rest
    } else {
        text
    };
    let (raw, body);
    (raw, body, patch.unlisted) = raw_and_patch(changes, truncated);
    let mut records = raw.split_terminator('\0');
    let mut doc = lines(body, clipped);
    let mut sections = doc
        .rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.text.starts_with("diff --git "))
        .peekable();
    while let Some((index, heading)) = sections.next() {
        let Some(status) = records
            .next()
            .and_then(|r| r.split_ascii_whitespace().next_back())
            .and_then(|s| s.chars().next())
        else {
            break;
        };
        if status == 'T' {
            // Git writes a type change as a deletion followed by a creation.
            sections.next_if(|(_, next)| next.text == heading.text);
        }
        let Some(path) = records.next() else { break };
        let (previous_path, target) = if matches!(status, 'R' | 'C') {
            let Some(dest) = records.next() else { break };
            (Some(display(path, &mut doc.truncated)), dest)
        } else {
            (None, path)
        };
        // Raw records are NUL-delimited paths, never the quoted diff heading.
        // A lossy path cannot be safely matched to an actual project file.
        let path = root.join(target);
        let path_in_project = (!target.contains(char::REPLACEMENT_CHARACTER)
            && super::relative_file(root, &path).is_ok())
        .then_some(path);
        patch.files.push(Change {
            status,
            path_in_project,
            previous_path,
            path: display(target, &mut doc.truncated),
            row: index,
        });
    }
    patch.align(&doc.rows);
    doc.patch = Some(Box::new(patch));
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
    doc
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(in crate::views) enum SplitLine {
    Header(usize),
    Sides([Option<usize>; 2]),
}

impl SplitLine {
    pub fn first(self) -> usize {
        match self {
            Self::Header(line) => line,
            Self::Sides([old, new]) => old.or(new).expect("a diff row has at least one side"),
        }
    }

    fn contains(self, line: usize) -> bool {
        match self {
            Self::Header(index) => line == index,
            Self::Sides(pair) => pair.contains(&Some(line)),
        }
    }
}

impl Patch {
    pub fn split_index(&self, line: usize) -> usize {
        self.split
            .iter()
            .position(|row| row.contains(line))
            .unwrap_or(0)
    }

    // Only align verified hunks. A binary patch, a partial hunk at the byte
    // limit, and rename headers must still render as readable single lines.
    fn align(&mut self, rows: &[Row]) {
        use crate::worker::rich::diff::{changed, hunk};

        self.highlights.resize(rows.len(), None);
        let mut i = 0;
        while i < rows.len() {
            self.split.push(SplitLine::Header(i));
            let header = &rows[i].text;
            i += 1;
            let Some(h) = hunk(header, rows[i..].iter().map(|r| r.text.as_str())) else {
                continue;
            };
            let end = i + h.count;
            while i < end {
                if rows[i].text.starts_with('\\') {
                    self.split.push(SplitLine::Header(i));
                    i += 1;
                } else if rows[i].text.starts_with(['-', '+']) {
                    let before = i;
                    while i < end && rows[i].text.starts_with('-') {
                        i += 1;
                    }
                    let after = i;
                    while i < end && rows[i].text.starts_with('+') {
                        i += 1;
                    }
                    let removed = after - before;
                    let added = i - after;
                    for k in 0..removed.max(added) {
                        let left = before + k;
                        let right = after + k;
                        self.split.push(SplitLine::Sides([
                            (k < removed).then_some(left),
                            (k < added).then_some(right),
                        ]));
                        if removed == added {
                            let (old, new) = changed(&rows[left].text, &rows[right].text);
                            self.highlights[left] = (!old.is_empty()).then_some(old);
                            self.highlights[right] = (!new.is_empty()).then_some(new);
                        }
                    }
                } else {
                    self.split.push(SplitLine::Sides([Some(i); 2]));
                    i += 1;
                }
            }
        }
    }
}

#[test]
fn split_view_pairs_edits_and_highlights_whole_graphemes() {
    let patch = lines(
        "@@ -1,5 +1,6 @@\n context\n-旧值e\u{301}！\n+旧值a\u{301}！\n context\n-line\n+replacement\n+extra\n end",
        false,
    );
    let mut model = Patch::default();
    model.align(&patch.rows);
    assert_eq!(model.split[1], SplitLine::Sides([Some(1); 2]));
    assert_eq!(model.split[2], SplitLine::Sides([Some(2), Some(3)]));
    assert_eq!(model.split.last().unwrap().first(), 8);
    assert_eq!(model.split[5], SplitLine::Sides([None, Some(7)]));
    assert_eq!(model.split_index(3), 2);
    assert_eq!(
        &patch.rows[2].text[model.highlights[2].clone().unwrap()],
        "e\u{301}"
    );
    assert_eq!(
        &patch.rows[3].text[model.highlights[3].clone().unwrap()],
        "a\u{301}"
    );
}

#[test]
fn commit_dates_name_their_time_zone() {
    let cases = [
        ("+0200", " UTC+2"),
        ("-1130", " UTC-11:30"),
        ("+0000", " UTC"),
        ("-0030", " UTC-0:30"),
    ];
    for (zone, shown) in cases {
        let time = "1970-01-01 00:00:00";
        assert_eq!(utc(&format!("{time} {zone}")), format!("{time}{shown}"));
    }
    assert_eq!(utc(""), "");
}

#[cfg(unix)]
#[test]
fn git_comes_from_the_path_and_never_from_the_repository() {
    use std::{fs, os::unix::fs::PermissionsExt};
    if std::env::var_os("GLADTERM_TEST_GIT").is_some() {
        let (answer, _) = run(&mut git_base(Path::new("."))).unwrap();
        assert_eq!(answer, "own\n");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let (repo, bin) = (dir.path().join("repo"), dir.path().join("bin"));
    for (folder, text) in [
        (&repo, "foreign"),
        (&repo.join("tools"), "foreign"),
        (&bin, "own"),
    ] {
        fs::create_dir_all(folder).unwrap();
        let program = folder.join("git");
        fs::write(&program, format!("#!/bin/sh\necho {text}\n")).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let status = Command::new(std::env::current_exe().unwrap())
        .current_dir(&repo)
        .env_clear()
        // An empty entry means the current folder.
        .env("PATH", format!(":.:tools:{}", bin.display()))
        .env("GLADTERM_TEST_GIT", "1")
        .args([
            "--exact",
            "views::data::git::git_comes_from_the_path_and_never_from_the_repository",
        ])
        .status()
        .unwrap();
    assert!(status.success());
}
