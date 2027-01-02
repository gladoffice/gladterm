//! One task owns the PTY and child. Detached sessions keep parsing on the same reactor.
use crate::{
    commands::events::{Changes, Windows},
    local_socket::{UnixStream, peer_pid},
    process::CANONICAL_LINE,
    pty::{self, Child, Inline, Master, Pty},
    screen::{
        Change, Colors, Engine, Frame, MAX_PENDING, Replies, Screen, Size, View, notices::Notice,
    },
};
use gladterm_control::{commands::Failure, file, program_name};
use std::{
    cell::{Cell, RefCell},
    ffi::OsStr,
    fs::File,
    io::{self, Write},
    mem::MaybeUninit,
    path::{Path, PathBuf},
    rc::{Rc, Weak},
    time::{Duration, Instant},
};
use tokio::{
    io::Interest,
    process::Command,
    sync::Notify,
    task,
    time::{error::Elapsed, sleep_until, timeout, timeout_at},
};

/// The desktop gives up after four seconds. Answer a whole request before that.
pub fn soon() -> Instant {
    Instant::now() + Duration::from_secs(3)
}

/// Where the program of a session is now, by the first process of the session.
/// This only reads the name.
pub fn directory(first: u32) -> Option<PathBuf> {
    crate::process::directory(crate::process::of_session(first)).filter(|dir| dir.is_absolute())
}

/// Run what can wait for a dead network folder away from the thread that serves
/// every PTY.
pub async fn aside<T: Send + 'static>(
    deadline: Instant,
    work: impl FnOnce() -> T + Send + 'static,
) -> io::Result<T> {
    match timeout_at(deadline.into(), task::spawn_blocking(work)).await {
        Ok(result) => Ok(result?),
        Err(e) => Err(no_answer(e)),
    }
}

pub fn no_answer(_: Elapsed) -> io::Error {
    io::Error::new(
        io::ErrorKind::TimedOut,
        "The folder or program does not respond. Check its disk or network connection.",
    )
}

/// Touch what a new process enters and runs, so that starting it cannot wait
/// for a dead mount. Starting itself reports a missing program, but it cannot
/// tell that from a missing folder.
pub fn touch(program: &OsStr, cwd: Option<&Path>) -> io::Result<()> {
    if let Some(dir) = cwd.filter(|dir| dir.is_absolute()) {
        let missing = match dir.metadata() {
            Ok(info) => !info.is_dir(),
            Err(e) => e.kind() == io::ErrorKind::NotFound,
        };
        if missing {
            return Err(Failure::missing(format!("There is no folder {}.", dir.display())).into());
        }
    }
    let open = |path: PathBuf| {
        let found = path.is_file();
        if found {
            let _ = File::open(path);
        }
        found
    };
    let separator = |byte: &u8| std::path::is_separator(char::from(*byte));
    if program.as_encoded_bytes().iter().any(separator) {
        open(cwd.unwrap_or(Path::new("")).join(program));
    } else if let Some(folders) = std::env::var_os("PATH") {
        std::env::split_paths(&folders).any(|dir| open(dir.join(program)));
    }
    Ok(())
}

/// Variables of other terminals. The first command can come from one, and its
/// service would hand them on. Programs then expect that terminal, and tmux
/// refuses to start.
const FOREIGN: [&str; 31] = [
    "TERM_PROGRAM",
    "TERM_PROGRAM_VERSION",
    "TERM_SESSION_ID",
    "TERMCAP",
    "TMUX",
    "TMUX_PANE",
    "STY",
    "WINDOW",
    "WINDOWID",
    "ZELLIJ",
    "ZELLIJ_PANE_ID",
    "ZELLIJ_SESSION_NAME",
    "COLORFGBG",
    "VTE_VERSION",
    "KONSOLE_VERSION",
    "KITTY_INSTALLATION_DIR",
    "KITTY_LISTEN_ON",
    "KITTY_PID",
    "KITTY_WINDOW_ID",
    "ALACRITTY_LOG",
    "ALACRITTY_SOCKET",
    "ALACRITTY_WINDOW_ID",
    "WEZTERM_EXECUTABLE",
    "WEZTERM_PANE",
    "WEZTERM_UNIX_SOCKET",
    "GHOSTTY_RESOURCES_DIR",
    "ITERM_SESSION_ID",
    "LC_TERMINAL",
    "LC_TERMINAL_VERSION",
    "WT_PROFILE_ID",
    "WT_SESSION",
];

fn open(
    size: Size,
    mut cmd: Command,
    cwd: Option<&Path>,
    events: Option<&Events>,
    launch: (&Path, &str),
    token: Option<&str>,
) -> io::Result<(Pty, Child)> {
    if let Some(dir) = cwd {
        if !dir.is_absolute() {
            return Err(io::Error::other("Use an absolute start directory."));
        }
        cmd.current_dir(dir);
        // The shells of Git for Windows expect their own form.
        #[cfg(unix)]
        cmd.env("PWD", dir);
    }
    // Finder starts the service with the folders of the system alone, and tools
    // can be new since then. Windows has its own way in pty/windows.rs.
    if cfg!(target_os = "macos")
        && let Ok(path) = gladterm_control::AgentPath::detect().joined()
    {
        cmd.env("PATH", path);
    }
    if let Some(events) = events {
        cmd.env("GLADTERM_EVENT_DIR", events.dir.path())
            .env("GLADTERM_EVENT_READER", &events.reader);
    }
    // Never hand on the token of a terminal that started this service.
    match token {
        Some(token) => cmd.env(crate::resume::TOKEN, token),
        None => cmd.env_remove(crate::resume::TOKEN),
    };
    for name in FOREIGN {
        cmd.env_remove(name);
    }
    // Our launcher sets this for Claude Code, which can start this service. It
    // must not reach a tmux in a session. The user can still have turned it off.
    const PICTURES: &str = "CLAUDE_CODE_FORCE_TERMINAL_IMAGES";
    if std::env::var_os(PICTURES).is_some_and(|value| value == "1") {
        cmd.env_remove(PICTURES);
    }
    cmd.env("TERM", "xterm-256color")
        .env("COLORTERM", "truecolor")
        .env("GLADTERM_SOCKET", launch.0)
        .env("GLADTERM_SESSION", launch.1)
        .envs(program().map(|path| ("GLADTERM_CLI", path)))
        .env("GLADTERM_PROFILE", gladterm_control::app_id()?)
        .env_remove("GLADTERM_WINDOW")
        .env_remove("LINES")
        .env_remove("COLUMNS");
    pty::spawn(cmd, size)
}

/// The command line of this installation. Several can be on one computer.
pub fn program() -> Option<std::path::PathBuf> {
    // After an update the path of a running service ends in " (deleted)", but
    // its folder is still right.
    let path = std::env::current_exe()
        .ok()?
        .with_file_name(program_name("gladterm"));
    path.is_file().then_some(path)
}

async fn sync_timer(deadline: Option<Instant>) {
    match deadline {
        Some(at) => sleep_until(at.into()).await,
        None => std::future::pending().await,
    }
}

// A routing hint and an additional paste precondition. Process names are
// neither proof of identity nor evidence that a program is accepting text.
#[derive(Debug, serde::Deserialize, serde::Serialize, PartialEq)]
pub struct Foreground {
    pub group: u32,
    pub program: String,
}

/// What gets the input now, to compare it with a later moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Receiver {
    /// The process group in the foreground. It belongs to one terminal only.
    group: Option<u32>,
    /// When its first process started. The number can be used again.
    start: Option<u64>,
    program: Option<String>,
    /// How many commands a shell with marks has started, and whether one runs.
    commands: Option<(u64, bool)>,
    /// What an interactive shell that runs something or has no marks started,
    /// which can share its group, and whether the terminal collects lines, as
    /// for `read`. At a marked prompt, jobs may come and go.
    started: Option<(Vec<u32>, bool)>,
    /// No program is left, and none can come.
    ended: bool,
    certain: bool,
}

