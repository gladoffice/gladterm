//! What a window asks `gladterm --internal-files` on the host of an SSH session.
//! One JSON line each way, and the bytes of a file after its line. Nothing here
//! can change a file.
use serde::{Deserialize, Serialize};

/// The answer to one `Next`. Typed characters share the line with it.
pub const PART: usize = 32 * 1024;
/// Only the start of a file is sent.
pub const START: usize = 256 * 1024;
/// Entries in one answer, and in all answers for one folder.
pub const PAGE: usize = 500;
pub const SHOWN: usize = 10_000;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    /// Choose the folder for all later requests, once. Only here may links lead on.
    Open { folder: String },
    /// A folder inside, or the folder itself if the path is empty.
    List { path: String },
    /// The next page of that list.
    More,
    /// Open a regular file inside.
    Read { path: String },
    /// Its next part.
    Next,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Opened {
    /// The absolute path without links.
    pub root: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Folder,
    File,
    Link,
    /// A device, pipe or socket.
    Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub kind: Kind,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Page {
    pub entries: Vec<Entry>,
    pub more: bool,
    /// Names that no page has: too many, or not UTF-8.
    pub left_out: usize,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct File {
    pub size: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Part {
    /// So many bytes follow the line.
    pub bytes: usize,
    pub end: bool,
    /// Somebody wrote to the file since `Read`. Only known at the end.
    pub changed: bool,
}
