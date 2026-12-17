//! Run a preview tool against the file already checked by the browser.
use super::process;
use std::{
    fs::File,
    io,
    os::{fd::AsRawFd, unix::process::CommandExt},
    process::{Command, Stdio},
};

/// Tools that need a seekable filename can open /proc/self/fd/0.
pub fn run(file: &File, program: &str, args: &[&str], max_bytes: usize) -> io::Result<Vec<u8>> {
    // Reopen the descriptor to start at zero without sharing the browser's offset.
    let input = File::open(format!("/proc/self/fd/{}", file.as_raw_fd()))?;
    let mut cmd = Command::new(program);
    cmd.args(args)
        .env_clear()
        .env("LC_ALL", "C.UTF-8")
        .current_dir("/")
        .stdin(input)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    process::kill_with_parent(&mut cmd);
    // Limit decoder allocations independently of the size of the returned preview.
    // SAFETY: only the Linux resource limit syscall runs in the child before exec.
    unsafe {
        cmd.pre_exec(|| {
            let limit = libc::rlimit {
                rlim_cur: 1 << 30,
                rlim_max: 1 << 30,
            };
            if libc::setrlimit(libc::RLIMIT_AS, &limit) != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }

    let mut child = cmd.spawn()?;
    let mut out = Vec::new();
    let status = process::output(&mut child, &mut out, &mut Vec::new(), max_bytes)?;
    if !status.success() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            status.to_string(),
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Seek, Write};

    #[test]
    fn preview_reads_the_open_file_from_the_start_without_moving_the_cursor() {
        let mut file = tempfile::tempfile().unwrap();
        let bytes = b"\0preview\xff";
        file.write_all(bytes).unwrap();
        let output = run(&file, "cat", &["-", "/proc/self/fd/0"], bytes.len() * 2).unwrap();
        assert_eq!(output, bytes.repeat(2));
        assert_eq!(file.stream_position().unwrap(), bytes.len() as u64);
    }

    #[test]
    fn oversized_and_failed_previews_never_return_partial_content() {
        let file = tempfile::tempfile().unwrap();
        assert_eq!(
            run(&file, "yes", &[], 1024).unwrap_err().kind(),
            io::ErrorKind::FileTooLarge
        );
        assert_eq!(
            run(&file, "false", &[], 1024).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn helper_warnings_beyond_the_limit_do_not_discard_its_output() {
        let file = tempfile::tempfile().unwrap();
        let script = "head -c 200000 /dev/zero >&2; printf ready";
        assert_eq!(run(&file, "sh", &["-c", script], 1024).unwrap(), b"ready");
    }

    #[test]
    fn replacing_a_preview_stops_its_helper() {
        let file = tempfile::tempfile().unwrap();
        let cancel = process::CancelOnDrop::default();
        let canceled = cancel.flag();
        let load = std::thread::spawn(move || {
            process::cancelable(canceled, || run(&file, "sleep", &["4"], 1024))
        });
        std::thread::sleep(std::time::Duration::from_millis(100));
        drop(cancel);
        assert_eq!(
            load.join().unwrap().unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
    }
}
