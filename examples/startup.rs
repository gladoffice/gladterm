//! A trusted PTY launcher. Compile once, then set GLADTERM_STARTUP_EXEC to its absolute path.
use std::{env, io, os::unix::process::CommandExt, process::Command};

fn main() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let program = args
        .next()
        .ok_or_else(|| io::Error::other("Expected a program"))?;
    // Keep the PTY, PID and literal arguments. Do not construct a shell command.
    let error = Command::new(&program)
        .args(args)
        .env("PS1", "ready> ")
        .exec();
    Err(io::Error::new(
        error.kind(),
        format!("Check {program:?} and its permissions. {error}"),
    ))
}
