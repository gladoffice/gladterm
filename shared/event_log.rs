//! A revision identifies the exact managed log prefix behind a Chat view.
use std::{fs::Metadata, os::unix::fs::MetadataExt, path::Path};

pub const LIMIT: u64 = 1024 * 1024;

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Batch {
    pub revision: Revision,
    pub text: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Revision {
    device: u64,
    inode: u64,
    pub bytes: u64,
    changed: (i64, i64),
}

impl Revision {
    pub fn new(info: &Metadata) -> Self {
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
