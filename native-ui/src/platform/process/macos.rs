//! Child ownership and process details from libproc and sysctl.
use std::{
    ffi::{OsStr, c_int, c_void},
    io,
    mem::{MaybeUninit, zeroed},
    os::unix::{ffi::OsStrExt, process::CommandExt},
    path::PathBuf,
    process::{self, Command},
    ptr::{null, null_mut},
    time::{Duration, SystemTime},
};

/// A child reads its standard input again under this name. This shares the
/// position, so read it only once.
pub const STDIN: &str = "/dev/fd/0";

/// Stop the child if this process exits. macOS has no death signal, so a small
/// process waits for either of them.
pub fn kill_with_parent(cmd: &mut Command) {
    let parent = process::id() as libc::pid_t;
    // SAFETY: only async-signal-safe syscalls run after both forks.
    unsafe {
        cmd.pre_exec(move || {
            let child = libc::getpid();
            match libc::fork() {
                -1 => Err(io::Error::last_os_error()),
                0 => watch(parent, child),
                _ => Ok(()),
            }
        });
    }
}

/// # Safety
/// Call this only in a new process. It closes every file.
unsafe fn watch(parent: libc::pid_t, child: libc::pid_t) -> ! {
    // SAFETY: these are plain syscalls on local values. The child is the
    // parent of this process, so its ID is not reused while getppid names it.
    unsafe {
        for fd in 0..libc::getdtablesize() {
            libc::close(fd);
        }
        let exit = |pid| libc::kevent {
            ident: pid as usize,
            filter: libc::EVFILT_PROC,
            flags: libc::EV_ADD,
            fflags: libc::NOTE_EXIT,
            data: 0,
            udata: null_mut(),
        };
        let queue = libc::kqueue();
        let watched = [exit(child), exit(parent)];
        let mut event: libc::kevent = zeroed();
        // An already missing process also produces an event.
        while libc::kevent(queue, watched.as_ptr(), 2, &mut event, 1, null()) < 0
            && *libc::__error() == libc::EINTR
        {}
        if event.ident != child as usize && libc::getppid() == child {
            libc::kill(child, libc::SIGKILL);
        }
        libc::_exit(0)
    }
}

/// macOS does not enforce a limit on allocations. Check exceeds_memory instead.
pub fn limit_memory(_: &mut Command, _: u64) {}

pub fn exceeds_memory(pid: u32, bytes: u64) -> bool {
    let mut usage = MaybeUninit::<libc::rusage_info_v0>::uninit();
    // SAFETY: this flavor fills in rusage_info_v0.
    unsafe {
        libc::proc_pid_rusage(
            pid as c_int,
            libc::RUSAGE_INFO_V0,
            usage.as_mut_ptr().cast(),
        ) == 0
            && usage.assume_init().ri_phys_footprint > bytes
    }
}

/// Read one fixed-size record. A short answer means the process is gone.
///
/// # Safety
/// T must be the plain C struct that the kernel fills in for this flavor.
unsafe fn info<T>(pid: u32, flavor: c_int) -> io::Result<T> {
    let mut record = MaybeUninit::<T>::uninit();
    let size = size_of::<T>() as c_int;
    // SAFETY: the kernel writes at most size bytes and returns their number.
    unsafe {
        if libc::proc_pidinfo(pid as c_int, flavor, 0, record.as_mut_ptr().cast(), size) == size {
            Ok(record.assume_init())
        } else {
            Err(io::Error::last_os_error())
        }
    }
}

pub fn working_directory(pid: u32) -> io::Result<PathBuf> {
    // SAFETY: this flavor fills in proc_vnodepathinfo.
    let paths: libc::proc_vnodepathinfo = unsafe { info(pid, libc::PROC_PIDVNODEPATHINFO)? };
    let path = text(paths.pvi_cdir.vip_path.as_flattened());
    if path.is_empty() {
        return Err(io::ErrorKind::NotFound.into());
    }
    Ok(OsStr::from_bytes(&path).into())
}

/// The running programs of this user, for a search that must not miss one. The
/// system does not tell the arguments of others.
pub struct Processes;

/// Processes with this effective user. The libc crate does not define it.
const PROC_UID_ONLY: u32 = 4;
/// The path of an open file, from sys/proc_info.h.
const PROC_PIDFDVNODEPATHINFO: c_int = 2;

