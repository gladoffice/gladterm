//! Local desktop control. Each request uses a fresh connection to the selected window.

use crate::{
    Action,
    commands::{Call, Code, Failure, NO_ANSWER},
    platform::{self, Listening, SocketFile, UnixListener, UnixStream, private_dir},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    env,
    ffi::{OsStr, OsString},
    fs,
    io::{self, BufRead, BufReader, ErrorKind, Write},
    path::{Path, PathBuf},
    time::Duration,
};

/// The ACP program of an agent. Some need a separate one.
pub fn acp_program(name: &str) -> &str {
    match name {
        "claude" => "claude-agent-acp",
        "codex" => "codex-acp",
        other => other,
    }
}

/// Snapshot the desktop search paths once per menu opening. Never run shell
/// startup files or search relative to the project selected for the session.
pub struct AgentPath {
    dirs: Vec<PathBuf>,
    home: Option<PathBuf>,
}

impl AgentPath {
    pub fn detect() -> Self {
        let home = platform::home();
        let nvm = env::var_os("NVM_DIR").map(PathBuf::from);
        Self::new(&platform::search_path(), home.as_deref(), nvm)
    }

    fn new(path: &OsStr, home: Option<&Path>, nvm: Option<PathBuf>) -> Self {
        let mut dirs: Vec<_> = env::split_paths(path)
            .filter(|dir| dir.is_absolute())
            .collect();
        let home = home.filter(|dir| dir.is_absolute());
        if let Some(home) = home {
            dirs.push(home.join(".local/bin"));
        }
        let nvm = nvm.or_else(|| home.map(|h| h.join(".nvm")));
        if let Some(bin) = nvm.filter(|dir| dir.is_absolute()).and_then(nvm_bin) {
            dirs.push(bin);
        }
        if let Some(home) = home {
            for path in [
                ".cargo/bin",
                ".bun/bin",
                ".local/share/pnpm",
                ".npm-global/bin",
            ] {
                let bin = home.join(path);
                if bin.is_dir() && !dirs.contains(&bin) {
                    dirs.push(bin);
                }
            }
        }
        for bin in platform::program_dirs() {
            if bin.is_dir() && !dirs.contains(&bin) {
                dirs.push(bin);
            }
        }
        Self {
            dirs,
            home: home.map(Path::to_owned),
        }
    }

    /// Look in this folder alone.
    pub fn only(dir: &Path) -> Self {
        Self {
            dirs: vec![dir.to_owned()],
            home: None,
        }
    }

    /// The same directories as a PATH value for programs started from here.
    pub fn joined(&self) -> Result<OsString, env::JoinPathsError> {
        env::join_paths(&self.dirs)
    }

    pub fn find(&self, program: &str) -> Option<PathBuf> {
        let private_bin = match program {
            "opencode" => Some(".opencode/bin"),
            "kimi" => Some(".kimi-code/bin"),
            "grok" => Some(".grok/bin"),
            _ => None,
        };
        let fallback = || Some(self.home.as_ref()?.join(private_bin?).join(program));
        self.dirs
            .iter()
            .map(|dir| dir.join(program))
            .chain(std::iter::once_with(fallback).flatten())
            .filter_map(platform::program_file)
            .find(|file| {
                // VS Code can put its own launcher ahead of a real Copilot CLI.
                program != "copilot"
                    || file
                        .canonicalize()
                        .is_ok_and(|p| !p.with_extension("").ends_with("copilot-shim/copilot"))
            })
    }
}

// Use the default Node version, never an arbitrary older global installation.
fn nvm_bin(nvm: PathBuf) -> Option<PathBuf> {
    let alias = fs::read_to_string(nvm.join("alias/default")).ok()?;
    let version = alias.trim().trim_start_matches('v');
    let prefix = match version {
        "node" | "stable" => vec![],
        _ => version
            .split('.')
            .map(str::parse::<u32>)
            .collect::<Result<Vec<_>, _>>()
            .ok()?,
    };
    fs::read_dir(nvm.join("versions/node"))
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let version: [u32; 3] = name
                .to_str()?
                .strip_prefix('v')?
                .split('.')
                .map(str::parse::<u32>)
                .collect::<Result<Vec<_>, _>>()
                .ok()?
                .try_into()
                .ok()?;
            let bin = entry.path().join("bin");
            (version.starts_with(&prefix) && bin.join("node").is_file()).then_some((version, bin))
        })
        .max_by_key(|(version, _)| *version)
        .map(|(_, bin)| bin)
}

