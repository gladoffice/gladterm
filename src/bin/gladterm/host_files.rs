//! Lists folders, reads and saves files for a window on another computer. The service
//! starts this for one connection and stays out of it, so that a disk that does
//! not answer stops only this process. See [`gladterm_control::files`].
#[path = "host_files/save.rs"]
mod save;
#[path = "host_search.rs"]
mod search;
use super::{Result, host_git};
use gladterm_control::files::{
    Entry, File as Found, Kind, LONGEST_REQUEST, MOST, Opened, PAGE, PART, Page, Part, Request,
    SHOWN, Written,
};
use rustix::{
    fs::{AtFlags, CWD, Dir, FileType, Mode, OFlags, Stat, fstat, openat, statat},
    process::Signal,
};
use serde::Serialize;
use std::{
    fs::File,
    io::{self, BufRead, BufReader, Cursor, Read, Write},
    os::{
        fd::{AsFd, OwnedFd},
        unix::{net::UnixStream, process::parent_id},
    },
    path::Path,
    sync::mpsc::{SyncSender, sync_channel},
    thread,
    time::Duration,
};

const LONGEST_PATH: usize = 4096;
/// Names that one listing reads and sorts at most.
const READ: usize = 100_000;
/// A window asks again much sooner, sends spaces while an answer arrives slowly or
/// closes the connection. Each byte starts this time again.
const SILENCE: Duration = Duration::from_secs(60);

const FOLDER: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);
/// A folder on the way to another one. Its own names can be private.
#[cfg(target_os = "linux")]
const WAY: OFlags = FOLDER.union(OFlags::PATH);
#[cfg(not(target_os = "linux"))]
const WAY: OFlags = FOLDER;
/// Opening a pipe must not wait for its other end.
const FILE: OFlags = OFlags::RDONLY
    .union(OFlags::NONBLOCK)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

// The desktop translates these.
const LINK: &str = "Links are not followed here.";
const IRREGULAR: &str = "Choose a regular file.";
const CHANGED: &str = "The file changed. Refresh to reopen it.";

/// The names in a path below the folder. Nothing else gets to the system.
fn names(path: &str) -> io::Result<Vec<&str>> {
    let names: Vec<_> = path.split('/').collect();
    let inside = |name: &&str| !matches!(*name, "" | "." | "..") && !name.contains('\0');
    if path.len() > LONGEST_PATH || !names.iter().all(inside) {
        return Err(io::Error::other("Choose a file inside this folder."));
    }
    Ok(names)
}

/// Open one name without following it.
fn step(at: impl AsFd, name: &str, flags: OFlags) -> io::Result<OwnedFd> {
    openat(&at, name, flags, Mode::empty()).map_err(|error| {
        let kind = statat(&at, name, AtFlags::SYMLINK_NOFOLLOW);
        if kind.is_ok_and(|found| FileType::from_raw_mode(found.st_mode as _).is_symlink()) {
            io::Error::other(LINK)
        } else {
            error.into()
        }
    })
}

fn descend(root: &OwnedFd, names: &[&str]) -> io::Result<OwnedFd> {
    let mut at = root.try_clone()?;
    for name in names {
        at = step(&at, name, WAY)?;
    }
    Ok(at)
}

/// Open a folder by its path without links. If a link takes the place of any
/// folder on the way, this fails and leads nowhere else.
fn root(path: &str) -> io::Result<OwnedFd> {
    let top = openat(CWD, "/", WAY, Mode::empty())?;
    let names: Vec<_> = path.split('/').filter(|name| !name.is_empty()).collect();
    descend(&top, &names)
}

struct Listing {
    rest: std::vec::IntoIter<Entry>,
    left_out: bool,
}

