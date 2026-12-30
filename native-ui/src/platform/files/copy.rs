use super::system;
use std::{
    fs::{self, File, Metadata},
    io::{self, Read},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt, symlink},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

// Check for a cancel between chunks. io::copy still uses copy_file_range.
const CHUNK: u64 = 4 * 1024 * 1024;

/// Publish the whole copy at once, even when another process creates the
/// destination during a long paste. A failed or canceled copy leaves nothing.
/// Returns the last file whose copy may differ. One live log must not keep a
/// project from being copied.
pub fn copy_into(
    source: &Path,
    destination: &Path,
    canceled: &AtomicBool,
) -> io::Result<Option<super::Flaw>> {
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
    let slow = super::slow(&location(&directory, destination));
    let mut notes = Notes::default();
    copy_entry(source, &staged, canceled, slow, &mut notes)?;
    super::rename_new(&staged, destination)?;
    // Moving or removing the staged folders needs their write permission.
    for (folder, original, mode) in notes.protected {
        // Some filesystems cannot store it. The contents matter more. Another
        // program can already have replaced the folder.
        let _ = folder
            .strip_prefix(&staged)
            .map_err(io::Error::other)
            .and_then(|inside| super::open_no_follow(&destination.join(inside)))
            .and_then(|folder| {
                let found = folder.metadata()?;
                if (found.dev(), found.ino()) == original {
                    folder.set_permissions(fs::Permissions::from_mode(mode))?;
                }
                Ok(())
            });
    }
    Ok(notes.flaw)
}

#[derive(Default)]
struct Notes {
    flaw: Option<super::Flaw>,
    /// Staged folders whose owner may not write or read, with their numbers and
    /// their own mode. Inner folders come first.
    protected: Vec<(PathBuf, (u64, u64), u32)>,
}

fn check(canceled: &AtomicBool) -> io::Result<()> {
    if canceled.load(Ordering::Relaxed) {
        return Err(io::ErrorKind::Interrupted.into());
    }
    Ok(())
}

