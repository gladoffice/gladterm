//! One FSEvents stream for all watched directories. The system reports whole
//! trees by path, so entries of other directories are dropped on arrival. A
//! directory that takes the place of a deleted one needs no new watch.
use super::Changes;
use async_channel::{Receiver, Sender, TryRecvError};
use core_foundation::{
    array::{CFArray, CFArrayRef},
    base::{CFType, TCFType},
    dictionary::CFDictionary,
    number::CFNumber,
    string::CFString,
};
use dispatch2::{DispatchQueue, DispatchRetained};
use std::{
    collections::{HashMap, HashSet},
    ffi::c_void,
    io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    ptr::null,
};

type Callback =
    extern "C" fn(*const c_void, *const c_void, usize, CFArrayRef, *const u32, *const u64);

#[repr(C)]
struct Context {
    version: isize,
    info: *mut c_void,
    retain: Option<extern "C" fn(*const c_void) -> *const c_void>,
    release: Option<extern "C" fn(*mut c_void)>,
    describe: Option<extern "C" fn(*const c_void) -> *const c_void>,
}

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn FSEventStreamCreate(
        allocator: *const c_void,
        callback: Callback,
        context: *const Context,
        paths: CFArrayRef,
        since: u64,
        latency: f64,
        flags: u32,
    ) -> *mut c_void;
    fn FSEventStreamSetDispatchQueue(stream: *mut c_void, queue: *const DispatchQueue);
    fn FSEventStreamSetExclusionPaths(stream: *mut c_void, paths: CFArrayRef) -> u8;
    fn FSEventStreamStart(stream: *mut c_void) -> u8;
    fn FSEventStreamStop(stream: *mut c_void);
    fn FSEventStreamInvalidate(stream: *mut c_void);
    fn FSEventStreamRelease(stream: *mut c_void);
    fn FSEventStreamGetLatestEventId(stream: *mut c_void) -> u64;
    fn FSEventsGetCurrentEventId() -> u64;
}

// Creation flags: Core Foundation values, no delay for the first event, one
// event per file, and the inode with each path.
const DETAILS: u32 = 0x1 | 0x2 | 0x10 | 0x40;
const LATENCY: f64 = 0.05;

// Event flags.
const LOST: u32 = 0x1 | 0x2 | 0x4;
const LISTED: u32 = 0x100 | 0x200 | RENAMED; // Created, removed or renamed.
const RENAMED: u32 = 0x800;
const TOUCHED: u32 = 0x400 | 0x1000 | 0x4000 | 0x8000; // Contents, owner or attributes.

struct Event {
    path: PathBuf,
    inode: u64,
    flags: u32,
}

extern "C" fn receive(
    _: *const c_void,
    sender: *const c_void,
    count: usize,
    events: CFArrayRef,
    flags: *const u32,
    _: *const u64,
) {
    // SAFETY: the system passes live arrays with one item for each event, and
    // the stream owns the sender until its release.
    let (sender, events, flags) = unsafe {
        (
            &*sender.cast::<Sender<Vec<Event>>>(),
            CFArray::<CFDictionary<CFString, CFType>>::wrap_under_get_rule(events),
            std::slice::from_raw_parts(flags, count),
        )
    };
    let (path, inode) = (
        CFString::from_static_string("path"),
        CFString::from_static_string("fileID"),
    );
    let list = events.iter().zip(flags).filter_map(|(event, &flags)| {
        Some(Event {
            path: event
                .find(&path)?
                .downcast::<CFString>()?
                .to_string()
                .into(),
            inode: event
                .find(&inode)
                .and_then(|id| id.downcast::<CFNumber>()?.to_i64())
                .unwrap_or_default() as u64,
            flags,
        })
    });
    let _ = sender.try_send(list.collect());
}

extern "C" fn release(sender: *mut c_void) {
    // SAFETY: Stream::new gave up this box and the stream releases it once.
    drop(unsafe { Box::from_raw(sender.cast::<Sender<Vec<Event>>>()) });
}

struct Stream(*mut c_void);

// SAFETY: these functions may be called from any thread, one at a time.
unsafe impl Send for Stream {}