impl Listing {
    fn read(folder: OwnedFd) -> io::Result<Self> {
        let mut entries = Vec::new();
        let mut left_out = false;
        let folder = step(folder, ".", FOLDER)?;
        for (read, entry) in Dir::read_from(&folder)?.enumerate() {
            if read == READ {
                left_out = true;
                break;
            }
            let entry = entry?;
            let Ok(name) = entry.file_name().to_str() else {
                left_out = true;
                continue;
            };
            if matches!(name, "." | "..") {
                continue;
            }
            let mut kind = entry.file_type();
            if kind == FileType::Unknown {
                kind = statat(&folder, name, AtFlags::SYMLINK_NOFOLLOW)
                    .map_or(kind, |found| FileType::from_raw_mode(found.st_mode as _));
            }
            entries.push(Entry {
                name: name.into(),
                kind: match kind {
                    FileType::Directory => Kind::Folder,
                    FileType::RegularFile => Kind::File,
                    FileType::Symlink => Kind::Link,
                    _ => Kind::Other,
                },
            });
        }
        let folder_first = |entry: &Entry| entry.kind != Kind::Folder;
        entries
            .sort_unstable_by(|a, b| (folder_first(a), &a.name).cmp(&(folder_first(b), &b.name)));
        left_out |= entries.len() > SHOWN;
        entries.truncate(SHOWN);
        Ok(Self {
            rest: entries.into_iter(),
            left_out,
        })
    }

    fn page(&mut self) -> Page {
        Page {
            entries: self.rest.by_ref().take(PAGE).collect(),
            more: self.rest.len() > 0,
            left_out: self.left_out,
        }
    }
}

fn look(folder: &OwnedFd, name: &str) -> io::Result<Stat> {
    Ok(statat(folder, name, AtFlags::SYMLINK_NOFOLLOW)?)
}

/// Open a file to read it, but nothing else.
fn regular(folder: &OwnedFd, name: &str) -> io::Result<(File, Stat)> {
    // Opening a device can already do something.
    match FileType::from_raw_mode(look(folder, name)?.st_mode as _) {
        FileType::RegularFile => {}
        FileType::Symlink => return Err(io::Error::other(LINK)),
        _ => return Err(io::Error::other(IRREGULAR)),
    }
    let file = File::from(step(folder, name, FILE)?);
    let found = fstat(&file)?;
    if !FileType::from_raw_mode(found.st_mode as _).is_file() {
        return Err(io::Error::other(IRREGULAR));
    }
    Ok((file, found))
}

fn id(found: &Stat) -> [u64; 2] {
    [found.st_dev as _, found.st_ino as _]
}

/// An editor writes to the file or puts another one in its place.
fn unchanged(before: &Stat, now: &Stat) -> bool {
    let state = |s: &Stat| (s.st_dev, s.st_ino, s.st_size, s.st_mtime, s.st_mtime_nsec);
    state(before) == state(now)
}

/// The folder that the window shows. It stays open, so that nobody can put another
/// one in its place.
struct Root {
    path: String,
    folder: OwnedFd,
}

/// What is left of the start of a file.
struct Reading(Cursor<Vec<u8>>);

impl Reading {
    fn new(folder: &OwnedFd, name: &str, most: usize, settled: bool) -> io::Result<(Found, Self)> {
        let (file, start) = regular(folder, name)?;
        if settled {
            // Before the bytes, and the check below finds a save that ended just now.
            save::settled(&file)?;
        }
        let mut bytes = Vec::new();
        file.take(most.min(MOST) as u64).read_to_end(&mut bytes)?;
        if !look(folder, name).is_ok_and(|now| unchanged(&start, &now)) {
            return Err(io::Error::other(CHANGED));
        }
        let found = Found {
            size: start.st_size as u64,
            id: save::allowed(&start).then(|| id(&start)),
        };
        Ok((found, Self(Cursor::new(bytes))))
    }
}

#[derive(Default)]
struct Host {
    root: Option<Root>,
    listing: Option<Listing>,
    reading: Option<Reading>,
    writing: Option<save::Writing>,
    search: Option<search::Running>,
}

