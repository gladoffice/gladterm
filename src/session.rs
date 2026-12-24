//! One task owns the PTY and child. Detached sessions keep parsing on the same reactor.
use crate::{
    commands::events::{Changes, Windows},
    exit_watch::exit_watch,
    process::CANONICAL_LINE,
    screen::{
        Alacritty, Change, Engine, Frame, MAX_PENDING, Replies, Screen, Size, notices::Notice,
    },
};
use rustix_openpty::{
    openpty,
    rustix::{
        fs,
        io::{Errno, read},
        process, termios,
    },
};
use std::{
    cell::{Cell, RefCell},
    ffi::OsStr,
    fs::File,
    io::{self, Write},
    mem::MaybeUninit,
    os::{
        fd::BorrowedFd,
        unix::{
            ffi::OsStrExt,
            fs::{OpenOptionsExt, PermissionsExt},
        },
    },
    path::{Path, PathBuf},
    rc::{Rc, Weak},
    time::{Duration, Instant},
};
use tokio::{
    io::{Interest, unix::AsyncFd},
    process::Child,
    sync::Notify,
    task,
    time::{sleep_until, timeout, timeout_at},
};

/// The desktop gives up after four seconds. Answer a whole request before that.
pub fn soon() -> Instant {
    Instant::now() + Duration::from_secs(3)
}

/// Run what can wait for a dead network folder away from the thread that serves
/// every PTY.
pub async fn aside<T: Send + 'static>(
    deadline: Instant,
    work: impl FnOnce() -> T + Send + 'static,
) -> io::Result<T> {
    match timeout_at(deadline.into(), task::spawn_blocking(work)).await {
        Ok(result) => Ok(result?),
        Err(_) => Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "The folder or program does not respond. Check its disk or network connection.",
        )),
    }
}

fn terminal(size: Size) -> io::Result<(AsyncFd<File>, File)> {
    let rustix_openpty::Pty { controller, user } = openpty(None, Some(&size.winsize()))?;
    fs::fcntl_setfl(&controller, fs::OFlags::NONBLOCK)?;
    // SAFETY: AsyncFd exclusively owns the File until the pump drops it.
    let master = unsafe { AsyncFd::register(File::from(controller))? };
    Ok((master, user.into()))
}

/// Touch what a new process enters and runs, so that starting it cannot wait
/// for a dead mount. Starting itself reports a missing folder or program.
pub fn touch(program: &OsStr, cwd: Option<&Path>) {
    if let Some(dir) = cwd {
        let _ = dir.metadata();
    }
    let open = |path: PathBuf| {
        let found = path.is_file();
        if found {
            let _ = File::open(path);
        }
        found
    };
    if program.as_bytes().contains(&b'/') {
        open(cwd.unwrap_or(Path::new("")).join(program));
    } else if let Some(folders) = std::env::var_os("PATH") {
        std::env::split_paths(&folders).any(|dir| open(dir.join(program)));
    }
}

fn open(
    size: Size,
    argv: &[String],
    cwd: Option<&Path>,
    events: Option<&Events>,
    launch: (&Path, &str),
    token: Option<&str>,
) -> io::Result<(AsyncFd<File>, Child)> {
    let mut cmd = crate::startup::command(argv)?;
    if let Some(dir) = cwd {
        if !dir.is_absolute() {
            return Err(io::Error::other("Use an absolute start directory."));
        }
        cmd.current_dir(dir).env("PWD", dir);
    }
    if let Some(events) = events {
        cmd.env("GLADTERM_EVENT_DIR", events.dir.path());
    }
    // Never hand on the token of a terminal that started this service.
    match token {
        Some(token) => cmd.env(crate::resume::TOKEN, token),
        None => cmd.env_remove(crate::resume::TOKEN),
    };
    let (master, user) = terminal(size)?;
    cmd.kill_on_drop(true)
        .env("TERM", "xterm-256color")
        .env("COLORTERM", "truecolor")
        .env("GLADTERM_SOCKET", launch.0)
        .env("GLADTERM_SESSION", launch.1)
        .envs(program().map(|path| ("GLADTERM_CLI", path)))
        .env("GLADTERM_PROFILE", gladterm_control::app_id()?)
        .env_remove("GLADTERM_WINDOW")
        .env_remove("LINES")
        .env_remove("COLUMNS")
        .stdin(user.try_clone()?)
        .stdout(user.try_clone()?)
        .stderr(user);
    // SAFETY: only async-signal-safe syscalls between fork and exec.
    unsafe {
        cmd.pre_exec(|| {
            process::setsid()?;
            process::ioctl_tiocsctty(BorrowedFd::borrow_raw(0))?;
            Ok(())
        });
    }
    let child = cmd.spawn().map_err(|e| {
        let program = cmd.as_std().get_program();
        io::Error::new(
            e.kind(),
            format!("Cannot start {program:?}. Check the program, working directory and permissions. {e}"),
        )
    })?;
    // The command still holds the slave. If a short program has already ended,
    // this is the last close. On macOS that waits up to 0.6 s for the output to
    // be read and then discards it, so never do it on the thread that reads.
    #[cfg(target_os = "macos")]
    task::spawn_blocking(move || drop(cmd));
    Ok((master, child))
}

