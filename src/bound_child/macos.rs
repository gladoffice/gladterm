//! macOS has no parent death signal. A second copy of the helper waits for
//! either process to exit and kills the agent if the helper goes first.
#[path = "../exit_watch.rs"]
mod exit_watch;

use rustix_openpty::rustix::process::Pid;
use std::{
    env,
    io::{self, Read, Write},
    os::{fd::AsRawFd, unix::process::CommandExt},
    process::Stdio,
    ptr::null,
};
use tokio::process::{Child, Command};

const GUARD: &str = "--guard-child";

pub fn spawn(cmd: &mut Command) -> io::Result<Child> {
    let mut child = cmd.spawn()?;
    let guarded = child.id().map_or(Ok(true), start_guard);
    // Without a guard the agent must already have exited.
    if !matches!(guarded, Ok(true)) && child.try_wait()?.is_none() {
        child.start_kill()?;
        return Err(guarded
            .err()
            .unwrap_or_else(|| io::Error::other("Cannot watch the agent process.")));
    }
    Ok(child)
}

/// Wait until the guard watches the agent. Nothing reaps the agent before
/// that, so its number cannot be reused.
fn start_guard(pid: u32) -> io::Result<bool> {
    let mut guard = std::process::Command::new(gladterm_control::executable()?)
        .arg(GUARD)
        .arg(pid.to_string())
        // The terminal's hangup must not stop the guard before the agent.
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    // Only the end of this process closes the pipe.
    std::mem::forget(guard.stdin.take());
    let mut ready = [0];
    Ok(guard.stdout.take().unwrap().read(&mut ready)? == 1)
}

/// Call first in main. Returns true after acting as the guard of an agent.
pub fn guarded() -> bool {
    let mut args = env::args().skip(1);
    if args.next().is_none_or(|arg| arg != GUARD) {
        return false;
    }
    if let Some(pid) = args.next().and_then(|pid| Pid::from_raw(pid.parse().ok()?)) {
        // An error means that the agent has exited or that nobody was told
        // about this guard. The helper then stops the agent itself.
        let _ = guard(pid);
    }
    true
}

fn guard(pid: Pid) -> io::Result<()> {
    let queue = exit_watch::exit_watch(pid)?;
    let mut stdout = io::stdout();
    stdout.write_all(b"\n")?;
    stdout.flush()?;
    let hangup = exit_watch::event(0, libc::EVFILT_READ, 0);
    let mut events = [hangup; 2];
    // SAFETY: the kernel reads one event and writes at most two.
    let count = unsafe {
        libc::kevent(
            queue.as_raw_fd(),
            &hangup,
            1,
            events.as_mut_ptr(),
            events.len() as i32,
            null(),
        )
    };
    if count < 0 {
        return Err(io::Error::last_os_error());
    }
    let exited = |e: &libc::kevent| e.filter == libc::EVFILT_PROC;
    if !events[..count as usize].iter().any(exited) {
        // SAFETY: the watch has not reported an exit, so this is the agent.
        unsafe { libc::kill(pid.as_raw_nonzero().get(), libc::SIGKILL) };
    }
    Ok(())
}