impl Host {
    /// Only a `Put` comes with `bytes`.
    fn answer(&mut self, request: Request, bytes: Vec<u8>) -> io::Result<Vec<u8>> {
        let early = || io::Error::other("Nothing is open.");
        if let Request::Open { folder } = request {
            if self.root.is_some() {
                return Err(io::Error::other("A folder is already open."));
            }
            if folder.len() > LONGEST_PATH || !folder.starts_with('/') {
                return Err(io::Error::other("Use an absolute folder."));
            }
            let real = Path::new(&folder).canonicalize()?.into_os_string();
            let real = real.into_string();
            let real = real.map_err(|_| io::Error::other("Use a folder with a UTF-8 path."))?;
            let folder = root(&real)?;
            let found = fstat(&folder)?;
            self.root = Some(Root {
                path: real.clone(),
                folder,
            });
            return line(&Opened {
                root: real,
                id: id(&found),
                saves: true,
            });
        }
        let root = self.root.as_ref().ok_or_else(early)?;
        match request {
            Request::Open { .. } => unreachable!(),
            Request::List { path } => {
                let names = if path.is_empty() {
                    vec![]
                } else {
                    names(&path)?
                };
                self.listing = None;
                let mut listing = Listing::read(descend(&root.folder, &names)?)?;
                let page = listing.page();
                self.listing = Some(listing);
                line(&page)
            }
            Request::More => line(&self.listing.as_mut().ok_or_else(early)?.page()),
            Request::Read {
                path,
                most,
                settled,
            } => {
                let names = names(&path)?;
                self.reading = None;
                let (name, folders) = names.split_last().unwrap();
                let folder = descend(&root.folder, folders)?;
                let (found, reading) = Reading::new(&folder, name, most, settled)?;
                self.reading = Some(reading);
                line(&found)
            }
            Request::Next => {
                let mut reading = self.reading.take().ok_or_else(early)?;
                let mut part = Vec::with_capacity(PART);
                let bytes = (&mut reading.0).take(PART as u64).read_to_end(&mut part)?;
                let end = reading.0.position() == reading.0.get_ref().len() as u64;
                if !end {
                    self.reading = Some(reading);
                }
                let mut reply = line(&Part { bytes, end })?;
                reply.extend(part);
                Ok(reply)
            }
            Request::Write {
                path,
                expected,
                size,
            } => {
                self.writing = None;
                let writing = save::Writing::new(root, path, expected, size)?;
                let reply = writing.as_ref().map_or(Written::Changed, |_| Written::More);
                self.writing = writing;
                line(&reply)
            }
            Request::Put { .. } => {
                let mut writing = self.writing.take().ok_or_else(early)?;
                let reply = writing.put(root, bytes)?;
                if reply == Written::More {
                    self.writing = Some(writing);
                }
                line(&reply)
            }
            Request::GitStatus
            | Request::GitHistory { .. }
            | Request::GitChange { .. }
            | Request::GitCommit { .. } => {
                if let Request::GitChange { path } = &request {
                    names(path)?;
                }
                self.reading = None;
                let (said, bytes) =
                    host_git::answer(&root.folder, Path::new(&root.path), &request)?;
                self.reading = Some(Reading(Cursor::new(bytes)));
                line(&said)
            }
            Request::Search(what) => {
                if self.search.is_some() {
                    return Err(io::Error::other("A search is already running."));
                }
                let mut running =
                    search::Running::start(&root.folder, &root.path, what, search::TIME)?;
                let matches = running.matches();
                self.search = Some(running);
                line(&matches)
            }
            Request::Matches => line(&self.search.as_mut().ok_or_else(early)?.matches()),
        }
    }
}

fn line(reply: &impl Serialize) -> io::Result<Vec<u8>> {
    let mut line = serde_json::to_vec(reply)?;
    line.push(b'\n');
    Ok(line)
}

/// A request and the bytes after its line.
type Received = (io::Result<Request>, Vec<u8>);

