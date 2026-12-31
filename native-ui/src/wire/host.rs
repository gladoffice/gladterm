//! Folders and files on the host of an SSH session. Its paths have types of
//! their own without a way to a `Path`, so that nothing opens them here.
use super::{Connection, decode_reply, within};
use futures_lite::io::AsyncReadExt;
use gladterm_control::files::{Entry, File, Opened, PART, Page, Part, Request, SHOWN};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    io,
    sync::Arc,
    time::{Duration, Instant},
};

/// Seconds for each answer. The disk of the host can be slow or gone.
const ANSWER: u64 = 10;
/// A part of a file that takes longer would be noticed while typing.
const QUICK: Duration = Duration::from_millis(50);

/// An absolute folder of a host. It has slashes also if the desktop runs on
/// Windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostFolder(Arc<str>);

impl HostFolder {
    pub fn new(path: &str) -> Option<Self> {
        path.starts_with('/').then(|| Self(path.into()))
    }

    /// The folder above and the name of this one in it.
    pub fn up(&self) -> Option<(Self, HostPath)> {
        let (above, name) = self
            .0
            .rsplit_once('/')
            .filter(|(_, name)| !name.is_empty())?;
        let above = if above.is_empty() { "/" } else { above };
        Some((Self(above.into()), HostPath(name.into())))
    }

    /// The whole path, only to show or to copy it.
    pub fn text(&self, path: &HostPath) -> String {
        match (self.0.as_ref(), path.0.as_str()) {
            (folder, "") => folder.into(),
            ("/", path) => format!("/{path}"),
            (folder, path) => format!("{folder}/{path}"),
        }
    }
}

/// A place in a [`HostFolder`]. The default is the folder itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HostPath(String);

impl HostPath {
    pub fn join(&self, name: &str) -> Self {
        Self(if self.0.is_empty() {
            name.into()
        } else {
            format!("{}/{name}", self.0)
        })
    }

    /// Only to show it, and to know the language of a text.
    pub fn name(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or_default()
    }

    pub fn within(&self, folder: &Self) -> bool {
        let rest = self.0.strip_prefix(&folder.0);
        rest.is_some_and(|rest| folder.0.is_empty() || rest.is_empty() || rest.starts_with('/'))
    }
}

/// A folder as a helper has found it. Another folder can take its place under
/// the same path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root {
    pub folder: HostFolder,
    id: [u64; 2],
}

#[cfg(test)]
impl Root {
    pub fn example() -> Self {
        Self {
            folder: HostFolder("/s".into()),
            id: [1, 2],
        }
    }
}

pub struct Listing {
    pub entries: Vec<Entry>,
    /// Whether the folder has more names.
    pub left_out: bool,
}

/// The start of a file, or nothing but its size.
pub struct Start {
    pub size: u64,
    pub bytes: Vec<u8>,
    pub partial: bool,
}

/// One connection and one helper on the host. Both end when this drops. Errors
/// of the kind `Other` carry the words of the host.
pub struct Files(Connection);

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

impl Files {
    /// Also returns the folder that is there now, without links in its path.
    pub async fn open(socket: &str, folder: &HostFolder) -> io::Result<(Self, Root)> {
        #[derive(Serialize)]
        struct Hello {
            op: &'static str,
        }
        #[derive(Deserialize)]
        struct Ready {
            #[serde(rename = "ok")]
            _ok: bool,
        }
        let mut files = Self(Connection::open(socket).await?);
        let _: Ready = files.ask(&Hello { op: "files" }).await?;
        let folder = folder.0.to_string();
        let opened: Opened = files.ask(&Request::Open { folder }).await?;
        let root = Root {
            folder: HostFolder::new(&opened.root).ok_or_else(invalid)?,
            id: opened.id,
        };
        Ok((files, root))
    }

    async fn ask<T: DeserializeOwned>(&mut self, request: &impl Serialize) -> io::Result<T> {
        decode_reply(&self.0.ask(ANSWER, request).await?)
    }

    /// The first names, in pages, so that typed characters come between them.
    pub async fn list(&mut self, path: &HostPath) -> io::Result<Listing> {
        let path = path.0.clone();
        let mut page: Page = self.ask(&Request::List { path }).await?;
        let mut entries = page.entries;
        while page.more && entries.len() < SHOWN {
            page = self.ask(&Request::More).await?;
            if page.entries.is_empty() {
                return Err(invalid());
            }
            entries.append(&mut page.entries);
        }
        Ok(Listing {
            entries,
            left_out: page.left_out,
        })
    }

    /// Up to `most` bytes from the start of a file, if its first part passes
    /// `wanted`. Tells `progress` how many have arrived.
    pub async fn read(
        &mut self,
        path: &HostPath,
        most: usize,
        wanted: impl Fn(&[u8]) -> bool,
        progress: impl Fn(usize),
    ) -> io::Result<Start> {
        let path = path.0.clone();
        let File { size } = self.ask(&Request::Read { path, most }).await?;
        let mut next = serde_json::to_vec(&Request::Next)?;
        next.push(b'\n');
        let expected = size.min(most as u64);
        let mut bytes = Vec::new();
        // Typed characters wait for the parts that are on the way. Only a line
        // that takes a part in no time gets more than one.
        let (mut waiting, mut ahead) = (0, 1);
        loop {
            let asked = |waiting: usize| (bytes.len() + waiting * PART) as u64;
            let mut more = 0;
            while waiting == 0 || waiting < ahead && asked(waiting) < expected {
                waiting += 1;
                more += 1;
            }
            let answer = self.0.exchange(ANSWER, &next.repeat(more)).await?;
            let part: Part = decode_reply(&answer)?;
            waiting -= 1;
            let from = bytes.len();
            if part.bytes > PART || from + part.bytes > most || !part.end && part.bytes == 0 {
                return Err(invalid());
            }
            let start = Instant::now();
            bytes.resize(from + part.bytes, 0);
            within(ANSWER, self.0.0.read_exact(&mut bytes[from..])).await?;
            ahead = if start.elapsed() < QUICK { 4 } else { 1 };
            progress(bytes.len());
            if from == 0 && !wanted(&bytes) {
                bytes.clear();
            } else if !part.end {
                continue;
            }
            return Ok(Start {
                size,
                partial: (bytes.len() as u64) < size,
                bytes,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_of_a_host_keep_their_slashes_and_their_folder() {
        assert!(HostFolder::new("srv").is_none() && HostFolder::new("C:\\srv").is_none());
        let shop = HostFolder::new("/srv/shop").unwrap();
        let src = HostPath::default().join("src");
        let file = src.join("a\\b.rs");
        assert_eq!(shop.text(&HostPath::default()), "/srv/shop");
        assert_eq!(shop.text(&file), "/srv/shop/src/a\\b.rs");
        let (srv, name) = shop.up().unwrap();
        assert_eq!(srv.text(&name), "/srv/shop");
        let (root, name) = srv.up().unwrap();
        assert_eq!((root.text(&name), root.up()), ("/srv".into(), None));
        assert!(file.within(&src) && src.within(&src) && src.within(&HostPath::default()));
        assert!(!HostPath::default().join("src2").within(&src) && !src.within(&file));
    }
}
