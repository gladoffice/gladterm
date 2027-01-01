//! Run a preview tool against the file already checked by the browser.
pub use super::process::STDIN;
use super::{files, process};
use std::{
    ffi::OsStr,
    fs::File,
    io,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
};

/// Homebrew and MacPorts install the tools that macOS lacks.
pub(super) const ENVIRONMENT: &[(&str, &str)] = if cfg!(target_os = "macos") {
    &[
        ("LC_ALL", "en_US.UTF-8"),
        (
            "PATH",
            "/usr/bin:/bin:/opt/homebrew/bin:/usr/local/bin:/opt/local/bin",
        ),
    ]
} else if cfg!(windows) {
    &[]
} else {
    &[("LC_ALL", "C.UTF-8")]
};
/// Limit decoder allocations independently of the size of the returned preview.
const MEMORY: u64 = 1 << 30;

/// A helper with a fixed environment, so that its output is in English.
pub(super) fn command(program: impl AsRef<OsStr>) -> Command {
    let mut cmd = Command::new(program);
    cmd.env_clear()
        .envs(process::needed())
        .envs(ENVIRONMENT.iter().copied());
    cmd
}

/// This program, to run a part of it as a helper.
pub fn itself() -> io::Result<PathBuf> {
    // An update may have replaced the file.
    if cfg!(target_os = "linux") {
        Ok("/proc/self/exe".into())
    } else {
        std::env::current_exe()
    }
}

/// Tools that need a seekable filename can open STDIN.
pub fn run(
    file: &File,
    program: impl AsRef<OsStr>,
    args: &[&str],
    max_bytes: usize,
) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    write(file, program, args, max_bytes, &mut out)?;
    Ok(out)
}

/// Only the first bytes of the output.
pub(super) fn start(
    file: &File,
    program: impl AsRef<OsStr>,
    args: &[&str],
    bytes: usize,
) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    match write(file, program, args, bytes, &mut out) {
        Err(e) if e.kind() != io::ErrorKind::FileTooLarge => Err(e),
        _ => Ok(out),
    }
}

/// The start of what a program says about the file, also if it then fails.
pub fn report(
    file: &File,
    program: impl AsRef<OsStr>,
    args: &[&str],
    max_bytes: usize,
) -> io::Result<Vec<u8>> {
    let mut report = Vec::new();
    let limits = (0, max_bytes as u64);
    output(
        on_file(file, program, args)?,
        None,
        limits,
        &mut Vec::new(),
        &mut report,
    )?;
    Ok(report)
}

/// Pass on what a program prints about the file.
fn write(
    file: &File,
    program: impl AsRef<OsStr>,
    args: &[&str],
    max_bytes: usize,
    out: &mut dyn io::Write,
) -> io::Result<()> {
    let messages = &mut Vec::new();
    succeeded(write_with_messages(
        file, program, args, max_bytes, out, messages,
    )?)
}

pub(super) fn write_with_messages(
    file: &File,
    program: impl AsRef<OsStr>,
    args: &[&str],
    max_bytes: usize,
    out: &mut dyn io::Write,
    messages: &mut Vec<u8>,
) -> io::Result<ExitStatus> {
    let cmd = on_file(file, program, args)?;
    output(cmd, None, (max_bytes, 4096), out, messages)
}

/// Run a tool with the output of a first one, which gets the file.
pub(super) fn run_piped(
    file: &File,
    first: (&Path, &[&str]),
    second: (&Path, &[&str]),
    max_bytes: usize,
) -> io::Result<Vec<u8>> {
    let mut before = on_file(file, first.0, first.1)?;
    before.current_dir("/").stderr(Stdio::null());
    let mut before = spawn(&mut before)?;
    let mut cmd = command(second.0);
    cmd.args(second.1).stdin(before.stdout.take().unwrap());
    let mut out = Vec::new();
    let limits = (max_bytes, 4096);
    let result = output(cmd, Some(before.id()), limits, &mut out, &mut Vec::new());
    if !result.as_ref().is_ok_and(ExitStatus::success) {
        let _ = before.kill();
    }
    let status = before.wait()?;
    succeeded(result?)?;
    succeeded(status)?;
    Ok(out)
}

/// A helper that reads the file as its input or opens it as STDIN.
fn on_file(file: &File, program: impl AsRef<OsStr>, args: &[&str]) -> io::Result<Command> {
    let mut cmd = command(program);
    #[cfg(windows)]
    let path = files::path(file)?;
    #[cfg(windows)]
    let args = args.iter().map(|arg| match *arg {
        STDIN => path.as_os_str(),
        arg => arg.as_ref(),
    });
    // Reopen the descriptor to start at zero without sharing the browser's offset.
    cmd.args(args).stdin(files::reopen(file)?);
    Ok(cmd)
}

fn spawn(cmd: &mut Command) -> io::Result<Child> {
    cmd.stdout(Stdio::piped());
    process::kill_with_parent(cmd);
    process::limit_memory(cmd, MEMORY);
    let child = cmd.spawn()?;
    process::adopt(&child)?;
    Ok(child)
}

/// Read what a helper prints. Its input is set, maybe to the output of the
/// process `before`. The limits are for the output and for the messages.
fn output(
    mut cmd: Command,
    before: Option<u32>,
    limits: (usize, u64),
    out: &mut dyn io::Write,
    messages: &mut Vec<u8>,
) -> io::Result<ExitStatus> {
    cmd.current_dir("/").stderr(Stdio::piped());
    let mut child = spawn(&mut cmd)?;
    process::output_within(
        &mut child,
        before,
        out,
        messages,
        limits,
        MEMORY,
        process::PATIENCE,
    )
}

fn succeeded(status: ExitStatus) -> io::Result<()> {
    if !status.success() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            status.to_string(),
        ));
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::{Seek, Write};

    #[test]
    fn preview_reads_the_open_file_from_the_start_without_moving_the_cursor() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        let bytes = b"\0preview\xff";
        file.write_all(bytes).unwrap();
        let output = run(file.as_file(), "cat", &[STDIN], bytes.len()).unwrap();
        assert_eq!(output, bytes);
        assert_eq!(file.stream_position().unwrap(), bytes.len() as u64);
    }

    #[test]
    fn oversized_and_failed_previews_never_return_partial_content() {
        let file = tempfile::NamedTempFile::new().unwrap();
        assert_eq!(
            run(file.as_file(), "yes", &[], 1024).unwrap_err().kind(),
            io::ErrorKind::FileTooLarge
        );
        assert!(
            start(file.as_file(), "yes", &[], 1024)
                .unwrap()
                .starts_with(&b"y\n".repeat(512))
        );
        assert_eq!(
            run(file.as_file(), "false", &[], 1024).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn helper_warnings_beyond_the_limit_do_not_discard_its_output() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let script = "head -c 200000 /dev/zero >&2; printf ready";
        assert_eq!(
            run(file.as_file(), "sh", &["-c", script], 1024).unwrap(),
            b"ready"
        );
    }

    #[test]
    fn replacing_a_preview_stops_its_helper() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let cancel = process::CancelOnDrop::default();
        let canceled = cancel.flag();
        let load = std::thread::spawn(move || {
            process::cancelable(canceled, || run(file.as_file(), "sleep", &["4"], 1024))
        });
        std::thread::sleep(std::time::Duration::from_millis(100));
        drop(cancel);
        assert_eq!(
            load.join().unwrap().unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
    }
}
