//! Process ownership and byte streams for the native desktop client.
use async_io::{Async, Timer};
use futures_lite::{
    future,
    io::{AsyncRead, AsyncReadExt, copy, sink},
};
use std::time::{Duration, Instant};

use std::{
    cell::RefCell,
    io,
    os::unix::process::CommandExt,
    process::{self, Child, Command},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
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

/// Keep buffers of photos out of the heap. By default glibc learns from the
/// first ones to keep up to 32 MiB at the end of the heap of every thread, where
/// `trim_heap` cannot free them. Call this before other threads start.
pub fn limit_heap() {
    // SAFETY: Both options accept any size.
    #[cfg(target_env = "gnu")]
    unsafe {
        libc::mallopt(libc::M_MMAP_THRESHOLD, 1 << 20);
        libc::mallopt(libc::M_TRIM_THRESHOLD, 2 << 20);
    }
}

/// Return freed memory between used blocks to the system.
pub fn trim_heap() {
    // SAFETY: glibc owns the heap and accepts any padding.
    #[cfg(target_env = "gnu")]
    unsafe {
        libc::malloc_trim(0);
    }
}

pub const NULL_DEVICE: &str = "/dev/null";

async fn read(pipe: impl AsyncRead + Unpin, out: &mut Vec<u8>, limit: usize) -> io::Result<()> {
    if pipe.take(limit as u64 + 1).read_to_end(out).await? > limit {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    Ok(())
}

// A helper's first error lines explain a failure. Drain the rest, since a
// chatty but successful helper must neither block nor fail.
async fn read_errors(mut pipe: impl AsyncRead + Unpin, out: &mut Vec<u8>) -> io::Result<()> {
    (&mut pipe).take(4096).read_to_end(out).await?;
    copy(pipe, sink()).await?;
    Ok(())
}

// A background load blocks a single thread, so a thread-local flag reaches its
// helpers without passing through every decoder.
thread_local! {
    static CANCELED: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
}

#[derive(Default)]
pub struct CancelOnDrop(Arc<AtomicBool>);

impl CancelOnDrop {
    pub fn flag(&self) -> Arc<AtomicBool> {
        self.0.clone()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn canceled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.cancel();
    }
}

pub(crate) fn load_canceled() -> bool {
    CANCELED.with_borrow(|flag| {
        flag.as_ref()
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
    })
}

/// Run a blocking job whose helper processes stop once the flag is set.
pub fn cancelable<T>(canceled: Arc<AtomicBool>, job: impl FnOnce() -> T) -> T {
    CANCELED.set(Some(canceled));
    let result = job();
    CANCELED.set(None);
    result
}

pub fn output(
    child: &mut Child,
    out: &mut Vec<u8>,
    err: &mut Vec<u8>,
    limit: usize,
) -> io::Result<process::ExitStatus> {
    let canceled = CANCELED.with_borrow(Clone::clone);
    // Drain both pipes concurrently. On the output limit stop and reap the child.
    let result = async_io::block_on(future::or(
        async {
            future::try_zip(
                read(Async::new(child.stdout.take().unwrap())?, out, limit),
                read_errors(Async::new(child.stderr.take().unwrap())?, err),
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
            let deadline = Instant::now() + Duration::from_secs(5);
            while Instant::now() < deadline {
                if canceled
                    .as_ref()
                    .is_some_and(|flag| flag.load(Ordering::Relaxed))
                {
                    return Err(io::Error::from(io::ErrorKind::Interrupted));
                }
                Timer::after(Duration::from_millis(50)).await;
            }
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

// npm, Python and shell launchers can keep the interpreter as the group
// leader. Take only the script basename. Never forward arguments to the UI.
pub fn launcher_name(group: u32, program: String) -> String {
    use std::io::{BufRead, Read};
    let interpreted = matches!(
        program.as_str(),
        "node" | "nodejs" | "bun" | "deno" | "sh" | "dash" | "bash" | "zsh" | "ruby" | "env"
    ) || program.starts_with("python");
    if !interpreted && !program.contains('-') {
        return program;
    }
    let launcher = || {
        let file = std::fs::File::open(format!("/proc/{group}/cmdline")).ok()?;
        let mut args = std::io::BufReader::new(file.take(8192)).split(0);
        let arg = args.nth(usize::from(interpreted))?.ok()?;
        let path = std::path::Path::new(std::str::from_utf8(&arg).ok()?);
        let name = path.file_name()?.to_str()?;
        if interpreted {
            return path.is_absolute().then(|| name.to_owned());
        }
        // Qoder and Grok install symlinks to versioned native executables.
        // Match argv[0] only when the executable confirms the same name.
        let version = program.strip_prefix(name)?.strip_prefix('-')?;
        version
            .starts_with(|c: char| c.is_ascii_digit())
            .then(|| name.to_owned())
    };
    launcher().unwrap_or(program)
}
