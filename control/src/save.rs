//! What the Editor and the helper for files of a host do alike when they put a
//! new version in the place of a file.
#[cfg_attr(target_os = "macos", path = "save/macos.rs")]
#[cfg_attr(not(target_os = "macos"), path = "save/linux.rs")]
mod system;
use std::{
    fs::{File, TryLockError},
    io,
};
#[cfg(target_os = "macos")]
pub use system::copy_extended_attributes;
pub use system::keep_extended_attributes;

/// Wait until the contents of a file are stored, and report late write errors.
pub fn sync(file: &File) -> io::Result<()> {
    let result = file.sync_all();
    // On macOS sync_all asks the drive to empty its cache as well. Network
    // drives can lack that.
    #[cfg(target_os = "macos")]
    if result.as_ref().is_err_and(sync_unsupported) {
        return Ok(rustix::fs::fsync(file)?);
    }
    result
}

/// Whether a file system lacks the full sync of macOS. Any other error means
/// that the contents may be lost.
#[cfg(any(target_os = "macos", test))]
fn sync_unsupported(error: &io::Error) -> bool {
    matches!(
        error.raw_os_error(),
        Some(libc::ENOTSUP | libc::ENOTTY | libc::EINVAL)
    )
}

/// Lock a file while it is saved. Keep the result as long, because it can hold
/// the lock instead of `file`. `writable` opens the same file for writing.
pub fn lock(
    file: &File,
    writable: impl FnOnce() -> io::Result<File>,
) -> Result<Option<File>, TryLockError> {
    match file.try_lock() {
        // NFS refuses an exclusive lock on a file opened for reading. A shared
        // one would let two windows save at the same time.
        Err(TryLockError::Error(e)) if e.raw_os_error() == Some(libc::EBADF) => {
            let writable = writable().map_err(TryLockError::Error)?;
            writable.try_lock()?;
            Ok(Some(writable))
        }
        result => result.map(|()| None),
    }
}

#[cfg(test)]
#[test]
fn only_a_missing_full_sync_allows_the_plain_one() {
    let unsupported = |code| sync_unsupported(&io::Error::from_raw_os_error(code));
    assert!([libc::ENOTSUP, libc::ENOTTY, libc::EINVAL].map(unsupported) == [true; 3]);
    let lost = [libc::EIO, libc::ENOSPC, libc::EDQUOT, libc::ENOTCONN];
    assert!(lost.map(unsupported) == [false; 4]);
}