impl Stream {
    fn new(
        roots: &[PathBuf],
        ignored: Option<&Path>,
        since: u64,
        sender: Sender<Vec<Event>>,
        queue: &DispatchQueue,
    ) -> io::Result<Self> {
        let array = |paths: &[&Path]| {
            let names = paths.iter().map(|p| CFString::new(&p.to_string_lossy()));
            CFArray::from_CFTypes(&names.collect::<Vec<_>>())
        };
        let roots = array(&roots.iter().map(PathBuf::as_path).collect::<Vec<_>>());
        let context = Context {
            version: 0,
            info: Box::into_raw(Box::new(sender)).cast(),
            retain: None,
            release: Some(release),
            describe: None,
        };
        // SAFETY: the system copies the context and the paths.
        unsafe {
            let stream = FSEventStreamCreate(
                null(),
                receive,
                &context,
                roots.as_concrete_TypeRef(),
                since,
                LATENCY,
                DETAILS,
            );
            if stream.is_null() {
                return Err(io::ErrorKind::Unsupported.into());
            }
            FSEventStreamSetDispatchQueue(stream, queue);
            if let Some(path) = ignored {
                // Without this the events arrive and are dropped here.
                FSEventStreamSetExclusionPaths(stream, array(&[path]).as_concrete_TypeRef());
            }
            let stream = Self(stream);
            if FSEventStreamStart(stream.0) == 0 {
                return Err(io::ErrorKind::Unsupported.into());
            }
            Ok(stream)
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: the stream is live and has a queue.
        unsafe {
            FSEventStreamStop(self.0);
            FSEventStreamInvalidate(self.0);
            FSEventStreamRelease(self.0);
        }
    }
}

pub(super) struct Group {
    stream: Option<Stream>,
    queue: DispatchRetained<DispatchQueue>,
    events: (Sender<Vec<Event>>, Receiver<Vec<Event>>),
    // Events name real paths. A subscribed path can contain a link such as /tmp.
    paths: HashMap<PathBuf, PathBuf>,
    roots: Vec<PathBuf>,
    ignored: Option<PathBuf>,
}

impl Group {
    pub(super) fn new() -> io::Result<Self> {
        Ok(Self {
            stream: None,
            queue: DispatchQueue::new("gladterm.files", None),
            events: async_channel::unbounded(),
            paths: HashMap::new(),
            roots: vec![],
            ignored: None,
        })
    }

    // Register before requesting the initial listing, so a change during
    // enumeration always has a corresponding follow-up scan.
    pub(super) fn update(&mut self, paths: HashSet<PathBuf>) -> Changes {
        let old: HashSet<_> = self.paths.drain().map(|(_, path)| path).collect();
        let directories = paths.difference(&old).cloned().collect();
        self.paths = paths
            .into_iter()
            .map(|path| (path.canonicalize().unwrap_or_else(|_| path.clone()), path))
            .collect();
        // One stream reports everything below its roots.
        let mut roots: Vec<_> = (self.paths.keys())
            .filter(|path| !path.ancestors().skip(1).any(|p| self.paths.contains_key(p)))
            .cloned()
            .collect();
        roots.sort_unstable();
        // Every application keeps writing below ~/Library.
        let ignored = std::env::home_dir()
            .and_then(|home| home.join("Library").canonicalize().ok())
            .filter(|library| !self.paths.keys().any(|path| path.starts_with(library)));
        if roots != self.roots || ignored != self.ignored {
            // SAFETY: the old stream is live. Its successor continues after
            // the last event that it delivered.
            let since = unsafe {
                match &self.stream {
                    Some(stream) => FSEventStreamGetLatestEventId(stream.0),
                    None => FSEventsGetCurrentEventId(),
                }
            };
            self.stream = None;
            if !roots.is_empty() {
                let sender = self.events.0.clone();
                self.stream =
                    Stream::new(&roots, ignored.as_deref(), since, sender, &self.queue).ok();
            }
            self.roots = if self.stream.is_some() { roots } else { vec![] };
            self.ignored = ignored;
        }
        Changes {
            subscription: true,
            directories,
            ..Default::default()
        }
    }

    /// Wait for at least one event in a watched directory and collect what has
    /// arrived.
    pub(super) async fn changed(&mut self, changes: &mut Changes) -> io::Result<()> {
        loop {
            let events = self.events.1.recv().await.map_err(io::Error::other)?;
            if self.apply(events, changes) {
                return Ok(());
            }
        }
    }