/// The command line of this installation. Several can be on one computer.
fn program() -> Option<std::path::PathBuf> {
    // After an update the path of a running service ends in " (deleted)", but
    // its folder is still right.
    let path = std::env::current_exe().ok()?.with_file_name("gladterm");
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
#[derive(serde::Deserialize, serde::Serialize, PartialEq)]
pub struct Foreground {
    pub group: u32,
    pub program: String,
}

/// Whether this is a shell without a script or a command to run.
fn interactive_shell(target: &Foreground) -> bool {
    if !matches!(
        target.program.as_str(),
        "bash" | "zsh" | "fish" | "dash" | "sh"
    ) {
        return false;
    }
    let Some(args) = crate::process::arguments(target.group) else {
        return false;
    };
    let mut args = args.iter().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_slice() {
            b"-i" | b"-l" | b"--norc" | b"--noprofile" | b"--login" => {}
            b"--rcfile" if args.next().is_some() => {}
            _ => return false,
        }
    }
    true
}

/// A connection that can control sessions.
pub struct Client {
    pid: Option<u32>,
}

impl Client {
    pub fn new(peer: &tokio::net::UnixStream) -> Rc<Self> {
        let pid = peer.peer_cred().ok().and_then(|peer| peer.pid());
        Rc::new(Self {
            pid: pid.and_then(|pid| pid.try_into().ok()),
        })
    }

    /// Whether this is a window on this computer. Other devices connect
    /// through a program such as the SSH bridge.
    fn window(&self) -> bool {
        let Some(path) = self.pid.and_then(crate::process::executable) else {
            return false;
        };
        // After an update Linux adds " (deleted)" to the name.
        path.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("gladterm-ui"))
    }
}

pub struct Events {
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
        let file = File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&path)
            .ok()?;
        file.try_lock_shared().ok()?;
        revision.matches(&path).then_some(file)
    }

    fn new(directory: &Path, reader: String, inline_cwd: Option<String>) -> io::Result<Self> {
        let dir = tempfile::Builder::new()
            .prefix("events-")
            .rand_bytes(16)
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir_in(directory)?;
        let file = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(dir.path().join("events.jsonl"))?;
        Ok(Self {
            dir,
            reader,
            inline_cwd,
            activity: std::sync::Arc::new(crate::activity::Activity::new(file)),
        })
    }
}

// Keep the slave open until the launcher exits. This prevents a transient
// hangup before the child opens it and lets us drain its final output.
struct InlinePty {
    master: Rc<AsyncFd<File>>,
    _slave: File,
}

