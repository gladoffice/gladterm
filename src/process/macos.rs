//! Process details from libproc and sysctl.
use super::Identity;
use std::{
    ffi::{OsStr, c_int, c_void},
    mem::MaybeUninit,
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    ptr::null_mut,
};

/// The terminal holds 1024 bytes of unread input including the line ending and
/// discards the rest of a longer line.
pub const CANONICAL_LINE: usize = 1023;

/// Read one fixed-size record. A short answer means the process is gone.
///
/// # Safety
/// T must be the plain C struct that the kernel fills in for this flavor.
unsafe fn info<T>(pid: u32, flavor: c_int) -> Option<T> {
    let mut record = MaybeUninit::<T>::uninit();
    let size = size_of::<T>() as c_int;
    // SAFETY: the kernel writes at most size bytes and returns their number.
    unsafe {
        (libc::proc_pidinfo(pid as c_int, flavor, 0, record.as_mut_ptr().cast(), size) == size)
            .then(|| record.assume_init())
    }
}

pub fn directory(pid: u32) -> Option<PathBuf> {
    // SAFETY: this flavor fills in proc_vnodepathinfo.
    let paths: libc::proc_vnodepathinfo = unsafe { info(pid, libc::PROC_PIDVNODEPATHINFO)? };
    let path = paths.pvi_cdir.vip_path.as_flattened();
    let path: Vec<u8> = path
        .iter()
        .take_while(|c| **c != 0)
        .map(|c| *c as u8)
        .collect();
    (!path.is_empty()).then(|| OsStr::from_bytes(&path).into())
}

pub fn executable(pid: u32) -> Option<PathBuf> {
    let mut path = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: the kernel writes at most the given size and returns the length.
    let len =
        unsafe { libc::proc_pidpath(pid as c_int, path.as_mut_ptr().cast(), path.len() as u32) };
    (len > 0).then(|| OsStr::from_bytes(&path[..len as usize]).into())
}

/// Every argument including the program name.
pub fn arguments(pid: u32) -> Option<Vec<Vec<u8>>> {
    parse_arguments(&start_data(pid)?)
}

/// A variable that the process started with. It can hide or change it later.
pub fn variable(pid: u32, name: &str) -> Option<String> {
    let data = start_data(pid)?;
    let (count, fields) = split_fields(&data)?;
    super::find_variable(fields.skip(count), name)
}

fn start_data(pid: u32) -> Option<Vec<u8>> {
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
    Some(data)
}

/// The argument count, the executable path, padding, then each argument.
/// The environment follows the arguments.
fn split_fields(data: &[u8]) -> Option<(usize, impl Iterator<Item = &[u8]>)> {
    let (count, rest) = data.split_first_chunk()?;
    let count = usize::try_from(c_int::from_ne_bytes(*count)).ok()?;
    let path = rest.iter().position(|b| *b == 0)?;
    let padding = rest[path..].iter().position(|b| *b != 0)?;
    Some((count, rest[path + padding..].split(|b| *b == 0)))
}

fn parse_arguments(data: &[u8]) -> Option<Vec<Vec<u8>>> {
    let (count, mut fields) = split_fields(data)?;
    (0..count)
        .map(|_| fields.next().map(<[u8]>::to_vec))
        .collect()
}

/// Only for a running process of this user.
pub fn identity(pid: u32) -> Option<Identity> {
    let own = rustix_openpty::rustix::process::geteuid().as_raw();
    // SAFETY: this flavor fills in proc_bsdinfo.
    let process: libc::proc_bsdinfo = unsafe { info(pid, libc::PROC_PIDTBSDINFO)? };
    any_identity(pid).filter(|_| process.pbi_uid == own)
}

/// Also for a program of another user, if the system tells.
pub fn any_identity(pid: u32) -> Option<Identity> {
    // SAFETY: this flavor fills in proc_bsdinfo.
    let process: libc::proc_bsdinfo = unsafe { info(pid, libc::PROC_PIDTBSDINFO)? };
    if process.pbi_status == libc::SZOMB {
        return None;
    }
    Some(Identity {
        pid,
        parent: process.pbi_ppid,
        start: process.pbi_start_tvsec * 1_000_000 + process.pbi_start_tvusec,
    })
}

/// The processes that this one started and that still run.
pub fn started_by(pid: u32) -> Option<Vec<u32>> {
    let mut child = [0 as libc::pid_t; 256];
    // SAFETY: the kernel writes at most the given number of bytes.
    let found = unsafe {
        libc::proc_listchildpids(
            pid as c_int,
            child.as_mut_ptr().cast(),
            size_of_val(&child) as c_int,
        )
    };
    let found = usize::try_from(found).ok()?;
    let started = child.get(..found)?.iter();
    Some(started.map(|pid| *pid as u32).collect())
}

/// Whether the process sleeps and has no children.
pub fn waits_alone(pid: u32) -> bool {
    // SAFETY: these flavors fill in proc_bsdinfo and proc_taskinfo.
    let (process, task): (Option<libc::proc_bsdinfo>, Option<libc::proc_taskinfo>) = unsafe {
        (
            info(pid, libc::PROC_PIDTBSDINFO),
            info(pid, libc::PROC_PIDTASKINFO),
        )
    };
    let (Some(process), Some(task)) = (process, task) else {
        return false;
    };
    if matches!(process.pbi_status, libc::SSTOP | libc::SZOMB) || task.pti_numrunning != 0 {
        return false;
    }
    started_by(pid).is_some_and(|started| started.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    #[test]
    fn reads_another_process_until_it_is_reaped() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path().canonicalize().unwrap();
        let mut child = Command::new("/bin/cat")
            .args(["-u", "", "-"])
            .env("LAST", "not an argument")
            .current_dir(&dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        assert_eq!(directory(pid), Some(dir));
        assert_eq!(executable(pid), Some("/bin/cat".into()));
        assert_eq!(
            arguments(pid).unwrap(),
            [&b"/bin/cat"[..], b"-u", b"", b"-"]
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !waits_alone(pid) {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        // The test process has a child.
        assert!(!waits_alone(std::process::id()));
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(directory(pid), None);
        assert_eq!(executable(pid), None);
        assert_eq!(arguments(pid), None);
        assert!(!waits_alone(pid));
    }
}
