use async_io::Async;
use futures_lite::io::AsyncReadExt;
use inotify::{Inotify, WatchMask};
use std::{
    fs::File,
    io,
    os::fd::{AsRawFd, OwnedFd},
};

pub struct Watcher(Async<File>);

impl Watcher {
    pub fn new(file: &File) -> io::Result<Self> {
        let watch = Inotify::init()?;
        watch.watches().add(
            format!("/proc/self/fd/{}", file.as_raw_fd()),
            WatchMask::MODIFY | WatchMask::ATTRIB | WatchMask::MOVE_SELF | WatchMask::DELETE_SELF,
        )?;
        Ok(Self(Async::new(File::from(OwnedFd::from(watch)))?))
    }

    /// Wait until the file was written, moved or deleted since the last call.
    pub async fn changed(&mut self) -> io::Result<()> {
        let mut notifications = [0u8; 4096];
        self.0.read(&mut notifications).await?;
        Ok(())
    }
}