impl Receiver {
    /// Whether nobody else gets the input now. What is unknown never matches.
    pub fn is(&self, now: &Self) -> bool {
        self.certain && self == now
    }

    #[cfg(all(test, unix))]
    pub fn started_count(&self) -> Option<usize> {
        self.started.as_ref().map(|(all, _)| all.len())
    }

    pub fn foreground(&self) -> Option<Foreground> {
        Some(Foreground {
            group: self.group?,
            program: self.program.clone()?,
        })
    }
}

/// How to tell that the shell is done with the command of a `terminal run`.
#[derive(Clone, Copy, PartialEq)]
pub enum Ran {
    /// With marks: as long as the numbers of commands that have started and ended
    /// are these, it still has to read that command.
    Counts(u64, u64),
    /// Without marks: when that `run` is done.
    Waits,
    /// That `run` is done, but the prompt was one where the shell edits the line
    /// itself. If the terminal collects lines, a command reads input.
    Edits,
}

/// A connection that can control sessions.
pub struct Client {
    pid: Option<u32>,
    /// See [`Session::claim`]. Nothing shows or logs it.
    secret: Cell<Option<Secret>>,
}

/// Random bytes that one view of a desktop keeps for itself.
pub type Secret = [u8; 16];

impl Client {
    pub fn new(peer: &UnixStream) -> Rc<Self> {
        Rc::new(Self {
            pid: peer_pid(peer).ok(),
            secret: Cell::default(),
        })
    }

    /// Whether this is a window on this computer. Other devices connect
    /// through a program such as the SSH bridge.
    fn window(&self) -> bool {
        self.pid.is_some_and(crate::process::is_window)
    }
}

