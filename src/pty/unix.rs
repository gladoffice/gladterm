//! Pseudoterminals of Linux and macOS.
use crate::{exit_watch::exit_watch, screen::Size};
use rustix_openpty::{
    openpty,
    rustix::{
        fs,
        io::{Errno, read as read_fd},
        process, termios,
    },
};
use std::{
    fs::File,
    io,
    mem::MaybeUninit,
    os::fd::{BorrowedFd, OwnedFd},
    rc::Rc,
    time::Duration,
};
use tokio::{
    io::{Interest, unix::AsyncFd},
    process::Command,
};

/// Our end of the terminal.
pub type Master = File;
pub type Pty = AsyncFd<Master>;
pub use tokio::process::Child;

/// How long the last output can take after the program has ended.
pub const DRAIN: Duration = Duration::from_millis(300);

fn terminal(size: Size) -> io::Result<(Pty, File)> {
    // Linux says "No space left on device" and macOS "Device not configured".
    let rustix_openpty::Pty { controller, user } =
        openpty(None, Some(&size.winsize())).map_err(|e| match e {
            Errno::NOSPC | Errno::NXIO | Errno::AGAIN | Errno::MFILE | Errno::NFILE => {
                super::none_left(e.into())
            }
            e => e.into(),
        })?;
    // Our input is UTF-8. Without this Backspace erases one byte of a character
    // for programs that read whole lines. A program can still turn it off.
    let mut modes = termios::tcgetattr(&user)?;
    modes.input_modes |= termios::InputModes::IUTF8;
    termios::tcsetattr(&user, termios::OptionalActions::Now, &modes)?;
    fs::fcntl_setfl(&controller, fs::OFlags::NONBLOCK)?;
    // SAFETY: AsyncFd exclusively owns the File until the pump drops it.
    let master = unsafe { AsyncFd::register(File::from(controller))? };
    Ok((master, user.into()))
}

/// Start a program in a new terminal.
pub fn spawn(mut cmd: Command, size: Size) -> io::Result<(Pty, Child)> {
    let (master, user) = terminal(size)?;
    cmd.kill_on_drop(true)
        .stdin(user.try_clone()?)
        .stdout(user.try_clone()?)
        .stderr(user);
    // SAFETY: only async-signal-safe syscalls between fork and exec.
    unsafe {
        cmd.pre_exec(|| {
            // First leave the group of the service. Its signals would end this child,
            // once the defaults are back.
            process::setsid()?;
            // Whoever started the service can have ignored or blocked signals, as
            // nohup does. Programs would inherit that and outlive their terminal.
            // The two signals that nobody can change only return an error.
            for signal in 1..32 {
                libc::signal(signal, libc::SIG_DFL);
            }
            let mut none = std::mem::zeroed();
            libc::sigemptyset(&mut none);
            if libc::sigprocmask(libc::SIG_SETMASK, &none, std::ptr::null_mut()) < 0 {
                return Err(io::Error::last_os_error());
            }
            process::ioctl_tiocsctty(BorrowedFd::borrow_raw(0))?;
            Ok(())
        });
    }
    let child = cmd
        .spawn()
        .map_err(|e| super::cannot_start(cmd.as_std().get_program(), e))?;
    // The command still holds the slave. If a short program has already ended,
    // this is the last close. On macOS that waits up to 0.6 s for the output to
    // be read and then discards it, so never do it on the thread that reads.
    #[cfg(target_os = "macos")]
    tokio::task::spawn_blocking(move || drop(cmd));
    Ok((master, child))
}

/// The program has ended. The kernel ends the output by itself.
pub fn finish(_: &Pty) {}

/// Closing the terminal hangs up its programs.
pub fn end_descendants(_: &Child) {}

pub fn read<'a>(pty: &Master, buf: &'a mut [MaybeUninit<u8>]) -> io::Result<&'a mut [u8]> {
    Ok(read_fd(pty, buf)?.0)
}

/// Linux returns EIO when the last slave closes.
pub fn ended(error: &io::Error) -> bool {
    error.raw_os_error() == Some(Errno::IO.raw_os_error())
}

pub fn resize(pty: &Master, size: Size) -> io::Result<()> {
    Ok(termios::tcsetwinsize(pty, size.winsize())?)
}

/// The process group in the foreground.
pub fn foreground(pty: &Master) -> Option<u32> {
    let group = termios::tcgetpgrp(pty).ok()?;
    Some(group.as_raw_nonzero().get() as u32)
}

/// Whether the terminal collects whole lines for the program.
pub fn collects_lines(pty: &Master) -> io::Result<bool> {
    Ok(termios::tcgetattr(pty)?
        .local_modes
        .contains(termios::LocalModes::ICANON))
}

/// Whether the terminal reads a whole line without echo, as for a password.
/// Shells and full-screen programs read single keys instead.
pub fn hides_input(pty: &Master) -> bool {
    use termios::LocalModes;
    termios::tcgetattr(pty).is_ok_and(|tty| {
        (tty.local_modes & (LocalModes::ICANON | LocalModes::ECHO)) == LocalModes::ICANON
    })
}

/// Waits for the end of another program.
pub struct Watch(AsyncFd<OwnedFd>);

impl Watch {
    pub fn new(pid: u32) -> io::Result<Self> {
        let fd = exit_watch(number(pid)?)?;
        // SAFETY: AsyncFd exclusively owns the descriptor until the watcher ends.
        Ok(Self(unsafe {
            AsyncFd::register_with_interest(fd, Interest::READABLE)?
        }))
    }

    pub async fn exited(&mut self) {
        let _ = self.0.readable().await;
    }
}

fn number(pid: u32) -> io::Result<process::Pid> {
    i32::try_from(pid)
        .ok()
        .and_then(process::Pid::from_raw)
        .ok_or_else(|| io::Error::other("Cannot identify the Chat launcher."))
}

/// Whether a program runs in the foreground of the terminal that `leader` opened.
pub fn in_foreground(pty: &Master, leader: u32, pid: u32) -> io::Result<bool> {
    let pid = number(pid)?;
    Ok(
        process::getsid(Some(pid))?.as_raw_nonzero().get() as u32 == leader
            && termios::tcgetpgrp(pty)? == process::getpgid(Some(pid))?,
    )
}

/// A second terminal in the same session for the program of an inline Chat.
/// Keep the slave open until the launcher exits. This prevents a transient
/// hangup before the child opens it and lets us drain its final output.
pub struct Inline {
    pub master: Rc<Pty>,
    _slave: File,
}

impl Inline {
    /// Also returns the name with which the launcher opens it.
    pub fn open(size: Size) -> io::Result<(Self, String)> {
        let (master, slave) = terminal(size)?;
        let tty = termios::ttyname(&slave, Vec::new())?
            .into_string()
            .map_err(io::Error::other)?;
        let inline = Self {
            master: Rc::new(master),
            _slave: slave,
        };
        Ok((inline, tty))
    }
}