/// Hand on each request until the window leaves, says nothing for too long or
/// does not wait for its answers.
fn receive(socket: UnixStream, requests: SyncSender<Received>) {
    let mut socket = BufReader::new(socket);
    loop {
        let mut request = Vec::new();
        let read = (&mut socket)
            .take(LONGEST_REQUEST)
            .read_until(b'\n', &mut request);
        if read.is_err() || !request.ends_with(b"\n") {
            return;
        }
        let request = serde_json::from_slice(&request).map_err(io::Error::from);
        let mut bytes = Vec::new();
        if let Ok(Request::Put { bytes: count }) = request {
            if count > PART {
                return;
            }
            bytes.resize(count, 0);
            if socket.read_exact(&mut bytes).is_err() {
                return;
            }
        }
        if requests.try_send((request, bytes)).is_err() {
            return;
        }
    }
}

fn serve(mut socket: UnixStream, leave: fn()) -> io::Result<()> {
    // The service waits for its sockets in another way.
    socket.set_nonblocking(false)?;
    socket.set_read_timeout(Some(SILENCE))?;
    socket.set_write_timeout(Some(SILENCE))?;
    let (send, requests) = sync_channel(4);
    let input = socket.try_clone()?;
    thread::spawn(move || {
        receive(input, send);
        leave();
    });
    socket.write_all(b"{\"ok\":true}\n")?;
    let mut host = Host::default();
    for (request, bytes) in requests {
        let reply = request
            .and_then(|request| host.answer(request, bytes))
            .or_else(|error| line(&serde_json::json!({"error": error.to_string()})))?;
        socket.write_all(&reply)?;
    }
    Ok(())
}

/// End now, also a Git that still works for this process.
fn leave() {
    let _ = rustix::process::kill_current_process_group(Signal::KILL);
}

