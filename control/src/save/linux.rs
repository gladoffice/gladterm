//! Extended attributes of files on Linux.
use std::{
    collections::BTreeMap,
    ffi::{CStr, CString},
    fs::File,
    io,
    os::fd::AsRawFd,
};

type Attributes = BTreeMap<CString, Vec<u8>>;

/// Whether replacing a file keeps its ACLs, capabilities and user metadata.
pub fn keep_extended_attributes(original: &File, replacement: &File) -> io::Result<bool> {
    Ok(interchangeable(
        &extended_attributes(original)?,
        &extended_attributes(replacement)?,
    ))
}

// The kernel labels every file on SELinux systems, so a matching label is fine.
// An extra attribute matters too: an inherited ACL can grant new access.
fn interchangeable(original: &Attributes, replacement: &Attributes) -> bool {
    original == replacement
}

fn extended_attributes(file: &File) -> io::Result<Attributes> {
    let fd = file.as_raw_fd();
    // SAFETY: the pointer and length describe a live, writable buffer.
    let list =
        read_attribute(|buf| unsafe { libc::flistxattr(fd, buf.as_mut_ptr().cast(), buf.len()) });
    let names = match list {
        Err(e) if e.raw_os_error() == Some(libc::EOPNOTSUPP) => return Ok(Attributes::new()),
        list => list?,
    };
    let mut attributes = Attributes::new();
    for name in names.split_inclusive(|&b| b == 0) {
        let name = CStr::from_bytes_with_nul(name).map_err(io::Error::other)?;
        // SAFETY: the name is NUL-terminated and the buffer is live and writable.
        let value = read_attribute(|buf| unsafe {
            libc::fgetxattr(fd, name.as_ptr(), buf.as_mut_ptr().cast(), buf.len())
        });
        match value {
            Ok(value) => drop(attributes.insert(name.to_owned(), value)),
            // Removed after listing.
            Err(e) if e.raw_os_error() == Some(libc::ENODATA) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(attributes)
}

fn read_attribute(read: impl FnOnce(&mut [u8]) -> isize) -> io::Result<Vec<u8>> {
    // Linux limits a name list or a value to 64 KiB. A buffer of that size
    // cannot become too small between a size query and the read.
    let mut buf = vec![0; 64 * 1024];
    let size = usize::try_from(read(&mut buf)).map_err(|_| io::Error::last_os_error())?;
    buf.truncate(size);
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacement_requires_identical_extended_attributes() {
        let attributes = |pairs: &[(&CStr, &str)]| -> Attributes {
            pairs
                .iter()
                .map(|&(name, value)| (name.to_owned(), value.into()))
                .collect()
        };
        let plain = attributes(&[]);
        let label = (c"security.selinux", "user_home_t");
        let labeled = attributes(&[label]);
        assert!(interchangeable(&plain, &plain));
        assert!(interchangeable(&labeled, &attributes(&[label])));
        let relabeled = attributes(&[(c"security.selinux", "etc_t")]);
        assert!(!interchangeable(&labeled, &relabeled));
        for name in [
            c"security.capability",
            c"system.posix_acl_access",
            c"user.review",
        ] {
            let special = attributes(&[label, (name, "value")]);
            assert!(!interchangeable(&special, &labeled), "lost {name:?}");
            assert!(!interchangeable(&labeled, &special), "gained {name:?}");
        }
    }
}