/// Copy what the file had at the start. A log can grow faster than its copy.
/// Files of the system report no length, so read those to the end. An empty log
/// that grows has a length after the first chunk.
fn copy_contents(
    file: &File,
    length: u64,
    output: &mut File,
    canceled: &AtomicBool,
) -> io::Result<()> {
    let mut input = file.take(if length == 0 { u64::MAX } else { length });
    while io::copy(&mut input.by_ref().take(CHUNK), output)? > 0 {
        check(canceled)?;
        if length == 0 && file.metadata()?.len() > 0 {
            break;
        }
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
    notes: &mut Notes,
) -> io::Result<()> {
    check(canceled)?;
    // Read through the pinned entry even if the source name is replaced.
    let entry = system::pin_entry(source)?;
    let metadata = entry.metadata()?;
    let mode = metadata.permissions().mode() & 0o777;
    if metadata.is_file() {
        let input = super::reopen(&entry)?;
        let before = input.metadata()?;
        // macOS stores no extended attributes in a read-only file.
        let protected = cfg!(target_os = "macos") && mode & 0o200 == 0;
        let mut output = File::options()
            .write(true)
            .create_new(true)
            .mode(if protected { mode | 0o200 } else { mode })
            .open(destination)?;
        copy_contents(&input, before.len(), &mut output, canceled)?;
        #[cfg(target_os = "macos")]
        if !matches!(system::copy_extended_attributes(&input, &output), Ok(true)) {
            notes.flaw = super::flaw(source, super::LOST_TAGS);
        }
        confirm(&output, slow)?;
        if written_since(&input, &before)? {
            notes.flaw = super::flaw(source, super::CHANGED);
        }
        if protected {
            let mode = mode & output.metadata()?.permissions().mode();
            output.set_permissions(fs::Permissions::from_mode(mode))?;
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
            copy_entry(&child.path(), &target, canceled, slow, notes)?;
        }
        let copy = File::open(destination)?;
        #[cfg(target_os = "macos")]
        if !matches!(system::copy_extended_attributes(&entry, &copy), Ok(true)) {
            notes.flaw = super::flaw(source, super::LOST_TAGS);
        }
        keep_modified(&copy, &metadata);
        if mode & 0o700 != 0o700 {
            let made = copy.metadata()?;
            let mode = mode & made.permissions().mode();
            let id = (made.dev(), made.ino());
            notes.protected.push((destination.to_owned(), id, mode));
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
    use std::{
        io::Write as _,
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
        let input = File::open(&source)?;
        assert!(copy_contents(&input, 3 * CHUNK, &mut output, &canceled).is_err());
        assert_eq!(output.metadata()?.len(), CHUNK);
        copy_contents(&File::open(&source)?, 3 * CHUNK, &mut output, &RUN)?;
        assert_eq!(output.metadata()?.len(), 4 * CHUNK);
        Ok(())
    }

    #[test]
    fn a_growing_file_is_copied_up_to_its_first_length() -> io::Result<()> {
        let mut source = tempfile::NamedTempFile::new()?;
        source.write_all(b"one two")?;
        let mut output = tempfile::tempfile()?;
        // Two more lines came after the length was read.
        copy_contents(&source.reopen()?, 3, &mut output, &RUN)?;
        assert_eq!(output.metadata()?.len(), 3);
        // It was empty at the start.
        source.as_file().set_len(3 * CHUNK)?;
        let mut output = tempfile::tempfile()?;
        copy_contents(&source.reopen()?, 0, &mut output, &RUN)?;
        assert_eq!(output.metadata()?.len(), CHUNK);
        #[cfg(target_os = "linux")]
        {
            let status = File::open("/proc/self/status")?;
            assert_eq!(status.metadata()?.len(), 0);
            let mut output = tempfile::tempfile()?;
            copy_contents(&status, 0, &mut output, &RUN)?;
            assert!(output.metadata()?.len() > 100);
        }
        Ok(())
    }

    #[test]
    fn read_only_folders_stay_read_only() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let (source, target) = (root.path().join("source"), root.path().join("target"));
        let mode = |path: &Path, mode| fs::set_permissions(path, fs::Permissions::from_mode(mode));
        fs::create_dir_all(source.join("inner"))?;
        fs::write(source.join("inner/notes"), b"text")?;
        mode(&source.join("inner"), 0o500)?;
        mode(&source, 0o555)?;
        let copied = copy_into(&source, &target, &RUN);
        // A failed copy must still be able to clean up.
        let taken = copy_into(&source, &target, &RUN);
        let found = [&target, &target.join("inner")].map(|path| {
            let info = path
                .metadata()
                .map(|info| info.permissions().mode() & 0o777);
            info.unwrap_or_default()
        });
        for path in [&source, &target] {
            let _ = mode(path, 0o755);
            let _ = mode(&path.join("inner"), 0o755);
        }
        copied?;
        assert_eq!(taken.unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(found, [0o555, 0o500]);
        assert_eq!(fs::read(target.join("inner/notes"))?, b"text");
        assert_eq!(root.path().read_dir()?.count(), 2);
        Ok(())
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn copies_keep_tags_and_resource_forks() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let (source, target) = (root.path().join("source"), root.path().join("target"));
        fs::create_dir(&source)?;
        let file = source.join("notes");
        fs::write(&file, b"text")?;
        // Hexadecimal, since both are binary data.
        let kept = [
            (c"com.apple.metadata:_kMDItemUserTags", "62706C697374"),
            (c"com.apple.ResourceFork", "0000010000000100"),
            (c"user.review", "6B657074"),
        ];
        for (name, value) in kept {
            let set = std::process::Command::new("/usr/bin/xattr")
                .args(["-wx", name.to_str().unwrap(), value])
                .arg(&file)
                .status()?;
            assert!(set.success());
        }
        let tag = kept[0].0;
        let set = std::process::Command::new("/usr/bin/xattr")
            .args(["-w", tag.to_str().unwrap(), "folder"])
            .arg(&source)
            .status()?;
        assert!(set.success());
        fs::set_permissions(&file, fs::Permissions::from_mode(0o444))?;
        assert_eq!(copy_into(&source, &target, &RUN)?, None);
        let attribute = |path: &Path, name| super::super::attribute(path, name).unwrap();
        for (name, _) in kept {
            let copied = attribute(&target.join("notes"), name);
            assert_eq!(copied, attribute(&file, name), "{name:?}");
        }
        assert_eq!(attribute(&target, tag), b"folder");
        let mode = target.join("notes").metadata()?.permissions().mode();
        assert_eq!(mode & 0o777, 0o444);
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
