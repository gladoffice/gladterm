//! Changes in the expanded directories of a Files pane.
#[cfg_attr(target_os = "macos", path = "watch/fsevents.rs")]
#[cfg_attr(target_os = "linux", path = "watch/inotify.rs")]
#[cfg_attr(windows, path = "watch/windows.rs")]
mod system;
use async_io::Timer;
use futures_lite::future;
use std::{
    collections::{HashMap, HashSet},
    io,
    path::PathBuf,
    sync::Once,
    time::Duration,
};
use system::Group;

#[derive(Default)]
pub struct Changes {
    pub subscription: bool,
    pub directories: HashSet<PathBuf>,
    pub metadata: HashSet<PathBuf>,
    pub renamed: Vec<(PathBuf, PathBuf)>,
    /// Whether each of them is a folder. Nobody looks where a link leads.
    pub folders: Vec<Option<bool>>,
    // The reader can wake between the two halves of a rename. Keep unpaired
    // ones across reads until the debounce interval ends.
    moved: HashMap<u64, PathBuf>,
}

/// Later renames can have moved an entry on.
fn folders(renamed: &[(PathBuf, PathBuf)]) -> Vec<Option<bool>> {
    let kind = |(i, (_, to)): (usize, &(PathBuf, PathBuf))| {
        let later = renamed[i + 1..].iter();
        let now = later.fold(to.clone(), |now, (from, to)| match now.strip_prefix(from) {
            Ok(rest) if rest.as_os_str().is_empty() => to.clone(),
            Ok(rest) => to.join(rest),
            Err(_) => now,
        });
        let info = now.symlink_metadata().ok();
        let info = info.filter(|info| !info.is_symlink());
        info.map(|info| info.is_dir())
    };
    renamed.iter().enumerate().map(kind).collect()
}

#[test]
fn the_kind_is_that_of_the_entry_after_all_renames() {
    let temp = tempfile::tempdir().unwrap();
    let [a, b, c, d, e] = ["a", "b", "c", "d", "e"].map(|name| temp.path().join(name));
    std::fs::write(&c, "").unwrap();
    std::fs::create_dir(&e).unwrap();
    let renamed = [(a.clone(), b.clone()), (d, e), (b, c), (a.clone(), a)];
    let expected = [Some(false), Some(true), Some(false), None];
    assert_eq!(folders(&renamed), expected);
}

pub async fn monitor(
    subscriptions: async_channel::Receiver<HashSet<PathBuf>>,
    updates: async_channel::Sender<Changes>,
) -> io::Result<()> {
    watch(Group::new(), subscriptions, updates).await
}

async fn watch(
    group: io::Result<Group>,
    subscriptions: async_channel::Receiver<HashSet<PathBuf>>,
    updates: async_channel::Sender<Changes>,
) -> io::Result<()> {
    let mut group = match group {
        Ok(group) => group,
        // Linux limits how many watches a user has. Each folder is still read
        // when a pane starts to show it.
        Err(error) => {
            static TOLD: Once = Once::new();
            TOLD.call_once(|| eprintln!("Folders do not follow changes. {error}"));
            let mut known = HashSet::new();
            while let Ok(paths) = subscriptions.recv().await {
                let changes = Changes {
                    subscription: true,
                    directories: paths.difference(&known).cloned().collect(),
                    ..Default::default()
                };
                known = paths;
                if updates.send(changes).await.is_err() {
                    break;
                }
            }
            return Ok(());
        }
    };
    loop {
        let mut changes = Changes::default();
        let event = future::or(async { Ok(Some(subscriptions.recv().await)) }, async {
            group.changed(&mut changes).await.map(|()| None)
        })
        .await?;
        match event {
            Some(Ok(paths)) => changes = group.update(paths),
            Some(Err(_)) => return Ok(()),
            None => {
                // An editor may move a file aside just before writing the new one.
                // Give the latest rename time to settle, up to a limit.
                for _ in 0..5 {
                    Timer::after(Duration::from_millis(100)).await;
                    let renamed = changes.renamed.len();
                    if let Err(e) = group.drain(&mut changes)
                        && e.kind() != io::ErrorKind::WouldBlock
                    {
                        return Err(e);
                    }
                    if changes.renamed.len() == renamed {
                        break;
                    }
                }
                group.finish(&mut changes);
                changes.folders = folders(&changes.renamed);
            }
        }
        if updates.send(changes).await.is_err() {
            return Ok(());
        }
    }
}

#[test]
fn without_a_watch_each_new_folder_is_still_read_once() {
    let (paths, subscriptions) = async_channel::unbounded();
    let (updates, changes) = async_channel::unbounded();
    let [a, b] = ["a", "b"].map(PathBuf::from);
    for folders in [vec![&a], vec![&a, &b], vec![&b], vec![&a]] {
        let folders = folders.into_iter().cloned().collect();
        paths.try_send(folders).unwrap();
    }
    drop(paths);
    let exhausted = Err(io::ErrorKind::QuotaExceeded.into());
    future::block_on(watch(exhausted, subscriptions, updates)).unwrap();
    for expected in [vec![&a], vec![&b], vec![], vec![&a]] {
        let change = changes.try_recv().unwrap();
        assert!(change.subscription);
        assert_eq!(change.directories.iter().collect::<Vec<_>>(), expected);
    }
}
