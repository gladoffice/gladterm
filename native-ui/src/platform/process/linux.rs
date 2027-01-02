//! Child ownership and process details from procfs.
use std::{
    fs, io,
    os::unix::{fs::MetadataExt, process::CommandExt},
    path::{Path, PathBuf},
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
    // The limit counts addresses. The GNU C library reserves 64 MiB of them for
    // each thread, nearly 2 GiB for FFmpeg. One arena is enough and as fast.
    cmd.env("MALLOC_ARENA_MAX", "1");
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

/// Every argument including the program name.
pub fn arguments(pid: u32) -> Option<Vec<Vec<u8>>> {
    let line = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let line = line.strip_suffix(&[0]).unwrap_or(&line);
    Some(line.split(|b| *b == 0).map(<[u8]>::to_vec).collect())
}

/// Whether the program started with this NAME=value entry.
pub fn has_environment(pid: u32, entry: &[u8]) -> bool {
    fs::read(format!("/proc/{pid}/environ"))
        .is_ok_and(|env| env.split(|b| *b == 0).any(|found| found == entry))
}

/// A field after the name, which can contain anything. The kernel can cut the
/// name inside a character.
fn state(stat: &[u8], field: usize) -> Option<&str> {
    let end = stat.iter().rposition(|&byte| byte == b')')?;
    let fields = std::str::from_utf8(&stat[end + 1..]).ok()?;
    fields.split_whitespace().nth(field)
}

/// Whether the process started at the time that Claude Code recorded for it.
pub fn started_at(pid: u32, recorded: &str) -> bool {
    let start = || {
        let stat = fs::read(format!("/proc/{pid}/stat")).ok()?;
        Some(state(&stat, 19)? == recorded)
    };
    start().unwrap_or(false)
}

/// The open files that `wanted` accepts and on which exactly this process holds
/// an exclusive flock. Another process that only has one open does not count.
pub fn locked_files(pid: u32, wanted: impl Fn(&Path) -> bool) -> io::Result<Vec<PathBuf>> {
    Processes::new().locked(pid, wanted)
}

/// Whether another process holds an exclusive flock on this file.
pub fn locked_by_another(path: &Path, pid: u32) -> bool {
    let holders = || {
        let inode = fs::metadata(path).ok()?.ino().to_string();
        let locks = fs::read_to_string("/proc/locks").ok()?;
        // `1: FLOCK  ADVISORY  WRITE 4711 00:2d:815 0 EOF`
        let found = locks.lines().filter_map(|line| {
            let words: Vec<_> = line.split_whitespace().collect();
            let [_, "FLOCK", _, "WRITE", holder, file, ..] = words[..] else {
                return None;
            };
            let holder: u32 = holder.parse().ok()?;
            (file.rsplit(':').next() == Some(&inode) && holder != pid).then_some(holder)
        });
        // Another disk can have the same number.
        Some(found.collect::<Vec<_>>().into_iter().any(|holder| {
            locked_files(holder, |file| file == path).is_ok_and(|files| !files.is_empty())
        }))
    };
    holders().unwrap_or(false)
}

/// The open files that `wanted` accepts.
pub fn open_files(pid: u32, wanted: impl Fn(&Path) -> bool) -> io::Result<Vec<PathBuf>> {
    files(Path::new(&format!("/proc/{pid}")), wanted, |_| true)
}

fn files(
    folder: &Path,
    wanted: impl Fn(&Path) -> bool,
    fits: impl Fn(&str) -> bool,
) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for file in fs::read_dir(folder.join("fd"))? {
        let file = file?;
        // Some files close while this looks at the others.
        let Ok(path) = fs::read_link(file.path()) else {
            continue;
        };
        if wanted(&path)
            && !files.contains(&path)
            && fs::read_to_string(folder.join("fdinfo").join(file.file_name()))
                .is_ok_and(|info| fits(&info))
        {
            files.push(path);
        }
    }
    Ok(files)
}

/// `lock: 1: FLOCK ADVISORY WRITE 4711 00:2d:815 0 EOF`
fn holds_lock(info: &str, pid: u32) -> bool {
    info.lines()
        .filter_map(|line| line.strip_prefix("lock:"))
        .any(|line| {
            let mut words = line.split_whitespace().skip(1);
            words.next() == Some("FLOCK")
                && words.nth(1) == Some("WRITE")
                && words.next().and_then(|word| word.parse().ok()) == Some(pid)
        })
}

/// The running programs, for a search that must not miss one. Tests use a
/// folder of their own.
pub struct Processes(PathBuf);

impl Processes {
    pub fn new() -> Self {
        Self("/proc".into())
    }

    #[cfg(test)]
    pub fn in_folder(proc: &Path) -> Self {
        Self(proc.into())
    }

