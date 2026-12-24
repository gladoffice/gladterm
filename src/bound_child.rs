//! Start an agent that never outlives its helper, even if the service kills
//! the helper outright.
#[cfg_attr(target_os = "macos", path = "bound_child/macos.rs")]
#[cfg_attr(windows, path = "bound_child/windows.rs")]
#[cfg_attr(not(any(target_os = "macos", windows)), path = "bound_child/linux.rs")]
mod platform;
pub use platform::*;

/// Only Windows collects what an agent starts.
#[cfg(unix)]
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

/// Ask a child that has not been reaped to end by itself.
#[cfg(unix)]
#[allow(dead_code)]
pub fn ask_to_end(pid: u32) {
    // SAFETY: its number cannot be reused.
    unsafe {
        libc::kill(pid as libc::pid_t, libc::SIGTERM);
    }
}
