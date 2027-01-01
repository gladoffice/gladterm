//! What a window asks `gladterm --internal-files` on the host of an SSH session.
//! One JSON line each way, and the bytes of a file after its line. Nothing here
//! can change a file.
use serde::{Deserialize, Serialize};

/// The answer to one `Next`. Typed characters share the line with it.
pub const PART: usize = 32 * 1024;
/// What a window asks for first.
pub const START: usize = 256 * 1024;
/// No more of a file is sent.
pub const MOST: usize = 8 * 1024 * 1024;
/// No more of an answer of Git is sent.
pub const GIT: usize = 256 * 1024;
/// Entries in one answer, and in all answers for one folder.
pub const PAGE: usize = 500;
pub const SHOWN: usize = 10_000;
/// Bytes of one request with the end of its line.
pub const LONGEST_REQUEST: u64 = 64 * 1024;
/// Matches in one answer, and in all answers for one search.
pub const MATCHES_PAGE: usize = 100;
pub const MATCHES: usize = 2000;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    /// Choose the folder for all later requests, once. Only here may links lead on.
    Open { folder: String },
    /// A folder inside, or the folder itself if the path is empty.
    List { path: String },
    /// The next page of that list.
    More,
    /// Read the first `most` bytes of a regular file inside, at once, so that its
    /// parts belong together.
    Read { path: String, most: usize },
    /// Its next part.
    Next,
    /// Look for a text in the files of the folder, once in a connection. Closing
    /// the connection ends it.
    Search(Search),
    /// The matches since the last answer. It can have none although more follow.
    Matches,
    /// The changed files as `git status` lists them. This and the next three send
    /// what Git said in parts, like a file. None of them changes the repository.
    GitStatus,
    /// The commits after the first `skip`.
    GitHistory { skip: usize },
    /// What changed in one file since the last commit.
    GitChange { path: String },
    /// A commit by its full ID, with its patch.
    GitCommit { id: String },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Search {
    pub query: String,
    /// Look at the names of files and folders instead of what is in the files.
    pub names: bool,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub hidden: bool,
    pub ignored: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Match {
    /// Below the folder.
    pub path: String,
    pub folder: bool,
    /// Counted from 1, or 0 for a name.
    pub line: usize,
    /// Bytes before the match in its line.
    pub column: usize,
    /// The line, or the part of a long one around the match. For a name, the path.
    pub text: String,
    /// The bytes of `text` that match.
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cut {
    /// There are more than [`MATCHES`].
    Many,
    Time,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Matches {
    pub matches: Vec<Match>,
    pub more: bool,
    /// Files and folders that could not be read.
    pub skipped: usize,
    /// Why the search ended before it had seen everything.
    pub cut: Option<Cut>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Opened {
    /// The absolute path without links.
    pub root: String,
    /// Device and inode. Another folder at the same path has other ones.
    pub id: [u64; 2],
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
    /// No page has every name: there are too many, or one is not UTF-8.
    pub left_out: bool,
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
}

/// An answer of Git.
#[derive(Debug, Serialize, Deserialize)]
pub struct Said {
    pub size: u64,
    /// There was more.
    pub truncated: bool,
    /// The way from the top of the repository to the folder, with a slash at its
    /// end. The paths in the status start with it.
    pub prefix: String,
}