/// The C struct vnode_fdinfowithpath.
#[repr(C)]
struct OpenFile {
    flags: u32,
    status: u32,
    offset: i64,
    kind: i32,
    guard: u32,
    info: libc::vnode_info_path,
}

/// Read a list that can grow between two calls. The kernel fills in at most
/// the given number of bytes and returns how many it wrote.
///
/// # Safety
/// T must be the plain C struct that the call writes.
unsafe fn list<T>(call: impl Fn(*mut c_void, c_int) -> c_int) -> io::Result<Vec<T>> {
    let mut entries = Vec::<T>::with_capacity(256);
    loop {
        let bytes = entries.capacity() * size_of::<T>();
        let size = c_int::try_from(bytes).map_err(io::Error::other)?;
        let written = call(entries.as_mut_ptr().cast(), size);
        if written <= 0 {
            return Err(io::Error::last_os_error());
        }
        // A full buffer can miss some.
        if (written as usize) + size_of::<T>() <= bytes {
            // SAFETY: the kernel initialized this many entries.
            unsafe { entries.set_len(written as usize / size_of::<T>()) };
            return Ok(entries);
        }
        entries.reserve(entries.capacity() * 2);
    }
}

fn text(field: &[libc::c_char]) -> Vec<u8> {
    let bytes = field.iter().map(|c| *c as u8);
    bytes.take_while(|c| *c != 0).collect()
}

impl Processes {
    pub fn new() -> Self {
        Self
    }

    /// Those that can be listed, and whether that is all.
    pub fn list(&self) -> io::Result<(Vec<u32>, bool)> {
        let own = rustix::process::geteuid().as_raw();
        // SAFETY: this call writes process IDs.
        let found: Vec<libc::pid_t> =
            unsafe { list(|buffer, size| libc::proc_listpids(PROC_UID_ONLY, own, buffer, size))? };
        let found = found.into_iter().filter(|pid| *pid > 0);
        Ok((found.map(|pid| pid as u32).collect(), true))
    }

    fn details(&self, pid: u32) -> io::Result<libc::proc_bsdinfo> {
        // SAFETY: this flavor fills in proc_bsdinfo.
        unsafe { info(pid, libc::PROC_PIDTBSDINFO) }
    }

    /// The list has only those of this user, also protected ones. Those hide
    /// their arguments, which is an error and leads to a question. A program
    /// that runs as the administrator, such as login or sudo, is no agent.
    pub fn own(&self, _: u32) -> bool {
        true
    }

    /// One that has ended and waits for its parent does not count.
    pub fn exists(&self, pid: u32) -> bool {
        !self
            .details(pid)
            .is_err_and(|e| e.raw_os_error() == Some(libc::ESRCH))
    }

    /// The file name of the program behind links.
    pub fn name(&self, pid: u32) -> io::Result<String> {
        let info = self.details(pid)?;
        let name = match text(&info.pbi_name) {
            name if name.is_empty() => text(&info.pbi_comm),
            name => name,
        };
        Ok(String::from_utf8_lossy(&name).into_owned())
    }

    /// Claude Code installs its program under the name of the version. It can
    /// also run behind an interpreter.
    pub fn is_claude(&self, pid: u32) -> io::Result<bool> {
        let version = |path: &[u8]| path.windows(17).any(|part| part == b"/claude/versions/");
        let command = self.command(pid)?;
        let words = command
            .split(|b| *b == 0)
            .filter(|word| !word.is_empty() && !word.starts_with(b"-"));
        if words
            .take(2)
            .any(|word| word.rsplit(|b| *b == b'/').next() == Some(b"claude"))
        {
            return Ok(true);
        }
        let mut path = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        // SAFETY: the kernel writes at most the given size and returns the length.
        let len = unsafe {
            libc::proc_pidpath(pid as c_int, path.as_mut_ptr().cast(), path.len() as u32)
        };
        if len <= 0 {
            return match io::Error::last_os_error() {
                // An update deleted the program while it runs. Only the name
                // it was started with is left.
                e if e.raw_os_error() == Some(libc::ENOENT) => {
                    Ok(command.split(|b| *b == 0).next().is_some_and(version))
                }
                e => Err(e),
            };
        }
        Ok(version(&path[..len as usize]))
    }

