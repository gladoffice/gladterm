//! macOS rules for sockets.
use std::{fs, io, path::Path};

/// Identity of a socket, which macOS cannot open as a file. APFS never reuses
/// an inode number, so its metadata still identifies it after unlink.
#[derive(Debug)]
pub struct Node(fs::Metadata);

impl Node {
    pub fn open(path: &Path) -> io::Result<Self> {
        path.symlink_metadata().map(Self)
    }

    pub fn metadata(&self) -> io::Result<fs::Metadata> {
        Ok(self.0.clone())
    }
}
