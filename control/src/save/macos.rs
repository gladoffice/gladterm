//! Access lists and extended attributes of files on macOS.
use std::{
    collections::BTreeMap,
    ffi::{CStr, CString},
    fs::File,
    io,
    os::fd::AsRawFd,
};

fn copy_metadata(original: &File, copy: &File, what: libc::copyfile_flags_t) -> bool {
    let (from, to) = (original.as_raw_fd(), copy.as_raw_fd());
    // SAFETY: both descriptors stay open and a null state is allowed.
    unsafe { libc::fcopyfile(from, to, std::ptr::null_mut(), what) == 0 }
}

/// Copy Finder tags, resource forks and other extended attributes. This copies
/// the others when the system or the drive refuses one. False means that some
/// are missing.
pub fn copy_extended_attributes(original: &File, copy: &File) -> io::Result<bool> {
    copy_metadata(original, copy, libc::COPYFILE_XATTR);
    Ok(extended_attributes(original)? == extended_attributes(copy)?)
}

/// Copy ACLs and extended attributes such as Finder tags to the replacement.
/// False means that some of them would be lost.
pub fn keep_extended_attributes(original: &File, replacement: &File) -> io::Result<bool> {
    if !copy_metadata(original, replacement, libc::COPYFILE_ACL) {
        return Err(io::Error::last_os_error());
    }
    copy_extended_attributes(original, replacement)
}

fn extended_attributes(file: &File) -> io::Result<BTreeMap<CString, Vec<u8>>> {
    let fd = file.as_raw_fd();
    // SAFETY: the pointer and length describe a live, writable buffer or null.
    let names = read_attribute(|buf, size| unsafe { libc::flistxattr(fd, buf.cast(), size, 0) })?;
    let mut attributes = BTreeMap::new();
    for name in names.split_inclusive(|&b| b == 0) {
        let name = CStr::from_bytes_with_nul(name).map_err(io::Error::other)?;
        // The system records which app wrote a file and which apps the user
        // opened it with. It can refuse changes to both, and neither is user data.
        if name == c"com.apple.provenance" || name == c"com.apple.macl" {
            continue;
        }
        // SAFETY: the name is NUL-terminated and the buffer is live or null.
        let value = read_attribute(|buf, size| unsafe {
            libc::fgetxattr(fd, name.as_ptr(), buf, size, 0, 0)
        });
        match value {
            Ok(value) => drop(attributes.insert(name.to_owned(), value)),
            // Removed after listing.
            Err(e) if e.raw_os_error() == Some(libc::ENOATTR) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(attributes)
}

// A resource fork can be large, so ask for the size first. Growth between the
// two calls is an error.
fn read_attribute(read: impl Fn(*mut libc::c_void, usize) -> isize) -> io::Result<Vec<u8>> {
    let size = |n| usize::try_from(n).map_err(|_| io::Error::last_os_error());
    let mut buf = vec![0; size(read(std::ptr::null_mut(), 0))?];
    if !buf.is_empty() {
        let read = size(read(buf.as_mut_ptr().cast(), buf.len()))?;
        buf.truncate(read);
    }
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_replacement_receives_extended_attributes() -> io::Result<()> {
        let (original, replacement) = (tempfile::NamedTempFile::new()?, tempfile::tempfile()?);
        let status = std::process::Command::new("/usr/bin/xattr")
            .args(["-w", "user.review", "kept"])
            .arg(original.path())
            .status()?;
        assert!(status.success());
        assert!(keep_extended_attributes(original.as_file(), &replacement)?);
        let kept = extended_attributes(&replacement)?;
        assert_eq!(kept.get(c"user.review").unwrap(), b"kept");
        Ok(())
    }
}
