//! Use Git's own history and patch generation, with literal pathspecs.
use super::{BYTES, Document, Row, display, lines};
use crate::{
    i18n::{msg, tr},
    platform::process,
};
use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};

pub(in crate::views) mod source;
pub(in crate::views) mod status;

/// Git without the hooks of the repository.
fn without_hooks(root: &Path) -> Command {
    let mut cmd = git_base(root);
    cmd.args(["-c", &format!("core.hooksPath={}", process::NULL_DEVICE)]);
    cmd
}

/// Git for queries that skip the user's settings.
pub(in crate::views) fn git(root: &Path) -> Command {
    let mut cmd = without_hooks(root);
    for folder in safe_folders() {
        cmd.args(["-c", &format!("safe.directory={folder}")]);
    }
    cmd
}

/// The folders of other accounts that the user declared safe, and when they were
/// read. A folder that Git refused makes them old at once.
pub(super) static SAFE_FOLDERS: Mutex<Option<(Instant, Vec<String>)>> = Mutex::new(None);
/// The user can also take a folder back while the window is open.
pub(super) const SAFE_AGE: Duration = Duration::from_secs(5);

/// Automatic queries skip the user's settings, but Git asks for this one there.
/// The same setting in a repository never counts.
fn safe_folders() -> Vec<String> {
    if let Some((read, folders)) = &*SAFE_FOLDERS.lock().unwrap()
        && read.elapsed() < SAFE_AGE
    {
        return folders.clone();
    }
    let read = Instant::now();
    let mut cmd = source::config(git_base(Path::new("/")));
    cmd.args(["config", "-z", "--show-scope", "--path"]);
    cmd.args(["--get-all", "safe.directory"]);
    let Ok((list, _)) = run_output(&mut cmd, true) else {
        return Vec::new();
    };
    let mut fields = list.split_terminator('\0');
    let mut folders = Vec::new();
    while let (Some(scope), Some(folder)) = (fields.next(), fields.next()) {
        // An empty one takes back those before it.
        if matches!(scope, "system" | "global") {
            folders.push(folder.to_owned());
        }
    }
    *SAFE_FOLDERS.lock().unwrap() = Some((read, folders.clone()));
    folders
}

/// Where Git finds the settings of the user. The last ones belong to Windows.
const HOME: &[&str] = if cfg!(windows) {
    &[
        "HOME",
        "XDG_CONFIG_HOME",
        "USERPROFILE",
        "HOMEDRIVE",
        "HOMEPATH",
        "ProgramData",
    ]
} else {
    &["HOME", "XDG_CONFIG_HOME"]
};

fn home() -> impl Iterator<Item = (&'static str, OsString)> {
    HOME.iter()
        .filter_map(|name| Some((*name, std::env::var_os(name)?)))
}

/// Automatic queries skip the user's settings, because these can run programs.
#[cfg(not(windows))]
fn safe_settings() -> &'static str {
    process::NULL_DEVICE
}