    pub(super) fn drain(&mut self, changes: &mut Changes) -> io::Result<()> {
        let mut found = false;
        // Yield regularly even while another program is generating files.
        for _ in 0..32 {
            match self.events.1.try_recv() {
                Ok(events) => found |= self.apply(events, changes),
                Err(TryRecvError::Empty) if found => break,
                Err(TryRecvError::Empty) => return Err(io::ErrorKind::WouldBlock.into()),
                Err(e) => return Err(io::Error::other(e)),
            }
        }
        Ok(())
    }

    /// False if no event concerns a watched directory.
    fn apply(&self, events: Vec<Event>, changes: &mut Changes) -> bool {
        let mut found = false;
        for Event { path, inode, flags } in events {
            if flags & LOST != 0 {
                let below = self
                    .paths
                    .iter()
                    .filter(|(real, _)| real.starts_with(&path));
                changes
                    .directories
                    .extend(below.map(|(_, dir)| dir.clone()));
                found = true;
                continue;
            }
            if flags & LISTED != 0
                && let Some(directory) = self.paths.get(&path)
            {
                changes.directories.insert(directory.clone());
                found = true;
            }
            let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
                continue;
            };
            let Some(directory) = self.paths.get(parent) else {
                continue;
            };
            found = true;
            let entry = directory.join(name);
            if flags & RENAMED != 0 {
                // Both names of a renamed entry arrive with its inode, the old
                // one first. Only the new one still leads to it.
                if path.symlink_metadata().is_ok_and(|m| m.ino() == inode) {
                    if let Some(from) = changes.moved.remove(&inode)
                        && from != entry
                    {
                        changes.renamed.push((from, entry.clone()));
                    }
                } else {
                    changes.moved.entry(inode).or_insert_with(|| entry.clone());
                }
            }
            if flags & LISTED != 0 {
                changes.directories.insert(directory.clone());
            }
            if flags & TOUCHED != 0 {
                changes.metadata.insert(entry);
            }
        }
        found
    }

    // Call once the events have settled. A file whose old name exists again
    // was moved aside as a backup, not renamed.
    pub(super) fn finish(&mut self, changes: &mut Changes) {
        changes.renamed.retain(|(from, to)| {
            from.symlink_metadata().is_err() || to.symlink_metadata().is_ok_and(|m| m.is_dir())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        time::{Duration, Instant},
    };

    fn until(group: &mut Group, done: impl Fn(&Changes) -> bool) -> Changes {
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut changes = Changes::default();
        while !done(&changes) {
            assert!(Instant::now() < deadline, "no event arrived");
            std::thread::sleep(Duration::from_millis(20));
            let _ = group.drain(&mut changes);
        }
        group.finish(&mut changes);
        changes
    }

    #[test]
    fn events_keep_the_subscribed_paths_and_skip_other_directories() {
        let dir = tempfile::tempdir().unwrap();
        let (root, child) = (dir.path().to_owned(), dir.path().join("child"));
        let (from, to) = (child.join("input"), root.join("output"));
        fs::create_dir_all(child.join("closed")).unwrap();
        let mut group = Group::new().unwrap();
        let both = HashSet::from([root.clone(), child.clone()]);
        assert_eq!(group.update(both.clone()).directories, both);
        assert!(group.update(both).directories.is_empty());
        fs::write(child.join("closed/file"), "").unwrap();
        fs::write(&from, "text").unwrap();
        let changes = until(&mut group, |c| c.metadata.contains(&from));
        assert!(changes.directories.contains(&child));
        assert!(!changes.directories.contains(&child.join("closed")));
        fs::rename(&from, &to).unwrap();
        let changes = until(&mut group, |c| !c.renamed.is_empty());
        assert_eq!(changes.renamed, [(from, to)]);
    }

    #[test]
    fn a_replaced_directory_is_still_watched() {
        let dir = tempfile::tempdir().unwrap();
        let (root, child) = (dir.path().to_owned(), dir.path().join("child"));
        fs::create_dir(&child).unwrap();
        let mut group = Group::new().unwrap();
        group.update(HashSet::from([root, child.clone()]));
        fs::remove_dir(&child).unwrap();
        fs::create_dir(&child).unwrap();
        until(&mut group, |c| c.directories.contains(&child));
        let file = child.join("file");
        fs::write(&file, "text").unwrap();
        until(&mut group, |c| c.metadata.contains(&file));
    }
}
