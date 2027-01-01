//! Saving on a file system without file locks, as some network drives.
use std::{
    fs::{File, TryLockError},
    io,
    os::unix::fs::OpenOptionsExt,
    path::Path,
    thread,
    time::{Duration, Instant},
};

/// Take the result of a lock for saving. If the file system has no locks, the
/// result is a lock of this computer instead, which all such files share.
pub fn or_local(lock: Result<Option<File>, TryLockError>) -> Result<Option<File>, TryLockError> {
    match lock {
        Err(TryLockError::Error(error)) if missing(&error) => {
            let dir = crate::runtime_dir().map_err(TryLockError::Error)?;
            local(&dir, Duration::from_secs(2)).map(Some)
        }
        lock => lock,
    }
}

/// ENOLCK comes from NFS without its lock service.
fn missing(error: &io::Error) -> bool {
    use rustix::io::Errno;
    let missing = [Errno::NOTSUP, Errno::OPNOTSUPP, Errno::NOSYS, Errno::NOLCK];
    Errno::from_io_error(error).is_some_and(|e| missing.contains(&e))
}

/// Wait for the save of another process. It only compares and renames meanwhile,
/// but its drive can stop answering.
fn local(dir: &Path, patience: Duration) -> Result<File, TryLockError> {
    let file = open(dir).map_err(TryLockError::Error)?;
    let end = Instant::now() + patience;
    loop {
        match file.try_lock() {
            Err(TryLockError::WouldBlock) if Instant::now() < end => {
                thread::sleep(Duration::from_millis(20));
            }
            result => return result.map(|()| file),
        }
    }
}

fn open(dir: &Path) -> io::Result<File> {
    crate::private_dir(dir)?;
    let mut options = File::options();
    options.create(true).truncate(false).write(true).mode(0o600);
    options
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(dir.join("save.lock"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustix::io::Errno;

    #[test]
    fn only_missing_locks_allow_a_save_without_one() {
        let missing = |error: Errno| missing(&error.into());
        let none = [Errno::NOTSUP, Errno::OPNOTSUPP, Errno::NOSYS, Errno::NOLCK];
        assert!(none.map(missing) == [true; 4]);
        let other = [Errno::WOULDBLOCK, Errno::BADF, Errno::IO, Errno::INTR];
        assert!(other.map(missing) == [false; 4]);
        let held = or_local(Err(TryLockError::WouldBlock));
        assert!(matches!(held, Err(TryLockError::WouldBlock)));
        assert!(or_local(Err(TryLockError::Error(Errno::IO.into()))).is_err());
    }

    #[test]
    fn two_processes_share_the_local_lock() -> Result<(), TryLockError> {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path().join("private");
        let local = |time| local(&dir, Duration::from_millis(time));
        let first = local(0)?;
        assert!(matches!(local(50), Err(TryLockError::WouldBlock)));
        drop(first);
        local(0).map(drop)
    }
}
