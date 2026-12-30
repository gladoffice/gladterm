//! A pseudoterminal, the program in it and the end of both.
#[cfg_attr(windows, path = "pty/windows.rs")]
#[cfg_attr(not(windows), path = "pty/unix.rs")]
mod platform;
pub use platform::*;
use std::{ffi::OsStr, io};

fn cannot_start(program: &OsStr, error: io::Error) -> io::Error {
    io::Error::new(
        error.kind(),
        format!(
            "Cannot start {program:?}. Check the program, working directory and permissions. {error}"
        ),
    )
}

/// The words of the system hardly tell that a limit is reached.
fn none_left(error: io::Error) -> io::Error {
    io::Error::new(
        error.kind(),
        format!(
            "No more terminals can open. Close some that you do not need and try again. {error}"
        ),
    )
}
