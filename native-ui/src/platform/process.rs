//! Process ownership and byte streams for the native desktop client.
#[cfg_attr(target_os = "macos", path = "process/macos.rs")]
#[cfg_attr(target_os = "linux", path = "process/linux.rs")]
#[cfg_attr(windows, path = "process/windows.rs")]
mod system;
use async_io::Timer;
use futures_lite::{
    future,
    io::{AsyncRead, AsyncReadExt, copy, sink},
};
use std::time::{Duration, Instant};

use std::{
    cell::RefCell,
    io,
    process::{self, Child},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[cfg(windows)]
pub(super) use system::in_background;
pub(super) use system::{
    Processes, arguments, exceeds_memory, kill_with_parent, limit_memory, started_at,
};
#[cfg(windows)]
pub use system::{adopt, keep_log, lower_priority, start_service, use_console};
#[cfg(target_os = "linux")]
pub(super) use system::{locked_by_another, locked_files, open_files};
/// A pipe of a child without waiting for it. Windows can only read these with
/// another thread.
#[cfg(windows)]
pub type Pipe<T> = blocking::Unblock<T>;
#[cfg(unix)]
pub type Pipe<T> = async_io::Async<T>;

#[cfg(windows)]
pub fn pipe<T>(pipe: T) -> io::Result<Pipe<T>> {
    Ok(Pipe::new(pipe))
}

#[cfg(unix)]
pub fn pipe<T: std::os::fd::AsFd>(pipe: T) -> io::Result<Pipe<T>> {
    Pipe::new(pipe)
}

/// `kill_with_parent` is enough here.
#[cfg(unix)]
pub fn adopt(_: &Child) -> io::Result<()> {
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub(super) use locked_files as open_files;
/// Neither macOS nor Windows tells which process holds a lock.
#[cfg(not(target_os = "linux"))]
pub(super) fn locked_files(
    _: u32,
    _: impl Fn(&std::path::Path) -> bool,
) -> io::Result<Vec<std::path::PathBuf>> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(not(target_os = "linux"))]
pub(super) fn locked_by_another(_: &std::path::Path, _: u32) -> bool {
    false
}

/// Let this thread work in the background.
#[cfg(target_os = "linux")]
pub fn lower_priority() {
    let _ = rustix::process::nice(10);
}

/// Let this thread work in the background. `nice` would slow down the whole
/// process for good, and every program that it starts.
#[cfg(target_os = "macos")]
pub fn lower_priority() {
    // SAFETY: This only changes the calling thread.
    unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_UTILITY, 0) };
}
pub use system::{STDIN, working_directory};

/// Where the program of a session is now, by the first process of the session.
pub fn session_directory(first: u32) -> io::Result<std::path::PathBuf> {
    working_directory(Processes::new().of_session(first))
}

impl Processes {
    /// See `session_program`.
    fn of_session(&self, first: u32) -> u32 {
        let started = |parent| {
            let (all, _) = self.list().unwrap_or_default();
            let children = all
                .into_iter()
                .filter(|pid| self.parent(*pid).is_ok_and(|found| found == parent));
            let mut children: Vec<_> = children
                .map(|pid| (self.age(pid).unwrap_or_default(), pid))
                .collect();
            children.sort_by(|(a, _), (b, _)| b.total_cmp(a));
            children.into_iter().map(|(_, pid)| pid).collect()
        };
        gladterm_control::session_program(first, |pid| self.name(pid).ok(), started)
    }
}

/// Keep buffers of photos out of the heap. By default glibc learns from the
/// first ones to keep up to 32 MiB at the end of the heap of every thread, where
/// `trim_heap` cannot free them. Call this before other threads start.
pub fn limit_heap() {
    // SAFETY: Both options accept any size.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        libc::mallopt(libc::M_MMAP_THRESHOLD, 1 << 20);
        libc::mallopt(libc::M_TRIM_THRESHOLD, 2 << 20);
    }
}

/// Start a long helper that leaves the processor to others and ends with this
/// process.
#[cfg(unix)]
pub(super) fn in_background(cmd: &mut process::Command) {
    use std::os::unix::process::CommandExt as _;
    kill_with_parent(cmd);
    // SAFETY: only system calls that change this child run after fork.
    unsafe {
        cmd.pre_exec(|| {
            libc::nice(10);
            Ok(())
        });
    }
}

/// A helper with all processes that it starts. Dropping it ends them.
pub(super) struct Group {
    child: Child,
    memory: u64,
    #[cfg(windows)]
    _job: system::Job,
}

impl Group {
    #[cfg(unix)]
    pub fn spawn(cmd: &mut process::Command, memory: u64) -> io::Result<Self> {
        use std::os::unix::process::CommandExt as _;
        let child = cmd.process_group(0).spawn()?;
        Ok(Self { child, memory })
    }

    #[cfg(windows)]
    pub fn spawn(cmd: &mut process::Command, memory: u64) -> io::Result<Self> {
        let job = system::Job::new(Some(memory)).ok_or(io::ErrorKind::Unsupported)?;
        let group = Self {
            child: cmd.spawn()?,
            memory,
            _job: job,
        };
        group._job.add(&group.child)?;
        Ok(group)
    }

