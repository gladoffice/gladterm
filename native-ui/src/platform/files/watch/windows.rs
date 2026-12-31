//! Changes below the top folders of a Files pane. Watching each folder by
//! itself would keep other programs from renaming the folders above it, so the
//! system reports whole trees and entries of other folders are dropped.
use super::Changes;
use async_io::os::windows::Waitable;
use std::{
    collections::HashSet,
    ffi::OsString,
    fs::File,
    io,
    os::windows::{
        ffi::OsStringExt,
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
};
use windows::Win32::{
    Foundation::{ERROR_IO_INCOMPLETE, HANDLE, STATUS_PENDING},
    Storage::FileSystem::*,
    System::{
        IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
        Threading::{CreateEventW, ResetEvent, SetEvent},
    },
};

pub(super) struct Group {
    /// Set when any request completes.
    ready: Waitable<OwnedHandle>,
    trees: Vec<Tree>,
    paths: HashSet<PathBuf>,
    // Top folders that cannot be watched now, for example deleted ones.
    lost: HashSet<PathBuf>,
}

struct Tree {
    root: PathBuf,
    directory: File,
    request: Box<Request>,
}

struct Request {
    state: OVERLAPPED,
    /// The records need an alignment of eight bytes.
    records: [u64; 8 * 1024],
}

// SAFETY: the kernel uses the memory of a request from any thread, and only the
// owner of the tree reads it after completion.
unsafe impl Send for Tree {}
// SAFETY: shared references give no access to a request.
unsafe impl Sync for Tree {}

fn event(ready: &Waitable<OwnedHandle>) -> HANDLE {
    HANDLE(ready.as_raw_handle())
}

impl Tree {
    fn new(root: &Path, event: HANDLE) -> io::Result<Self> {
        let directory = File::options()
            .access_mode(FILE_LIST_DIRECTORY.0)
            .custom_flags(
                (FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED | FILE_FLAG_OPEN_REPARSE_POINT)
                    .0,
            )
            .open(root)?;
        if !directory.metadata()?.is_dir() {
            return Err(io::ErrorKind::NotADirectory.into());
        }
        let mut tree = Self {
            root: root.to_owned(),
            directory,
            request: Box::new(Request {
                state: OVERLAPPED::default(),
                records: [0; 8 * 1024],
            }),
        };
        tree.request(event)?;
        Ok(tree)
    }

    fn handle(&self) -> HANDLE {
        HANDLE(self.directory.as_raw_handle())
    }

    /// Ask for the next changes. This may reset the event.
    fn request(&mut self, event: HANDLE) -> io::Result<()> {
        self.request.state = OVERLAPPED {
            hEvent: event,
            ..Default::default()
        };
        let filter = FILE_NOTIFY_CHANGE_FILE_NAME
            | FILE_NOTIFY_CHANGE_DIR_NAME
            | FILE_NOTIFY_CHANGE_ATTRIBUTES
            | FILE_NOTIFY_CHANGE_SIZE
            | FILE_NOTIFY_CHANGE_LAST_WRITE;
        let handle = self.handle();
        // SAFETY: the boxed request stays in its place until it completed. Drop
        // waits for that.
        let started = unsafe {
            ReadDirectoryChangesExW(
                handle,
                self.request.records.as_mut_ptr().cast(),
                size_of_val(&self.request.records) as u32,
                true,
                filter,
                None,
                Some(&mut self.request.state),
                None,
                ReadDirectoryNotifyExtendedInformation,
            )
        };
        if started.is_err() {
            // Drop must not wait for a request that never started.
            self.request.state.Internal = 0;
        }
        Ok(started?)
    }

    /// The size of the completed records, or None if nothing changed yet.
    fn completed(&self) -> io::Result<Option<usize>> {
        let mut size = 0;
        // SAFETY: the request belongs to this handle.
        match unsafe { GetOverlappedResult(self.handle(), &self.request.state, &mut size, false) } {
            Ok(()) => Ok(Some(size as usize)),
            Err(e) if e.code() == ERROR_IO_INCOMPLETE.to_hresult() => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn records(&self, size: usize) -> Vec<(FILE_ACTION, u64, PathBuf)> {
        let mut found = Vec::new();
        if size == 0 {
            return found;
        }
        let mut at = self.request.records.as_ptr().cast::<u8>();
        loop {
            // SAFETY: the system wrote a chain of records. Each offset leads to
            // the next and the last one is zero. Records start at multiples of
            // four only, so the fields are read without a reference.
            unsafe {
                let start = at.cast::<FILE_NOTIFY_EXTENDED_INFORMATION>();
                let length = (&raw const (*start).FileNameLength).read_unaligned();
                let name = std::slice::from_raw_parts(
                    (&raw const (*start).FileName).cast::<u16>(),
                    length as usize / 2,
                );
                found.push((
                    (&raw const (*start).Action).read_unaligned(),
                    (&raw const (*start).FileId).read_unaligned() as u64,
                    self.root.join(OsString::from_wide(name)),
                ));
                match (&raw const (*start).NextEntryOffset).read_unaligned() {
                    0 => return found,
                    next => at = at.add(next as usize),
                }
            }
        }
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        // SAFETY: the memory must stay until the system stops using it. The
        // event can belong to another request, so ask for the state itself.
        unsafe {
            let _ = CancelIoEx(self.handle(), Some(&self.request.state));
            while std::ptr::read_volatile(&self.request.state.Internal) == STATUS_PENDING.0 as usize
            {
                std::thread::yield_now();
            }
        }
    }
}

impl Group {
    pub(super) fn new() -> io::Result<Self> {
        // SAFETY: the new event belongs to the group.
        let event =
            unsafe { OwnedHandle::from_raw_handle(CreateEventW(None, true, false, None)?.0) };
        Ok(Self {
            ready: Waitable::new(event)?,
            trees: Vec::new(),
            paths: HashSet::new(),
            lost: HashSet::new(),
        })
    }

    /// Wait for at least one event and collect what has arrived.
    pub(super) async fn changed(&mut self, changes: &mut Changes) -> io::Result<()> {
        loop {
            match self.drain(changes) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => self.ready.ready().await?,
                result => return result,
            }
        }
    }

    // Register before requesting the initial listing, so a change during
    // enumeration always has a corresponding follow-up scan.
    pub(super) fn update(&mut self, paths: HashSet<PathBuf>) -> Changes {
        let added = paths.difference(&self.paths).cloned().collect();
        self.paths = paths;
        let tops: HashSet<_> = self
            .paths
            .iter()
            .filter(|path| {
                let mut above = path.ancestors().skip(1);
                !above.any(|folder| self.paths.contains(folder))
            })
            .cloned()
            .collect();
        self.trees.retain(|tree| tops.contains(&tree.root));
        self.lost.clear();
        for path in &tops {
            if !self.trees.iter().any(|tree| tree.root == *path) {
                self.add(path);
            }
        }
        Changes {
            subscription: true,
            directories: added,
            ..Default::default()
        }
    }

    fn add(&mut self, path: &Path) -> bool {
        match Tree::new(path, event(&self.ready)) {
            Ok(tree) => {
                self.trees.push(tree);
                true
            }
            Err(_) => {
                self.lost.insert(path.to_owned());
                false
            }
        }
    }

    // Call once the events have settled. Watch a folder that took the place of
    // a lost one, and report it because its entries were not observed. A file
    // whose old name exists again was moved aside as a backup, not renamed.
    pub(super) fn finish(&mut self, changes: &mut Changes) {
        for path in std::mem::take(&mut self.lost) {
            if self.add(&path) {
                changes.directories.extend(
                    self.paths
                        .iter()
                        .filter(|dir| dir.starts_with(&path))
                        .cloned(),
                );
            }
        }
        changes.renamed.retain(|(from, to)| {
            from.symlink_metadata().is_err() || to.symlink_metadata().is_ok_and(|m| m.is_dir())
        });
    }

    pub(super) fn drain(&mut self, changes: &mut Changes) -> io::Result<()> {
        // SAFETY: the event belongs to the group.
        unsafe { ResetEvent(event(&self.ready)) }?;
        let mut found = false;
        // A new request can reset the event of another one that completed
        // meanwhile, so ask all again. Yield while a program generates files.
        for _ in 0..32 {
            let mut quiet = true;
            let mut at = 0;
            while at < self.trees.len() {
                let tree = &mut self.trees[at];
                let size = match tree.completed() {
                    Ok(None) => {
                        at += 1;
                        continue;
                    }
                    Ok(Some(size)) => size,
                    Err(_) => {
                        self.lost.insert(self.trees.swap_remove(at).root.clone());
                        (quiet, found) = (false, true);
                        continue;
                    }
                };
                quiet = false;
                let records = tree.records(size);
                let lost = tree.request(event(&self.ready)).is_err();
                // Most changes in a tree are in folders that nobody watches.
                found |= lost || size == 0;
                if size == 0 {
                    // More changed than the buffer can hold.
                    let root = &self.trees[at].root;
                    let below = self.paths.iter().filter(|dir| dir.starts_with(root));
                    changes.directories.extend(below.cloned());
                }
                for (action, number, path) in records {
                    found |= self.note(action, number, path, changes);
                }
                if lost {
                    self.lost.insert(self.trees.swap_remove(at).root.clone());
                } else {
                    at += 1;
                }
            }
            if quiet {
                return if found {
                    Ok(())
                } else {
                    Err(io::ErrorKind::WouldBlock.into())
                };
            }
        }
        if !found {
            // Only other folders change, without a pause. Continue at once, because
            // a request can have reset the event of a completed one.
            // SAFETY: the event belongs to the group.
            unsafe { SetEvent(event(&self.ready)) }?;
            return Err(io::ErrorKind::WouldBlock.into());
        }
        Ok(())
    }

    /// Whether the change is in a watched folder.
    fn note(&self, action: FILE_ACTION, number: u64, path: PathBuf, changes: &mut Changes) -> bool {
        let Some(folder) = path.parent().filter(|dir| self.paths.contains(*dir)) else {
            // A move out of sight has no second half.
            return false;
        };
        if action == FILE_ACTION_MODIFIED {
            changes.metadata.insert(path);
            return true;
        }
        changes.directories.insert(folder.to_owned());
        if action == FILE_ACTION_REMOVED || action == FILE_ACTION_RENAMED_OLD_NAME {
            changes.moved.insert(number, path);
            return true;
        }
        // Another folder may have taken the place of an expanded one.
        let below = self.paths.iter().filter(|dir| dir.starts_with(&path));
        changes.directories.extend(below.cloned());
        if let Some(from) = changes.moved.remove(&number)
            && from != path
        {
            changes.renamed.push((from, path));
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        time::{Duration, Instant},
    };

    fn watching(paths: &[&Path]) -> Group {
        let mut group = Group::new().unwrap();
        group.update(paths.iter().map(|&path| path.to_owned()).collect());
        group
    }

    /// Collect until the changes contain what the test expects.
    fn until(group: &mut Group, expected: impl Fn(&Changes) -> bool) -> Changes {
        let mut changes = Changes::default();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) {
            let _ = group.drain(&mut changes);
            group.finish(&mut changes);
            if expected(&changes) {
                return changes;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("{:?} {:?}", changes.directories, changes.renamed);
    }

    #[test]
    fn expanded_folders_are_watched_and_others_are_not() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (child, other) = (root.join("child"), root.join("other"));
        fs::create_dir(&child).unwrap();
        fs::create_dir(&other).unwrap();
        let mut group = watching(&[root, &child]);
        assert_eq!(group.trees.len(), 1);
        fs::write(other.join("hidden"), "text").unwrap();
        let (from, to) = (child.join("input"), root.join("output"));
        fs::write(&from, "text").unwrap();
        fs::rename(&from, &to).unwrap();
        let changes = until(&mut group, |changes| !changes.renamed.is_empty());
        assert_eq!(changes.renamed, [(from, to)]);
        assert!(!changes.directories.contains(&other));
    }

    #[test]
    fn changes_in_other_folders_wake_nobody() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let other = root.join("other");
        fs::create_dir(&other).unwrap();
        let mut group = watching(&[root]);
        fs::write(other.join("hidden"), "text").unwrap();
        fs::write(other.join("hidden"), "more text").unwrap();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(1) {
            let mut changes = Changes::default();
            match group.drain(&mut changes) {
                Err(e) => assert_eq!(e.kind(), io::ErrorKind::WouldBlock),
                // The time of the folder itself changed, which is an entry of the root.
                Ok(()) => assert_eq!(changes.metadata, HashSet::from([other.clone()])),
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        fs::write(root.join("seen"), "text").unwrap();
        until(&mut group, |changes| changes.directories.contains(root));
    }

    #[test]
    fn the_folder_above_a_watched_one_can_be_renamed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (old, new) = (root.join("old"), root.join("new"));
        fs::create_dir_all(old.join("inner")).unwrap();
        let mut group = watching(&[root, &old, &old.join("inner")]);
        fs::rename(&old, &new).unwrap();
        until(&mut group, |changes| {
            changes.renamed == [(old.clone(), new.clone())]
        });
    }

    #[test]
    fn a_top_folder_that_was_replaced_is_watched_again() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        fs::create_dir(&root).unwrap();
        let mut group = watching(&[&root]);
        fs::remove_dir(&root).unwrap();
        fs::create_dir(&root).unwrap();
        until(&mut group, |changes| changes.directories.contains(&root));
        fs::write(root.join("file"), "text").unwrap();
        until(&mut group, |changes| {
            changes.metadata.contains(&root.join("file"))
        });
    }

    #[test]
    fn a_change_wakes_the_reader() {
        let dir = tempfile::tempdir().unwrap();
        let mut group = watching(&[dir.path()]);
        let path = dir.path().join("file");
        let writer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            fs::write(path, "text").unwrap();
        });
        let mut changes = Changes::default();
        async_io::block_on(group.changed(&mut changes)).unwrap();
        writer.join().unwrap();
        assert!(changes.directories.contains(dir.path()));
    }
}
