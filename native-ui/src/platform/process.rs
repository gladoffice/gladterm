//! Process ownership and byte streams for the native desktop client.
use async_io::{Async, Timer};
use futures_lite::{
    future,
    io::{AsyncRead, AsyncReadExt},
};
use std::time::Duration;

use std::{
    io,
    os::{
        fd::{AsRawFd, OwnedFd},
        unix::{net::UnixStream, process::CommandExt},
    },
    process::{self, Child, Command, Stdio},
};

/// Stop the child if its spawning thread exits.
pub(super) fn kill_with_parent(cmd: &mut Command) {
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

pub type PluginChannel = UnixStream;

pub fn spawn_plugin(path: &str, peer: PluginChannel) -> io::Result<ChildGroup> {
    if path.ends_with(".py") {
        python(path, peer)
    } else {
        executable(path, peer)
    }
}

pub struct ChildGroup(Child);
impl Drop for ChildGroup {
    fn drop(&mut self) {
        // SAFETY: process_group(0) below creates a private group. The leader
        // has not been reaped, so its PID cannot have been reused.
        unsafe {
            libc::kill(-(self.0.id() as i32), libc::SIGKILL);
        }
        let _ = self.0.wait();
    }
}

fn python(plugin: &str, peer: UnixStream) -> io::Result<ChildGroup> {
    let fd = peer.as_raw_fd();
    let script = std::env::current_exe()?
        .with_file_name("ui")
        .join("worker.py");
    #[cfg(not(feature = "distribution"))]
    let script = if script.is_file() {
        script
    } else {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/worker.py")
    };
    let mut cmd = Command::new("/usr/bin/python3");
    cmd.args(["-I", "-B"])
        .arg(script)
        .arg(plugin)
        .arg(fd.to_string())
        .arg(process::id().to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    // SAFETY: fcntl is async-signal-safe. Inherit just the worker socket,
    // in this child only, without exposing it to concurrent spawns.
    unsafe {
        cmd.pre_exec(move || {
            if libc::fcntl(fd, libc::F_SETFD, 0) == -1 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Ok(ChildGroup(cmd.spawn()?))
}

// A trusted standalone program reads requests from stdin and writes replies
// to stdout. Use the same cancellation, validation and timeout as Python.
fn executable(path: &str, peer: UnixStream) -> io::Result<ChildGroup> {
    let mut cmd = Command::new(path);
    cmd.stdin(OwnedFd::from(peer.try_clone()?))
        .stdout(OwnedFd::from(peer))
        .stderr(Stdio::null())
        .process_group(0);
    kill_with_parent(&mut cmd);
    Ok(ChildGroup(cmd.spawn()?))
}

pub const NULL_DEVICE: &str = "/dev/null";

async fn read(pipe: impl AsyncRead + Unpin, out: &mut Vec<u8>, limit: usize) -> io::Result<()> {
    if pipe.take(limit as u64 + 1).read_to_end(out).await? > limit {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    Ok(())
}

pub fn output(
    child: &mut Child,
    out: &mut Vec<u8>,
    err: &mut Vec<u8>,
    limit: usize,
) -> io::Result<process::ExitStatus> {
    // Drain both pipes concurrently. On either limit stop and reap the child.
    let result = async_io::block_on(future::or(
        async {
            future::try_zip(
                read(Async::new(child.stdout.take().unwrap())?, out, limit),
                read(Async::new(child.stderr.take().unwrap())?, err, 4096),
            )
            .await?;
            loop {
                if let Some(status) = child.try_wait()? {
                    return Ok(status);
                }
                Timer::after(Duration::from_millis(5)).await;
            }
        },
        async {
            Timer::after(Duration::from_secs(5)).await;
            Err(io::Error::from(io::ErrorKind::TimedOut))
        },
    ));
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

pub fn working_directory(group: u32) -> io::Result<std::path::PathBuf> {
    std::fs::read_link(format!("/proc/{group}/cwd"))
}

// interactive_shell sets this only when it installs GladTerm's startup
// scripts. They unset it so a nested shell doesn't inherit the marker.
pub fn gladterm_shell(group: u32) -> bool {
    std::fs::read(format!("/proc/{group}/environ")).is_ok_and(|env| {
        env.split(|b| *b == 0)
            .any(|entry| entry == b"GLADTERM_FOLDER_WIDGET=1")
    })
}