/// Git for Windows converts line ends for every user. Without this setting all
/// text files would look changed. A file, unlike an option, leaves the last
/// word to the repository.
#[cfg(windows)]
fn safe_settings() -> &'static Path {
    use io::Write as _;
    static FILE: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    let file = FILE.get_or_init(|| {
        let folder = gladterm_control::runtime_dir().ok()?;
        gladterm_control::private_dir(&folder).ok()?;
        let mut cmd = Command::new(program());
        gladterm_control::without_console(&mut cmd);
        cmd.current_dir(&folder)
            .env_clear()
            .envs(process::needed())
            .envs(home())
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

/// Git from the folders where GladTerm looks for every program. Only absolute ones
/// count, so the current folder never matters. As in a shell, a folder of a
/// repository counts if the PATH names it in full.
fn program() -> PathBuf {
    let name = format!("git{}", std::env::consts::EXE_SUFFIX);
    let found = gladterm_control::AgentPath::detect().find(&name);
    // Without PATH, Unix looks in the folders of the system alone. Windows would
    // look further, so name a file that cannot exist.
    let missing = if cfg!(windows) { r"\\?\git.exe" } else { "git" };
    found.unwrap_or_else(|| missing.into())
}

fn git_base(root: &Path) -> Command {
    let mut cmd = Command::new(program());
    gladterm_control::without_console(&mut cmd);
    cmd.current_dir(root).env_clear().envs(process::needed());
    cmd.env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", safe_settings())
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .args([
            "--no-pager",
            "--no-optional-locks",
            "--literal-pathspecs",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.quotePath=false",
            "-c",
            "core.bigFileThreshold=8m",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(test)]
    if std::env::var_os("GLADTERM_TEST_OTHER_OWNER").is_some() {
        cmd.env("GIT_TEST_ASSUME_DIFFERENT_OWNER", "1");
        // The system can trust every folder, as on the computers of GitHub.
        cmd.env("GIT_CONFIG_SYSTEM", process::NULL_DEVICE);
    }
    cmd
}

fn late() -> String {
    tr("Git timed out. Select a single file or try a smaller repository.").into()
}

fn run(cmd: &mut Command) -> Result<(String, bool), String> {
    run_output(cmd, false)
}

fn run_output(cmd: &mut Command, diff_exit: bool) -> Result<(String, bool), String> {
    let (out, truncated) = run_bytes(cmd, diff_exit)?;
    Ok((String::from_utf8_lossy(&out).into_owned(), truncated))
}

fn run_bytes(cmd: &mut Command, diff_exit: bool) -> Result<(Vec<u8>, bool), String> {
    run_limited(cmd, diff_exit, BYTES, process::PATIENCE)
}

pub(in crate::views) fn run_limited(
    cmd: &mut Command,
    diff_exit: bool,
    limit: usize,
    patience: Duration,
) -> Result<(Vec<u8>, bool), String> {
    let mut child = cmd.spawn().map_err(|e| {
        // A missing folder fails like a missing program.
        if let Some(folder) = cmd.get_current_dir().filter(|dir| !dir.is_dir()) {
            return msg("Cannot list {}. {}", &[&folder.display(), &e]);
        }
        msg(
            "Cannot start Git. Check the folder and Git installation. {}",
            &[&e],
        )
    })?;
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let result = process::output(&mut child, &mut out, &mut err, limit, patience);
    let truncated = out.len() > limit;
    if err.starts_with(b"fatal: detected dubious ownership") {
        // The user can follow the advice of Git and try again.
        *SAFE_FOLDERS.lock().unwrap() = None;
    }
    if !truncated {
        match result {
            Ok(status)
                if status.success()
                    || (diff_exit && status.code() == Some(1) && only_warnings(&err)) => {}
            Err(e) if e.kind() == io::ErrorKind::TimedOut => {
                return Err(late());
            }
            _ if err.starts_with(b"fatal: not a git repository") => {
                return Err(
                    tr("This folder is not in a Git repository. Choose another folder.").into(),
                );
            }
            // Its usage follows, which helps nobody here.
            _ if err.starts_with(b"error: unknown option") => {
                return Err(msg(
                    "Cannot start Git. Check the folder and Git installation. {}",
                    &[&"Git 2.26 or later is needed."],
                ));
            }
            _ if !err.is_empty() => return Err(String::from_utf8_lossy(&err).trim().to_owned()),
            Ok(status) => return Err(msg("Git failed ({}). Check the repository.", &[&status])),
            Err(e) => return Err(msg("Cannot read Git output. {}", &[&e])),
        }
    }
    out.truncate(limit);
    Ok((out, truncated))
}

/// Git warns about line ends that it will convert, but the diff is complete.
fn only_warnings(messages: &[u8]) -> bool {
    messages
        .split(|byte| *byte == b'\n')
        .all(|line| line.is_empty() || line.starts_with(b"warning: "))
}

fn full_id(id: &str) -> bool {
    matches!(id.len(), 40 | 64) && id.bytes().all(|c| c.is_ascii_hexdigit())
}

fn pathspec<'a>(root: &Path, file: Option<&'a Path>) -> Option<&'a Path> {
    // Restrict nested projects to their launch directory. At the worktree root,
    // even a "." pathspec would hide some merges and empty commits from log.
    file.or_else(|| (!root.join(".git").exists()).then_some(Path::new(".")))
}

const PAGE: usize = 200;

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
    offset: usize,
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

/// Whether the current branch has no commit yet. Git reports that with an error
/// in its own language, so ask the references instead. A damaged reference
/// keeps its error, and without an answer in time nobody can tell.
fn unborn(root: &Path) -> Result<bool, String> {
    let read = |args: &[&str]| match run(git(root).args(args)) {
        Err(e) if e == late() => Err(e),
        answer => Ok(answer.ok().map(|(out, _)| out)),
    };
    let Some(branch) = read(&["symbolic-ref", "--quiet", "HEAD"])? else {
        return Ok(false);
    };
    if read(&["rev-parse", "--verify", "--quiet", "HEAD"])?.is_some() {
        return Ok(false);
    }
    let path = read(&["rev-parse", "--git-path", branch.trim_end()])?;
    Ok(path.is_some_and(|path| !root.join(path.trim_end_matches(['\r', '\n'])).is_file()))
}

fn history_page(root: &Path, file: Option<&Path>, cursor: Cursor) -> Result<Document, String> {
    let output = match log(root, file, cursor.offset, Some("HEAD")) {
        // Other branches can have commits.
        Err(_) if unborn(root)? => log(root, file, cursor.offset, None),
        output => output,
    }?;
    read_log(output, cursor)
}

fn log(
    root: &Path,
    file: Option<&Path>,
    offset: usize,
    head: Option<&str>,
) -> Result<(String, bool), String> {
    let mut cmd = git(root);
    // Revisit one row at a page boundary. Don't join two histories if the
    // branch tips moved between requests. --parents rewrites the graph when
    // a path limits the walk, so hidden ancestors don't leave dangling rails.
    cmd.arg("log")
        .arg(format!(
            "--max-count={}",
            PAGE + 1 + usize::from(offset > 0)
        ))
        .arg(format!("--skip={}", offset.saturating_sub(1)))
        .args([
            "--topo-order",
            "--parents",
            "--no-show-signature",
            "--no-notes",
            "--no-color",
            "--decorate=full",
            "--encoding=UTF-8",
            "--date=format-local:%Y-%m-%d %H:%M",
            "--format=%H%x00%P%x00%cd%x00%an%x00%D%x00%s",
            "--branches",
            "--remotes",
            "--tags",
        ])
        .args(head)
        .arg("--")
        .args(pathspec(root, file));
    run(&mut cmd)
}

fn read_log((mut log, truncated): (String, bool), mut cursor: Cursor) -> Result<Document, String> {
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

/// Git for Windows sets up Git LFS for every user. Only repositories that ask
/// for it run it, and only an administrator can change this entry.
fn foreign_filter(scope: &str, key: &str, kinds: &[&str]) -> bool {
    key.starts_with("filter.")
        && kinds.iter().any(|kind| key.ends_with(kind))
        && !(cfg!(windows) && scope == "system" && key.starts_with("filter.lfs."))
}

fn check_filters(root: &Path, command: impl Fn() -> Command) -> Result<(), String> {
    // --no-ext-diff and --no-textconv do not disable clean filters.
    let (list, truncated) =
        run(command().args(["config", "-z", "--list", "--name-only", "--show-scope"]))?;
    let mut fields = list.split_terminator('\0');
    let mut filter = truncated;
    let mut own = truncated;
    while let (Some(scope), Some(key)) = (fields.next(), fields.next()) {
        own |= scope == "local";
        // Git 2.54 also runs hooks from configuration, and core.hooksPath does
        // not disable them. Never run one that came with the repository.
        if matches!(scope, "local" | "worktree")
            && key.starts_with("hook.")
            && key.ends_with(".command")
        {
            return Err(tr("Use Git in the terminal for this repository.").into());
        }
        filter |= foreign_filter(scope, key, &[".clean", ".process"]);
    }
    if !own {
        // Git leaves out the settings of a repository that it does not trust.
        // Usually it says so now. Else only a repository without any may go on.
        let settings = source::shared_folder(root, command())?.join("config");
        let none = match settings.metadata() {
            Ok(file) => file.len() == 0,
            Err(e) => e.kind() == io::ErrorKind::NotFound,
        };
        if !none {
            return Err(tr("Use Git in the terminal for this repository.").into());
        }
    }
    if filter {
        return Err(tr(
            "Cannot rule out a Git clean filter. Inspect working changes in a trusted Git client.",
        )
        .into());
    }
    Ok(())
}

/// Each line of the details is an element of its own.
const DETAIL_ROWS: usize = 200;

/// What the pane shows above the patch of a commit.
const DETAILS: &str = "--format=Commit: %H%nParents: %P%nAuthor: %an <%ae>%nAuthor Date: %ad%n\
    Committer: %cn <%ce>%nCommitter Date: %cd%n%n%B%x00";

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
    let mut cmd = git(root);
    if let Some(id) = revision {
        if !full_id(id) {
            return Err(tr("Select a commit from Git history.").into());
        }
        cmd.args([
            // The repository can choose another way for -m.
            "-c",
            "log.diffMerges=first-parent",
            "show",
            "--date=format:%Y-%m-%d %H:%M:%S %z",
            DETAILS,
            "--encoding=UTF-8",
            "--no-show-signature",
            "--no-notes",
            // Git before 2.31 has no --diff-merges=first-parent.
            "-m",
            "--first-parent",
        ]);
    } else {
        check_filters(root, || git(root))?;
        cmd.arg("diff");
    }
    let commit = revision.is_some();
    let result = patch(cmd, root, file, &[revision.unwrap_or("HEAD")], commit);
    if result.is_err() && !commit && unborn(root)? {
        // Before the first commit, compare with an empty tree. Its ID depends
        // on the hash of the repository.
        let (tree, _) = run(git(root).args(["hash-object", "-t", "tree", "--stdin"]))?;
        let mut cmd = git(root);
        cmd.arg("diff");
        return patch(cmd, root, file, &[tree.trim()], false);
    }
    result
}

pub(super) fn compare(
    root: &Path,
    file: Option<&Path>,
    from: &str,
    to: &str,
) -> Result<Document, String> {
    if !full_id(from) || !full_id(to) {
        return Err(tr("Select a commit from Git history.").into());
    }
    let mut cmd = git(root);
    cmd.arg("diff");
    patch(cmd, root, file, &[from, to], false)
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
/// its pointer. Say so in place of a patch that replaces every line.
fn without_pointers(text: &str) -> String {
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

fn patch(
    mut cmd: Command,
    root: &Path,
    file: Option<&Path>,
    revisions: &[&str],
    commit: bool,
) -> Result<Document, String> {
    cmd.args([
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--relative",
        "--raw",
        "-z",
        "--patch",
        "--find-renames=50%",
        "-l200",
        // Only which commit of a submodule belongs here, not the files in it.
        "--ignore-submodules=dirty",
        "--submodule=short",
    ])
    .args(revisions)
    .arg("--")
    .args(pathspec(root, file));
    let (mut text, truncated) = run(&mut cmd)?;
    // Only files on the disk have other contents than Git keeps.
    if !commit && revisions.len() == 1 && text.contains(LFS_POINTER) {
        text = without_pointers(&text);
    }
    Ok(patch_document(root, &text, truncated, commit))
}

fn patch_document(root: &Path, text: &str, truncated: bool, commit: bool) -> Document {
    let mut patch = Patch::default();
    let mut clipped = truncated;
    // Else a message alone exceeded the limit, and nobody knows the files.
    let listed = !commit || text.contains('\0');
    let changes = if commit {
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
        let mut details = lines(format!("{fields}\n\n{text}").trim_end(), false);
        clipped |= details.truncated || details.rows.len() > DETAIL_ROWS;
        details.rows.truncate(DETAIL_ROWS);
        patch.message = details.rows;
        rest.trim_start_matches(['\0', '\n'])
    } else {
        text
    };
    let (raw, body) = match changes.split_once("\0\0") {
        Some(parts) => parts,
        None => {
            let text = tr("Git returned too many changes. Use Git in the terminal.");
            patch.unlisted = (truncated && listed).then_some(text);
            ("", patch.unlisted.unwrap_or(""))
        }
    };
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
