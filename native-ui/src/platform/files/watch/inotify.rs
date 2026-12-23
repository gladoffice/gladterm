//! One nonblocking inotify stream for all watched directories.
use super::Changes;
use async_io::Async;
use inotify::{EventMask, Inotify, WatchDescriptor, WatchMask};
use std::{
    collections::{HashMap, HashSet},
    io,
    os::fd::{AsFd, OwnedFd},
    path::{Path, PathBuf},
};

pub(super) struct Group {
    source: Inotify,
    ready: Async<OwnedFd>,
    paths: HashMap<WatchDescriptor, PathBuf>,
    // Subscribed directories that were deleted or moved. A moved one keeps its
    // watch until another directory takes its place.
    lost: HashSet<PathBuf>,
}

impl Group {
    pub(super) fn new() -> io::Result<Self> {
        let source = Inotify::init()?;
        Ok(Self {
            ready: Async::new(source.as_fd().try_clone_to_owned()?)?,
            source,
            paths: HashMap::new(),
            lost: HashSet::new(),
        })
    }

    /// Wait for at least one event and collect what has arrived.
    pub(super) async fn changed(&mut self, changes: &mut Changes) -> io::Result<()> {
        loop {
            match self.drain(changes) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => self.ready.readable().await?,
                result => return result,
            }
        }
    }

    // Register before requesting the initial listing, so a change during
    // enumeration always has a corresponding follow-up scan.
    pub(super) fn update(&mut self, paths: HashSet<PathBuf>) -> Changes {
        let mut watches = self.source.watches();
        self.lost.retain(|path| paths.contains(path));
        let mut changes = Changes {
            subscription: true,
            directories: paths,
            ..Default::default()
        };
        self.paths.retain(|wd, path| {
            if changes.directories.remove(path) {
                true
            } else {
                let _ = watches.remove(wd.clone());
                false
            }
        });
        for path in &changes.directories {
            self.add(path);
        }
        changes
    }

    fn add(&mut self, path: &Path) -> bool {
        let mask = WatchMask::CREATE
            | WatchMask::DELETE
            | WatchMask::MOVED_FROM
            | WatchMask::MOVED_TO
            | WatchMask::DELETE_SELF
            | WatchMask::MOVE_SELF
            | WatchMask::CLOSE_WRITE
            | WatchMask::ATTRIB
            | WatchMask::ONLYDIR
            | WatchMask::DONT_FOLLOW;
        let mut watches = self.source.watches();
        let Ok(added) = watches.add(path, mask) else {
            self.lost.insert(path.to_owned());
            return false;
        };
        self.paths.retain(|wd, old| {
            let keep = *wd == added || old.as_path() != path;
            if !keep {
                let _ = watches.remove(wd.clone());
            }
            keep
        });
        self.paths.insert(added, path.to_owned());
        true
    }

    // Call once the events have settled. Watch a directory that took the place
    // of a lost one, and report it because its entries were not observed. A file
    // whose old name exists again was moved aside as a backup, not renamed.
    pub(super) fn finish(&mut self, changes: &mut Changes) {
        for path in std::mem::take(&mut self.lost) {
            if self.add(&path) {
                changes.directories.insert(path);
            }
        }
        changes.renamed.retain(|(from, to)| {
            from.symlink_metadata().is_err() || to.symlink_metadata().is_ok_and(|m| m.is_dir())
        });
    }

    pub(super) fn drain(&mut self, changes: &mut Changes) -> io::Result<()> {
        let mut buffer = [0; 16384];
        // Yield regularly even while another program is generating files.
        for i in 0..32 {
            let events = match self.source.read_events(&mut buffer) {
                Err(error) if i > 0 && error.kind() == io::ErrorKind::WouldBlock => break,
                other => other?,
            };
            for event in events {
                if event.mask.contains(EventMask::Q_OVERFLOW) {
                    changes.directories.extend(self.paths.values().cloned());
                    continue;
                }
                if event.mask.contains(EventMask::IGNORED) {
                    self.lost.extend(self.paths.remove(&event.wd));
                    continue;
                }
                let Some(path) = self.paths.get(&event.wd) else {
                    continue;
                };
                if let Some(name) = event.name {
                    if event
                        .mask
                        .intersects(EventMask::ATTRIB | EventMask::CLOSE_WRITE)
                    {
                        changes.metadata.insert(path.join(name));
                        continue;
                    }
                    if event.mask.contains(EventMask::MOVED_FROM) {
                        changes.moved.insert(event.cookie.into(), path.join(name));
                    } else if event.mask.contains(EventMask::MOVED_TO)
                        && let Some(from) = changes.moved.remove(&event.cookie.into())
                    {
                        changes.renamed.push((from, path.join(name)));
                    }
                }
                if event.mask.contains(EventMask::MOVE_SELF) {
                    let below = self.paths.values().filter(|dir| dir.starts_with(path));
                    self.lost.extend(below.cloned());
                }
                changes.directories.insert(path.clone());
            }
        }
        Ok(())
    }
}

