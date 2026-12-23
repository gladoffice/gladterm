//! Run a preview tool against the file already checked by the browser.
pub use super::process::STDIN;
use super::{files, process};
use std::{
    fs::File,
    io,
    process::{Command, Stdio},
};

/// Homebrew and MacPorts install the tools that macOS lacks.
const ENVIRONMENT: &[(&str, &str)] = if cfg!(target_os = "macos") {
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
/// What programs on Windows need to start and to find their libraries.
const KEPT: &[&str] = if cfg!(windows) {
    &[
        "PATH",
        "PATHEXT",
        "SystemRoot",
        "SystemDrive",
        "TEMP",
        "TMP",
    ]
} else {
    &[]
};
/// Limit decoder allocations independently of the size of the returned preview.
const MEMORY: u64 = 1 << 30;

/// Tools that need a seekable filename can open STDIN.
pub fn run(file: &File, program: &str, args: &[&str], max_bytes: usize) -> io::Result<Vec<u8>> {
    // Reopen the descriptor to start at zero without sharing the browser's offset.
    let input = files::reopen(file)?;
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    let path = files::path(file)?;
    #[cfg(windows)]
    let args = args.iter().map(|arg| match *arg {
        STDIN => path.as_os_str(),
        arg => arg.as_ref(),
    });
    cmd.args(args)
        .env_clear()
        .envs(
            KEPT.iter()
                .filter_map(|name| Some((name, std::env::var_os(name)?))),
        )
        .envs(ENVIRONMENT.iter().copied())
        .current_dir("/")
        .stdin(input)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    process::kill_with_parent(&mut cmd);
    process::limit_memory(&mut cmd, MEMORY);

    let mut child = cmd.spawn()?;
    process::adopt(&child)?;
    let mut out = Vec::new();
    let status = process::output_within(&mut child, &mut out, &mut Vec::new(), max_bytes, MEMORY)?;
    if !status.success() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            status.to_string(),
        ));
    }
    Ok(out)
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
