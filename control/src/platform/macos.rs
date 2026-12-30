//! macOS rules for sockets, paths and executables.
pub use crate::unix::*;
use rustix::fs::{Mode, OFlags, open};
use std::{
    env,
    ffi::{CStr, OsStr, OsString, c_char, c_int, c_void},
    fs,
    io::{self, ErrorKind},
    os::{
        fd::AsRawFd,
        unix::{
            ffi::OsStrExt,
            fs::{MetadataExt, OpenOptionsExt},
        },
    },
    path::{Path, PathBuf},
};

/// Finder starts applications with only the system directories on PATH.
pub fn program_dirs() -> Vec<PathBuf> {
    vec!["/opt/homebrew/bin".into(), "/usr/local/bin".into()]
}

/// Whether this process belongs to the login session of the desktop. One that
/// was started over SSH does not, and macOS refuses it the login keychain.
pub fn in_desktop_session() -> bool {
    const CALLER: u32 = u32::MAX;
    const GRAPHIC_ACCESS: u32 = 0x10;
    #[link(name = "Security", kind = "framework")]
    unsafe extern "C" {
        fn SessionGetInfo(session: u32, id: *mut u32, attributes: *mut u32) -> i32;
    }
    let (mut id, mut attributes) = (0, 0);
    // SAFETY: the call writes one number to each place.
    let status = unsafe { SessionGetInfo(CALLER, &mut id, &mut attributes) };
    // Say nothing without an answer.
    status != 0 || attributes & GRAPHIC_ACCESS != 0
}

/// This executable, with symbolic links resolved. The system reports the path
/// used at launch, which can be a link outside the application bundle.
pub fn executable() -> io::Result<PathBuf> {
    env::current_exe()?.canonicalize()
}

/// Parent of the private runtime directory when XDG_RUNTIME_DIR is unset.
/// The per-user directory is the same in Finder, a shell and an SSH login.
/// The system removes unused files from /tmp and TMPDIR but not from here.
pub fn runtime_parent() -> PathBuf {
    const CS_DARWIN_USER_DIR: c_int = 65536;
    unsafe extern "C" {
        fn confstr(name: c_int, buffer: *mut c_char, size: usize) -> usize;
    }
    let mut buffer = [0u8; 1024];
    // SAFETY: confstr writes at most the given size, including the final NUL.
    let size = unsafe { confstr(CS_DARWIN_USER_DIR, buffer.as_mut_ptr().cast(), buffer.len()) };
    match CStr::from_bytes_until_nul(&buffer) {
        Ok(path) if size != 0 && path.count_bytes() + 1 == size => {
            OsStr::from_bytes(path.to_bytes()).into()
        }
        _ => "/tmp".into(),
    }
}

/// Identity of a socket, which macOS cannot open as a file. APFS never reuses
/// an inode number, so its metadata still identifies it after unlink.
#[derive(Debug)]
pub struct SocketFile(fs::Metadata);

impl SocketFile {
    pub fn open(path: &Path) -> io::Result<Self> {
        path.symlink_metadata().map(Self)
    }

    pub fn metadata(&self) -> io::Result<fs::Metadata> {
        Ok(self.0.clone())
    }
}

fn lock_path(socket: &Path) -> PathBuf {
    let mut name = OsString::from(socket);
    name.push(".lock");
    name.into()
}

fn remove_lock(path: &Path) -> io::Result<()> {
    fs::remove_file(path).or_else(|e| match e.kind() {
        ErrorKind::NotFound => Ok(()),
        _ => Err(e),
    })
}

pub fn remove_stale(socket: &Path) -> io::Result<()> {
    remove_lock(&lock_path(socket))?;
    fs::remove_file(socket)
}

/// macOS refuses a connection both when nobody listens and when the listen
/// queue is full. A listener holds a lock beside its socket, so that a busy
/// one is never mistaken for a stale socket and replaced.
pub struct Listening {
    path: PathBuf,
    file: fs::File,
}

impl Listening {
    /// Call after binding the socket. Only then is any older lock file stale.
    pub fn mark(socket: &Path) -> io::Result<Self> {
        let path = lock_path(socket);
        remove_lock(&path)?;
        let file = fs::File::options()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)?;
        file.lock()?;
        Ok(Self { path, file })
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        // A replacement listener may already have its own lock file.
        if let (Ok(own), Ok(current)) = (self.file.metadata(), self.path.symlink_metadata())
            && (own.dev(), own.ino()) == (current.dev(), current.ino())
        {
            let _ = fs::remove_file(&self.path);
        }
    }
}

pub fn connect_error(socket: &Path, error: io::Error) -> io::Error {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let held = || {
        open(lock_path(socket), flags, Mode::empty()).is_ok_and(|file| {
            matches!(
                fs::File::from(file).try_lock_shared(),
                Err(fs::TryLockError::WouldBlock)
            )
        })
    };
    if error.kind() == ErrorKind::ConnectionRefused && held() {
        return ErrorKind::WouldBlock.into();
    }
    error
}

/// The process at the other end of a connected socket.
pub fn peer_pid(socket: &UnixStream) -> io::Result<u32> {
    const SOL_LOCAL: c_int = 0;
    const LOCAL_PEERPID: c_int = 2;
    unsafe extern "C" {
        fn getsockopt(
            socket: c_int,
            level: c_int,
            name: c_int,
            value: *mut c_void,
            size: *mut u32,
        ) -> c_int;
    }
    let mut pid: c_int = 0;
    let mut size = size_of::<c_int>() as u32;
    // SAFETY: the kernel writes at most the given size.
    let result = unsafe {
        getsockopt(
            socket.as_raw_fd(),
            SOL_LOCAL,
            LOCAL_PEERPID,
            (&raw mut pid).cast(),
            &mut size,
        )
    };
    if result != 0 {
        return Err(io::Error::last_os_error());
    }
    u32::try_from(pid).map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_parent_belongs_to_this_user() {
        let dir = runtime_parent();
        assert!(dir.starts_with("/var/folders"), "{dir:?}");
        assert_eq!(
            dir.metadata().unwrap().uid(),
            rustix::process::getuid().as_raw()
        );
    }

    #[test]
    fn a_full_queue_is_busy_and_a_dead_listener_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("socket");
        let listener = UnixListener::bind(&path).unwrap();
        let mark = Listening::mark(&path).unwrap();
        let mut waiting = Vec::new();
        let error = loop {
            match crate::stream(&path) {
                Ok(stream) => waiting.push(stream),
                Err(error) => break error,
            }
            assert!(waiting.len() < 4096);
        };
        assert_eq!(error.kind(), ErrorKind::WouldBlock);
        drop((listener, mark, waiting));
        assert!(!lock_path(&path).exists());
        assert_eq!(
            crate::stream(&path).unwrap_err().kind(),
            ErrorKind::ConnectionRefused
        );
    }
}