/// `service` is the process that started this one.
pub(super) fn run(service: &str) -> Result<()> {
    let service: u32 = service.parse()?;
    // Without a group of its own, `leave` would end the service too.
    rustix::process::setpgid(None, None)?;
    // A killed service says nothing, but this process gets another parent. A pipe
    // from the service would stay open in any child of it that cannot start yet,
    // and Linux binds its signal for this to a thread that does not stay.
    thread::spawn(move || {
        while parent_id() == service {
            thread::sleep(Duration::from_secs(1));
        }
        save::leave();
    });
    let socket = io::stdout().as_fd().try_clone_to_owned()?;
    // Also ends a listing or a read that still waits for the disk.
    Ok(serve(socket.into(), save::leave)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::{fs, os::unix::fs::symlink};

    pub(super) struct Window(BufReader<UnixStream>, pub tempfile::TempDir);

    impl Window {
        /// A window that has opened `project` in a new folder.
        pub fn new() -> Self {
            let mut window = Self::connect();
            fs::create_dir(window.1.path().join("project")).unwrap();
            let project = window.1.path().canonicalize().unwrap().join("project");
            let reply = window.ask(json!({"op":"open", "folder":project}));
            assert_eq!(reply["root"], json!(project));
            window
        }

        pub fn connect() -> Self {
            let (ours, theirs) = UnixStream::pair().unwrap();
            thread::spawn(move || serve(theirs, || ()));
            let mut window = Self(BufReader::new(ours), tempfile::tempdir().unwrap());
            assert_eq!(window.reply(), json!({"ok":true}));
            window
        }

        /// Another connection to the same project.
        pub fn again(self) -> Self {
            let project = self.project();
            let mut window = Self::connect();
            window.1 = self.1;
            window.ask(json!({"op":"open", "folder":project}));
            window
        }

        pub fn project(&self) -> std::path::PathBuf {
            self.1.path().join("project")
        }

        pub(super) fn reply(&mut self) -> Value {
            let mut line = String::new();
            self.0.read_line(&mut line).unwrap();
            serde_json::from_str(&line).unwrap()
        }

        pub fn ask(&mut self, request: Value) -> Value {
            writeln!(self.0.get_mut(), "{request}").unwrap();
            self.reply()
        }

        pub fn refused(&mut self, request: Value) -> String {
            let reply = self.ask(request);
            reply["error"]
                .as_str()
                .unwrap_or_else(|| panic!("{reply}"))
                .into()
        }

        pub(super) fn send(&mut self, request: Value, bytes: &[u8]) {
            let request = [format!("{request}\n").as_bytes(), bytes].concat();
            self.0.get_mut().write_all(&request).unwrap();
        }

        pub(super) fn refused_put(&mut self, part: &[u8]) -> String {
            self.send(json!({"op":"put", "bytes":part.len()}), part);
            let reply = self.reply();
            let error = reply["error"].as_str();
            error.unwrap_or_else(|| panic!("{reply}")).into()
        }

        fn next(&mut self) -> (Value, Vec<u8>) {
            let part = self.ask(json!({"op":"next"}));
            let mut bytes = vec![0; part["bytes"].as_u64().unwrap() as usize];
            self.0.read_exact(&mut bytes).unwrap();
            (part, bytes)
        }
    }

    #[test]
    fn only_plain_names_below_the_folder_are_paths() {
        assert_eq!(names("a/b c/..d").unwrap(), ["a", "b c", "..d"]);
        let long = "a/".repeat(LONGEST_PATH / 2) + "a";
        for path in [
            "",
            "/",
            "/etc/passwd",
            "..",
            "../a",
            "a/../..",
            ".",
            "a/./b",
            "a//b",
            "a/",
            "a\0b",
            &long,
        ] {
            assert!(names(path).is_err(), "{path}");
        }
    }

    #[test]
    fn nothing_leads_out_of_the_folder() {
        let mut window = Window::new();
        let outside = window.1.path().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("secret"), "secret").unwrap();
        fs::create_dir(window.project().join("real")).unwrap();
        symlink(&outside, window.project().join("folder")).unwrap();
        symlink(outside.join("secret"), window.project().join("file")).unwrap();
        for path in ["folder/secret", "file"] {
            assert_eq!(
                window.refused(json!({"op":"read", "path":path, "most":9})),
                LINK
            );
        }
        assert_eq!(window.refused(json!({"op":"list", "path":"folder"})), LINK);
        for path in ["../outside", "/etc", "real/../../outside"] {
            window.refused(json!({"op":"list", "path":path}));
            window.refused(json!({"op":"read", "path":format!("{path}/secret"), "most":9}));
        }
        window.refused(json!({"op":"read", "path":"", "most":9}));
        // Another folder can take the place of the open one, but not its role.
        fs::rename(window.project(), window.1.path().join("moved")).unwrap();
        symlink(&outside, window.project()).unwrap();
        let list = window.ask(json!({"op":"list", "path":""}));
        let names: Vec<_> = list["entries"].as_array().unwrap().iter().collect();
        assert_eq!(
            names,
            [
                &json!({"name":"real", "kind":"folder"}),
                &json!({"name":"file", "kind":"link"}),
                &json!({"name":"folder", "kind":"link"}),
            ]
        );
        let again = json!({"op":"open", "folder":outside});
        assert!(window.refused(again).contains("already"));
    }

    #[test]
    fn another_folder_at_the_same_path_has_another_identity() {
        let mut window = Window::new();
        let project = window.project().canonicalize().unwrap();
        let open = json!({"op":"open", "folder":project});
        let id = |reply: Value| reply["id"].as_array().unwrap().clone();
        let first = id(Window::connect().ask(open.clone()));
        assert_eq!(id(Window::connect().ask(open.clone())), first);
        fs::rename(&project, window.1.path().join("moved")).unwrap();
        fs::create_dir(&project).unwrap();
        assert_ne!(id(Window::connect().ask(open)), first);
        // This helper still has the first one.
        fs::write(project.join("new"), "").unwrap();
        let list = window.ask(json!({"op":"list", "path":""}));
        assert_eq!(list["entries"], json!([]));
    }

    #[test]
    fn a_link_on_the_way_to_the_folder_leads_nowhere() {
        let window = Window::new();
        let base = window.1.path().canonicalize().unwrap();
        fs::create_dir_all(base.join("other/sub")).unwrap();
        symlink(base.join("other"), base.join("way")).unwrap();
        // As if the link had come right after the path was resolved.
        let path = base.join("way/sub").into_os_string().into_string().unwrap();
        assert_eq!(root(&path).unwrap_err().to_string(), LINK);
        assert!(root(base.join("other/sub").to_str().unwrap()).is_ok());
        assert!(root("/").is_ok());
        // The window may name a folder through links and learns the real one.
        let reply = Window::connect().ask(json!({"op":"open", "folder":path}));
        assert_eq!(reply["root"], json!(base.join("other/sub")));
    }

    /// Many servers let everybody pass through a folder without showing its names.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_folder_that_only_lets_pass_is_no_obstacle() {
        use std::os::unix::fs::PermissionsExt;
        let window = Window::new();
        let private = window.project().join("private");
        fs::create_dir_all(private.join("open")).unwrap();
        fs::write(private.join("open/file"), "text").unwrap();
        let mode = |path: &Path, mode| {
            fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        };
        mode(&private, 0o311);
        let mut above = Window::connect();
        above.ask(json!({"op":"open", "folder":private.join("open")}));
        let list = above.ask(json!({"op":"list", "path":""}));
        let mut project = Window::connect();
        project.ask(json!({"op":"open", "folder":window.project()}));
        let inside = project.ask(json!({"op":"list", "path":"private/open"}));
        let read = project.ask(json!({"op":"read", "path":"private/open/file", "most":9}));
        let closed = project.ask(json!({"op":"list", "path":"private"}));
        // Root may read it all the same.
        let readable = fs::read_dir(&private).is_ok();
        // Before a failure, so that the folder can go.
        mode(&private, 0o755);
        assert_eq!(list["entries"], json!([{"name":"file", "kind":"file"}]));
        assert_eq!(inside, list);
        assert_eq!(read["size"], 4);
        assert_eq!(closed["error"].is_string(), !readable);
    }

    #[test]
    fn a_name_that_is_not_utf8_is_not_silently_missing() {
        let mut window = Window::new();
        let list = json!({"op":"list", "path":""});
        assert_eq!(window.ask(list.clone())["left_out"], false);
        let odd: &std::ffi::OsStr = std::os::unix::ffi::OsStrExt::from_bytes(b"\xff");
        // macOS refuses such a name itself.
        if fs::write(window.project().join(odd), "").is_ok() {
            assert_eq!(window.ask(list)["left_out"], true);
        }
    }

    #[test]
    fn a_folder_comes_first_and_only_once() {
        let mut window = Window::connect();
        for request in [
            json!({"op":"list", "path":""}),
            json!({"op":"more"}),
            json!({"op":"next"}),
            json!({"op":"open", "folder":"relative"}),
            json!({"op":"open", "folder":"/nowhere/at/all"}),
            json!({"op":"open", "folder":"/", "newer":1}),
            json!({"op":"write", "path":"a"}),
        ] {
            window.refused(request);
        }
        assert_eq!(window.ask(json!({"op":"open", "folder":"/"}))["root"], "/");
    }

    #[test]
    fn a_pipe_does_not_wait_and_is_no_file() {
        let mut window = Window::new();
        let pipe = window.project().join("pipe");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        let list = window.ask(json!({"op":"list", "path":""}));
        assert_eq!(list["entries"][0]["kind"], "other");
        assert_eq!(
            window.refused(json!({"op":"read", "path":"pipe", "most":9})),
            IRREGULAR
        );
        assert_eq!(
            window.refused(json!({"op":"read", "path":"pipe", "most":9})),
            IRREGULAR
        );
    }

    #[test]
    fn a_large_folder_comes_in_pages_up_to_a_limit() {
        let mut window = Window::new();
        for i in 0..SHOWN + 2 {
            fs::write(window.project().join(format!("{i:05}")), "").unwrap();
        }
        let mut page = window.ask(json!({"op":"list", "path":""}));
        let mut found = 0;
        loop {
            let entries = page["entries"].as_array().unwrap();
            assert_eq!(entries.len(), PAGE);
            assert_eq!(entries[0]["name"], format!("{found:05}"));
            assert_eq!(page["left_out"], true);
            found += PAGE;
            if page["more"] == false {
                break;
            }
            page = window.ask(json!({"op":"more"}));
        }
        assert_eq!(found, SHOWN);
    }

    #[test]
    fn a_file_comes_in_parts_up_to_a_limit() {
        let mut window = Window::new();
        let path = window.project().join("log");
        let most = 4 * PART;
        fs::write(&path, vec![b'x'; MOST + 1]).unwrap();
        window.ask(json!({"op":"read", "path":"log", "most":MOST + 1}));
        let mut sum = 0;
        loop {
            let (part, bytes) = window.next();
            sum += bytes.len();
            if part["end"] == true {
                break;
            }
        }
        assert_eq!(sum, MOST);
        let read = json!({"op":"read", "path":"log", "most":most});
        assert_eq!(window.ask(read.clone())["size"], MOST + 1);
        for i in 1..=4 {
            let (part, bytes) = window.next();
            assert_eq!(bytes, vec![b'x'; PART]);
            assert_eq!(part["end"], i == 4);
        }
        window.refused(json!({"op":"next"}));
        // All parts are from the moment of the request.
        fs::write(&path, [vec![b'1'; PART], b"2".into()].concat()).unwrap();
        window.ask(read);
        fs::write(&path, "three").unwrap();
        assert_eq!(window.next().1, vec![b'1'; PART]);
        assert_eq!(window.next().1, b"2");
        fs::write(&path, "").unwrap();
        assert_eq!(
            window.ask(json!({"op":"read", "path":"log", "most":most}))["size"],
            0
        );
        assert_eq!(window.next().0, json!({"bytes":0, "end":true}));
    }

    #[test]
    fn a_file_that_is_written_or_replaced_has_changed() {
        let folder = tempfile::tempdir().unwrap();
        let (file, new) = (folder.path().join("a"), folder.path().join("b"));
        let look = || rustix::fs::lstat(&file).unwrap();
        fs::write(&file, "one").unwrap();
        let first = look();
        assert!(unchanged(&first, &look()));
        fs::write(&file, "three").unwrap();
        assert!(!unchanged(&first, &look()));
        // The same size and time, but another file.
        let second = look();
        fs::write(&new, "seven").unwrap();
        let time = fs::metadata(&file).unwrap().modified().unwrap();
        File::options()
            .write(true)
            .open(&new)
            .unwrap()
            .set_modified(time)
            .unwrap();
        fs::rename(&new, &file).unwrap();
        assert!(!unchanged(&second, &look()));
    }

    #[test]
    fn a_window_that_leaves_ends_everything() {
        let (left, gone) = std::sync::mpsc::channel();
        static LEFT: std::sync::Mutex<Option<std::sync::mpsc::Sender<()>>> =
            std::sync::Mutex::new(None);
        *LEFT.lock().unwrap() = Some(left);
        let start = |request: &[u8]| {
            let (mut ours, theirs) = UnixStream::pair().unwrap();
            thread::spawn(|| {
                serve(theirs, || {
                    LEFT.lock().unwrap().as_ref().unwrap().send(()).unwrap()
                })
            });
            // macOS refuses to set up a socket whose other end has closed already.
            ours.read_exact(&mut [0; b"{\"ok\":true}\n".len()]).unwrap();
            ours.write_all(request).unwrap();
            ours
        };
        let wait = || gone.recv_timeout(Duration::from_secs(5)).unwrap();
        drop(start(b""));
        wait();
        let _open = start(&vec![b' '; LONGEST_REQUEST as usize + 1]);
        wait();
        let _open = start(format!("{}\n", json!({"op":"put", "bytes":PART + 1})).as_bytes());
        wait();
    }
}
