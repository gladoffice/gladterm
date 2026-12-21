//! One nonblocking inotify stream for the expanded directories of a Files pane.
use async_io::{Async, Timer};
use futures_lite::future;
use inotify::{EventMask, Inotify, WatchDescriptor, WatchMask};
use std::{
    collections::{HashMap, HashSet},
    io,
    os::fd::AsFd,
    path::PathBuf,
    time::Duration,
};

#[derive(Default)]
pub struct Changes {
    pub subscription: bool,
    pub directories: HashSet<PathBuf>,
    pub metadata: HashSet<PathBuf>,
    pub renamed: Vec<(PathBuf, PathBuf)>,
    // inotify can wake the reader between MOVED_FROM and MOVED_TO. Keep
    // unpaired cookies across reads until the debounce interval ends.
    moved: HashMap<u32, PathBuf>,
}

struct Group {
    source: Inotify,
    paths: HashMap<WatchDescriptor, PathBuf>,
}

impl Group {
    // Register before requesting the initial listing, so a change during
    // enumeration always has a corresponding follow-up scan.
    fn update(&mut self, paths: HashSet<PathBuf>) -> Changes {
        let mut watches = self.source.watches();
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
        for path in &changes.directories {
            if let Ok(wd) = watches.add(path, mask) {
                self.paths.insert(wd, path.clone());
            }
        }
        changes
    }

    fn drain(&mut self, changes: &mut Changes) -> io::Result<()> {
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
                    self.paths.remove(&event.wd);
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
                        changes.moved.insert(event.cookie, path.join(name));
                    } else if event.mask.contains(EventMask::MOVED_TO)
                        && let Some(from) = changes.moved.remove(&event.cookie)
                    {
                        changes.renamed.push((from, path.join(name)));
                    }
                }
                changes.directories.insert(path.clone());
            }
        }
        Ok(())
    }
}

pub async fn monitor(
    subscriptions: async_channel::Receiver<HashSet<PathBuf>>,
    updates: async_channel::Sender<Changes>,
) -> io::Result<()> {
    let source = Inotify::init()?;
    let fd = Async::new(source.as_fd().try_clone_to_owned()?)?;
    let mut group = Group {
        source,
        paths: HashMap::new(),
    };
    loop {
        let mut changes = Changes::default();
        let event = future::or(async { Ok(Some(subscriptions.recv().await)) }, async {
            fd.read_with(|_| group.drain(&mut changes))
                .await
                .map(|()| None)
        })
        .await?;
        match event {
            Some(Ok(paths)) => changes = group.update(paths),
            Some(Err(_)) => return Ok(()),
            None => {
                Timer::after(Duration::from_millis(100)).await;
                if let Err(e) = group.drain(&mut changes)
                    && e.kind() != io::ErrorKind::WouldBlock
                {
                    return Err(e);
                }
            }
        }
        if updates.send(changes).await.is_err() {
            return Ok(());
        }
    }
}

#[test]
fn watch_tracks_expanded_directories_and_forgets_collapsed_ones() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let child = root.join("child");
    std::fs::create_dir(&child).unwrap();
    let mut group = Group {
        source: Inotify::init().unwrap(),
        paths: HashMap::new(),
    };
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
