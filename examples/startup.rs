//! A trusted PTY launcher. Compile once, then set GLADTERM_STARTUP_EXEC to its absolute path.
use std::{env, io, process::Command};

#[cfg(unix)]
fn exec(command: &mut Command) -> io::Error {
    std::os::unix::process::CommandExt::exec(command)
}

/// Windows cannot replace a program, so wait for its end.
#[cfg(windows)]
fn exec(command: &mut Command) -> io::Error {
    match command.status() {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(error) => error,
    }
}

fn main() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let program = args
        .next()
        .ok_or_else(|| io::Error::other("Expected a program"))?;
    // Keep the PTY, PID and literal arguments. Do not construct a shell command.
    let error = exec(Command::new(&program).args(args).env("PS1", "ready> "));
    Err(io::Error::new(
        error.kind(),
        format!("Check {program:?} and its permissions. {error}"),
    ))
}