/// Remove what a service left behind that could not clean up. Windows ends it
/// at a sign-out, and nothing else empties this folder.
#[cfg(windows)]
pub fn remove_old_events(directory: &Path) {
    for entry in directory.read_dir().into_iter().flatten().flatten() {
        // As `Events::new` names them.
        let name = entry.file_name();
        let random = name.to_str().and_then(|name| name.strip_prefix("events-"));
        let ours = random.is_some_and(|id| id.len() == 16);
        // This fails while a service has the folder, and for one without the file.
        if ours && File::open(entry.path().join(OWNER)).is_ok() {
            // The next start tries again.
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Nobody can open this file as long as its service lives.
#[cfg(windows)]
const OWNER: &str = "gladterm-service";

pub struct Events {
    /// Closes before the folder is removed.
    #[cfg(windows)]
    _owner: File,
    pub inline_cwd: Option<String>,
    pub dir: tempfile::TempDir,
    pub reader: String,
    pub activity: std::sync::Arc<crate::activity::Activity>,
}

impl Events {
    // A hook can already be appending the previous turn before the first
    // byte changes the revision. Hold an independent read lock through
    // input admission, without waiting on the PTY reactor.
    pub fn lock_current(&self, revision: crate::event_log::Revision) -> Option<File> {
        let path = self.dir.path().join("events.jsonl");
        let file = file::no_follow(File::options().read(true))
            .open(&path)
            .ok()?;
        file::try_lock_shared(&file).ok()?;
        let current = revision.matches(&path) || revision.only_text_since(&file).unwrap_or(false);
        current.then_some(file)
    }

    fn new(directory: &Path, reader: String, inline_cwd: Option<String>) -> io::Result<Self> {
        let mut dir = tempfile::Builder::new();
        dir.prefix("events-").rand_bytes(16);
        // On Windows it inherits the rules of the private directory.
        #[cfg(unix)]
        dir.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
        let dir = dir.tempdir_in(directory)?;
        #[cfg(windows)]
        let owner = {
            use std::os::windows::fs::OpenOptionsExt;
            let mut file = File::options();
            file.write(true).create_new(true).share_mode(0);
            file.open(dir.path().join(OWNER))?
        };
        let file = file::private(File::options().read(true).write(true).create_new(true))
            .open(dir.path().join("events.jsonl"))?;
        Ok(Self {
            #[cfg(windows)]
            _owner: owner,
            dir,
            reader,
            inline_cwd,
            activity: std::sync::Arc::new(crate::activity::Activity::new(file)),
        })
    }
}

pub struct Session {
    pub pid: u32,
    pub cwd: Option<PathBuf>,
    pub workspace: Option<String>,
    pub engine: Engine,
    pub name: RefCell<Option<String>>,
    pub events: RefCell<Option<Events>>,
    controller: RefCell<Weak<Client>>,
    master: Weak<Pty>,
    screen: RefCell<Box<dyn Screen>>,
    latest: RefCell<Weak<Frame>>,
    replies: Replies,
    seq: Cell<u64>,
    published_seq: Cell<u64>,
    /// Whether the last frame reported hidden input.
    hidden: Cell<bool>,
    /// What programs had reported when the screen was last whole.
    reported: Cell<crate::screen::Reported>,
    changed: Notify,
    wake: Notify,
    closed: Cell<bool>,
    hung_up: Cell<bool>,
    /// Whether anybody has sent input.
    typed: Cell<bool>,
    /// The last command that `terminal run` sent.
    pub ran: Cell<Option<Ran>>,
    inline: RefCell<Option<task::AbortHandle>>,
    inline_pty: RefCell<Option<Inline>>,
    pub exit: RefCell<Option<String>>,
    pub watch: RefCell<Option<crate::agents::Watch>>,
    /// The number of this session and the listeners of `gladterm events`.
    pub changes: std::cell::OnceCell<(u64, Rc<Changes>)>,
    /// The windows that show notifications of programs.
    pub notices: std::cell::OnceCell<Rc<Windows>>,
}

impl Session {
    pub fn start(
        size: Size,
        (argv, command): (&[String], Command),
        cwd: Option<PathBuf>,
        workspace: Option<String>,
        engine: Engine,
        feed: Option<(&Path, String)>,
        launch: (&Path, &str),
    ) -> io::Result<Rc<Self>> {
        let (mut screen, replies) = engine.open(size.check()?)?;
        if cfg!(windows) {
            screen.follow_console();
        }
        // The log belongs to this PTY, including while detached. Only the
        // producer knows the adapter protocol. Ordinary shells create no files.
        let events = feed
            .map(|(directory, reader)| Events::new(directory, reader, None))
            .transpose()?;
        let token = match crate::agents::may_report(argv) {
            true => crate::resume::token()?,
            false => None,
        };
        let (pty, mut child) = open(
            size,
            command,
            cwd.as_deref(),
            events.as_ref(),
            launch,
            token.as_deref(),
        )?;
        let pty = Rc::new(pty);
        if let Some(token) = token {
            let started = crate::agents::started(argv);
            screen.programs().open(token, child.id().unwrap(), started);
        }
        let s = Rc::new(Self {
            pid: child.id().unwrap(),
            cwd,
            workspace,
            engine,
            name: RefCell::default(),
            events: RefCell::new(events),
            controller: RefCell::default(),
            master: Rc::downgrade(&pty),
            screen: RefCell::new(screen),
            latest: RefCell::default(),
            replies,
            seq: Cell::new(1),
            published_seq: Cell::new(1),
            hidden: Cell::default(),
            reported: Cell::default(),
            changed: Notify::new(),
            wake: Notify::new(),
            closed: Cell::new(false),
            hung_up: Cell::new(false),
            typed: Cell::new(false),
            ran: Cell::default(),
            inline: RefCell::default(),
            inline_pty: RefCell::default(),
            exit: RefCell::new(None),
            watch: RefCell::default(),
            changes: Default::default(),
            notices: Default::default(),
        });
        let owner = s.clone();
        task::spawn_local(async move {
            // A descendant may keep the slave open after the session leader exits.
            let grace = Duration::from_millis(300);
            let result = tokio::select! {
                result = owner.pump(&pty, None) => {
                    // EOF means no slave descriptors remain. A redirected
                    // build can still be writing to a file. Closing the
                    // master here would send SIGHUP to the running job.
                    if result.is_ok() && !owner.closed.get() {
                        owner.hung_up.set(true);
                        tokio::select! {
                            _ = child.wait() => {}
                            _ = owner.wait_for_close() => {}
                        }
                    }
                    result
                },
                _ = child.wait() => {
                    pty::finish(&pty);
                    owner.pump(&pty, Some(Instant::now() + pty::DRAIN)).await
                }
            };
            owner.inline_pty.take();
            drop(pty);
            let status = match timeout(grace, child.wait()).await {
                Ok(Ok(status)) => status.to_string(),
                _ => match child.kill().await {
                    Ok(()) => "terminated".to_owned(),
                    Err(error) => error.to_string(),
                },
            };
            if owner.closed.get() {
                pty::end_descendants(&child);
            }
            // Flushing makes held output visible. Publish it and exit in the
            // same reactor turn, with no await before the revision changes.
            while !owner.closed.get() {
                if owner.behind() {
                    task::yield_now().await;
                    owner.catch_up();
                } else if owner.updating() {
                    owner.end_update();
                } else {
                    break;
                }
            }
            owner
                .exit
                .replace(Some(result.err().map_or(status, |e| e.to_string())));
            owner.bump();
            if !owner.closed.get() {
                owner.report(
                    "session.exited",
                    || serde_json::json!({"status":*owner.exit.borrow()}),
                );
            }
        });
        Ok(s)
    }
    /// How to start the program in this terminal again, if it said so.
    pub fn program(&self) -> Option<crate::resume::Program> {
        if self.exit.borrow().is_some() {
            return None;
        }
        self.screen.borrow_mut().programs().current()
    }

    /// Tell the listeners of `gladterm events`. `data` runs only if there are any.
    pub fn report(&self, name: &str, data: impl FnOnce() -> serde_json::Value) {
        if let Some((id, changes)) = self.changes.get() {
            changes.report(name, *id, data);
        }
    }

    fn bump(&self) {
        self.seq.set(self.seq.get() + 1);
        self.published_seq.set(self.seq.get());
        self.changed.notify_waiters();
    }

    pub fn chat_events(&self) -> Option<std::cell::Ref<'_, Events>> {
        std::cell::Ref::filter_map(self.events.borrow(), |e| {
            e.as_ref()
                .filter(|events| matches!(events.reader.as_str(), "claude" | "codex"))
        })
        .ok()
    }

    // The watch follows the launcher through exec (ACP) or wait (native Chat).
    // Only the native TUIs receive message bytes through a PTY.
    pub async fn inline(
        self: &Rc<Self>,
        peer: &UnixStream,
        directory: &Path,
        reader: String,
        cwd: String,
    ) -> io::Result<(PathBuf, Option<String>)> {
        // The shell can have asked something in an update that is still open. The
        // agent must not get that reply. Nothing after this may wait.
        self.finish_output(None).await;
        if self.events.borrow().is_some() {
            return Err(io::Error::other(
                "Exit the active Chat before starting another.",
            ));
        }
        let pid = peer_pid(peer)?;
        let mut launcher = pty::Watch::new(pid)?;
        if !pty::in_foreground(self.master()?.get_ref(), self.pid, pid)? {
            return Err(io::Error::other(
                "Launch Chat from the foreground GladTerm shell.",
            ));
        }
        let events = Events::new(directory, reader, Some(cwd))?;
        let path = events.dir.path().to_owned();
        let tty = if matches!(events.reader.as_str(), "claude" | "codex" | "opencode") {
            let (inline, tty) = Inline::open(self.replies.size.get())?;
            self.inline_pty.replace(Some(inline));
            self.switch_input();
            Some(tty)
        } else {
            None
        };
        self.events.replace(Some(events));
        let session = Rc::downgrade(self);
        let watcher = task::spawn_local(async move {
            launcher.exited().await;
            if let Some(s) = session.upgrade() {
                if let Some(pty) = s.inline_master() {
                    // The launcher has reaped the agent. Its last screen update
                    // can still be readable when the launcher exits.
                    s.finish_output(Some(&pty)).await;
                    // The agent has gone, so nobody waits for its replies.
                    s.inline_pty.take();
                    s.switch_input();
                }
                s.events.take();
                s.bump();
            }
        });
        self.inline.replace(Some(watcher.abort_handle()));
        Ok((path, tty))
    }

    /// Parse what was read, also in an update without an end, while replies still
    /// go to the program that wrote it. Read the rest of an agent that ended.
    async fn finish_output(&self, agent: Option<&Pty>) {
        // One read returns about 4 KiB. A surviving descendant can keep writing,
        // so stop at a limit.
        let mut left: usize = 256 * 1024;
        loop {
            if self.behind() {
                task::yield_now().await;
                self.catch_up();
            } else if left > 0
                && let Some(pty) = agent
                && let Ok(n @ 1..) = self.read_output::<16384>(pty.get_ref())
            {
                left = left.saturating_sub(n)
            } else if self.updating() {
                self.end_update();
            } else {
                break;
            }
        }
    }

    fn switch_input(&self) {
        // A sequence without an end must not take in what the next program
        // writes. Every state of the parser ends with CAN. Reports of the mouse,
        // focus, colors and special keys that one program asked for would be
        // typed into the next one. A shell sets its own again at its prompt.
        self.draw(|screen| {
            screen.feed(b"\x18\x1b[?1;1000;1002;1003;1004;1005;1006;1016;2004;2031l");
            screen.feed(b"\x1b[>4m");
            screen.forget_keyboard()
        });
        // Pending input, including a partial paste, belongs to the old PTY.
        self.replies.queue.borrow_mut().clear();
        self.wake.notify_one();
        self.bump();
    }

    pub fn compact_if_idle(&self) -> bool {
        self.screen.borrow_mut().compact_if_idle(self.seq.get())
    }

    pub fn close(&self) {
        self.closed.set(true);
        // An agent that ignores SIGHUP must not keep the daemon running.
        if let Some(watcher) = self.inline.take() {
            watcher.abort();
        }
        self.wake.notify_one();
        self.changed.notify_waiters();
    }

    async fn wait_for_close(&self) {
        while !self.closed.get() {
            if self.behind() {
                self.catch_up();
                task::yield_now().await;
                continue;
            }
            let deadline = self.screen.borrow().sync_deadline();
            tokio::select! {
                _ = self.wake.notified() => {}
                _ = sync_timer(deadline) => self.end_update(),
            }
        }
    }

    /// Whether output that has been read still waits for its turn.
    pub fn behind(&self) -> bool {
        self.screen.borrow().behind()
    }

    /// Parse more of the output that was too much for one turn.
    fn catch_up(&self) {
        self.draw(|screen| screen.feed(&[]));
        self.drawn();
    }

    fn end_update(&self) {
        self.draw(|screen| screen.flush());
        self.drawn();
    }

    /// Publish what was drawn, but never a part of what was read.
    fn drawn(&self) {
        if !self.behind() {
            self.reported.set(self.screen.borrow().activity());
            self.bump()
        }
    }

    /// Whether output that the service already holds will change the screen.
    pub fn updating(&self) -> bool {
        self.behind() || self.screen.borrow().sync_deadline().is_some()
    }

    /// Wait until no output waits for its turn, so that the screen is whole.
    /// What follows without another `await` sees the same screen.
    pub async fn settled(&self) -> io::Result<()> {
        self.free_of(Self::behind).await
    }

    async fn free_of(&self, busy: fn(&Self) -> bool) -> io::Result<()> {
        while busy(self) {
            self.next_change(self.revision()).await?;
        }
        Ok(())
    }

    /// The same with a limit.
    pub async fn whole(&self, seconds: u64) -> io::Result<()> {
        self.free_within(seconds, Self::behind).await
    }

    /// Also without an open synchronized update. It can hide a new question of
    /// the program.
    pub async fn whole_for_input(&self, seconds: u64) -> io::Result<()> {
        self.free_within(seconds, Self::updating).await
    }

    async fn free_within(&self, seconds: u64, busy: fn(&Self) -> bool) -> io::Result<()> {
        timeout(Duration::from_secs(seconds), self.free_of(busy))
            .await
            .unwrap_or_else(|_| Err(io::Error::other(gladterm_control::BUSY)))
    }

    /// Change the screen and tell the listeners what programs reported.
    fn draw(&self, draw: impl FnOnce(&mut dyn Screen)) {
        let changes = {
            let mut screen = self.screen.borrow_mut();
            draw(&mut **screen);
            screen.scheme_followed_by(&|| self.foreground_group());
            screen.take_changes()
        };
        for change in changes {
            match &change {
                Change::Notice(notice) => self.show(notice),
                Change::Withdrawn(number) => {
                    self.tell_windows("withdrawn", || serde_json::json!({"number":number}));
                    continue;
                }
                _ => {}
            }
            self.report(change.name(), || change.data());
        }
    }

    /// Hand an OSC 99 notification to the window that controls this terminal.
    fn show(&self, notice: &Notice) {
        let number = notice.number;
        let owner = self.controller.borrow().upgrade();
        let owner = owner.and_then(|client| client.pid);
        let listens = self.notices.get().is_some_and(|all| all.include(owner));
        if listens && self.tell_windows("notice", || serde_json::json!(notice)) {
            let group = self.foreground_group();
            self.state(|vt| vt.notice_from(number, group));
            return;
        }
        self.state(|vt| vt.alert());
        let _ = self.answer_notice(number, false);
    }

    fn tell_windows(&self, name: &str, data: impl FnOnce() -> serde_json::Value) -> bool {
        let (Some(windows), Some((id, _))) = (self.notices.get(), self.changes.get()) else {
            return false;
        };
        windows.tell(name, *id, data)
    }

    fn foreground_group(&self) -> Option<u32> {
        let pty = self.master().ok()?;
        pty::foreground(pty.get_ref())
    }

    /// Tell the program what became of its notification, if it asked for that.
    /// After it has left the foreground the report would be input of another
    /// program, so nobody gets it. An interactive shell would read it as typed
    /// text at its prompt.
    pub fn answer_notice(&self, number: u64, opened: bool) -> io::Result<()> {
        let answer = self.state(|vt| vt.answer_notice(number, opened));
        let Some((group, report)) = answer else {
            return Ok(());
        };
        if self.hung_up.get()
            || self.exit.borrow().is_some()
            || group.is_some_and(|group| Some(group) != self.foreground_group())
            || self.state(|vt| vt.runs_command()) == Some(false)
            || self
                .foreground()
                .is_some_and(|f| crate::process::is_interactive_shell(f.group, &f.program))
        {
            return Ok(());
        }
        self.write_pty(&*self.master()?, report.as_bytes())
    }

    fn read_output<const N: usize>(&self, pty: &Master) -> io::Result<usize> {
        let mut buf = [MaybeUninit::<u8>::uninit(); N];
        let data = pty::read(pty, &mut buf)?;
        if !data.is_empty() {
            self.draw(|screen| screen.feed(data));
        }
        Ok(data.len())
    }

    /// Read output until it ends, or fail at `end`. The time to parse output that
    /// takes several turns does not count for that, up to a limit: a program in
    /// the background can go on forever.
    async fn pump(&self, shell: &Pty, mut end: Option<Instant>) -> io::Result<()> {
        // All PTYs on this reactor share one thread. A change since our last
        // read means another PTY also produced output while we yielded.
        thread_local! {
            static READ_TURN: Cell<u64> = const { Cell::new(0) };
        }
        let limit = Instant::now() + Duration::from_secs(30);
        let mut last_turn = None;
        while !self.closed.get() {
            let mut start = Instant::now();
            let inline = self.inline_master();
            let pty = inline.as_deref().unwrap_or(shell);
            let deadline = self.screen.borrow().sync_deadline();
            let writing = !self.replies.queue.borrow().is_empty();
            let behind = self.behind();
            tokio::select! {
                // A PTY switch invalidates both parked I/O operations.
                biased;
                _ = self.wake.notified() => {}
                _ = sync_timer(deadline) => self.end_update(),
                result = pty.async_io(Interest::WRITABLE, |mut file| {
                    file.write(self.replies.queue.borrow().as_slices().0)
                }), if writing => {
                    let mut queue = self.replies.queue.borrow_mut();
                    match result {
                        Ok(n) => drop(queue.drain(..n)),
                        // The program has gone. Its last output and the end
                        // of input come below.
                        Err(e) if inline.is_some() || pty::ended(&e) => queue.clear(),
                        Err(e) => return Err(e),
                    }
                }
                // Read no more before this is done, so that the program waits.
                _ = std::future::ready(()), if behind => self.catch_up(),
                _ = sync_timer(end) => {
                    return Err(io::Error::other("session leader exited; output drain timed out"));
                }
                // Keep full reads for a lone producer and isolated redraws.
                // Competing streams take shorter turns until the backlog drains.
                result = pty.async_io(Interest::READABLE, |file| {
                    start = Instant::now();
                    let turn = READ_TURN.get();
                    let result = if last_turn.is_some_and(|last| last != turn) {
                        self.read_output::<1024>(file)
                    } else {
                        self.read_output::<16384>(file)
                    };
                    last_turn = match result {
                        Ok(n) => {
                            READ_TURN.set(turn + 1);
                            (n >= 1024).then_some(turn + 1)
                        }
                        Err(_) => None,
                    };
                    result
                }) => {
                    let ended = match result {
                        Ok(n) => n == 0,
                        Err(e) if pty::ended(&e) => true,
                        Err(e) => return Err(e),
                    };
                    if ended && inline.is_some() {
                        // macOS revokes the Chat terminal when its program
                        // exits, even from us. The watcher switches back.
                        tokio::select! {
                            _ = self.wake.notified() => {}
                            _ = sync_timer(end) => {}
                        }
                        continue;
                    }
                    if ended {
                        break;
                    }
                    self.drawn();
                }
            }
            // A permanently readable PTY must not starve other sessions.
            task::yield_now().await;
            if let Some(end) = &mut end
                && (behind || self.behind())
            {
                *end = limit.min(*end + start.elapsed());
            }
        }
        Ok(())
    }

    fn inline_master(&self) -> Option<Rc<Pty>> {
        self.inline_pty.borrow().as_ref().map(|p| p.master.clone())
    }

    fn master(&self) -> io::Result<Rc<Pty>> {
        self.inline_master()
            .or_else(|| self.master.upgrade())
            .ok_or_else(|| io::Error::other("process ended"))
    }

    /// Where the desktop finds the log of an agent, as for `Claim`.
    pub fn log_place(&self) -> serde_json::Value {
        let events = self.events.borrow();
        serde_json::json!({
            "target": self.foreground(),
            "events": events.as_ref().map(|e| e.dir.path().file_name().unwrap().to_str().unwrap()),
            "reader": events.as_ref().map(|e| &e.reader),
        })
    }

    pub fn reported_activity(&self) -> crate::screen::Reported {
        if self.behind() {
            return self.reported.get();
        }
        self.screen.borrow().activity()
    }

    pub fn revision(&self) -> u64 {
        self.seq.get()
    }

    /// Wait until the screen changes after revision `after` or the program ends.
    pub async fn next_change(&self, after: u64) -> io::Result<u64> {
        loop {
            if self.closed.get() {
                return Err(io::Error::new(io::ErrorKind::NotFound, "Session closed."));
            }
            // Typed input alone raises only `seq`, so that nobody wakes up.
            if self.published_seq.get() > after {
                return Ok(self.published_seq.get());
            }
            self.changed.notified().await;
        }
    }

    pub fn look(&self) -> Option<crate::rules::Look> {
        if self.behind() {
            return None;
        }
        let mut look = self.screen.borrow().look();
        look.seq = self.seq.get();
        Some(look)
    }

    pub fn forget_title(&self) {
        self.screen.borrow_mut().forget_title();
    }

    pub async fn inherited_directory(&self, deadline: Instant) -> io::Result<Option<PathBuf>> {
        // Read the shell's directory on its host at spawn time. A foreground
        // build can change directories independently, and OSC 7 is untrusted.
        let live = if self.exit.borrow().is_none() {
            directory(self.pid)
        } else {
            None
        };
        let mut folders = [live, self.cwd.clone()].into_iter().flatten();
        aside(deadline, move || folders.find(|dir| dir.is_dir())).await
    }
    pub fn controlled(&self) -> bool {
        self.controller.borrow().strong_count() != 0
    }

    /// Whether a client that is not a window on this computer has control.
    pub fn controlled_elsewhere(&self) -> bool {
        let owner = self.controller.borrow().upgrade();
        owner.is_some_and(|client| !client.window())
    }

    // A free session returns false. A conflicting controller is an error.
    pub fn owns_control(&self, client: &Rc<Client>) -> io::Result<bool> {
        let Some(owner) = self.controller.borrow().upgrade() else {
            return Ok(false);
        };
        if !Rc::ptr_eq(&owner, client) {
            return Err(io::Error::other(
                "Session already controlled. Use Sessions → Release in the other window or detach there, then try again.",
            ));
        }
        Ok(true)
    }

    /// Take control of a free session, or of one whose controller claimed it with
    /// the same secret. After a change of network, SSH on this computer can hold
    /// the dead connection of a view for hours.
    pub fn claim(&self, client: &Rc<Client>, secret: Option<Secret>) -> io::Result<()> {
        if secret.is_some() {
            let owner = self.controller.borrow().upgrade();
            if owner.is_some_and(|owner| owner.secret.get() == secret) {
                self.controller.take();
            }
            client.secret.set(secret);
        }
        self.control(client, |_| Ok(()))
    }

    // Editing a label neither claims a detached PTY nor changes its revision.
    pub fn rename(&self, client: &Rc<Client>, name: String) -> io::Result<()> {
        self.owns_control(client)?;
        self.set_name(&name);
        Ok(())
    }

    // The connection task owns the only strong reference. No await between
    // checking ownership and granting it after the first successful command.
    pub fn control(
        &self,
        client: &Rc<Client>,
        command: impl FnOnce(&Self) -> io::Result<()>,
    ) -> io::Result<()> {
        if self.owns_control(client)? {
            return command(self);
        }
        command(self)?;
        self.controller.replace(Rc::downgrade(client));
        Ok(())
    }

    pub fn resize(&self, size: Size) -> io::Result<()> {
        let size = size.check()?;
        let shell = self
            .master
            .upgrade()
            .ok_or_else(|| io::Error::other("process ended"))?;
        pty::resize(shell.get_ref(), size)?;
        if let Some(pty) = self.inline_master() {
            pty::resize(pty.get_ref(), size)?;
        }
        self.replies.size.set(size);
        self.screen.borrow_mut().resize(size)?;
        // Ghostty can queue a size report. The parked pump must write it.
        if !self.replies.queue.borrow().is_empty() {
            self.wake.notify_one();
        }
        self.bump();
        Ok(())
    }

    pub fn capture(&self, seq: u64, start: usize) -> io::Result<Vec<u8>> {
        let screen = self.screen.borrow();
        if seq != self.seq.get() || self.updating() {
            return Err(io::Error::other(
                "Output changed. Take the screenshot again.",
            ));
        }
        let frame = screen.capture(seq, start)?;
        Ok(frame.encode(None, false, true, true, None)?)
    }

    pub fn transcript(&self) -> io::Result<Vec<u8>> {
        if self.updating() {
            return Err(io::Error::other(
                "Screen update in progress. Refresh the search.",
            ));
        }
        let screen = self.screen.borrow();
        #[derive(serde::Serialize)]
        struct Transcript {
            seq: u64,
            offset: usize,
            #[serde(flatten)]
            history: crate::screen::History,
        }
        Ok(serde_json::to_vec(&Transcript {
            seq: self.seq.get(),
            offset: screen.offset(),
            history: screen.transcript()?,
        })?)
    }

    /// Numbered rows and marked commands of the whole screen. After `settled`
    /// it always is.
    pub fn text<T>(&self, read: impl FnOnce(&mut View) -> T) -> io::Result<T> {
        if self.behind() {
            return Err(io::Error::other("Screen update in progress. Try again."));
        }
        Ok(self.state(read))
    }

    /// The same for what does not depend on the text.
    fn state<T>(&self, read: impl FnOnce(&mut View) -> T) -> T {
        read(&mut self.screen.borrow_mut().text())
    }

    pub fn size(&self) -> Size {
        self.replies.size.get()
    }

    pub fn title(&self) -> String {
        self.replies.title.borrow().clone()
    }

    pub fn set_name(&self, name: &str) {
        self.name
            .replace((!name.is_empty()).then(|| name.to_owned()));
        self.report(
            "session.renamed",
            || serde_json::json!({"title":*self.name.borrow()}),
        );
    }

    /// Put the terminal into its first state. The program does not notice.
    pub fn reset(&self) {
        self.draw(|screen| {
            screen.flush();
            screen.feed(b"\x1bc");
        });
        if self.behind() {
            self.wake.notify_one();
        }
        self.drawn();
    }

    pub fn clear_scrollback(&self) -> io::Result<()> {
        if self.updating() {
            return Err(io::Error::other(
                "Screen update in progress. Try clearing scrollback again.",
            ));
        }
        self.screen.borrow_mut().clear_scrollback()?;
        self.bump();
        Ok(())
    }

    pub fn take_copy(&self) -> Option<crate::screen::Copied> {
        self.screen.borrow_mut().take_copy()
    }

    pub fn scroll(&self, delta: i32, expected: Option<u64>) -> io::Result<()> {
        if expected.is_some_and(|seq| seq != self.seq.get()) {
            return Err(io::Error::other(
                "Output changed. Search again with Ctrl Shift F.",
            ));
        }
        let limit = crate::screen::HISTORY_LIMIT as i32;
        self.screen.borrow_mut().scroll(delta.clamp(-limit, limit));
        self.bump();
        Ok(())
    }

    pub async fn poll(&self, after: u64, wait: u64) -> io::Result<Option<Rc<Frame>>> {
        // Ordinary keystrokes invalidate reviews but can wait for output.
        if wait > 0 && (self.published_seq.get()..=self.seq.get()).contains(&after) {
            let _ = timeout(
                Duration::from_millis(wait.min(1000)),
                self.changed.notified(),
            )
            .await;
        }
        // Never show a part of what was read. Who has a frame keeps it.
        if (1..=self.seq.get()).contains(&after) {
            // A phone asks without waiting and would miss every short gap.
            if timeout(Duration::from_secs(1), self.settled())
                .await
                .is_err()
            {
                return Ok(None);
            }
        } else {
            // An error would look like a lost session, so come close to the limit
            // of the desktop. A client that has gone keeps its claim until then.
            self.whole(25).await?;
        }
        if self.closed.get() {
            return Err(io::Error::other("session closed"));
        }
        // A program can turn echo off or on without any output. Look while
        // somebody waits for this screen anyway.
        if wait > 0 && self.seq.get() == after && self.hides_input() != self.hidden.get() {
            self.bump();
        }
        let seq = self.seq.get();
        if seq == after {
            return Ok(None);
        }
        // Only subscribers retain frames. Concurrent readers of the same
        // revision share one immutable viewport, including its text buffers.
        if let Some(frame) = self.latest.borrow().upgrade()
            && frame.seq == seq
        {
            return Ok(Some(frame));
        }
        let mut frame = self
            .screen
            .borrow_mut()
            .frame(seq, self.exit.borrow().clone())?;
        self.hidden.set(self.hides_input());
        if self.hidden.get() {
            frame.modes.push("hidden_input");
        }
        let frame = Rc::new(frame);
        self.latest.replace(Rc::downgrade(&frame));
        Ok(Some(frame))
    }

    /// Whether the terminal reads a whole line without echo, as for a password.
    /// Shells and full-screen programs read single keys instead.
    fn hides_input(&self) -> bool {
        self.master()
            .is_ok_and(|pty| pty::hides_input(pty.get_ref()))
    }

    /// Whether closing this terminal ends nothing but a waiting shell.
    pub fn idle_shell(&self, target: Option<&Foreground>) -> bool {
        // A shell runs its own commands, such as `read`, without another process.
        // Trust its marks. Without them a shell on Windows gives no sign of it,
        // so there it matters whether anybody typed a command or it got one at
        // its start. The folder in its prompt tells that this one has ended.
        let waits = || match self.text(|vt| vt.runs_command()) {
            Ok(Some(runs)) => !runs,
            #[cfg(windows)]
            _ => {
                let prompted = self.state(|vt| vt.reported_directory().is_some());
                let began = target.is_some_and(|t| crate::process::began_with_command(t.group));
                !self.typed.get() && (prompted || !began)
            }
            #[cfg(unix)]
            _ => !self.reads_line(),
        };
        self.only_shell(target) && !self.updating() && waits()
    }

    /// Whether an end without a question loses nothing. The program that asks
    /// for the end can itself run here, but nothing beside it.
    pub fn ends_unasked(&self, caller: Option<u32>) -> bool {
        let target = self.foreground();
        let own = caller.is_some_and(|caller| {
            target.as_ref().is_some_and(|target| target.group == caller)
                && crate::process::runs_only(self.pid, caller)
        });
        own || self.idle_shell(target.as_ref())
    }

    /// Whether an interactive shell has no other programs.
    pub fn only_shell(&self, target: Option<&Foreground>) -> bool {
        target.is_some_and(|target| {
            self.events.borrow().is_none()
                && crate::process::is_idle_shell(self.pid, target.group, &target.program)
        })
    }

    // Only explicit queries and foreground-guarded input look up a process.
    // Ordinary terminal I/O and rendering skip it. Never return argv or paths.
    pub fn foreground(&self) -> Option<Foreground> {
        let (group, program) = self.front()?;
        program.map(|program| Foreground { group, program })
    }

    /// The group in the foreground, and its program if the system tells.
    fn front(&self) -> Option<(u32, Option<String>)> {
        let group = self.foreground_group()?;
        let program = match crate::process::executable(group) {
            Some(file) => crate::process::program(&file),
            None => crate::process::arguments(group)
                .and_then(|words| crate::agents::hidden(&words).map(str::to_owned)),
        };
        Some((group, program))
    }

    /// Whether the shell itself reads a line for a command of `terminal run`.
    pub fn reads_line(&self) -> bool {
        self.ran.get() == Some(Ran::Edits) && self.collects_lines()
    }

    pub fn collects_lines(&self) -> bool {
        self.master()
            .is_ok_and(|pty| pty::collects_lines(pty.get_ref()).unwrap_or(false))
    }

    pub fn receiver(&self) -> Receiver {
        use crate::process;
        #[cfg(windows)]
        process::look_again();
        if self.exit.borrow().is_some() {
            return Receiver {
                ended: true,
                certain: true,
                ..Receiver::default()
            };
        }
        let Some((group, program)) = self.front() else {
            return Receiver::default();
        };
        let start = process::any_identity(group).map(|process| process.start);
        let commands = self.state(|vt| Some((vt.counts().0, vt.runs_command()?)));
        let shell = commands.is_none_or(|(_, runs)| runs)
            && program
                .as_deref()
                .is_some_and(|program| process::is_interactive_shell(group, program));
        let started = shell.then(|| process::started_by(group)).flatten();
        let started = started.map(|all| (all, self.collects_lines()));
        Receiver {
            group: Some(group),
            start,
            program,
            commands,
            ended: false,
            certain: commands.is_some() || start.is_some() && (!shell || started.is_some()),
            started,
        }
    }

    /// Whether the program takes pastes in brackets. A long backlog counts as no.
    fn brackets_pastes(&self, pty: &Pty) -> bool {
        self.read_ahead(pty) && self.screen.borrow().brackets_pastes()
    }

    /// Ctrl+C as the program reads it now. A client knows only earlier modes.
    pub fn interrupt(&self) -> io::Result<()> {
        // A program that never stops writing is interrupted all the same.
        self.read_ahead(&*self.master()?);
        let key = crate::input::Key {
            name: "c",
            control: true,
            ..Default::default()
        };
        let modes = self.screen.borrow().key_modes();
        self.input(key.pressed(modes).unwrap_or(vec![3]), None, None)
    }

    /// What a program has already written can change its modes, so it goes to the
    /// screen first, also from an open update. False if a long backlog is left.
    fn read_ahead(&self, pty: &Pty) -> bool {
        // The output can ask for replies, which the pump sends.
        self.wake.notify_one();
        // A program that never stops writing must still get its paste.
        let mut reads = 4;
        for _ in 0..12 {
            if self.behind() {
                self.catch_up()
            } else if reads > 0 {
                reads -= 1;
                match self.read_output::<16384>(pty.get_ref()) {
                    Ok(1..) => self.drawn(),
                    // Nothing waits. The pump handles the end of the output.
                    _ => reads = 0,
                }
            } else if self.updating() {
                self.end_update()
            } else {
                return true;
            }
        }
        false
    }

    pub fn input(
        &self,
        data: Vec<u8>,
        expected: Option<u64>,
        target: Option<Foreground>,
    ) -> io::Result<()> {
        let pty = self.master()?;
        if self.hung_up.get() {
            return Err(io::Error::other(
                "Terminal input closed. Wait for the process to finish.",
            ));
        }
        // A window can still show the program that asked for the brackets. The
        // checks below need the screen after this.
        let blocked = crate::input::needs_brackets(&data) && !self.brackets_pastes(&pty);
        if expected.is_some_and(|seq| {
            seq != self.seq.get() || self.updating() || !self.replies.queue.borrow().is_empty()
        }) {
            return Err(io::Error::other(
                "screen changed; review the new frame before pasting",
            ));
        }
        if target.is_some() && self.foreground() != target {
            return Err(io::Error::other(
                "Foreground application changed. Reopen Chat and check the prompt.",
            ));
        }
        if blocked {
            return Err(io::Error::other(crate::input::PASTE_BLOCKED));
        }
        // The kernel would silently cut a longer line.
        if data.len() > CANONICAL_LINE
            && data
                .split(|b| *b == b'\n' || *b == b'\r')
                .any(|line| line.len() > CANONICAL_LINE)
            && pty::collects_lines(pty.get_ref())?
        {
            return Err(io::Error::other(
                "Line too long for canonical input. Use a file or shorten the line.",
            ));
        }
        if data.is_empty() {
            return Ok(());
        }
        self.typed.set(true);
        self.state(|vt| vt.touch());
        self.write_pty(&pty, &data)?;
        let scrolled = self.screen.borrow().offset() != 0;
        if scrolled {
            self.screen.borrow_mut().scroll(i32::MIN);
        }
        if scrolled || expected.is_some() {
            // A second paste needs a fresh revision even if the first one
            // produced no echo. Never retry a write against a newer prompt.
            self.bump();
        } else {
            // Invalidate all earlier paste reviews, including on no-echo PTYs.
            // No pixels changed. Let output or the long-poll timeout wake readers.
            self.seq.set(self.seq.get() + 1);
        }
        Ok(())
    }

    /// Movement of the mouse. A program that reads nothing gets no more of it. The
    /// rest of the room is for everything else, which is never dropped.
    pub fn movement(&self, data: Vec<u8>, target: Option<Foreground>) -> io::Result<()> {
        if self.replies.queue.borrow().len() > MAX_PENDING / 2 {
            return Ok(());
        }
        self.input(data, None, target)
    }

    // Focus is a terminal protocol response, not a typed key. It neither
    // returns to live output nor invalidates an unchanged search snapshot.
    pub fn focus(&self, active: bool) -> io::Result<()> {
        if self.hung_up.get()
            || self.exit.borrow().is_some()
            || !self.screen.borrow().reports_focus()
        {
            return Ok(());
        }
        let pty = self.master()?;
        self.write_pty(&pty, if active { b"\x1b[I" } else { b"\x1b[O" })
    }

    /// Take over the colors of the window in control. A program that follows
    /// them learns when they change between light and dark.
    pub fn set_colors(&self, colors: Colors) {
        self.replies.colors.set(Some(colors));
        if self.hung_up.get() || self.exit.borrow().is_some() {
            return;
        }
        let group = || self.foreground_group();
        let notice = self.screen.borrow().scheme_notice(&group);
        if let Some(notice) = notice
            && self.reads_keys_itself()
            && let Ok(pty) = self.master()
            && self.write_pty(&pty, notice).is_ok()
        {
            self.screen.borrow_mut().scheme_told()
        }
    }

    /// Whether the program in the foreground surely reads single keys itself. A
    /// line or a prompt would show a report that nobody asked for as typed text.
    fn reads_keys_itself(&self) -> bool {
        let single = |pty: &Rc<Pty>| pty::collects_lines(pty.get_ref()).is_ok_and(|lines| !lines);
        self.master().is_ok_and(|pty| single(&pty))
            && self
                .foreground()
                .is_some_and(|f| !crate::process::passes_input_on(&f.program))
    }

    fn write_pty(&self, pty: &Pty, data: &[u8]) -> io::Result<()> {
        let mut q = self.replies.queue.borrow_mut();
        if q.len() + data.len() > MAX_PENDING {
            return Err(io::Error::other("input queue full; wait for application"));
        }
        // Most keystrokes fit in one nonblocking write. Avoid a trip around
        // every busy PTY before delivery, but never pass queued input or VT
        // replies. The pump drains any unwritten suffix in order.
        let written = if q.is_empty() {
            match pty.try_io(Interest::WRITABLE, |mut file| file.write(data)) {
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => 0,
                Err(e) => return Err(e),
            }
        } else {
            0
        };
        if written < data.len() {
            q.extend(&data[written..]);
            self.wake.notify_one();
        }
        Ok(())
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    /// The text of the terminal once it is what the test waits for.
    async fn wait(s: &Session, ready: impl Fn(&str) -> bool) -> String {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            let frame = s.poll(0, 0).await.unwrap().unwrap();
            let row = |row: &Vec<crate::screen::Run>| -> String {
                row.iter().map(|run| run.1.as_str()).collect()
            };
            let text = frame.lines.iter().map(row).collect::<Vec<_>>().join("\n");
            if ready(text.trim_end()) {
                return text;
            }
            assert!(Instant::now() < end, "{text}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    #[tokio::test]
    async fn new_colors_never_type_at_a_prompt() {
        const PYTHON: &str = r#"python3 -c '
import os, tty, termios
old = termios.tcgetattr(0)
tty.setraw(0)
os.write(1, b"\x1b[?2031hready ")
while (data := os.read(0, 99)) != b"q":
    os.write(1, data.replace(b"\x1b", b"<"))
termios.tcsetattr(0, termios.TCSANOW, old)
'"#;
        let shell = ["/usr/bin/env", "HISTFILE=/dev/null", "PS1=$ ", "/bin/bash"];
        let argv = [&shell[..], &["--norc", "--noprofile", "-i"]].concat();
        let argv: Vec<_> = argv.into_iter().map(str::to_owned).collect();
        let launch = (Path::new("/nonexistent"), "test");
        let test = async {
            let s = Session::start(
                Size(80, 24),
                (&argv, crate::startup::command(&argv).unwrap()),
                None,
                None,
                Engine::default(),
                None,
                launch,
            )
            .unwrap();
            let color = |rgb| s.set_colors([rgb; 19]);
            let typed = |text: &str| {
                s.input(format!("{text}\r").into_bytes(), None, None)
                    .unwrap()
            };
            color(0);
            wait(&s, |text| text.ends_with('$')).await;
            for command in [
                r"printf '\033[?2031h'",
                r"/usr/bin/printf '\033[?2031h'",
                r"/usr/bin/printf '\033[?2031h'; read -r line",
                PYTHON,
            ] {
                // Without leftovers of the round before.
                typed("clear");
                wait(&s, |text| text == "$").await;
                typed(command);
                let python = command == PYTHON;
                if python {
                    wait(&s, |text| text.ends_with("ready")).await;
                    color(0xffffff);
                    wait(&s, |text| text.ends_with("ready <[?997;2n")).await;
                    s.input(b"q".to_vec(), None, None).unwrap();
                }
                let waits = command.ends_with("line");
                if !waits {
                    wait(&s, |text| text.ends_with('$')).await;
                }
                // The program can end just before or after its output is read.
                tokio::time::sleep(Duration::from_millis(100)).await;
                for rgb in [0, 0xffffff, 0] {
                    color(rgb);
                }
                if waits {
                    typed("");
                }
                typed("echo af''ter");
                let text = wait(&s, |text| text.contains("\nafter")).await;
                assert!(text.contains("$ echo af''ter"), "{text}");
                let reports = text.matches("997;").count();
                assert_eq!(reports, usize::from(python), "{text}");
            }
            s.close();
        };
        task::LocalSet::new().run_until(test).await
    }

    #[tokio::test]
    async fn movement_cannot_take_the_room_of_clicks_and_keys() {
        // It reads nothing until the file exists.
        let home = tempfile::tempdir().unwrap();
        let go = home.path().join("go");
        let script = format!(
            "stty raw -echo; printf ready; until [ -e {} ]; do sleep .05; done; \
             head -n 1 | tr -dc 'a-zA-Z' | tail -c 6; exec sleep 99",
            go.display()
        );
        let argv = ["/bin/bash".to_owned(), "-c".to_owned(), script];
        let test = async {
            let s = Session::start(
                Size(80, 24),
                (&argv, crate::startup::command(&argv).unwrap()),
                None,
                None,
                Engine::default(),
                None,
                (Path::new("/nonexistent"), "test"),
            )
            .unwrap();
            wait(&s, |text| text.contains("ready")).await;
            for column in 0..40_000 {
                let report = format!("\x1b[<35;{column};1M");
                s.movement(report.into(), None).unwrap();
            }
            // The last one looks like movement, but somebody typed it.
            for data in ["\x1b[<0;9;1M", "\x1b[<0;9;1m", "x", "\x1b[MCa\n"] {
                s.input(data.into(), None, None).unwrap();
            }
            std::fs::write(&go, "").unwrap();
            wait(&s, |text| text.ends_with("MmxMCa")).await;
            s.close();
        };
        task::LocalSet::new().run_until(test).await
    }

    #[tokio::test]
    async fn ctrl_c_follows_the_keyboard_mode_of_that_moment() {
        // The second program does not ask for the protocol.
        let script = r"stty raw -echo; printf '\033[>1uready'; \
            head -c 7 | od -An -tx1; head -c 1 > /dev/null; printf '\033[<uplain'; \
            head -c 1 | od -An -tx1; exec cat";
        let argv = ["/bin/bash", "-c", script].map(str::to_owned);
        let test = async {
            let s = Session::start(
                Size(80, 24),
                (&argv, crate::startup::command(&argv).unwrap()),
                None,
                None,
                Engine::default(),
                None,
                (Path::new("/nonexistent"), "test"),
            )
            .unwrap();
            wait(&s, |text| text.contains("ready")).await;
            s.interrupt().unwrap();
            wait(&s, |text| text.contains("1b 5b 39 39 3b 35 75")).await;
            s.input(b"x".to_vec(), None, None).unwrap();
            // The service has had no turn to read the change.
            std::thread::sleep(Duration::from_millis(500));
            s.interrupt().unwrap();
            wait(&s, |text| text.contains("plain") && text.contains(" 03")).await;
            s.close();
        };
        task::LocalSet::new().run_until(test).await
    }

    #[tokio::test]
    async fn a_paste_in_brackets_needs_a_program_that_asks_for_them() {
        let script = r"stty -echo; printf '\033[?2004hon'; read x; printf '\033[?2004loff'; \
            read x; printf '\033[?2004h\033[?2026h\033[?2004l'; \
            read x; read x; read x; printf '\033[?2004hnew'; read x; printf '\033[?2004l\033[6n'; \
            read -d R x && printf replied; read x";
        let argv = ["/bin/bash", "-c", script].map(str::to_owned);
        let test = async |engine| {
            let s = Session::start(
                Size(80, 24),
                (&argv, crate::startup::command(&argv).unwrap()),
                None,
                None,
                engine,
                None,
                (Path::new("/nonexistent"), "test"),
            )
            .unwrap();
            wait(&s, |text| text == "on").await;
            let paste = |text: &str| {
                let data = format!("\x1b[200~{text}\x1b[201~").into_bytes();
                s.input(data, None, None)
            };
            paste("one\ntwo").unwrap();
            wait(&s, |text| text.contains("off")).await;
            let error = paste("one\ntwo").unwrap_err();
            assert_eq!(error.to_string(), crate::input::PASTE_BLOCKED);
            assert!(paste("one\ttwo").is_err());
            // A window of alpha.1 adds the paste to a key that waits.
            let batch = b"x\x1b[200~a\tb\x1b[201~".to_vec();
            assert!(s.input(batch, None, None).is_err());
            paste("one").unwrap();
            // The service has no chance to read before the next paste.
            s.input(b"\n".to_vec(), None, None).unwrap();
            std::thread::sleep(Duration::from_millis(500));
            s.draw(|screen| screen.feed(b"\x1b[?2004h"));
            assert!(paste("one\ntwo").is_err());
            // Output that waits counts too, however it names the mode.
            let hold = |output: &[u8]| s.draw(|screen| screen.feed(output));
            hold(b"\x1b[?2004h\x1b[?2026hbusy");
            paste("one\ntwo").unwrap();
            assert!(!s.updating());
            hold(b"\x1b[?2026h\x1b[?02004;40l");
            assert!(paste("one\ntwo").is_err());
            hold(b"\x1b[?2026h$ \x1b[?20\x0004h\x1b[?2026l\x1b[?2026hbusy");
            assert!(s.behind());
            paste("one\ntwo").unwrap();
            hold(&b"\x1b#8".repeat(20));
            assert!(paste("one\ntwo").is_err() && s.behind());
            // Nor before a paste into the prompt that the user has seen.
            s.whole(5).await.unwrap();
            let unread = || {
                s.input(b"\n".to_vec(), None, None).unwrap();
                std::thread::sleep(Duration::from_millis(500));
            };
            unread();
            let data = b"\x1b[200~one\ntwo\x1b[201~".to_vec();
            let error = s.input(data, Some(s.revision()), None).unwrap_err();
            assert!(error.to_string().starts_with("screen changed"), "{error}");
            // A program that waits for a reply gets it, although nothing follows.
            wait(&s, |text| text.contains("new")).await;
            unread();
            assert!(paste("one\ntwo").is_err());
            wait(&s, |text| text.contains("replied")).await;
            s.close();
        };
        for &engine in crate::screen::tests::ENGINES {
            task::LocalSet::new().run_until(test(engine)).await
        }
    }

    #[tokio::test]
    async fn a_shell_with_an_open_update_is_not_idle() {
        let argv = ["/bin/bash", "--norc", "--noprofile", "-i"].map(str::to_owned);
        let test = async {
            let command = crate::startup::command(&argv).unwrap();
            let launch = (Path::new("/nonexistent"), "test");
            let engine = Engine::default();
            let program = (&argv[..], command);
            let s = Session::start(Size(80, 24), program, None, None, engine, None, launch);
            let s = s.unwrap();
            let idle = || s.idle_shell(s.foreground().as_ref());
            while !idle() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            // The mark of a command that runs is still inside.
            s.draw(|screen| screen.feed(b"\x1b[?2026h\x1b]133;C\x07"));
            assert!(!idle());
            s.end_update();
            assert!(!idle());
            s.close();
        };
        let test = timeout(Duration::from_secs(20), test);
        task::LocalSet::new().run_until(test).await.unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn only_event_folders_without_a_service_are_removed() {
        let root = tempfile::tempdir().unwrap();
        let events = || Events::new(root.path(), "test".into(), None).unwrap();
        let (live, mut killed) = (events(), events());
        killed.dir.disable_cleanup(true);
        let old = killed.dir.path().to_owned();
        drop(killed);
        // Another version or the user made these.
        let others = ["events-0123456789abcdef", "windows"].map(|name| root.path().join(name));
        for other in &others {
            std::fs::create_dir(other).unwrap();
        }
        assert!(old.join("events.jsonl").exists());
        remove_old_events(root.path());
        assert!(!old.exists());
        assert!(others.iter().all(|other| other.is_dir()));
        let log = live.dir.path().join("events.jsonl");
        assert!(log.exists());
        drop(live);
        assert!(!log.parent().unwrap().exists());
    }

    #[test]
    fn programs_that_hide_another_reader_are_known() {
        use crate::process::passes_input_on;
        assert!(
            ["bash", "fish", "ssh", "sudo", "docker"]
                .iter()
                .all(|p| passes_input_on(p))
        );
        assert!(
            !["claude", "node", "nvim", "tmux", "python3"]
                .iter()
                .any(|p| passes_input_on(p))
        );
    }
}
