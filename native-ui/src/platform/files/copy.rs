use super::system;
use std::{
    ffi::OsString,
    fs::{self, File, Metadata},
    io::{self, Read},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt, symlink},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

// Check for a cancel between chunks. io::copy still uses copy_file_range.
const CHUNK: u64 = 4 * 1024 * 1024;

/// Publish the whole copy at once, even when another process creates the
/// destination during a long paste. A failed or canceled copy leaves nothing.
/// Returns the name of a file that another program wrote during the copy. One
/// live log must not keep a project from being copied.
pub fn copy_into(
    source: &Path,
    destination: &Path,
    canceled: &AtomicBool,
) -> io::Result<Option<OsString>> {
    let staging = tempfile::Builder::new()
        .prefix(".gladterm-copy-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(destination.parent().unwrap())?;
    let directory = system::pin_entry(staging.path())?;
    let inside = system::pinned_path(&directory)?;
    // Find out before a long copy whether this filesystem can publish it.
    let probe = inside.join("probe");
    if source.symlink_metadata()?.is_dir() {
        fs::create_dir(&probe)?;
    } else {
        File::create_new(&probe)?;
    }
    super::rename_new(&probe, &inside.join("probed"))?;
    let staged = inside.join("item");
    let mut changed = None;
    let slow = super::slow(&location(&directory, destination));
    copy_entry(source, &staged, canceled, slow, &mut changed)?;
    super::rename_new(&staged, destination)?;
    Ok(changed)
}

fn check(canceled: &AtomicBool) -> io::Result<()> {
    if canceled.load(Ordering::Relaxed) {
        return Err(io::ErrorKind::Interrupted.into());
    }
    Ok(())
}

fn copy_contents(input: &mut File, output: &mut File, canceled: &AtomicBool) -> io::Result<()> {
    while io::copy(&mut input.by_ref().take(CHUNK), output)? > 0 {
        check(canceled)?;
    }
    Ok(())
}

fn written_since(input: &File, before: &Metadata) -> io::Result<bool> {
    let after = input.metadata()?;
    Ok(after.len() != before.len() || after.modified()? != before.modified()?)
}

/// Where a copy is made. The pinned path of a destination hides its mount on
/// macOS, so ask the open folder beside it.
fn location(staging: &File, destination: &Path) -> PathBuf {
    system::real_path(staging).unwrap_or_else(|_| destination.to_owned())
}

/// A network drive can report a full disk or a lost connection only when the
/// data leaves this computer. Closing the file would hide that error.
fn confirm(copy: &File, slow: bool) -> io::Result<()> {
    if slow { super::sync(copy) } else { Ok(()) }
}

// Some filesystems cannot store a time. The contents still matter more.
fn keep_modified(copy: &File, original: &Metadata) {
    let _ = original.modified().and_then(|time| copy.set_modified(time));
}

fn copy_entry(
    source: &Path,
    destination: &Path,
    canceled: &AtomicBool,
    slow: bool,
    changed: &mut Option<OsString>,
) -> io::Result<()> {
    check(canceled)?;
    // Read through the pinned entry even if the source name is replaced.
    let entry = system::pin_entry(source)?;
    let metadata = entry.metadata()?;
    let mode = metadata.permissions().mode() & 0o777;
    if metadata.is_file() {
        let mut input = super::reopen(&entry)?;
        let before = input.metadata()?;
        let mut output = File::options()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(destination)?;
        copy_contents(&mut input, &mut output, canceled)?;
        confirm(&output, slow)?;
        if written_since(&input, &before)? {
            *changed = source.file_name().map(Into::into);
        }
        keep_modified(&output, &before);
    } else if metadata.is_dir() {
        // Keep the new directory writable for both population and cleanup.
        fs::DirBuilder::new()
            .mode(mode | 0o700)
            .create(destination)?;
        for child in fs::read_dir(system::pinned_path(&entry)?)? {
            let child = child?;
            let target = destination.join(child.file_name());
            copy_entry(&child.path(), &target, canceled, slow, changed)?;
        }
        keep_modified(&File::open(destination)?, &metadata);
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
    use std::{
        os::unix::net::UnixListener,
        time::{Duration, SystemTime},
    };

    static RUN: AtomicBool = AtomicBool::new(false);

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

        let old = SystemTime::UNIX_EPOCH + Duration::from_millis(1_500_000_000_250);
        for path in [&script, &source.join("nested"), &source] {
            File::open(path)?.set_modified(old)?;
        }

        assert_eq!(copy_into(&source, &target, &RUN)?, None);
        for path in ["nested/.script", "nested", ""] {
            assert_eq!(target.join(path).metadata()?.modified()?, old, "{path}");
        }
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

        let error = copy_into(&source, &target, &RUN).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&target)?, b"existing");
        assert_eq!(fs::read(&source)?, b"new");
        assert_eq!(root.path().read_dir()?.count(), 2);
        Ok(())
    }

    #[test]
    fn canceled_copy_stops_between_chunks_and_removes_staging() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("source");
        File::create_new(&source)?.set_len(3 * CHUNK)?;
        let canceled = AtomicBool::new(true);

        let error = copy_into(&source, &root.path().join("target"), &canceled).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
        assert_eq!(root.path().read_dir()?.count(), 1);

        let mut output = tempfile::tempfile()?;
        assert!(copy_contents(&mut File::open(&source)?, &mut output, &canceled).is_err());
        assert_eq!(output.metadata()?.len(), CHUNK);
        copy_contents(&mut File::open(&source)?, &mut output, &RUN)?;
        assert_eq!(output.metadata()?.len(), 4 * CHUNK);
        Ok(())
    }

    #[test]
    fn a_pinned_destination_shows_its_real_folder() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let staging = root.path().join("staging");
        fs::create_dir(&staging)?;
        let parent = system::pin_entry(root.path())?;
        let destination = system::pinned_path(&parent)?.join("copy");
        let directory = system::pin_entry(&staging)?;
        let found = location(&directory, &destination);
        assert_eq!(found, staging.canonicalize()?);
        Ok(())
    }

    #[test]
    fn a_failed_sync_fails_a_copy_only_on_a_slow_mount() -> io::Result<()> {
        // A pipe cannot be synchronized.
        let (_reader, writer) = io::pipe()?;
        let broken = File::from(std::os::fd::OwnedFd::from(writer));
        assert!(confirm(&broken, true).is_err());
        confirm(&broken, false)?;
        confirm(&tempfile::tempfile()?, true)
    }

    #[test]
    fn source_written_during_the_copy_is_detected() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("source");
        fs::write(&source, b"original")?;
        let input = File::open(&source)?;
        let before = input.metadata()?;
        assert!(!written_since(&input, &before)?);
        input.set_modified(before.modified()? + Duration::from_secs(1))?;
        assert!(written_since(&input, &before)?);
        fs::write(&source, b"original and more")?;
        input.set_modified(before.modified()?)?;
        assert!(written_since(&input, &before)?);
        Ok(())
    }

    #[test]
    fn special_file_aborts_the_whole_paste() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("source");
        fs::create_dir(&source)?;
        fs::write(source.join("notes"), b"keep")?;
        let _socket = UnixListener::bind(source.join("socket"))?;

        let error = copy_into(&source, &root.path().join("target"), &RUN).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Unsupported);
        assert_eq!(root.path().read_dir()?.count(), 1);
        assert_eq!(fs::read(source.join("notes"))?, b"keep");
        Ok(())
    }
}