    fn file(&self, pid: u32, name: &str) -> PathBuf {
        self.0.join(pid.to_string()).join(name)
    }

    /// Those that can be listed, and whether that is all.
    pub fn list(&self) -> io::Result<(Vec<u32>, bool)> {
        let mut complete = true;
        let mut processes = Vec::new();
        for entry in fs::read_dir(&self.0)? {
            match entry {
                Ok(entry) => {
                    let name = entry.file_name();
                    processes.extend(name.to_str().and_then(|name| name.parse::<u32>().ok()));
                }
                Err(_) => complete = false,
            }
        }
        Ok((processes, complete))
    }

    /// Whether the process belongs to this user. The files of a protected
    /// process belong to the administrator.
    pub fn own(&self, pid: u32) -> bool {
        let own = rustix::process::geteuid().as_raw();
        fs::metadata(self.file(pid, "")).is_ok_and(|meta| {
            meta.uid() == own || meta.uid() == 0 && self.real_user(pid) == Some(own)
        })
    }

    fn real_user(&self, pid: u32) -> Option<u32> {
        let status = fs::read_to_string(self.file(pid, "status")).ok()?;
        let ids = status.lines().find_map(|line| line.strip_prefix("Uid:"))?;
        ids.split_whitespace().next()?.parse().ok()
    }

    pub fn exists(&self, pid: u32) -> bool {
        self.file(pid, "").exists()
    }

    pub fn name(&self, pid: u32) -> io::Result<String> {
        let name = fs::read(self.file(pid, "comm"))?;
        Ok(String::from_utf8_lossy(&name).trim_end().to_owned())
    }

    /// Claude Code sets this name itself, also behind an interpreter.
    pub fn is_claude(&self, pid: u32) -> io::Result<bool> {
        Ok(self.name(pid)? == "claude")
    }

    /// Each argument with a zero byte. Nothing if the process has ended and
    /// waits for its parent, or belongs to the kernel.
    pub fn command(&self, pid: u32) -> io::Result<Vec<u8>> {
        fs::read(self.file(pid, "cmdline"))
    }

    pub fn environment(&self, pid: u32) -> io::Result<Vec<u8>> {
        fs::read(self.file(pid, "environ"))
    }

    pub fn folder(&self, pid: u32) -> io::Result<PathBuf> {
        fs::read_link(self.file(pid, "cwd"))
    }

    fn state(&self, pid: u32, field: usize) -> io::Result<u64> {
        state(&fs::read(self.file(pid, "stat"))?, field)
            .and_then(|field| field.parse().ok())
            .ok_or(io::ErrorKind::InvalidData.into())
    }

    pub fn parent(&self, pid: u32) -> io::Result<u32> {
        u32::try_from(self.state(pid, 1)?).map_err(io::Error::other)
    }

    /// Seconds since the process started.
    pub fn age(&self, pid: u32) -> io::Result<f64> {
        let start = self.state(pid, 19)?;
        let uptime = fs::read_to_string(self.0.join("uptime"))?;
        let now = uptime.split_whitespace().next();
        let now: f64 = now
            .and_then(|now| now.parse().ok())
            .ok_or(io::ErrorKind::InvalidData)?;
        // Linux counts the start in hundredths of a second.
        Ok(now - start as f64 / 100.)
    }

    /// The same as `locked_files` among these processes.
    pub fn locked(&self, pid: u32, wanted: impl Fn(&Path) -> bool) -> io::Result<Vec<PathBuf>> {
        files(&self.file(pid, ""), wanted, |info| holds_lock(info, pid))
    }

    /// The paths of its open files. Some open and close during the search.
    pub fn files(&self, pid: u32) -> io::Result<Vec<PathBuf>> {
        let mut files = Vec::new();
        for file in fs::read_dir(self.file(pid, "fd"))? {
            files.extend(fs::read_link(file?.path()));
        }
        Ok(files)
    }
}

#[cfg(test)]
#[test]
fn only_the_process_that_holds_the_lock_counts() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let find = |pid| locked_files(pid, |path| path == file.path()).unwrap();
    assert!(find(process::id()).is_empty());
    file.as_file().lock().unwrap();
    assert_eq!(find(process::id()), [file.path()]);
    let mut child = Command::new("sleep")
        .arg("9")
        .stdin(file.reopen().unwrap())
        .spawn()
        .unwrap();
    assert!(find(child.id()).is_empty());
    child.kill().unwrap();
    child.wait().unwrap();

    let line = "lock:\t1: FLOCK  ADVISORY  WRITE 4711 00:2d:815 0 EOF\n";
    assert!(holds_lock(line, 4711) && !holds_lock(line, 815));
    assert!(!holds_lock(&line.replace("WRITE", "READ "), 4711));
    assert!(!holds_lock(&line.replace("FLOCK", "POSIX"), 4711));
}