    /// Each argument with a zero byte.
    pub fn command(&self, pid: u32) -> io::Result<Vec<u8>> {
        Ok(joined(self.started_with(pid)?.0))
    }

    /// Empty for a program whose environment the system hides.
    pub fn environment(&self, pid: u32) -> io::Result<Vec<u8>> {
        Ok(joined(self.started_with(pid)?.1))
    }

    fn started_with(&self, pid: u32) -> io::Result<Started> {
        started_with(pid).ok_or(io::ErrorKind::InvalidData.into())
    }

    pub fn folder(&self, pid: u32) -> io::Result<PathBuf> {
        working_directory(pid)
    }

    pub fn parent(&self, pid: u32) -> io::Result<u32> {
        Ok(self.details(pid)?.pbi_ppid)
    }

    /// Seconds since the process started. After the clock went back, nobody
    /// knows, so call it old.
    pub fn age(&self, pid: u32) -> io::Result<f64> {
        let info = self.details(pid)?;
        let start = Duration::new(info.pbi_start_tvsec, info.pbi_start_tvusec as u32 * 1000);
        let age = (SystemTime::UNIX_EPOCH + start).elapsed();
        Ok(age.map_or(f64::INFINITY, |age| age.as_secs_f64()))
    }

    /// The paths of its open files. Some open and close during the search.
    pub fn files(&self, pid: u32) -> io::Result<Vec<PathBuf>> {
        // SAFETY: this flavor writes proc_fdinfo records.
        let open: Vec<libc::proc_fdinfo> = unsafe {
            list(|buffer, size| {
                libc::proc_pidinfo(pid as c_int, libc::PROC_PIDLISTFDS, 0, buffer, size)
            })?
        };
        let mut files = Vec::new();
        for file in open {
            if file.proc_fdtype != libc::PROX_FDTYPE_VNODE as u32 {
                continue;
            }
            let mut record = MaybeUninit::<OpenFile>::uninit();
            let size = size_of::<OpenFile>() as c_int;
            // SAFETY: the kernel writes at most size bytes and returns their number.
            let info = unsafe {
                let written = libc::proc_pidfdinfo(
                    pid as c_int,
                    file.proc_fd,
                    PROC_PIDFDVNODEPATHINFO,
                    record.as_mut_ptr().cast(),
                    size,
                );
                if written != size {
                    match io::Error::last_os_error() {
                        e if matches!(e.raw_os_error(), Some(libc::EBADF | libc::ENOENT)) => {
                            continue;
                        }
                        e => return Err(e),
                    }
                }
                record.assume_init()
            };
            files.push(OsStr::from_bytes(&text(info.info.vip_path.as_flattened())).into());
        }
        Ok(files)
    }
}

fn joined(words: Vec<Vec<u8>>) -> Vec<u8> {
    let mut all = Vec::new();
    for word in words {
        all.extend(word);
        all.push(0);
    }
    all
}

type Started = (Vec<Vec<u8>>, Vec<Vec<u8>>);

/// Arguments including the program name, then the environment. The system
/// leaves the environment of its own programs out.
fn started_with(pid: u32) -> Option<Started> {
    let mut name = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid as c_int];
    let mut query = |buffer: *mut c_void, size: &mut usize| {
        // SAFETY: the name has three parts and the kernel writes at most size bytes.
        unsafe { libc::sysctl(name.as_mut_ptr(), 3, buffer, size, null_mut(), 0) == 0 }
    };
    let mut size = 0;
    query(null_mut(), &mut size).then_some(())?;
    let mut data = vec![0u8; size];
    query(data.as_mut_ptr().cast(), &mut size).then_some(())?;
    data.truncate(size);
    split(&data)
}

/// The argument count, the executable path, padding, each argument, each entry
/// of the environment and an empty string.
fn split(data: &[u8]) -> Option<Started> {
    let (count, rest) = data.split_first_chunk()?;
    let count = usize::try_from(c_int::from_ne_bytes(*count)).ok()?;
    let path = rest.iter().position(|b| *b == 0)?;
    let padding = rest[path..].iter().position(|b| *b != 0)?;
    let mut fields = rest[path + padding..]
        .split(|b| *b == 0)
        .map(<[u8]>::to_vec);
    let arguments = (0..count).map(|_| fields.next()).collect::<Option<_>>()?;
    Some((arguments, fields.take_while(|s| !s.is_empty()).collect()))
}