/// npm launchers commonly use /usr/bin/env node. The daemon can have a
/// different PATH from the window that picked this version of the agent.
pub fn agent_command(program: &Path) -> std::process::Command {
    let mut cmd = platform::program_command(program);
    if let Some(bin) = program.parent().filter(|dir| dir.is_absolute())
        && bin.join(platform::NODE).is_file()
    {
        let path = env::var_os("PATH").unwrap_or_default();
        if let Ok(path) =
            env::join_paths(std::iter::once(bin.to_owned()).chain(env::split_paths(&path)))
        {
            cmd.env("PATH", path);
        }
    }
    cmd
}

/// Maximum encoded request size, including the final newline.
pub const MAX_REQUEST: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    pub fn focus_action(self) -> Action {
        match self {
            Self::Left => Action::Left,
            Self::Right => Action::Right,
            Self::Up => Action::Up,
            Self::Down => Action::Down,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct WindowInfo {
    pub window: u64,
    /// User-supplied title, or None when following the active session.
    pub title: Option<String>,
    pub panes: Vec<PaneInfo>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PaneInfo {
    pub pane: u64,
    pub session: u64,
    pub instance: String,
    pub tab: usize,
    pub title: String,
    pub active: bool,
    pub watching: bool,
    pub rows: usize,
    pub cols: usize,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    List,
    Perform {
        action: Action,
    },
    Chat {
        action: Action,
        cwd: String,
        source: Option<String>,
    },
    Spawn {
        cwd: Option<String>,
        argv: Vec<String>,
    },
    SplitPane {
        direction: Direction,
        cwd: Option<String>,
        argv: Vec<String>,
    },
    ActivatePane {
        pane: u64,
    },
    ActivateTab {
        tab: usize,
    },
    SetTabTitle {
        title: String,
    },
    SetWindowTitle {
        title: String,
    },
    GetText {
        pane: Option<u64>,
    },
    GetPaneDirection {
        direction: Direction,
    },
    SendText {
        pane: u64,
        text: String,
    },
    /// A command from the catalog. The reply is described at `exchange`.
    Command(Call),
    /// Ask the user a question of the service, with the same kind of reply.
    Ask {
        question: u64,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Reply {
    Ok(Value),
    Error(String),
}

/// The daily install selects its own profile by location. Shell children
/// inherit normal XDG paths and can still launch the development binary.
pub fn app_id() -> io::Result<&'static str> {
    let exe = platform::executable()?;
    Ok(exe.parent().map_or("gladterm", app_id_in))
}

fn app_id_in(bin: &Path) -> &'static str {
    if bin.ends_with("gladterm-daily") {
        "gladterm-daily"
    } else {
        "gladterm"
    }
}

/// Keep the daemon and the window control sockets in the same profile.
pub fn runtime_dir() -> io::Result<PathBuf> {
    Ok(runtime_folder(app_id()?))
}

/// The same for the programs in another folder.
pub fn runtime_dir_of(bin: &Path) -> PathBuf {
    runtime_folder(app_id_in(bin))
}

fn runtime_folder(app: &str) -> PathBuf {
    env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(platform::runtime_parent)
        .join(platform::runtime_name(app))
}

fn window_dir() -> io::Result<PathBuf> {
    let runtime = runtime_dir()?;
    private_dir(&runtime)?;
    let windows = runtime.join("windows");
    private_dir(&windows)?;
    Ok(windows)
}

/// Refuse a folder that another account made first. Without XDG_RUNTIME_DIR it is
/// in /tmp on Linux.
#[cfg(unix)]
fn check_own_folder(socket: &Path) -> io::Result<()> {
    let Some(folder) = socket.parent().filter(|folder| {
        // Any other folder is the choice of the user.
        runtime_dir().is_ok_and(|own| own == *folder)
    }) else {
        return Ok(());
    };
    // A link could lead to another folder a moment later.
    if folder.symlink_metadata()?.is_dir() && platform::is_private(folder)? {
        return Ok(());
    }
    Err(io::Error::new(
        ErrorKind::PermissionDenied,
        format!(
            "Use a private runtime directory owned by you (mode 0700): {}",
            folder.display()
        ),
    ))
}

pub fn stream(path: &Path) -> io::Result<UnixStream> {
    #[cfg(unix)]
    check_own_folder(path)?;
    platform::connect(path).map_err(|e| platform::connect_error(path, e))
}

// Serialize cleanup with bind/listen so a newly bound socket is never mistaken
// for a stale one. The caller keeps the directory lock through listener setup.
fn clear_stale(path: &Path) -> io::Result<fs::File> {
    let dir = platform::open_dir(path.parent().unwrap())?;
    dir.lock()?;
    if SocketFile::open(path).is_ok_and(|file| file.is_own_socket())
        && stream(path).is_err_and(|e| e.kind() == ErrorKind::ConnectionRefused)
    {
        platform::remove_stale(path)?;
    }
    Ok(dir)
}

/// The number of the window that was active last, next to the sockets.
const LAST: &str = "last";

/// Remember the window that has the keyboard. All desktops of a profile share it.
pub fn note_active(window: u64) -> io::Result<()> {
    fs::write(window_dir()?.join(LAST), window.to_string())
}

/// Keep this guard alive for the lifetime of the desktop window.
pub struct WindowGuard {
    client: Client,
    _listening: Listening,
}

impl Drop for WindowGuard {
    fn drop(&mut self) {
        if self.client.is_current() {
            let _ = fs::remove_file(&self.client.path);
        }
    }
}

/// The first workspace uses the desktop PID. Detached workspaces share that
/// process, so give each a distinct number that survives closing its siblings.
pub fn bind_window() -> io::Result<(u64, UnixListener, WindowGuard)> {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let serial = NEXT.fetch_add(1, Ordering::Relaxed);
    let id = (u64::from(serial) << 32) | u64::from(std::process::id());
    let (listener, guard) = bind(window_dir()?.join(id.to_string()))?;
    Ok((id, listener, guard))
}

fn bind(path: PathBuf) -> io::Result<(UnixListener, WindowGuard)> {
    let _lock = clear_stale(&path)?;
    let listener = UnixListener::bind(&path)?;
    let guard = WindowGuard {
        _listening: Listening::mark(&path)?,
        client: Client::pin(path)?,
    };
    Ok((listener, guard))
}

/// A window sends this line before a reply that takes longer.
const ACCEPTED: &[u8] = b"{\"accepted\":null}\n";

/// A single local window, pinned for the duration of a script or MCP session.
#[derive(Debug)]
pub struct Client {
    path: PathBuf,
    node: SocketFile,
}

impl Client {
    fn pin(path: PathBuf) -> io::Result<Self> {
        let node = SocketFile::open(&path)?;
        if !node.is_own_socket() {
            return Err(io::Error::new(
                ErrorKind::PermissionDenied,
                "This is not the socket of your window. See gladterm window list.",
            ));
        }
        Ok(Self { path, node })
    }

    fn is_current(&self) -> bool {
        self.node.is_at(&self.path)
    }

    /// Whether a window that broke off its reply is closing. A window that stays
    /// must not disappear from the list, or a command could choose another one.
    fn closes(&self) -> bool {
        (0..25).any(|_| {
            std::thread::sleep(Duration::from_millis(10));
            !self.is_current()
        })
    }

    fn open(&self) -> io::Result<UnixStream> {
        let socket = stream(&self.path).map_err(|e| {
            let failure = match e.kind() {
                ErrorKind::NotFound | ErrorKind::ConnectionRefused => {
                    Failure::missing("The window was closed. See gladterm window list.")
                }
                ErrorKind::WouldBlock => {
                    Failure::new(Code::Failed, "The window is busy. Nothing was sent.")
                }
                _ => Failure::new(Code::Failed, format!("Cannot reach the window ({e}).")),
            };
            io::Error::new(e.kind(), failure)
        })?;
        // Check after connect and before sending anything to a possibly reused window ID.
        if !self.is_current() {
            return Err(Failure::missing(
                "The selected window changed. Nothing was sent. See gladterm window list.",
            )
            .into());
        }
        Ok(socket)
    }

    /// List every local desktop, independent of the caller's session.
    pub fn windows() -> io::Result<Vec<WindowInfo>> {
        Ok(discover(&window_dir()?)?
            .into_iter()
            .map(|(_, info)| info)
            .collect())
    }

    /// The window that was active last, or any other one if it is gone.
    pub fn last_active() -> io::Result<Option<Self>> {
        last_active(&window_dir()?)
    }

    /// Choose an explicit window ID, GLADTERM_WINDOW, or the owner of GLADTERM_SESSION.
    /// Without a hint, exactly one window must be running.
    pub fn connect(window: Option<u64>) -> io::Result<Self> {
        Self::choose(window, false)
    }

    /// Like `connect`, for commands of the catalog. If no window shows the
    /// calling terminal, the only open window serves it.
    pub fn connect_for_command(window: Option<u64>) -> io::Result<Self> {
        Self::choose(window, true)
    }

    fn choose(window: Option<u64>, or_only: bool) -> io::Result<Self> {
        let dir = window_dir()?;
        let id = if let Some(id) = window {
            id
        } else if let Some(value) = env::var_os("GLADTERM_WINDOW") {
            value.to_str().and_then(|s| s.parse().ok()).ok_or_else(|| {
                Failure::usage(
                    "GLADTERM_WINDOW is no window number. Use --window N from gladterm window list.",
                )
            })?
        } else {
            let session = env::var_os("GLADTERM_SESSION");
            return select(discover(&dir)?, session.as_deref(), or_only);
        };
        Self::pin(dir.join(id.to_string())).map_err(|e| match e.kind() {
            ErrorKind::NotFound => {
                let text = format!("There is no window {id}. See gladterm window list.");
                io::Error::new(e.kind(), Failure::missing(text))
            }
            _ => e,
        })
    }

    /// Run a command from the catalog. `item` gets the parts of a stream.
    pub fn command(
        &self,
        call: &Call,
        item: impl FnMut(Value) -> io::Result<()>,
    ) -> Result<Value, Failure> {
        let socket = self.open()?;
        exchange(socket, call, item)
    }

    /// Let this window ask the user the question of the service. An error means
    /// that the user did not allow it.
    pub fn ask(&self, question: u64) -> Result<(), Failure> {
        let request = Request::Ask { question };
        converse(self.open()?, &request, |_| Ok(())).map(|_| ())
    }

    /// What the window shows. Nothing changes, so a lost reply leaves no doubt.
    pub fn list(&self) -> io::Result<WindowInfo> {
        let reply = self.call(Request::List).map_err(|e| {
            if Failure::within(&e).is_some_and(|failure| failure.code == Code::Unknown) {
                let text = "A window does not answer, so nothing was done. Try again.";
                io::Error::new(e.kind(), Failure::new(Code::Failed, text))
            } else {
                e
            }
        })?;
        Ok(serde_json::from_value(reply)?)
    }

    /// Send one request. A lost reply leaves the result unknown, so never retry automatically.
    pub fn call(&self, request: Request) -> io::Result<Value> {
        let mut bytes = serde_json::to_vec(&request)?;
        bytes.push(b'\n');
        if bytes.len() > MAX_REQUEST {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "Shorten the request to fit within 1 MiB.",
            ));
        }
        let mut socket = self.open()?;
        let timeout = Some(Duration::from_secs(5));
        socket.set_read_timeout(timeout)?;
        socket.set_write_timeout(timeout)?;
        let waiting = socket.try_clone()?;
        socket.write_all(&bytes).map_err(lost_reply)?;
        let mut lines = BufReader::new(socket);
        let mut next = |bytes: &mut Vec<u8>| {
            bytes.clear();
            lines.read_until(b'\n', bytes).map_err(lost_reply)
        };
        next(&mut bytes)?;
        if bytes == ACCEPTED {
            // The user has to allow it in the window first.
            wait_forever(&waiting).map_err(lost_reply)?;
            next(&mut bytes)?;
        }
        if !bytes.ends_with(b"\n") {
            return Err(lost_reply(ErrorKind::UnexpectedEof.into()));
        }
        match serde_json::from_slice(&bytes).map_err(|e| lost_reply(e.into()))? {
            Reply::Ok(value) => Ok(value),
            Reply::Error(message) => Err(io::Error::other(message)),
        }
    }
}

/// The error of a connection that broke after the request was sent.
pub fn lost_reply(e: io::Error) -> io::Error {
    let reason = match e.kind() {
        // The system reports a time limit in both ways.
        ErrorKind::WouldBlock | ErrorKind::TimedOut => NO_ANSWER,
        ErrorKind::InvalidData => "GladTerm gave an answer that this version cannot read.",
        _ => "The connection to GladTerm closed without an answer.",
    };
    io::Error::new(e.kind(), Failure::lost(reason))
}

/// macOS refuses the option once the peer has closed the connection. The rest of
/// its reply is still readable then, and a read cannot block.
fn wait_forever(socket: &UnixStream) -> io::Result<()> {
    match socket.set_read_timeout(None) {
        Err(e) if cfg!(target_os = "macos") && e.kind() == ErrorKind::InvalidInput => Ok(()),
        result => result,
    }
}

/// Send a command from the catalog to a window or the service. The receiver
/// answers `{"accepted":null}` at once, any number of `{"item":VALUE}` lines and
/// then `{"ok":VALUE}` or `{"error":TEXT,"code":CODE}`. A lost reply leaves the
/// result unknown, so never repeat the command.
pub fn exchange(
    socket: UnixStream,
    call: &Call,
    item: impl FnMut(Value) -> io::Result<()>,
) -> Result<Value, Failure> {
    #[derive(Serialize)]
    struct Message<'a> {
        op: &'static str,
        #[serde(flatten)]
        call: &'a Call,
    }
    let op = "command";
    converse(socket, &Message { op, call }, item)
}

