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
    time::Duration,
};
use system::Group;

#[derive(Default)]
pub struct Changes {
    pub subscription: bool,
    pub directories: HashSet<PathBuf>,
    pub metadata: HashSet<PathBuf>,
    pub renamed: Vec<(PathBuf, PathBuf)>,
    // The reader can wake between the two halves of a rename. Keep unpaired
    // ones across reads until the debounce interval ends.
    moved: HashMap<u64, PathBuf>,
}

pub async fn monitor(
    subscriptions: async_channel::Receiver<HashSet<PathBuf>>,
    updates: async_channel::Sender<Changes>,
) -> io::Result<()> {
    let mut group = Group::new()?;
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
            }
        }
        if updates.send(changes).await.is_err() {
            return Ok(());
        }
    }
}
