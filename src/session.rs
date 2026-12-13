//! One task owns the PTY and child. Detached sessions keep parsing on the same reactor.
use crate::screen::{Frame, MAX_PENDING, Replies, Screen, Size};
use alacritty_terminal::grid::Scroll;
use rustix_openpty::{
    openpty,
    rustix::{fs, io::Errno, process, stdio, termios},
};
use std::{
    cell::{Cell, RefCell},
    fs::File,
    io::{self, Read, Write},
    rc::{Rc, Weak},
    time::{Duration, Instant},
};
use tokio::{
    io::{Interest, unix::AsyncFd},
    process::{Child, Command},
    sync::Notify,
    task,
    time::{sleep_until, timeout},
};

fn open(size: Size, argv: &[String]) -> io::Result<(AsyncFd<File>, Child)> {
    let program = argv
        .first()
        .ok_or_else(|| io::Error::other("specify a command"))?;
    let rustix_openpty::Pty { controller, user } = openpty(None, Some(&size.winsize()))?;
    fs::fcntl_setfl(&controller, fs::OFlags::NONBLOCK)?;
    // SAFETY: AsyncFd exclusively owns the File until the pump drops it.
    let master = unsafe { AsyncFd::register(File::from(controller))? };
    let mut cmd = Command::new(program);
    cmd.args(&argv[1..])
        .kill_on_drop(true)
        .env("TERM", "xterm-256color")
        .env("COLORTERM", "truecolor")
        .env_remove("LINES")
        .env_remove("COLUMNS")
        .stdin(user.try_clone()?)
        .stdout(user.try_clone()?)
        .stderr(user);
    // SAFETY: only async-signal-safe syscalls between fork and exec.
    unsafe {
        cmd.pre_exec(|| {
            process::setsid()?;
            process::ioctl_tiocsctty(stdio::stdin())?;
            Ok(())
        });
    }
    Ok((master, cmd.spawn()?))
}

async fn sync_timer(deadline: Option<Instant>) {
    match deadline {
        Some(at) => sleep_until(at.into()).await,
        None => std::future::pending().await,
    }
}

pub struct Session {
    pub pid: u32,
    master: Weak<AsyncFd<File>>,
    screen: RefCell<Screen>,
    replies: Replies,
    seq: Cell<u64>,
    changed: Notify,
    wake: Notify,
    closed: Cell<bool>,
    pub exit: RefCell<Option<String>>,
}

impl Session {
    pub fn start(size: Size, argv: Vec<String>) -> io::Result<Rc<Self>> {
        let (pty, mut child) = open(size.check()?, &argv)?;
        let pty = Rc::new(pty);
        let (screen, replies) = Screen::new(size);
        let s = Rc::new(Self {
            pid: child.id().unwrap(),
            master: Rc::downgrade(&pty),
            screen: RefCell::new(screen),
            replies,
            seq: Cell::new(1),
            changed: Notify::new(),
            wake: Notify::new(),
            closed: Cell::new(false),
            exit: RefCell::new(None),
        });
        let owner = s.clone();
        task::spawn_local(async move {
            // A descendant may keep the slave open after the session leader exits.
            let grace = Duration::from_millis(300);
            let result = tokio::select! {
                result = owner.pump(&pty) => result,
                _ = child.wait() => timeout(grace, owner.pump(&pty)).await.unwrap_or_else(|_| {
                    Err(io::Error::other("session leader exited; output drain timed out"))
                }),
            };
            drop(pty);
            owner.screen.borrow_mut().flush();
            let status = match timeout(grace, child.wait()).await {
                Ok(Ok(status)) => status.to_string(),
                _ => match child.kill().await {
                    Ok(()) => "terminated".to_owned(),
                    Err(error) => error.to_string(),
                },
            };
            owner
                .exit
                .replace(Some(result.err().map_or(status, |e| e.to_string())));
            owner.bump();
        });
        Ok(s)
    }
    fn bump(&self) {
        self.seq.set(self.seq.get() + 1);
        self.changed.notify_waiters();
    }
    pub fn close(&self) {
        self.closed.set(true);
        self.wake.notify_one();
        self.changed.notify_waiters();
    }

    async fn pump(&self, pty: &AsyncFd<File>) -> io::Result<()> {
        let mut buf = [0; 16384];
        while !self.closed.get() {
            let deadline = self.screen.borrow().sync_deadline();
            let writing = !self.replies.queue.borrow().is_empty();
            tokio::select! {
                _ = self.wake.notified() => {}
                _ = sync_timer(deadline) => {
                    self.screen.borrow_mut().flush();
                    self.bump();
                }
                n = pty.async_io(Interest::WRITABLE, |mut file| {
                    file.write(self.replies.queue.borrow().as_slices().0)
                }), if writing => {
                    self.replies.queue.borrow_mut().drain(..n?);
                }
                result = pty.async_io(Interest::READABLE, |mut file| file.read(&mut buf)) => {
                    let n = match result {
                        Ok(0) => break,
                        Ok(n) => n,
                        // Linux returns EIO when the last slave closes.
                        Err(e) if e.raw_os_error() == Some(Errno::IO.raw_os_error()) => break,
                        Err(e) => return Err(e),
                    };
                    self.screen.borrow_mut().advance(&buf[..n]);
                    if self.replies.overflow.get() {
                        return Err(io::Error::other("terminal reply queue full"));
                    }
                    self.bump();
                }
            }
            // A permanently readable PTY must not starve other sessions.
            task::yield_now().await;
        }
        Ok(())
    }

    fn master(&self) -> io::Result<Rc<AsyncFd<File>>> {
        self.master
            .upgrade()
            .ok_or_else(|| io::Error::other("process ended"))
    }

    pub fn resize(&self, size: Size) -> io::Result<()> {
        let size = size.check()?;
        termios::tcsetwinsize(self.master()?.get_ref(), size.winsize())?;
        self.replies.size.set(size);
        self.screen.borrow_mut().vt.resize(size);
        self.bump();
        Ok(())
    }

    pub fn scroll(&self, delta: i32) {
        self.screen
            .borrow_mut()
            .vt
            .scroll_display(Scroll::Delta(delta.clamp(-1200, 1200)));
        self.bump();
    }

    pub async fn poll(&self, after: u64, wait: u64) -> io::Result<Option<Frame>> {
        if self.seq.get() == after && wait > 0 {
            let _ = timeout(
                Duration::from_millis(wait.min(1000)),
                self.changed.notified(),
            )
            .await;
        }
        if self.closed.get() {
            return Err(io::Error::other("session closed"));
        }
        let seq = self.seq.get();
        Ok((seq != after).then(|| self.screen.borrow().frame(seq, self.exit.borrow().clone())))
    }

    pub fn input(&self, data: Vec<u8>, expected: Option<u64>) -> io::Result<()> {
        self.master()?;
        if expected.is_some_and(|seq| {
            seq != self.seq.get() || self.screen.borrow().sync_deadline().is_some()
        }) {
            return Err(io::Error::other(
                "screen changed; review the new frame before pasting",
            ));
        }
        let mut q = self.replies.queue.borrow_mut();
        if q.len() + data.len() > MAX_PENDING {
            return Err(io::Error::other("input queue full; wait for application"));
        }
        q.extend(data);
        self.wake.notify_one();
        if self.screen.borrow().vt.grid().display_offset() != 0 {
            self.screen.borrow_mut().vt.scroll_display(Scroll::Bottom);
            self.bump();
        }
        Ok(())
    }
}