fn converse(
    mut socket: UnixStream,
    message: &impl Serialize,
    mut item: impl FnMut(Value) -> io::Result<()>,
) -> Result<Value, Failure> {
    #[derive(Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum Line {
        Accepted(()),
        Item(Value),
        Ok(Value),
    }
    let mut bytes = serde_json::to_vec(message).map_err(|e| Failure::usage(e.to_string()))?;
    bytes.push(b'\n');
    if bytes.len() > MAX_REQUEST {
        return Err(Failure::usage("Shorten the request to fit within 1 MiB."));
    }
    let timeout = Some(Duration::from_secs(5));
    socket.set_read_timeout(timeout)?;
    socket.set_write_timeout(timeout)?;
    socket.write_all(&bytes).map_err(lost_reply)?;
    let mut lines = BufReader::new(socket);
    loop {
        bytes.clear();
        lines.read_until(b'\n', &mut bytes).map_err(lost_reply)?;
        if !bytes.ends_with(b"\n") {
            return Err(lost_reply(ErrorKind::UnexpectedEof.into()).into());
        }
        if let Ok(failure) = serde_json::from_slice::<Failure>(&bytes) {
            return Err(failure);
        }
        match serde_json::from_slice(&bytes) {
            // Waiting and questions to the user take as long as they need.
            Ok(Line::Accepted(_)) => wait_forever(lines.get_ref()).map_err(lost_reply)?,
            Ok(Line::Item(value)) => item(value)?,
            Ok(Line::Ok(value)) => return Ok(value),
            Err(_) => {
                return Err(Failure::new(
                    Code::Failed,
                    "This GladTerm window or service is older than the command. Close and reopen the window, or restart the service.",
                ));
            }
        }
    }
}

