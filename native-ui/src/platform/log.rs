//! Track an opened log by file identity. Notifications only wake the reader.
//! Each batch and its revision refer to the same prefix of the file.
use anyhow::{Context as _, Result, ensure};
use async_io::Async;
use futures_lite::io::AsyncReadExt;
use inotify::{Inotify, WatchMask};
use std::{
    fs::{File, Metadata},
    io::Read,
    os::{
        fd::{AsRawFd, OwnedFd},
        unix::fs::MetadataExt,
    },
    path::Path,
};

// Review closes the event watcher. An approval can reach the local log
// before the PTY redraws, so confirmation also checks the reviewed file.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Revision {
    device: u64,
    inode: u64,
    bytes: u64,
    changed: (i64, i64),
}

impl Revision {
    fn new(info: &Metadata) -> Self {
        Self {
            device: info.dev(),
            inode: info.ino(),
            bytes: info.len(),
            changed: (info.ctime(), info.ctime_nsec()),
        }
    }

    pub fn matches(self, path: &Path) -> bool {
        path.symlink_metadata()
            .is_ok_and(|info| Self::new(&info) == self)
    }
}

pub struct LogFile<'a> {
    path: &'a Path,
    file: File,
    watcher: Async<File>,
    bytes: u64,
}

impl<'a> LogFile<'a> {
    pub fn open(path: &'a Path) -> Result<Self> {
        let file = super::files::open_no_follow(path)
            .context("Check the local --events file and reopen Reader")?;
        ensure!(
            file.metadata()?.is_file(),
            "Use a regular JSONL file with --events."
        );
        let watch = Inotify::init()?;
        // Bind to the opened inode before the initial read, even if a
        // writer is already appending. The path must keep naming it.
        watch.watches().add(
            format!("/proc/self/fd/{}", file.as_raw_fd()),
            WatchMask::MODIFY | WatchMask::ATTRIB | WatchMask::MOVE_SELF | WatchMask::DELETE_SELF,
        )?;
        let watcher = Async::new(File::from(OwnedFd::from(watch)))?;
        Ok(Self {
            path,
            file,
            watcher,
            bytes: 0,
        })
    }

    pub fn append_to(&mut self, data: &mut Vec<u8>) -> Result<Revision> {
        const LIMIT: u64 = 1024 * 1024;
        let current = self
            .path
            .symlink_metadata()
            .context("Event log missing. Check Terminal.")?;
        let opened = self.file.metadata()?;
        ensure!(
            current.dev() == opened.dev()
                && current.ino() == opened.ino()
                && opened.len() >= self.bytes,
            "Event log changed or truncated. Check its source before reopening."
        );
        ensure!(
            opened.len() <= LIMIT,
            "Event log exceeds 1 MiB. Continue in Terminal or attach a shorter log."
        );
        // Read exactly the prefix described by this metadata. A concurrent
        // append belongs to the next notification, not this document.
        let n = Read::by_ref(&mut self.file)
            .take(opened.len() - self.bytes)
            .read_to_end(data)?;
        self.bytes += n as u64;
        ensure!(
            self.bytes == opened.len(),
            "Event log truncated while reading. Check Terminal."
        );
        Ok(Revision::new(&opened))
    }

    pub async fn changed(&mut self) -> Result<()> {
        let mut notifications = [0u8; 4096];
        self.watcher.read(&mut notifications).await?;
        Ok(())
    }
}