pub struct Session {
    pub pid: u32,
    pub cwd: Option<PathBuf>,
    pub workspace: Option<String>,
    pub name: RefCell<Option<String>>,
    pub events: RefCell<Option<Events>>,
    controller: RefCell<Weak<Client>>,
    master: Weak<AsyncFd<File>>,
    screen: RefCell<Box<dyn Screen>>,
    latest: RefCell<Weak<Frame>>,
    replies: Replies,
    seq: Cell<u64>,
    published_seq: Cell<u64>,
    /// Whether the last frame reported hidden input.
    hidden: Cell<bool>,
    changed: Notify,
    wake: Notify,
    closed: Cell<bool>,
    hung_up: Cell<bool>,
    inline: RefCell<Option<task::AbortHandle>>,
    inline_pty: RefCell<Option<InlinePty>>,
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
        argv: Vec<String>,
        cwd: Option<PathBuf>,
        workspace: Option<String>,
        engine: Engine,
        feed: Option<(&Path, String)>,
        launch: (&Path, &str),
    ) -> io::Result<Rc<Self>> {
        let (mut screen, replies) = engine.open(size.check()?)?;
        // The log belongs to this PTY, including while detached. Only the
        // producer knows the adapter protocol. Ordinary shells create no files.
        let events = feed
            .map(|(directory, reader)| Events::new(directory, reader, None))
            .transpose()?;
        let token = match screen.programs() {
            Some(_) if crate::agents::may_report(&argv) => crate::resume::token()?,
            _ => None,
        };
        let (pty, mut child) = open(
            size,
            &argv,
            cwd.as_deref(),
            events.as_ref(),
            launch,
            token.as_deref(),
        )?;
        let pty = Rc::new(pty);
        if let (Some(programs), Some(token)) = (screen.programs(), token) {
            programs.open(token, child.id().unwrap());
        }
        let s = Rc::new(Self {
            pid: child.id().unwrap(),
            cwd,
            workspace,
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
            changed: Notify::new(),
            wake: Notify::new(),
            closed: Cell::new(false),
            hung_up: Cell::new(false),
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
                result = owner.pump(&pty) => {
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
                _ = child.wait() => timeout(grace, owner.pump(&pty)).await.unwrap_or_else(|_| {
                    Err(io::Error::other("session leader exited; output drain timed out"))
                }),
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
            // Flushing makes held output visible. Publish it and exit in the
            // same reactor turn, with no await before the revision changes.
            owner.draw(|screen| screen.flush());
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
        self.screen.borrow_mut().programs()?.current()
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
    pub fn inline(
        self: &Rc<Self>,
        peer: &tokio::net::UnixStream,
        directory: &Path,
        reader: String,
        cwd: String,
    ) -> io::Result<(PathBuf, Option<String>)> {
        if self.events.borrow().is_some() {
            return Err(io::Error::other(
                "Exit the active Chat before starting another.",
            ));
        }
        let pid = peer
            .peer_cred()?
            .pid()
            .and_then(process::Pid::from_raw)
            .ok_or_else(|| io::Error::other("Cannot identify the Chat launcher."))?;
        let fd = exit_watch(pid)?;
        // SAFETY: AsyncFd exclusively owns the descriptor until the watcher ends.
        let fd = unsafe { AsyncFd::register_with_interest(fd, Interest::READABLE)? };
        if process::getsid(Some(pid))?.as_raw_nonzero().get() as u32 != self.pid
            || termios::tcgetpgrp(self.master()?.get_ref())? != process::getpgid(Some(pid))?
        {
            return Err(io::Error::other(
                "Launch Chat from the foreground GladTerm shell.",
            ));
        }
        let events = Events::new(directory, reader, Some(cwd))?;
        let path = events.dir.path().to_owned();
        let tty = if matches!(events.reader.as_str(), "claude" | "codex") {
            let (master, slave) = terminal(self.replies.size.get())?;
            let tty = termios::ttyname(&slave, Vec::new())?
                .into_string()
                .map_err(io::Error::other)?;
            self.inline_pty.replace(Some(InlinePty {
                master: Rc::new(master),
                _slave: slave,
            }));
            self.switch_input();
            Some(tty)
        } else {
            None
        };
        self.events.replace(Some(events));
        let session = Rc::downgrade(self);
        let watcher = task::spawn_local(async move {
            let _ = fd.readable().await;
            if let Some(s) = session.upgrade() {
                if let Some(pty) = s.inline_pty.take() {
                    // The launcher has reaped the agent. Its last screen update
                    // can still be readable when the launcher exits. One
                    // read returns about 4 KiB. A surviving descendant can keep
                    // writing, so stop at a limit.
                    let mut left: usize = 256 * 1024;
                    while left > 0
                        && let Ok(n @ 1..) = s.read_output::<16384>(pty.master.get_ref())
                    {
                        // The agent has gone, so nobody waits for these replies.
                        s.replies.queue.borrow_mut().clear();
                        left = left.saturating_sub(n)
                    }
                    s.switch_input();
                }
                s.events.take();
                s.bump();
            }
        });
        self.inline.replace(Some(watcher.abort_handle()));
        Ok((path, tty))
    }

    fn switch_input(&self) {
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
            let deadline = self.screen.borrow().sync_deadline();
            tokio::select! {
                _ = self.wake.notified() => {}
                _ = sync_timer(deadline) => {
                    self.draw(|screen| screen.flush());
                    self.bump();
                }
            }
        }
    }

    /// Change the screen and tell the listeners what programs reported.
    fn draw(&self, draw: impl FnOnce(&mut dyn Screen)) {
        let changes = {
            let mut screen = self.screen.borrow_mut();
            draw(&mut **screen);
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
            let _ = self.text(|vt| vt.notice_from(number, group));
            return;
        }
        let _ = self.text(Alacritty::alert);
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
        let group = termios::tcgetpgrp(pty.get_ref()).ok()?;
        Some(group.as_raw_nonzero().get() as u32)
    }

    /// Tell the program what became of its notification, if it asked for that.
    /// After it has left the foreground the report would be input of another
    /// program, so nobody gets it. An interactive shell would read it as typed
    /// text at its prompt.
    pub fn answer_notice(&self, number: u64, opened: bool) -> io::Result<()> {
        let answer = self.text(|vt| vt.answer_notice(number, opened))?;
        let Some((group, report)) = answer else {
            return Ok(());
        };
        if self.hung_up.get()
            || self.exit.borrow().is_some()
            || group.is_some_and(|group| Some(group) != self.foreground_group())
            || self.text(|vt| vt.runs_command())? == Some(false)
            || self.foreground().is_some_and(|f| interactive_shell(&f))
        {
            return Ok(());
        }
        self.write_pty(&*self.master()?, report.as_bytes())
    }

    fn read_output<const N: usize>(&self, file: &File) -> io::Result<usize> {
        let mut buf = [MaybeUninit::<u8>::uninit(); N];
        let (data, _) = read(file, &mut buf)?;
        if !data.is_empty() {
            self.draw(|screen| screen.advance(data));
        }
        Ok(data.len())
    }

    async fn pump(&self, shell: &AsyncFd<File>) -> io::Result<()> {
        // All PTYs on this reactor share one thread. A change since our last
        // read means another PTY also produced output while we yielded.
        thread_local! {
            static READ_TURN: Cell<u64> = const { Cell::new(0) };
        }
        let mut last_turn = None;
        while !self.closed.get() {
            let inline = self.inline_master();
            let pty = inline.as_deref().unwrap_or(shell);
            let deadline = self.screen.borrow().sync_deadline();
            let writing = !self.replies.queue.borrow().is_empty();
            tokio::select! {
                // A PTY switch invalidates both parked I/O operations.
                biased;
                _ = self.wake.notified() => {}
                _ = sync_timer(deadline) => {
                    self.draw(|screen| screen.flush());
                    self.bump();
                }
                result = pty.async_io(Interest::WRITABLE, |mut file| {
                    file.write(self.replies.queue.borrow().as_slices().0)
                }), if writing => {
                    let mut queue = self.replies.queue.borrow_mut();
                    match result {
                        Ok(n) => drop(queue.drain(..n)),
                        // The Chat program has gone. See the end of input below.
                        Err(_) if inline.is_some() => queue.clear(),
                        Err(e) => return Err(e),
                    }
                }
                // Keep full reads for a lone producer and isolated redraws.
                // Competing streams take shorter turns until the backlog drains.
                result = pty.async_io(Interest::READABLE, |file| {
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
                        // Linux returns EIO when the last slave closes.
                        Err(e) if e.raw_os_error() == Some(Errno::IO.raw_os_error()) => true,
                        Err(e) => return Err(e),
                    };
                    if ended && inline.is_some() {
                        // macOS revokes the Chat terminal when its program
                        // exits, even from us. The watcher switches back.
                        self.wake.notified().await;
                        continue;
                    }
                    if ended {
                        break;
                    }
                    self.bump();
                }
            }
            // A permanently readable PTY must not starve other sessions.
            task::yield_now().await;
        }
        Ok(())
    }

    fn inline_master(&self) -> Option<Rc<AsyncFd<File>>> {
        self.inline_pty.borrow().as_ref().map(|p| p.master.clone())
    }

    fn master(&self) -> io::Result<Rc<AsyncFd<File>>> {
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
        let mut look = self.screen.borrow().look()?;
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
            crate::process::directory(self.pid).filter(|dir| dir.is_absolute())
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
        termios::tcsetwinsize(shell.get_ref(), size.winsize())?;
        if let Some(pty) = self.inline_master() {
            termios::tcsetwinsize(pty.get_ref(), size.winsize())?;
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
        if seq != self.seq.get() || screen.sync_deadline().is_some() {
            return Err(io::Error::other(
                "Output changed. Take the screenshot again.",
            ));
        }
        let frame = screen.capture(seq, start)?;
        Ok(frame.encode(None, false, true, true, None)?)
    }

    pub fn transcript(&self) -> io::Result<Vec<u8>> {
        let screen = self.screen.borrow();
        if screen.sync_deadline().is_some() {
            return Err(io::Error::other(
                "Screen update in progress. Refresh the search.",
            ));
        }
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

    /// Numbered rows and marked commands of the screen.
    pub fn text<T>(&self, read: impl FnOnce(&mut crate::screen::Alacritty) -> T) -> io::Result<T> {
        self.screen.borrow_mut().text().map(read).ok_or_else(|| {
            io::Error::other("Reading text needs the Alacritty backend of the service.")
        })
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
            screen.advance(b"\x1bc");
        });
        self.bump();
    }

    pub fn clear_scrollback(&self) -> io::Result<()> {
        if self.screen.borrow().sync_deadline().is_some() {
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
        use termios::LocalModes;
        self.master()
            .and_then(|pty| Ok(termios::tcgetattr(pty.get_ref())?))
            .is_ok_and(|tty| {
                (tty.local_modes & (LocalModes::ICANON | LocalModes::ECHO)) == LocalModes::ICANON
            })
    }

    // A shell can own the foreground while a background job or script is running.
    // Only skip the warning for a sleeping interactive leader with no children.
    pub fn idle_shell(&self, target: Option<&Foreground>) -> bool {
        let Some(target) = target else { return false };
        target.group == self.pid
            && self.events.borrow().is_none()
            && interactive_shell(target)
            && crate::process::waits_alone(self.pid)
    }

    // Only explicit queries and foreground-guarded input look up a process.
    // Ordinary terminal I/O and rendering skip it. Never return argv or paths.
    pub fn foreground(&self) -> Option<Foreground> {
        let group = self.foreground_group()?;
        let exe = crate::process::executable(group)?;
        Some(Foreground {
            group,
            program: crate::process::program(&exe)?.to_owned(),
        })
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
        if expected.is_some_and(|seq| {
            seq != self.seq.get()
                || self.screen.borrow().sync_deadline().is_some()
                || !self.replies.queue.borrow().is_empty()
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
        // The kernel would silently cut a longer line.
        if data.len() > CANONICAL_LINE
            && data
                .split(|b| *b == b'\n' || *b == b'\r')
                .any(|line| line.len() > CANONICAL_LINE)
            && termios::tcgetattr(pty.get_ref())?
                .local_modes
                .contains(termios::LocalModes::ICANON)
        {
            return Err(io::Error::other(
                "Line too long for canonical input. Use a file or shorten the line.",
            ));
        }
        if data.is_empty() {
            return Ok(());
        }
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

    fn write_pty(&self, pty: &AsyncFd<File>, data: &[u8]) -> io::Result<()> {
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