fn discover(dir: &Path) -> io::Result<Vec<(Client, WindowInfo)>> {
    let mut windows = Vec::new();
    for entry in fs::read_dir(dir)? {
        windows.extend(discover_one(&entry?)?);
    }
    windows.sort_by_key(|(_, info)| info.window);
    Ok(windows)
}

fn discover_one(entry: &fs::DirEntry) -> io::Result<Option<(Client, WindowInfo)>> {
    let Some(id) = entry
        .file_name()
        .to_str()
        .and_then(|s| s.parse::<u64>().ok())
    else {
        return Ok(None);
    };
    if !platform::is_socket(entry) {
        return Ok(None);
    }
    let client = match Client::pin(entry.path()) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        result => result?,
    };
    let info = match client.list() {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) if e.kind() == ErrorKind::ConnectionRefused => {
            clear_stale(&client.path)?;
            return Ok(None);
        }
        Err(_) if client.closes() => return Ok(None),
        result => result?,
    };
    if info.window != id {
        return Err(io::Error::other(
            "Unexpected window ID. Reopen the affected desktop window.",
        ));
    }
    Ok(Some((client, info)))
}

fn last_active(dir: &Path) -> io::Result<Option<Client>> {
    let last = fs::read_to_string(dir.join(LAST)).ok();
    if let Some(id) = last.and_then(|text| text.parse::<u64>().ok())
        && let Ok(client) = Client::pin(dir.join(id.to_string()))
        && client.list().is_ok()
    {
        return Ok(Some(client));
    }
    // A window that does not answer must not keep files from the others.
    Ok(fs::read_dir(dir)?
        .flatten()
        .filter_map(|entry| discover_one(&entry).ok().flatten())
        .max_by_key(|(_, info)| info.window)
        .map(|(client, _)| client))
}

