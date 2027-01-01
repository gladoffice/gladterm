//! How GladTerm asks Git about a repository that can be hostile, on this computer
//! and on the host of an SSH session. Nothing here runs a program that the
//! repository names, reaches the network or takes a lock.
use std::{
    borrow::Cow,
    ffi::OsString,
    io,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};

pub const NULL_DEVICE: &str = if cfg!(windows) { "NUL" } else { "/dev/null" };

/// Commits in one page of the history.
pub const PAGE: usize = 200;

/// The list of changes that Source Control parses.
pub const STATUS: [&str; 7] = [
    "status",
    "--porcelain=v2",
    "--branch",
    "-z",
    "--untracked-files=all",
    "--no-renames",
    "--ignore-submodules=dirty",
];

/// What the pane shows above the patch of a commit.
const DETAILS: &str = "--format=Commit: %H%nParents: %P%nAuthor: %an <%ae>%nAuthor Date: %ad%n\
    Committer: %cn <%ce>%nCommitter Date: %cd%n%n%B%x00";

/// Why there is no answer. The desktop translates all but the words of Git.
#[derive(Debug)]
pub enum Failure {
    /// It took too long.
    Late,
    /// There is no Git to start.
    Missing(io::Error),
    Git(String),
    /// A text with a place for each of these.
    Other(&'static str, Vec<String>),
}

impl From<&'static str> for Failure {
    fn from(text: &'static str) -> Self {
        Self::Other(text, vec![])
    }
}

const UNSUPPORTED: &str = "Use Git in the terminal for this repository.";

/// The output, and whether there was more of it.
pub type Answer = (Vec<u8>, bool);