pub fn arguments(pid: u32) -> Option<Vec<Vec<u8>>> {
    Some(started_with(pid)?.0)
}

/// Whether the program started with this NAME=value entry.
pub fn has_environment(pid: u32, entry: &[u8]) -> bool {
    started_with(pid).is_some_and(|(_, env)| env.iter().any(|found| found == entry))
}

/// Whether the process started at the time that Claude Code recorded for it.
/// It stores what `ps -o lstart=` prints.
pub fn started_at(pid: u32, recorded: &str) -> bool {
    // SAFETY: this flavor fills in proc_bsdinfo.
    let Ok(process) = (unsafe { info::<libc::proc_bsdinfo>(pid, libc::PROC_PIDTBSDINFO) }) else {
        return false;
    };
    let start = process.pbi_start_tvsec as libc::time_t;
    // The recording process can use another time zone, such as TZ=UTC.
    [libc::localtime_r, libc::gmtime_r]
        .into_iter()
        .any(|zone: unsafe extern "C" fn(_, _) -> _| {
            // SAFETY: a zeroed tm is valid and both functions fill it in.
            let time = unsafe {
                let mut time: libc::tm = zeroed();
                zone(&start, &mut time);
                time
            };
            lstart(&time)
                .split_whitespace()
                .eq(recorded.split_whitespace())
        })
}

// strftime would use the names of the current locale.
fn lstart(t: &libc::tm) -> String {
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!(
        "{} {} {:2} {:02}:{:02}:{:02} {}",
        DAYS[t.tm_wday as usize],
        MONTHS[t.tm_mon as usize],
        t.tm_mday,
        t.tm_hour,
        t.tm_min,
        t.tm_sec,
        1900 + t.tm_year
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        process::Stdio,
        time::Instant,
    };

    #[test]
    fn describes_this_process() {
        let pid = process::id();
        let directory = std::env::current_dir().unwrap().canonicalize().unwrap();
        assert_eq!(working_directory(pid).unwrap(), directory);
        let own: Vec<_> = std::env::args().map(String::into_bytes).collect();
        assert_eq!(arguments(pid).unwrap(), own);
        let path = format!("PATH={}", std::env::var("PATH").unwrap());
        assert!(has_environment(pid, path.as_bytes()));
        let ps = Command::new("/bin/ps")
            .args(["-o", "lstart=", "-p", &pid.to_string()])
            .env("LC_ALL", "C")
            .output()
            .unwrap();
        let recorded = String::from_utf8(ps.stdout).unwrap();
        assert!(started_at(pid, &recorded), "{recorded}");
        assert!(!started_at(pid, "Thu Jan  1 00:00:00 1970"));
        assert!((0.0..3600.0).contains(&Processes::new().age(pid).unwrap()));
        assert!(exceeds_memory(pid, 1 << 10) && !exceeds_memory(pid, 1 << 40));
    }

    // Runs as a separate process, which starts a helper and then exits.
    #[test]
    #[ignore]
    fn start_a_helper_and_exit() {
        let mut cmd = Command::new("/bin/sleep");
        cmd.arg("60");
        kill_with_parent(&mut cmd);
        println!("helper {}", cmd.spawn().unwrap().id());
        process::exit(0);
    }

    #[test]
    fn a_helper_ends_with_its_parent() {
        let mut parent = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--nocapture", "start_a_helper_and_exit"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let helper: u32 = BufReader::new(parent.stdout.take().unwrap())
            .lines()
            .find_map(|line| Some(line.unwrap().split_once("helper ")?.1.parse().unwrap()))
            .unwrap();
        parent.wait().unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while arguments(helper).is_some() {
            assert!(Instant::now() < deadline, "the helper still runs");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_helper_that_ends_does_not_hold_its_output_open() {
        let mut cmd = Command::new("/bin/echo");
        kill_with_parent(cmd.arg("done"));
        assert_eq!(cmd.output().unwrap().stdout, b"done\n");
    }
}