#[test]
fn watch_tracks_expanded_directories_and_forgets_collapsed_ones() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let child = root.join("child");
    std::fs::create_dir(&child).unwrap();
    let mut group = Group::new().unwrap();
    let both = HashSet::from([root.to_owned(), child.clone()]);
    assert_eq!(group.update(both.clone()).directories, both);
    let from = child.join("input");
    let to = root.join("output");
    std::fs::write(&from, "text").unwrap();
    std::fs::rename(&from, &to).unwrap();
    let mut changed = Changes::default();
    group.drain(&mut changed).unwrap();
    assert_eq!(changed.directories, both);
    assert!(changed.metadata.contains(&from));
    assert_eq!(changed.renamed, [(from.clone(), to)]);
    let fewer = group.update(HashSet::from([root.to_owned()]));
    assert!(fewer.directories.is_empty());
    std::fs::write(&from, "ignored").unwrap();
    std::fs::write(root.join("visible"), "text").unwrap();
    let mut changed = Changes::default();
    group.drain(&mut changed).unwrap();
    assert_eq!(changed.directories, HashSet::from([root.to_owned()]));
    assert!(!changed.metadata.contains(&from));
}

#[cfg(test)]
fn watching(paths: &[&Path]) -> Group {
    let mut group = Group::new().unwrap();
    group.update(paths.iter().map(|&path| path.to_owned()).collect());
    group
}

#[cfg(test)]
fn settled(group: &mut Group) -> Changes {
    let mut changes = Changes::default();
    group.drain(&mut changes).unwrap();
    group.finish(&mut changes);
    changes
}

#[test]
fn a_backup_made_while_saving_is_not_a_rename() {
    use std::fs::{create_dir, remove_file, rename, write};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut group = watching(&[root]);
    let [file, backup, temporary] = ["a", "a~", "tmp"].map(|name| root.join(name));
    write(&file, "old").unwrap();

    // Vim writes a new file and then deletes the backup.
    rename(&file, &backup).unwrap();
    write(&file, "new").unwrap();
    remove_file(&backup).unwrap();
    let changes = settled(&mut group);
    assert!(changes.renamed.is_empty());
    assert!(changes.directories.contains(root));

    // sed -i.bak keeps the backup and moves the new file into place.
    write(&temporary, "newer").unwrap();
    rename(&file, &backup).unwrap();
    rename(&temporary, &file).unwrap();
    assert_eq!(settled(&mut group).renamed, [(temporary, file.clone())]);

    // Follow real renames, even if a new folder takes the old name.
    let moved = root.join("b");
    rename(&file, &moved).unwrap();
    assert_eq!(settled(&mut group).renamed, [(file, moved)]);
    let [folder, renamed] = ["src", "lib"].map(|name| root.join(name));
    create_dir(&folder).unwrap();
    rename(&folder, &renamed).unwrap();
    create_dir(&folder).unwrap();
    assert_eq!(settled(&mut group).renamed, [(folder, renamed)]);
}

#[test]
fn a_directory_that_was_replaced_is_watched_again() {
    use std::fs::{create_dir, create_dir_all, remove_dir_all, rename, write};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    let child = root.join("child");
    let nested = child.join("nested");
    create_dir_all(&nested).unwrap();
    let mut group = watching(&[&root, &child, &nested]);
    for moved in [false, true] {
        if moved {
            rename(&child, dir.path().join("elsewhere")).unwrap();
        } else {
            remove_dir_all(&child).unwrap();
        }
        create_dir(&child).unwrap();
        assert!(settled(&mut group).directories.contains(&child));
        create_dir(&nested).unwrap();
        assert!(settled(&mut group).directories.contains(&nested));
        write(child.join("file"), "").unwrap();
        write(nested.join("file"), "").unwrap();
        let changes = settled(&mut group);
        assert_eq!(
            changes.directories,
            HashSet::from([child.clone(), nested.clone()])
        );
    }
    write(dir.path().join("elsewhere/file"), "").unwrap();
    let mut changes = Changes::default();
    let error = group.drain(&mut changes).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
}
