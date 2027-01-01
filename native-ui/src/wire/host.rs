//! Folders and files on the host of an SSH session. Its paths have types of
//! their own without a way to a `Path`, so that nothing opens them here.
mod search;
use super::{Connection, MAX_REPLY, decode_reply, within};
use futures_lite::io::{AsyncBufReadExt, AsyncWriteExt};
use gladterm_control::files::{
    Entry, File, GIT, Opened, PAGE, PART, Page, Part, Request, SHOWN, Said, Version, Written,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::{
    io,
    sync::Arc,
    time::{Duration, Instant},
};

pub use search::{Ended, Found};

/// Seconds without a byte from the host. Its disk or the line can be gone.
const ANSWER: u64 = 10;
/// Bytes of a name or characters of a text from a host. Real ones are shorter.
pub const LONGEST: usize = 4096;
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

    /// The file that a program in the folder `from` names. Nothing looks at the
    /// disk, so `..` leads to the folder above in the text and never behind a link.
    pub fn named(from: Option<&Self>, name: &str) -> Option<Self> {
        let from = if name.starts_with('/') { "" } else { &from?.0 };
        let mut names = Vec::new();
        for part in from.split('/').chain(name.split('/')) {
            match part {
                "" | "." => {}
                ".." => _ = names.pop(),
                part => names.push(part),
            }
        }
        (!names.is_empty()).then(|| Self(format!("/{}", names.join("/")).into()))
    }

    /// Where another path is in this folder, if it is inside.
    pub fn place_of(&self, other: &Self) -> Option<HostPath> {
        let rest = other.0.strip_prefix(self.0.trim_end_matches('/'))?;
        let rest = rest.strip_prefix('/').filter(|rest| !rest.is_empty())?;
        Some(HostPath(rest.into()))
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

    /// Only to show it. [`HostFolder::text`] has the whole path.
    pub fn text(&self) -> &str {
        &self.0
    }

    /// The folders on the way to it.
    pub fn above(&self) -> impl Iterator<Item = Self> + '_ {
        let ends = self.0.match_indices('/');
        ends.map(|(at, _)| Self(self.0[..at].into()))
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

/// The start of a file, or all of it.
pub struct Start {
    pub size: u64,
    /// Device and inode, if the user can save this file.
    pub id: Option<[u64; 2]>,
    pub bytes: Vec<u8>,
    pub partial: bool,
    /// Whether the host is new enough to save any file.
    pub saves: bool,
}

/// How an attempt to save a file ended.
#[derive(Debug)]
pub enum Saved {
    Done([u64; 2]),
    /// The file on the host is not the expected version. It stays as it is.
    Changed,
    /// Nothing was saved.
    Failed(io::Error),
    /// The host may have got everything, but its answer is missing.
    Unknown(io::Error),
}

/// What Git on the host said.
pub struct Output {
    pub text: String,
    /// There was more.
    pub truncated: bool,
    /// Paths in the status start with it.
    pub prefix: String,
}

/// One connection and one helper on the host. Both end when this drops. Errors
/// of the kind `Other` carry the words of the host.
pub struct Files {
    connection: Connection,
    /// When the host last heard something.
    told: Instant,
    saves: bool,
}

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
        let mut files = Self {
            connection: Connection::open(socket).await?,
            told: Instant::now(),
            saves: false,
        };
        let _: Ready = files.ask(&Hello { op: "files" }).await?;
        let folder = folder.0.to_string();
        let opened: Opened = files.ask(&Request::Open { folder }).await?;
        files.saves = opened.saves;
        let root = Root {
            folder: HostFolder::new(&opened.root).ok_or_else(invalid)?,
            id: opened.id,
        };
        Ok((files, root))
    }

    async fn ask<T: DeserializeOwned>(&mut self, request: &impl Serialize) -> io::Result<T> {
        let mut message = serde_json::to_vec(request)?;
        message.push(b'\n');
        self.tell(&message).await?;
        self.reply().await
    }

    async fn tell(&mut self, message: &[u8]) -> io::Result<()> {
        within(ANSWER, self.connection.0.get_mut().write_all(message)).await?;
        self.told = Instant::now();
        Ok(())
    }

    /// The only wait for the host. It goes on for as long as bytes arrive. The helper
    /// does not see them arrive and ends if it hears nothing for long, so it gets
    /// a space, which JSON allows before the next request.
    async fn arrived(&mut self) -> io::Result<&[u8]> {
        within(ANSWER, async {
            self.connection.0.fill_buf().await.map(|_| ())
        })
        .await?;
        if self.told.elapsed() >= Duration::from_secs(ANSWER) {
            self.tell(b" ").await?;
        }
        match self.connection.0.fill_buf().await? {
            [] => Err(io::ErrorKind::UnexpectedEof.into()),
            bytes => Ok(bytes),
        }
    }

    async fn reply<T: DeserializeOwned>(&mut self) -> io::Result<T> {
        decode_reply(&self.line().await?)
    }

    async fn line(&mut self) -> io::Result<Vec<u8>> {
        let mut line = Vec::new();
        while !line.ends_with(b"\n") {
            if line.len() >= MAX_REPLY {
                return Err(invalid());
            }
            let arrived = self.arrived().await?;
            let end = arrived.iter().position(|b| *b == b'\n');
            let read = end.map_or(arrived.len(), |end| end + 1);
            line.extend_from_slice(&arrived[..read]);
            self.connection.0.consume(read);
        }
        Ok(line)
    }

    async fn page(&mut self, request: &Request) -> io::Result<Page> {
        let page: Page = self.ask(request).await?;
        let fits = |entry: &Entry| entry.name.len() <= LONGEST;
        if page.entries.len() > PAGE || !page.entries.iter().all(fits) {
            return Err(invalid());
        }
        Ok(page)
    }

    /// The first names, in pages, so that typed characters come between them.
    pub async fn list(&mut self, path: &HostPath) -> io::Result<Listing> {
        let path = path.0.clone();
        let mut page = self.page(&Request::List { path }).await?;
        let mut entries = page.entries;
        while page.more && entries.len() < SHOWN {
            page = self.page(&Request::More).await?;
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

    /// Up to `most` bytes from the start of a file, or only its first part if that
    /// does not pass `wanted`. Tells `progress` how many percent of them have arrived.
    /// With `settled`, the host refuses while an earlier save could still come.
    pub async fn read(
        &mut self,
        path: &HostPath,
        most: usize,
        settled: bool,
        wanted: impl Fn(&[u8]) -> bool,
        progress: impl Fn(u64),
    ) -> io::Result<Start> {
        let path = path.0.clone();
        let request = Request::Read {
            path,
            most,
            settled,
        };
        let File { size, id } = self.ask(&request).await?;
        let start = self.parts(size, most, wanted, progress).await?;
        Ok(Start { id, ..start })
    }

    async fn parts(
        &mut self,
        size: u64,
        most: usize,
        wanted: impl Fn(&[u8]) -> bool,
        progress: impl Fn(u64),
    ) -> io::Result<Start> {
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
            if more > 0 {
                self.tell(&next.repeat(more)).await?;
            }
            let part: Part = self.reply().await?;
            waiting -= 1;
            let from = bytes.len();
            // Only the last part can be short, so a file has few of them.
            if part.bytes > PART || from + part.bytes > most || !part.end && part.bytes != PART {
                return Err(invalid());
            }
            let start = Instant::now();
            while bytes.len() < from + part.bytes {
                let missing = from + part.bytes - bytes.len();
                let arrived = self.arrived().await?;
                let read = missing.min(arrived.len());
                bytes.extend_from_slice(&arrived[..read]);
                self.connection.0.consume(read);
            }
            ahead = if start.elapsed() < QUICK { 4 } else { 1 };
            // The size of a file in /proc is 0.
            progress((bytes.len() as u64 * 100 / expected.max(1)).min(100));
            if !part.end && (from > 0 || wanted(&bytes)) {
                continue;
            }
            return Ok(Start {
                size,
                id: None,
                saves: self.saves,
                // The size of a file in /sys says nothing about its text.
                partial: !part.end || size > most as u64,
                bytes,
            });
        }
    }

    /// Put a text in the place of the expected version of a file. This sends it
    /// once. Nothing can be saved before the last part is on its way.
    pub async fn write(&mut self, path: &HostPath, expected: Version, text: &[u8]) -> Saved {
        // An empty text has one empty part.
        let last = text.len().saturating_sub(1) / PART * PART;
        let before = async {
            let path = path.0.clone();
            let size = text.len();
            let write = Request::Write {
                path,
                expected,
                size,
            };
            let mut reply: Written = self.ask(&write).await?;
            for part in text[..last].chunks(PART) {
                if reply != Written::More {
                    break;
                }
                self.tell(&put(part)?).await?;
                reply = self.reply().await?;
            }
            Ok(reply)
        };
        let message = match (before.await, put(&text[last..])) {
            (Ok(Written::More), Ok(message)) => message,
            (Ok(Written::Changed), _) => return Saved::Changed,
            // Nobody can have saved it yet, whatever the host says.
            (Ok(_), _) => return Saved::Failed(invalid()),
            (Err(error), _) => return Saved::Failed(error),
        };
        let answer = async {
            self.tell(&message).await?;
            self.line().await
        };
        let reply = match answer.await {
            Ok(reply) => reply,
            Err(error) => return Saved::Unknown(error),
        };
        // Only a clear answer says what happened.
        let reply: Value = serde_json::from_slice(&reply).unwrap_or_default();
        if let Some(error) = reply["error"].as_str() {
            return Saved::Failed(io::Error::other(error));
        }
        match serde_json::from_value(reply) {
            Ok(Written::Saved(id)) => Saved::Done(id),
            Ok(Written::Changed) => Saved::Changed,
            _ => Saved::Unknown(invalid()),
        }
    }

    async fn git(&mut self, question: Request) -> io::Result<Output> {
        let said: Said = self.ask(&question).await?;
        let all = self.parts(said.size, GIT, |_| true, |_| ()).await?;
        if all.bytes.len() as u64 != said.size || said.prefix.len() > LONGEST {
            return Err(invalid());
        }
        Ok(Output {
            text: String::from_utf8_lossy(&all.bytes).into_owned(),
            truncated: said.truncated,
            prefix: said.prefix,
        })
    }

    pub async fn git_status(&mut self) -> io::Result<Output> {
        self.git(Request::GitStatus).await
    }

    pub async fn git_history(&mut self, skip: usize) -> io::Result<Output> {
        self.git(Request::GitHistory { skip }).await
    }

    pub async fn git_change(&mut self, path: &HostPath) -> io::Result<Output> {
        let path = path.0.clone();
        self.git(Request::GitChange { path }).await
    }

    pub async fn git_commit(&mut self, id: &str) -> io::Result<Output> {
        self.git(Request::GitCommit { id: id.into() }).await
    }
}

fn put(part: &[u8]) -> io::Result<Vec<u8>> {
    let mut message = serde_json::to_vec(&Request::Put { bytes: part.len() })?;
    message.push(b'\n');
    message.extend(part);
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::local;
    use futures_lite::io::{AsyncReadExt as _, BufReader};

    /// A host that sends its answers without waiting for questions. It writes on
    /// its own, as a socket of macOS takes only 8 KB before someone reads. The
    /// thread's result is the other end, still open.
    pub(super) fn host(answers: &str) -> (Files, std::thread::JoinHandle<local::Stream>) {
        let (client, mut peer) = local::pair().unwrap();
        let answers = answers.to_owned();
        let sender = std::thread::spawn(move || {
            let _ = async_io::block_on(peer.write_all(answers.as_bytes()));
            peer
        });
        let files = Files {
            connection: Connection(BufReader::new(client)),
            told: Instant::now(),
            saves: false,
        };
        (files, sender)
    }

    #[test]
    fn a_host_cannot_send_endless_names() {
        let list = |names: Vec<String>| {
            let entries = names.iter().map(|name| Entry {
                name: name.clone(),
                kind: gladterm_control::files::Kind::File,
            });
            let page = Page {
                entries: entries.collect(),
                more: false,
                left_out: false,
            };
            let answer = serde_json::to_string(&page).unwrap() + "\n";
            async_io::block_on(async {
                let (mut files, _peer) = host(&answer);
                files
                    .list(&HostPath::default())
                    .await
                    .map(|l| l.entries.len())
            })
        };
        assert_eq!(list(vec!["a".repeat(LONGEST)]).unwrap(), 1);
        assert!(list(vec!["a".repeat(LONGEST + 1)]).is_err());
        assert_eq!(list(vec!["a".into(); PAGE]).unwrap(), PAGE);
        assert!(list(vec!["a".into(); PAGE + 1]).is_err());
    }

    #[test]
    fn only_the_last_part_of_a_file_is_short() {
        let read = |answers: &str| {
            async_io::block_on(async {
                let (mut files, _peer) = host(answers);
                let path = HostPath::default().join("a");
                files.read(&path, 2 * PART, false, |_| true, |_| ()).await
            })
        };
        let short = r#"{"bytes":1,"end":false}"#;
        let last = r#"{"bytes":1,"end":true}"#;
        assert!(read(&format!("{{\"size\":2}}\n{short}\na{last}\nb")).is_err());
        // A file in /sys is shorter than it says.
        let whole = read(&format!("{{\"size\":4096}}\n{last}\nb")).unwrap();
        assert!(whole.bytes == b"b" && !whole.partial);
        let more = read(&format!("{{\"size\":99999}}\n{last}\nb")).unwrap();
        assert!(more.partial);
    }

    /// What a host that answers like this, and then leaves, means for a save.
    #[test]
    fn only_a_clear_answer_to_the_last_part_says_what_happened() {
        let write = |size: usize, answers: &str| {
            async_io::block_on(async {
                let (mut files, peer) = host(answers);
                let expected = Version {
                    id: [1, 2],
                    sha256: String::new(),
                };
                let path = HostPath::default().join("a");
                // The other end reads all, and closes after these answers.
                let text = vec![b'x'; size];
                let close = async {
                    let mut peer = peer.join().unwrap();
                    let later = async_io::Timer::after(Duration::from_millis(200));
                    let read =
                        async { while matches!(peer.read(&mut [0; 4096]).await, Ok(1..)) {} };
                    futures_lite::future::or(read, async { _ = later.await }).await;
                    drop(peer);
                    std::future::pending().await
                };
                let write = async { format!("{:?}", files.write(&path, expected, &text).await) };
                let text = futures_lite::future::or(close, write).await;
                text.split(['(', '{']).next().unwrap().to_owned()
            })
        };
        let more = "\"more\"\n";
        let saved = "{\"saved\":[3,4]}\n";
        let error = "{\"error\":\"no\"}\n";
        for (size, parts) in [(0, 0), (1, 0), (PART, 0), (PART + 1, 1), (3 * PART, 2)] {
            let start = more.repeat(parts + 1);
            assert_eq!(write(size, &(start.clone() + saved)), "Done", "{size}");
            assert_eq!(write(size, &(start.clone() + "\"changed\"\n")), "Changed");
            assert_eq!(write(size, &(start.clone() + error)), "Failed");
            // Everything else after the last part is unknown.
            for odd in ["", more, "{\"saved\":", "{\"later\":1}\n", "nonsense\n"] {
                let reply = write(size, &(start.clone() + odd));
                assert_eq!(reply, "Unknown", "{size} {odd}");
            }
            // And everything before it is not saved.
            let start = more.repeat(parts);
            for odd in ["", error, saved, "nonsense\n"] {
                let reply = write(size, &(start.clone() + odd));
                assert_eq!(reply, "Failed", "{size} {odd}");
            }
            assert_eq!(write(size, &(start + "\"changed\"\n")), "Changed");
        }
    }

    #[test]
    fn an_answer_of_git_arrives_in_full_or_not_at_all() {
        let status = |answers: &str| {
            async_io::block_on(async {
                let (mut files, _peer) = host(answers);
                files.git_status().await
            })
        };
        let said = r#"{"size":2,"truncated":true,"prefix":"sub/"}"#;
        let all = status(&format!("{said}\n{{\"bytes\":2,\"end\":true}}\nab")).unwrap();
        assert!(all.text == "ab" && all.truncated && all.prefix == "sub/");
        assert!(status(&format!("{said}\n{{\"bytes\":1,\"end\":true}}\na")).is_err());
    }

    #[test]
    fn a_name_in_a_terminal_is_a_path_from_its_folder() {
        let folder = |path: &str| HostFolder::new(path).unwrap();
        let shop = folder("/srv/shop");
        let named = |name: &str| HostFolder::named(Some(&shop), name).map(|f| f.0.to_string());
        for (name, file) in [
            ("src/a.rs", "/srv/shop/src/a.rs"),
            ("./a\\b.rs", "/srv/shop/a\\b.rs"),
            ("../x/./a", "/srv/x/a"),
            ("/etc//hosts", "/etc/hosts"),
            ("../../../../etc/hosts", "/etc/hosts"),
        ] {
            assert_eq!(named(name).unwrap(), file, "{name}");
        }
        assert_eq!(named("../.."), None);
        // Only a whole path works without a folder.
        assert!(HostFolder::named(None, "a").is_none());
        assert!(HostFolder::named(None, "/a").is_some());
        let place = |root: &str, file: &str| folder(root).place_of(&folder(file)).map(|p| p.0);
        assert_eq!(place("/srv/shop", "/srv/shop/src/a").unwrap(), "src/a");
        assert_eq!(place("/", "/srv/a").unwrap(), "srv/a");
        for outside in ["/srv/shop2/a", "/srv/shop", "/srv", "/etc/a"] {
            assert!(place("/srv/shop", outside).is_none(), "{outside}");
        }
    }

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
        let above: Vec<_> = src.join("deep/a").above().collect();
        assert_eq!(above, [src.clone(), src.join("deep")]);
        assert!(file.within(&src) && src.within(&src) && src.within(&HostPath::default()));
        assert!(!HostPath::default().join("src2").within(&src) && !src.within(&file));
    }
}
