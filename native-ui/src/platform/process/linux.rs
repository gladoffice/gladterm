//! Child ownership and process details from procfs.
use std::{
    fs, io,
    os::unix::process::CommandExt,
    path::PathBuf,
    process::{self, Command},
};

/// A child reads its standard input again under this name.
pub const STDIN: &str = "/proc/self/fd/0";

/// Stop the child if its spawning thread exits.
pub fn kill_with_parent(cmd: &mut Command) {
    let parent = process::id();
    // SAFETY: only async-signal-safe syscalls run after fork. The parent
    // may have exited before the kernel installed the death signal.
    unsafe {
        cmd.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) < 0 {
                return Err(io::Error::last_os_error());
            }
            if libc::getppid() as u32 != parent {
                return Err(io::Error::from_raw_os_error(libc::ESRCH));
            }
            Ok(())
        });
    }
}

/// Fail allocations of the child beyond this size.
pub fn limit_memory(cmd: &mut Command, bytes: u64) {
    // SAFETY: only the Linux resource limit syscall runs in the child before exec.
    unsafe {
        cmd.pre_exec(move || {
            let limit = libc::rlimit {
                rlim_cur: bytes,
                rlim_max: bytes,
            };
            if libc::setrlimit(libc::RLIMIT_AS, &limit) != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

/// The kernel already enforces the limit.
pub fn exceeds_memory(_: u32, _: u64) -> bool {
    false
}

pub fn working_directory(pid: u32) -> io::Result<PathBuf> {
    fs::read_link(format!("/proc/{pid}/cwd"))
}

/// The first arguments including the program name.
pub fn arguments(pid: u32) -> Option<Vec<Vec<u8>>> {
    use io::Read;
    let mut line = Vec::new();
    let file = fs::File::open(format!("/proc/{pid}/cmdline")).ok()?;
    file.take(8192).read_to_end(&mut line).ok()?;
    let line = line.strip_suffix(&[0]).unwrap_or(&line);
    Some(line.split(|b| *b == 0).map(<[u8]>::to_vec).collect())
}

/// Whether the program started with this NAME=value entry.
pub fn has_environment(pid: u32, entry: &[u8]) -> bool {
    fs::read(format!("/proc/{pid}/environ"))
        .is_ok_and(|env| env.split(|b| *b == 0).any(|found| found == entry))
}

/// Whether the process started at the time that Claude Code recorded for it.
pub fn started_at(pid: u32, recorded: &str) -> bool {
    let start = || {
        let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        Some(stat.rsplit_once(')')?.1.split_whitespace().nth(19)? == recorded)
    };
    start().unwrap_or(false)
}
