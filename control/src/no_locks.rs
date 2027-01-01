//! Saving on a file system without file locks, as some network drives.
use std::{
    fs::{File, TryLockError},
    io,
    os::unix::fs::OpenOptionsExt,
    path::Path,
};

/// Take the result of a lock for saving. If the file system has no locks, the
/// result is a lock of this computer instead, which all such files share. Without
/// that one the save goes on, because it still compares the file before it
/// replaces it.
pub fn or_local(lock: Result<Option<File>, TryLockError>) -> Result<Option<File>, TryLockError> {
    match lock {
        Err(TryLockError::Error(error)) if missing(&error) => {
            Ok(crate::runtime_dir().and_then(|dir| local(&dir)).ok())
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

/// Wait for the save of another process. It only compares and renames meanwhile.
fn local(dir: &Path) -> io::Result<File> {
    crate::private_dir(dir)?;
    let mut options = File::options();
    options.create(true).truncate(false).write(true).mode(0o600);
    let file = options
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(dir.join("save.lock"))?;
    file.lock()?;
    Ok(file)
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
    fn two_processes_share_the_local_lock() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let dir = folder.path().join("private");
        let first = local(&dir)?;
        let second = File::options().write(true).open(dir.join("save.lock"))?;
        assert!(matches!(second.try_lock(), Err(TryLockError::WouldBlock)));
        drop(first);
        second.try_lock()?;
        Ok(())
    }
}
