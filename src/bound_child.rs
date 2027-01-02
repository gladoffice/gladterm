//! Start an agent that never outlives its helper, even if the service kills
//! the helper outright.
#[cfg_attr(target_os = "macos", path = "bound_child/macos.rs")]
#[cfg_attr(windows, path = "bound_child/windows.rs")]
#[cfg_attr(not(any(target_os = "macos", windows)), path = "bound_child/linux.rs")]
mod platform;
pub use platform::*;

/// Only Windows collects what an agent starts.
#[cfg(unix)]
#[allow(dead_code)]
pub fn end_rest() {}

/// Set up job control before the TUI can read its tty.
#[cfg(unix)]
#[allow(dead_code)]
pub fn in_group(cmd: &mut tokio::process::Command, foreground: bool) {
    cmd.process_group(0);
    // SAFETY: no allocation or locks between fork and exec. A background
    // process group needs SIGTTOU blocked while taking the foreground.
    unsafe {
        cmd.pre_exec(move || {
            if foreground {
                let mut mask = std::mem::zeroed();
                let mut previous = std::mem::zeroed();
                libc::sigemptyset(&mut mask);
                libc::sigaddset(&mut mask, libc::SIGTTOU);
                if libc::sigprocmask(libc::SIG_BLOCK, &mask, &mut previous) < 0
                    || libc::tcsetpgrp(0, libc::getpgrp()) < 0
                    || libc::sigprocmask(libc::SIG_SETMASK, &previous, std::ptr::null_mut()) < 0
                {
                    return Err(std::io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
}

/// Wait for the exit of a program from `in_group`. Its launcher leads a session
/// without a shell, so nobody else could continue it after Ctrl+Z. The kernel
/// ignores SIGTSTP for a program alone in its session, but not below a launcher.
/// Programs can wait for SIGCONT, so continue it. SIGSTOP stays a stop.
#[cfg(unix)]
pub async fn wait(tui: &mut tokio::process::Child) -> std::io::Result<std::process::ExitStatus> {
    use rustix_openpty::rustix::process::{
        Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid,
    };
    use tokio::signal::unix::{SignalKind, signal};

    let mut changed = signal(SignalKind::child())?;
    loop {
        // Without EXITED this never takes the exit status from tokio.
        let options = WaitIdOptions::STOPPED | WaitIdOptions::NOHANG;
        if let Some(pid) = tui.id().and_then(|pid| Pid::from_raw(pid as i32))
            && let Ok(Some(status)) = waitid(WaitId::Pid(pid), options)
            && status.stopping_signal() == Some(libc::SIGTSTP)
        {
            // An error means that the group has ended.
            let _ = kill_process_group(pid, Signal::CONT);
        }
        tokio::select! {
            status = tui.wait() => return status,
            Some(()) = changed.recv() => {}
        }
    }
}

/// Tell a program from `in_group` and what it started that its terminal is gone.
/// Nobody may have reaped it yet.
#[cfg(unix)]
#[allow(dead_code)]
pub fn hang_up(pid: u32) {
    // SAFETY: its number cannot be reused. A stopped group must run to end.
    unsafe {
        libc::killpg(pid as libc::pid_t, libc::SIGHUP);
        libc::killpg(pid as libc::pid_t, libc::SIGCONT);
    }
}

/// Ask a child that has not been reaped to end by itself.
#[cfg(unix)]
#[allow(dead_code)]
pub fn ask_to_end(pid: u32) {
    // SAFETY: its number cannot be reused.
    unsafe {
        libc::kill(pid as libc::pid_t, libc::SIGTERM);
    }
}