/// The time zone, and variables without which programs on Windows cannot
/// start or find their libraries. They stay when a helper gets an environment of its own.
pub fn needed() -> impl Iterator<Item = (&'static str, OsString)> {
    let names: &[&str] = if cfg!(windows) {
        &[
            "PATH",
            "PATHEXT",
            "SystemRoot",
            "SystemDrive",
            "TEMP",
            "TMP",
        ]
    } else {
        // Git shows times in this zone.
        &["TZ", "TZDIR"]
    };
    names
        .iter()
        .filter_map(|name| Some((*name, std::env::var_os(name)?)))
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

pub fn home() -> impl Iterator<Item = (&'static str, OsString)> {
    HOME.iter()
        .filter_map(|name| Some((*name, std::env::var_os(name)?)))
}

/// Git from the folders where GladTerm looks for every program. Only absolute ones
/// count, so the current folder never matters. As in a shell, a folder of a
/// repository counts if the PATH names it in full.
pub fn program() -> PathBuf {
    let name = format!("git{}", std::env::consts::EXE_SUFFIX);
    let found = crate::AgentPath::detect().find(&name);
    // Without PATH, Unix looks in the folders of the system alone. Windows would
    // look further, so name a file that cannot exist.
    let missing = if cfg!(windows) { r"\\?\git.exe" } else { "git" };
    found.unwrap_or_else(|| missing.into())
}

/// Git in a folder, with these settings in place of the user's, because those can
/// run programs.
pub fn base(root: &Path, settings: &Path) -> Command {
    let mut cmd = Command::new(program());
    crate::without_console(&mut cmd);
    cmd.current_dir(root).env_clear().envs(needed());
    cmd.env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", settings)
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
    cmd
}

/// Git without the hooks of the repository.
pub fn without_hooks(mut cmd: Command) -> Command {
    cmd.args(["-c", &format!("core.hooksPath={NULL_DEVICE}")]);
    cmd
}

/// Git with the settings of the user and the system.
pub fn with_own_settings(mut cmd: Command) -> Command {
    cmd.env_remove("GIT_CONFIG_GLOBAL")
        .env_remove("GIT_CONFIG_NOSYSTEM");
    cmd.envs(home());
    cmd
}

/// The folders of other accounts that the user declared safe, and when they were
/// read. A folder that Git refused makes them old at once.
pub static SAFE_FOLDERS: Mutex<Option<(Instant, Vec<String>)>> = Mutex::new(None);
/// The user can also take a folder back while the window is open.
pub const SAFE_AGE: Duration = Duration::from_secs(5);

/// Git for queries that skip the user's settings. Git asks for one of them there:
/// which folders are safe. The same setting in a repository never counts.
/// `outside` makes a command outside of any repository.
pub fn automatic(
    cmd: Command,
    outside: impl FnOnce() -> Command,
    run: impl FnOnce(&mut Command) -> Result<Answer, Failure>,
) -> Command {
    let mut cmd = without_hooks(cmd);
    for folder in safe_folders(outside, run) {
        cmd.args(["-c", &format!("safe.directory={folder}")]);
    }
    cmd
}

fn safe_folders(
    outside: impl FnOnce() -> Command,
    run: impl FnOnce(&mut Command) -> Result<Answer, Failure>,
) -> Vec<String> {
    if let Some((read, folders)) = &*SAFE_FOLDERS.lock().unwrap()
        && read.elapsed() < SAFE_AGE
    {
        return folders.clone();
    }
    let read = Instant::now();
    let mut cmd = with_own_settings(outside());
    cmd.args(["config", "-z", "--show-scope", "--path"]);
    cmd.args(["--get-all", "safe.directory"]);
    let Ok((list, _)) = run(&mut cmd) else {
        return Vec::new();
    };
    let list = String::from_utf8_lossy(&list);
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

/// Start Git and let `wait` collect up to `limit` bytes and the first errors. It
/// must end the process if it fails. Some commands end with 1 if they `differ`.
pub fn run(
    cmd: &mut Command,
    differ: bool,
    limit: usize,
    wait: impl FnOnce(&mut Child, &mut Vec<u8>, &mut Vec<u8>) -> io::Result<ExitStatus>,
) -> Result<Answer, Failure> {
    let mut child = cmd.spawn().map_err(|e| {
        // A missing folder fails like a missing program.
        if let Some(folder) = cmd.get_current_dir().filter(|dir| !dir.is_dir()) {
            let folder = folder.display().to_string();
            return Failure::Other("Cannot list {}. {}", vec![folder, e.to_string()]);
        }
        Failure::Missing(e)
    })?;
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let result = wait(&mut child, &mut out, &mut err);
    let truncated = out.len() > limit;
    if err.starts_with(b"fatal: detected dubious ownership") {
        // The user can follow the advice of Git and try again.
        *SAFE_FOLDERS.lock().unwrap() = None;
    }
    if !truncated {
        match result {
            Ok(status)
                if status.success()
                    || (differ && status.code() == Some(1) && only_warnings(&err)) => {}
            Err(e) if e.kind() == io::ErrorKind::TimedOut => return Err(Failure::Late),
            _ if err.starts_with(b"fatal: not a git repository") => {
                return Err(
                    "This folder is not in a Git repository. Choose another folder.".into(),
                );
            }
            // Its usage follows, which helps nobody here.
            _ if err.starts_with(b"error: unknown option") => {
                return Err(Failure::Other(
                    "Cannot start Git. Check the folder and Git installation. {}",
                    vec!["Git 2.26 or later is needed.".into()],
                ));
            }
            _ if !err.is_empty() => {
                return Err(Failure::Git(String::from_utf8_lossy(&err).trim().into()));
            }
            Ok(status) => {
                return Err(Failure::Other(
                    "Git failed ({}). Check the repository.",
                    vec![status.to_string()],
                ));
            }
            Err(e) => {
                return Err(Failure::Other(
                    "Cannot read Git output. {}",
                    vec![e.to_string()],
                ));
            }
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

pub fn full_id(id: &str) -> bool {
    matches!(id.len(), 40 | 64) && id.bytes().all(|c| c.is_ascii_hexdigit())
}

/// Git for Windows sets up Git LFS for every user. Only repositories that ask
/// for it run it, and only an administrator can change this entry.
pub fn foreign_filter(scope: &str, key: &str, kinds: &[&str]) -> bool {
    key.starts_with("filter.")
        && kinds.iter().any(|kind| key.ends_with(kind))
        && !(cfg!(windows) && scope == "system" && key.starts_with("filter.lfs."))
}

/// Questions about one repository.
pub struct Repository<'a> {
    pub root: &'a Path,
    /// A path without links.
    pub resolve: fn(&Path) -> io::Result<PathBuf>,
    /// A new command in this folder.
    pub command: &'a dyn Fn() -> Command,
    pub run: &'a dyn Fn(&mut Command) -> Result<Answer, Failure>,
}

impl Repository<'_> {
    fn ask(&self, args: &[&str]) -> Result<Answer, Failure> {
        (self.run)((self.command)().args(args))
    }

    /// Refuse a repository that could run a program when Git looks at its files.
    pub fn check_filters(&self) -> Result<(), Failure> {
        // --no-ext-diff and --no-textconv do not disable clean filters.
        let (list, truncated) =
            self.ask(&["config", "-z", "--list", "--name-only", "--show-scope"])?;
        let list = String::from_utf8_lossy(&list);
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
                return Err(UNSUPPORTED.into());
            }
            filter |= foreign_filter(scope, key, &[".clean", ".process"]);
        }
        if !own {
            // Git leaves out the settings of a repository that it does not trust.
            // Usually it says so now. Else only a repository without any may go on.
            let settings = self.shared_folder()?.join("config");
            let none = match settings.metadata() {
                Ok(file) => file.len() == 0,
                Err(e) => e.kind() == io::ErrorKind::NotFound,
            };
            if !none {
                return Err(UNSUPPORTED.into());
            }
        }
        if filter {
            return Err(
                "Cannot rule out a Git clean filter. Inspect working changes in a trusted Git client."
                    .into(),
            );
        }
        Ok(())
    }

    /// The folder with the settings and hooks that linked worktrees share. Git before
    /// 2.31 cannot give its full path: it prints that option and reports no error.
    pub fn shared_folder(&self) -> Result<PathBuf, Failure> {
        let (folder, truncated) = self.ask(&["rev-parse", "--git-common-dir"])?;
        let folder = String::from_utf8(folder).ok().filter(|_| !truncated);
        let folder = folder.ok_or(UNSUPPORTED)?;
        // Windows would take a `..` after a link from the place of the link.
        let root = (self.resolve)(self.root).map_err(|e| Failure::Git(e.to_string()))?;
        Ok(root.join(folder.trim_end_matches(['\r', '\n'])))
    }

    /// Whether the current branch has no commit yet. Git reports that with an error
    /// in its own language, so ask the references instead. A damaged reference
    /// keeps its error, and without an answer in time nobody can tell.
    fn unborn(&self) -> Result<bool, Failure> {
        let read = |args: &[&str]| match self.ask(args) {
            Err(Failure::Late) => Err(Failure::Late),
            answer => Ok(answer
                .ok()
                .map(|(out, _)| String::from_utf8_lossy(&out).into_owned())),
        };
        let Some(branch) = read(&["symbolic-ref", "--quiet", "HEAD"])? else {
            return Ok(false);
        };
        if read(&["rev-parse", "--verify", "--quiet", "HEAD"])?.is_some() {
            return Ok(false);
        }
        let path = read(&["rev-parse", "--git-path", branch.trim_end()])?;
        let path = path
            .as_deref()
            .map(|path| path.trim_end_matches(['\r', '\n']));
        Ok(path.is_some_and(|path| !self.root.join(path).is_file()))
    }

    /// The commits of all branches after the first `offset`.
    pub fn history(&self, scope: Option<&Path>, offset: usize) -> Result<Answer, Failure> {
        match self.log(scope, offset, Some("HEAD")) {
            // Other branches can have commits.
            Err(_) if self.unborn()? => self.log(scope, offset, None),
            output => output,
        }
    }

    fn log(
        &self,
        scope: Option<&Path>,
        offset: usize,
        head: Option<&str>,
    ) -> Result<Answer, Failure> {
        let mut cmd = (self.command)();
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
            .args(scope);
        (self.run)(&mut cmd)
    }

    /// The patch of a commit after its details and a zero.
    pub fn commit(&self, scope: Option<&Path>, id: &str) -> Result<Answer, Failure> {
        if !full_id(id) {
            return Err("Select a commit from Git history.".into());
        }
        let args = [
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
        ];
        self.patch(&args, &[id], scope)
    }

    /// What changed in the tracked files since the last commit.
    pub fn changes(&self, scope: Option<&Path>) -> Result<Answer, Failure> {
        self.check_filters()?;
        let result = self.patch(&["diff"], &["HEAD"], scope);
        if result.is_err() && self.unborn()? {
            // Before the first commit, compare with an empty tree. Its ID depends
            // on the hash of the repository.
            let (tree, _) = self.ask(&["hash-object", "-t", "tree", "--stdin"])?;
            let tree: Cow<str> = String::from_utf8_lossy(&tree);
            return self.patch(&["diff"], &[tree.trim()], scope);
        }
        result
    }

    /// From one commit to another.
    pub fn compare(&self, scope: Option<&Path>, from: &str, to: &str) -> Result<Answer, Failure> {
        if !full_id(from) || !full_id(to) {
            return Err("Select a commit from Git history.".into());
        }
        self.patch(&["diff"], &[from, to], scope)
    }

    fn patch(
        &self,
        command: &[&str],
        revisions: &[&str],
        scope: Option<&Path>,
    ) -> Result<Answer, Failure> {
        let mut cmd = (self.command)();
        cmd.args(command)
            .args([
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
            .args(scope);
        (self.run)(&mut cmd)
    }
}
