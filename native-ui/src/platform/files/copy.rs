use std::{
    fs::{self, File},
    io,
    os::{
        fd::AsRawFd,
        unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt, symlink},
    },
    path::{Path, PathBuf},
};

/// Publish the whole copy at once, even when another process creates the
/// destination during a long paste.
pub fn copy_into(source: &Path, destination: &Path) -> io::Result<()> {
    let staging = tempfile::Builder::new()
        .prefix(".gladterm-copy-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(destination.parent().unwrap())?;
    let directory = File::options()
        .read(true)
        .custom_flags(libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(staging.path())?;
    let staged = PathBuf::from(format!("/proc/self/fd/{}/item", directory.as_raw_fd()));
    copy_entry(source, &staged)?;
    super::rename_new(&staged, destination)
}

fn copy_entry(source: &Path, destination: &Path) -> io::Result<()> {
    // O_PATH pins the entry without opening a device or waiting on a FIFO.
    // Read through the pinned descriptor even if the source name is replaced.
    let entry = File::options()
        .read(true)
        .custom_flags(libc::O_PATH | libc::O_NOFOLLOW)
        .open(source)?;
    let metadata = entry.metadata()?;
    let pinned = PathBuf::from(format!("/proc/self/fd/{}", entry.as_raw_fd()));
    let mode = metadata.permissions().mode() & 0o777;
    if metadata.is_file() {
        let mut input = File::open(pinned)?;
        let mut output = File::options()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(destination)?;
        io::copy(&mut input, &mut output)?;
    } else if metadata.is_dir() {
        // Keep the new directory writable for both population and cleanup.
        fs::DirBuilder::new()
            .mode(mode | 0o700)
            .create(destination)?;
        for child in fs::read_dir(pinned)? {
            let child = child?;
            copy_entry(&child.path(), &destination.join(child.file_name()))?;
        }
    } else if metadata.is_symlink() {
        symlink(fs::read_link(source)?, destination)?;
    } else {
        return Err(io::ErrorKind::Unsupported.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    #[test]
    fn folder_copy_preserves_hidden_files_empty_directories_and_links() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("source");
        let target = root.path().join("target");
        fs::create_dir_all(source.join("nested/empty"))?;
        let script = source.join("nested/.script");
        fs::write(&script, b"original")?;
        fs::set_permissions(&script, fs::Permissions::from_mode(0o6700))?;
        symlink("..", source.join("nested/back"))?;
        symlink("missing", source.join("broken"))?;

        copy_into(&source, &target)?;
        fs::write(&script, b"edited")?;
        let copied = target.join("nested/.script");
        assert_eq!(fs::read(&copied)?, b"original");
        assert_eq!(copied.metadata()?.permissions().mode() & 0o7777, 0o700);
        assert!(target.join("nested/empty").is_dir());
        assert_eq!(fs::read_link(target.join("nested/back"))?, Path::new(".."));
        assert_eq!(fs::read_link(target.join("broken"))?, Path::new("missing"));
        Ok(())
    }

    #[test]
    fn collision_keeps_both_files_and_removes_staging() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("source");
        let target = root.path().join("target");
        fs::write(&source, b"new")?;
        fs::write(&target, b"existing")?;

        let error = copy_into(&source, &target).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&target)?, b"existing");
        assert_eq!(fs::read(&source)?, b"new");
        assert_eq!(root.path().read_dir()?.count(), 2);
        Ok(())
    }

    #[test]
    fn special_file_aborts_the_whole_paste() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("source");
        fs::create_dir(&source)?;
        fs::write(source.join("notes"), b"keep")?;
        let _socket = UnixListener::bind(source.join("socket"))?;

        let error = copy_into(&source, &root.path().join("target")).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Unsupported);
        assert_eq!(root.path().read_dir()?.count(), 1);
        assert_eq!(fs::read(source.join("notes"))?, b"keep");
        Ok(())
    }
}