    /// Until it ends, `stopped` says so or the time is over.
    pub fn wait(
        mut self,
        patience: Duration,
        stopped: impl Fn() -> bool,
    ) -> io::Result<process::ExitStatus> {
        let deadline = Instant::now() + patience;
        loop {
            if let Some(status) = self.child.try_wait()? {
                return Ok(status);
            }
            if stopped() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            if Instant::now() > deadline {
                return Err(io::ErrorKind::TimedOut.into());
            }
            if exceeds_memory(self.child.id(), self.memory) {
                return Err(io::ErrorKind::OutOfMemory.into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        // The group keeps its number while any of its processes runs.
        #[cfg(unix)]
        let _ = rustix::process::kill_process_group(
            rustix::process::Pid::from_child(&self.child),
            rustix::process::Signal::KILL,
        );
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Return freed memory between used blocks to the system.
pub fn trim_heap() {
    // SAFETY: glibc owns the heap and accepts any padding.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        libc::malloc_trim(0);
    }
}

pub use gladterm_control::git::{NULL_DEVICE, needed};

async fn read(
    pipe: impl AsyncRead + Unpin,
    out: &mut dyn io::Write,
    limit: usize,
) -> io::Result<()> {
    let mut pipe = pipe.take(limit as u64 + 1);
    let mut buffer = vec![0; 64 * 1024];
    let mut total = 0;
    loop {
        let n = pipe.read(&mut buffer).await?;
        if n == 0 {
            break;
        }
        out.write_all(&buffer[..n])?;
        total += n;
    }
    if total > limit {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    Ok(())
}

// A helper's first error lines explain a failure. Drain the rest, since a
// chatty but successful helper must neither block nor fail.
async fn read_errors(
    mut pipe: impl AsyncRead + Unpin,
    out: &mut Vec<u8>,
    limit: u64,
) -> io::Result<()> {
    (&mut pipe).take(limit).read_to_end(out).await?;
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

impl From<Arc<AtomicBool>> for CancelOnDrop {
    fn from(flag: Arc<AtomicBool>) -> Self {
        Self(flag)
    }
}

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

/// How long a helper may take. A busy test computer says nothing about it.
pub const PATIENCE: Duration = Duration::from_secs(if cfg!(test) { 30 } else { 5 });

pub fn output(
    child: &mut Child,
    out: &mut Vec<u8>,
    err: &mut Vec<u8>,
    limit: usize,
    patience: Duration,
) -> io::Result<process::ExitStatus> {
    output_within(child, None, out, err, (limit, 4096), u64::MAX, patience)
}

/// The memory limit also counts for a process `before` this one in a pipe.
pub(super) fn output_within(
    child: &mut Child,
    before: Option<u32>,
    out: &mut dyn io::Write,
    err: &mut Vec<u8>,
    (limit, errors): (usize, u64),
    memory: u64,
    patience: Duration,
) -> io::Result<process::ExitStatus> {
    let pids = before.into_iter().chain([child.id()]);
    let canceled = CANCELED.with_borrow(Clone::clone);
    // Drain both pipes concurrently. On the output limit stop and reap the child.
    let result = async_io::block_on(future::or(
        async {
            future::try_zip(
                read(pipe(child.stdout.take().unwrap())?, out, limit),
                read_errors(pipe(child.stderr.take().unwrap())?, err, errors),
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
            let deadline = Instant::now() + patience;
            while Instant::now() < deadline {
                if canceled
                    .as_ref()
                    .is_some_and(|flag| flag.load(Ordering::Relaxed))
                {
                    return Err(io::Error::from(io::ErrorKind::Interrupted));
                }
                if pids.clone().any(|pid| exceeds_memory(pid, memory)) {
                    return Err(io::ErrorKind::OutOfMemory.into());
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

// interactive_shell sets this only when it installs GladTerm's startup
// scripts. They unset it so a nested shell doesn't inherit the marker.
pub fn gladterm_shell(group: u32) -> bool {
    system::has_environment(group, b"GLADTERM_FOLDER_WIDGET=1")
}

/// The process that started this one.
pub fn parent(pid: u32) -> Option<u32> {
    Processes::new().parent(pid).ok()
}

// npm, Python and shell launchers can keep the interpreter as the group
// leader. Take only the script basename. Never forward arguments to the UI.
pub fn launcher_name(group: u32, program: String) -> String {
    let interpreted = matches!(
        program.as_str(),
        "node" | "nodejs" | "bun" | "deno" | "sh" | "dash" | "bash" | "zsh" | "ruby" | "env"
    ) || program.starts_with("python");
    if !interpreted && !program.contains('-') {
        return program;
    }
    let launcher = || {
        let arg = system::arguments(group)?
            .into_iter()
            .nth(usize::from(interpreted))?;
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

#[cfg(all(test, target_os = "linux"))]
#[test]
fn the_folder_of_a_session_is_that_of_the_program_behind_our_launcher() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path().canonicalize().unwrap();
    let tree = root.join("worktree");
    std::fs::create_dir(&tree).unwrap();
    for (name, expected) in [("gladterm-claude", &tree), ("bash", &root)] {
        let program = root.join(name);
        std::os::unix::fs::symlink("/bin/sh", &program).unwrap();
        let mut child = process::Command::new(program)
            .args(["-c", "(cd worktree && exec sleep 60) & read line; kill $!"])
            .current_dir(&root)
            .stdin(process::Stdio::piped())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let all = Processes::new();
        let moved = || {
            let (list, _) = all.list().unwrap();
            let mut children = list
                .into_iter()
                .filter(|pid| all.parent(*pid).is_ok_and(|parent| parent == child.id()));
            children.any(|pid| all.folder(pid).is_ok_and(|folder| folder == tree))
        };
        while !moved() {
            assert!(Instant::now() < deadline, "{name} started nothing");
            std::thread::sleep(Duration::from_millis(10));
        }
        let found = session_directory(child.id()).unwrap();
        drop(child.stdin.take());
        child.wait().unwrap();
        assert_eq!(&found, expected, "{name}");
    }
}
