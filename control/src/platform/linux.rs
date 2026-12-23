//! Linux rules for sockets.
use rustix::fs::{Mode, OFlags, open};
use std::{fs, io, path::Path};

/// Identity of a socket. Holding the inode open prevents its reuse after unlink.
#[derive(Debug)]
pub struct Node(fs::File);

impl Node {
    pub fn open(path: &Path) -> io::Result<Self> {
        let flags = OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        Ok(Self(open(path, flags, Mode::empty())?.into()))
    }

    pub fn metadata(&self) -> io::Result<fs::Metadata> {
        self.0.metadata()
    }
}