fn select(
    mut windows: Vec<(Client, WindowInfo)>,
    session: Option<&OsStr>,
    or_only: bool,
) -> io::Result<Client> {
    let controls = |info: &WindowInfo| {
        session.is_none_or(|hint| {
            info.panes.iter().any(|pane| {
                !pane.watching && hint == OsStr::new(&format!("{}:{}", pane.instance, pane.session))
            })
        })
    };
    if !(or_only && windows.len() == 1) {
        windows.retain(|(_, info)| controls(info));
    }
    let mut matches = windows.into_iter();
    let Some((client, _)) = matches.next() else {
        let failure = Failure::missing(if session.is_some() {
            "No window shows this terminal. Use --window N from gladterm window list."
        } else {
            "No GladTerm window is open. Start one with gladterm open."
        });
        return Err(io::Error::new(ErrorKind::NotFound, failure));
    };
    if matches.next().is_some() {
        return Err(Failure::usage(
            "Several windows are open. Use --window N from gladterm window list.",
        )
        .into());
    }
    Ok(client)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::thread;
    use tempfile::tempdir;

    #[test]
    fn session_selects_only_the_controlling_window_on_the_matching_service() -> io::Result<()> {
        let dir = tempdir()?;
        let mut guards = Vec::new();
        let mut desktops = Vec::new();
        for (pid, instance, watching) in
            [(1, "main", true), (2, "other", false), (3, "main", false)]
        {
            let (listener, guard) = bind(dir.path().join(pid.to_string()))?;
            guards.push(guard);
            desktops.push(thread::spawn(move || {
                let (mut socket, _) = listener.accept().unwrap();
                let mut line = String::new();
                BufReader::new(&socket).read_line(&mut line).unwrap();
                assert_eq!(
                    serde_json::from_str::<Value>(&line).unwrap(),
                    json!({"op":"list"})
                );
                let pane = json!({
                    "instance":instance, "session":7, "pane":1, "tab":1, "watching":watching,
                    "title":"Editor", "active":true, "rows":20, "cols":80
                });
                let info = json!({"window":pid, "title":null, "panes":[pane]});
                writeln!(socket, "{}", json!({"ok":info})).unwrap();
            }));
        }
        let windows = discover(dir.path())?;
        for desktop in desktops {
            desktop.join().unwrap();
        }
        assert_eq!(windows.len(), 3);
        let selected = select(windows, Some("main:7".as_ref()), true)?;
        assert_eq!(selected.path, dir.path().join("3"));
        Ok(())
    }

    #[test]
    fn files_go_to_the_window_that_was_active_last() -> io::Result<()> {
        let dir = tempdir()?;
        assert!(last_active(dir.path())?.is_none());
        let mut guards = Vec::new();
        for id in [1_u64, 2] {
            let (listener, guard) = bind(dir.path().join(id.to_string()))?;
            guards.push(guard);
            thread::spawn(move || {
                while let Ok((mut socket, _)) = listener.accept() {
                    let _ = BufReader::new(&socket).read_line(&mut String::new());
                    let info = json!({"window":id, "title":null, "panes":[]});
                    let _ = writeln!(socket, "{}", json!({"ok":info}));
                }
            });
        }
        let chosen = |last: &str| -> io::Result<_> {
            fs::write(dir.path().join(LAST), last)?;
            Ok(last_active(dir.path())?.map(|client| client.path))
        };
        assert_eq!(chosen("1")?, Some(dir.path().join("1")));
        // It closed, or the file is damaged.
        for gone in ["3", "", "x"] {
            assert_eq!(chosen(gone)?, Some(dir.path().join("2")));
        }
        Ok(())
    }

    #[test]
    fn a_closing_window_does_not_hide_the_others() -> io::Result<()> {
        let dir = tempdir()?;
        let (listener, guard) = bind(dir.path().join("1"))?;
        let closing = thread::spawn(move || {
            drop(listener.accept().unwrap());
            thread::sleep(Duration::from_millis(50));
            drop((listener, guard));
        });
        assert!(discover(dir.path())?.is_empty());
        closing.join().unwrap();

        let (listener, _guard) = bind(dir.path().join("2"))?;
        let staying = thread::spawn(move || drop(listener.accept().unwrap()));
        assert!(discover(dir.path()).is_err());
        staying.join().unwrap();
        Ok(())
    }

    #[test]
    fn only_commands_of_the_catalog_fall_back_to_the_only_window() -> io::Result<()> {
        let dir = tempdir()?;
        let path = dir.path().join("1");
        let (_listener, _guard) = bind(path.clone())?;
        let window = || {
            (
                Client::pin(path.clone()).unwrap(),
                WindowInfo {
                    window: 1,
                    title: None,
                    panes: vec![],
                },
            )
        };
        let missing = Some("missing:1".as_ref());
        assert!(select(vec![window()], missing, false).is_err());
        assert_eq!(select(vec![window()], missing, true)?.path, path);
        assert!(select(vec![window(), window()], missing, true).is_err());
        assert!(select(vec![], missing, true).is_err());
        assert_eq!(select(vec![window()], None, false)?.path, path);
        Ok(())
    }

    #[test]
    fn replacement_window_receives_no_command_from_an_old_client() -> io::Result<()> {
        let dir = tempdir()?;
        let path = dir.path().join("1");
        let (original, old_guard) = bind(path.clone())?;
        let client = Client::pin(path.clone())?;
        drop(original);
        fs::remove_file(&path)?;
        let (replacement, guard) = bind(path.clone())?;
        drop(old_guard);
        assert!(path.exists());
        let err = client
            .call(Request::Perform {
                action: Action::NewTab,
            })
            .unwrap_err();
        assert!(err.to_string().contains("window changed"));
        let (socket, _) = replacement.accept()?;
        assert_eq!(BufReader::new(socket).read_line(&mut String::new())?, 0);
        drop(guard);
        assert!(!path.exists());
        Ok(())
    }

    #[test]
    fn a_command_waits_after_the_first_line_and_streams() {
        let call = Call::new(crate::commands::find("pane list").unwrap());
        let talk = |reply: &'static str| {
            let (near, far) = UnixStream::pair().unwrap();
            let peer = thread::spawn(move || {
                let mut line = String::new();
                BufReader::new(&far).read_line(&mut line).unwrap();
                (&far).write_all(reply.as_bytes()).unwrap();
                serde_json::from_str::<Value>(&line).unwrap()
            });
            let mut items = vec![];
            let result = exchange(near, &call, |item| {
                items.push(item);
                Ok(())
            });
            let sent = peer.join().unwrap();
            assert_eq!(
                (&sent["op"], &sent["command"]),
                (&json!("command"), &json!("pane list"))
            );
            (result, items)
        };
        let (result, items) =
            talk("{\"accepted\":null}\n{\"item\":1}\n{\"item\":2}\n{\"ok\":[3]}\n");
        assert_eq!((result, items), (Ok(json!([3])), vec![json!(1), json!(2)]));
        let (result, _) =
            talk("{\"accepted\":null}\n{\"error\":\"No\",\"code\":\"denied\",\"question\":4}\n");
        let failure = result.unwrap_err();
        assert_eq!((failure.code, failure.question), (Code::Denied, Some(4)));
        // Nobody knows whether the command ran.
        for reply in ["", "{\"accepted\":null}\n", "{\"accepted\":null}\n{\"ok\":"] {
            assert_eq!(talk(reply).0.unwrap_err().code, Code::Unknown, "{reply}");
        }
        let failure = talk("").0.unwrap_err().message;
        assert!(failure.contains("result is unknown"), "{failure}");
        // The answer of a version without this request.
        let (result, _) = talk("{\"error\":\"unknown variant `command`\"}\n");
        let failure = result.unwrap_err();
        assert_eq!(failure.code, Code::Failed);
        assert!(failure.message.contains("older than the command"));
        assert!(failure.message.contains("restart the service"));
    }

    #[test]
    fn a_reply_that_never_comes_is_unknown_only_after_a_change() -> io::Result<()> {
        let dir = tempdir()?;
        let (listener, _guard) = bind(dir.path().join("1"))?;
        let client = Client::pin(dir.path().join("1"))?;
        let silent = thread::spawn(move || {
            for _ in 0..2 {
                let (socket, _) = listener.accept().unwrap();
                BufReader::new(socket)
                    .read_line(&mut String::new())
                    .unwrap();
            }
        });
        // Nothing was sent that could have changed something.
        let error = Failure::from(client.list().unwrap_err());
        assert_eq!(error.code, Code::Failed, "{error}");
        let paste = Request::SendText {
            pane: 1,
            text: "x".into(),
        };
        let error = Failure::from(client.call(paste).unwrap_err());
        assert_eq!(error.code, Code::Unknown, "{error}");
        silent.join().unwrap();
        // A time limit has other names than a closed connection.
        for kind in [ErrorKind::WouldBlock, ErrorKind::TimedOut] {
            let error = Failure::from(lost_reply(kind.into()));
            assert_eq!(error.code, Code::Unknown);
            assert!(error.message.starts_with(NO_ANSWER), "{error}");
        }
        let system = io::Error::from(ErrorKind::WouldBlock);
        let error = Failure::before(system);
        assert_eq!(error.code, Code::Failed);
        assert!(error.message.starts_with(NO_ANSWER), "{error}");
        Ok(())
    }

    #[test]
    fn choosing_a_window_has_a_code_for_each_mistake() -> io::Result<()> {
        let dir = tempdir()?;
        let path = dir.path().join("1");
        let (_listener, _guard) = bind(path.clone())?;
        let window = || {
            let info = WindowInfo {
                window: 1,
                title: None,
                panes: vec![],
            };
            (Client::pin(path.clone()).unwrap(), info)
        };
        let code = |windows| {
            let error = select(windows, None, true).unwrap_err();
            Failure::from(error).code
        };
        assert_eq!(code(vec![]), Code::Missing);
        assert_eq!(code(vec![window(), window()]), Code::Usage);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn discovery_removes_only_stale_sockets() -> io::Result<()> {
        let dir = tempdir()?;
        let path = dir.path().join("1");
        let file = dir.path().join("2");
        let link = dir.path().join("3");
        use std::os::unix::fs::symlink;
        drop(UnixListener::bind(&path)?);
        fs::write(&file, "keep")?;
        symlink(&file, &link)?;
        assert!(discover(dir.path())?.is_empty());
        assert!(!path.exists());
        assert_eq!(fs::read_to_string(&file)?, "keep");
        assert!(link.is_symlink());
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn refuses_shared_or_redirected_window_directories() -> io::Result<()> {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempdir()?;
        let windows = dir.path().join("windows");
        private_dir(&windows)?;
        let link = dir.path().join("link");
        symlink(&windows, &link)?;
        assert!(private_dir(&link).is_err());
        fs::set_permissions(&windows, fs::Permissions::from_mode(0o755))?;
        assert_eq!(
            private_dir(&windows).unwrap_err().kind(),
            ErrorKind::PermissionDenied
        );
        Ok(())
    }

    #[test]
    fn oversized_text_is_rejected_before_connecting() -> io::Result<()> {
        let dir = tempdir()?;
        let path = dir.path().join("1");
        let (listener, _guard) = bind(path.clone())?;
        let client = Client::pin(path)?;
        let message = Request::SendText {
            pane: 1,
            text: "x".repeat(MAX_REQUEST),
        };
        assert_eq!(
            client.call(message).unwrap_err().kind(),
            ErrorKind::InvalidInput
        );
        listener.set_nonblocking(true)?;
        assert_eq!(listener.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
        Ok(())
    }
}

#[cfg(unix)]
#[test]
fn desktop_finds_opencode_without_interactive_shell_setup() {
    let home = tempfile::tempdir().unwrap();
    let bin = home.path().join(".opencode/bin");
    fs::create_dir_all(&bin).unwrap();
    let exe = bin.join("opencode");
    std::os::unix::fs::symlink("/bin/sh", &exe).unwrap();
    assert_eq!(
        AgentPath::new(OsStr::new(""), Some(home.path()), None).find("opencode"),
        Some(exe)
    );
}

#[cfg(unix)]
#[test]
fn desktop_finds_kimi_without_searching_its_directory_for_unrelated_commands() {
    let home = tempfile::tempdir().unwrap();
    let bin = home.path().join(".kimi-code/bin");
    fs::create_dir_all(&bin).unwrap();
    for program in ["kimi", "codex"] {
        std::os::unix::fs::symlink("/bin/sh", bin.join(program)).unwrap();
    }
    let paths = AgentPath::new(OsStr::new(""), Some(home.path()), None);
    assert_eq!(paths.find("kimi"), Some(bin.join("kimi")));
    assert_eq!(paths.find("codex"), None);
}

#[cfg(unix)]
#[test]
fn copilot_skips_the_vscode_shim_and_finds_the_next_executable() {
    use std::os::unix::fs::symlink;
    let home = tempfile::tempdir().unwrap();
    let shim = home.path().join("copilot-shim/copilot");
    let real = home.path().join(".local/bin/copilot");
    fs::create_dir_all(shim.parent().unwrap()).unwrap();
    fs::create_dir_all(real.parent().unwrap()).unwrap();
    fs::copy("/bin/sh", &shim).unwrap();
    symlink(&shim, home.path().join("copilot")).unwrap();
    let paths = AgentPath::new(home.path().as_os_str(), Some(home.path()), None);
    assert_eq!(paths.find("copilot"), None);
    symlink("/bin/sh", &real).unwrap();
    assert_eq!(paths.find("copilot"), Some(real));
}

#[cfg(unix)]
#[test]
fn desktop_uses_the_default_node_installation_after_path() {
    use std::os::unix::fs::symlink;
    let home = tempfile::tempdir().unwrap();
    let nvm = home.path().join(".nvm");
    fs::create_dir_all(nvm.join("alias")).unwrap();
    fs::write(nvm.join("alias/default"), "24\n").unwrap();
    for version in ["v24.9.0", "v24.21.0", "v25.1.0"] {
        let bin = nvm.join("versions/node").join(version).join("bin");
        fs::create_dir_all(&bin).unwrap();
        symlink("/bin/sh", bin.join("node")).unwrap();
        symlink("/bin/sh", bin.join("codebuddy")).unwrap();
    }
    let bin = nvm.join("versions/node/v24.21.0/bin");
    let paths = AgentPath::new(OsStr::new("."), Some(home.path()), None);
    assert_eq!(paths.find("codebuddy"), Some(bin.join("codebuddy")));
    fs::write(bin.join("codex"), "not executable").unwrap();
    assert!(paths.find("codex").is_none());
    let other = nvm.join("versions/node/v24.9.0/bin");
    let paths = AgentPath::new(other.as_os_str(), Some(home.path()), None);
    assert_eq!(paths.find("codebuddy"), Some(other.join("codebuddy")));
}
