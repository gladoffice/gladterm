//! A private copy of the visible messages of each transcript. It only decides
//! which records a search has to read. The transcript itself supplies every
//! result, so an index can never show something that is no longer there.
//! Each transcript has its own file. A search reads what has none directly and
//! leaves it to a thread, which writes the file afterwards. Typing never waits
//! for that thread or stops it. Readers always see a complete file.
use super::*;
use crate::{
    file_index::path_key,
    platform::{
        files::{Inspect, MetadataExt},
        process,
    },
};
use serde_json::json;
use std::{
    collections::HashSet,
    ffi::OsString,
    io::Write,
    sync::Mutex,
    thread,
    time::{Duration, SystemTime},
};

/// Another version can recognize other messages. The number is also in VERSION.
const MAGIC: &[u8] = concat!("GladTerm messages 5 ", env!("CARGO_PKG_VERSION"), "\n").as_bytes();
/// Windows of two versions can be open at once. Each has a folder of its own,
/// or both would delete what the other one just wrote.
pub(super) const VERSION: &str = concat!("5-", env!("CARGO_PKG_VERSION"));
/// How long the folder of another version stays after its last change.
const UNUSED: Duration = Duration::from_secs(7 * 24 * 3600);
/// Older messages of a transcript with more text are read from it as before.
const TEXT_LIMIT: usize = if cfg!(test) { 64 } else { 32 * 1024 } * 1024;
/// All transcripts together. The most recent ones come first.
const TOTAL_LIMIT: u64 = 512 * 1024 * 1024;
/// A search reads this much new data itself instead of saving it each time.
const TAIL_LIMIT: u64 = if cfg!(test) { 1 } else { 256 } * 1024;
/// Removing a smaller file makes no room worth another build.
const SMALL: u64 = 4096;
const BUILDING: &str = ".building";

/// What a record can do to a search. Every other one changes nothing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
enum Kind {
    User,
    Assistant,
    /// The text lists the paths, one per line.
    Edit,
    /// Neither text nor JSON.
    Broken,
    Oversized,
}

struct Record<'a> {
    kind: Kind,
    offset: u64,
    length: usize,
    text: &'a str,
}

impl<'a> Record<'a> {
    fn write(&self, out: &mut Vec<u8>) {
        out.push(self.kind as u8);
        out.extend(self.offset.to_le_bytes());
        out.extend((self.length as u32).to_le_bytes());
        put_bytes(out, self.text.as_bytes());
    }

    fn read(input: &mut &'a [u8]) -> Option<Self> {
        let kind = match take::<1>(input)?[0] {
            0 => Kind::User,
            1 => Kind::Assistant,
            2 => Kind::Edit,
            3 => Kind::Broken,
            4 => Kind::Oversized,
            _ => return None,
        };
        let offset = u64::from_le_bytes(take(input)?);
        let length = u32::from_le_bytes(take(input)?) as usize;
        let text = take_bytes(input)?;
        Some(Self {
            kind,
            offset,
            length,
            text: std::str::from_utf8(text).ok()?,
        })
    }
}

fn take<const N: usize>(input: &mut &[u8]) -> Option<[u8; N]> {
    let (value, rest) = input.split_first_chunk()?;
    *input = rest;
    Some(*value)
}

fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend((bytes.len() as u32).to_le_bytes());
    out.extend(bytes);
}

fn take_bytes<'a>(input: &mut &'a [u8]) -> Option<&'a [u8]> {
    let length = u32::from_le_bytes(take(input)?) as usize;
    let (bytes, rest) = input.split_at_checked(length)?;
    *input = rest;
    Some(bytes)
}

/// The indexed part of one transcript.
pub(super) struct Rows {
    pub range: Range<u64>,
    /// The hash of the transcript up to the end of the range.
    digest: u64,
    /// What a compressed Codex transcript says about itself, or null. Only
    /// unpacking it would tell this again.
    pub head: Value,
    /// The newest one first.
    records: Vec<u8>,
}

/// A record to read from the transcript.
pub(super) struct Wanted {
    offset: u64,
    /// None if it is too large.
    length: Option<usize>,
}

impl Rows {
    /// The records that a search of a transcript of this length has to read.
    pub fn wanted(&self, target: &Target, length: u64, cancelled: &AtomicBool) -> Vec<Wanted> {
        let mut wanted = vec![];
        // An edit leads to the prompt before it. The newer text can start with
        // one, and the search leaves out what it does not need.
        let mut pending = self.range.end < length;
        let mut input = self.records.as_slice();
        while !cancelled.load(Ordering::Relaxed)
            && let Some(record) = Record::read(&mut input)
        {
            let found = match target {
                Target::Text { filter, .. } => {
                    let role = match record.kind {
                        Kind::User => Some(Role::User),
                        Kind::Assistant => Some(Role::Assistant),
                        _ => None,
                    };
                    role.is_some_and(|role| filter.takes(role))
                        && !target.excerpts(record.text).is_empty()
                }
                Target::Related(paths) => {
                    let edit = record.kind == Kind::Edit
                        && paths.iter().any(|path| {
                            path.file_name()
                                .and_then(|name| name.to_str())
                                .is_none_or(|name| record.text.contains(name))
                        });
                    let found = pending || edit;
                    pending = match record.kind {
                        Kind::User | Kind::Broken | Kind::Oversized => false,
                        Kind::Assistant | Kind::Edit => found,
                    };
                    found
                }
            };
            // The search counts every record that is too large.
            if found || record.kind == Kind::Oversized {
                wanted.push(Wanted {
                    offset: record.offset,
                    length: (record.kind != Kind::Oversized).then_some(record.length),
                });
            }
        }
        wanted
    }
}

pub(super) fn visit(
    log: &mut Log,
    wanted: &[Wanted],
    cancelled: &AtomicBool,
    mut visit: impl FnMut(u64, Option<&[u8]>) -> bool,
) -> io::Result<bool> {
    for record in wanted {
        if cancelled.load(Ordering::Relaxed) {
            return Ok(false);
        }
        let length = record.length;
        let row = length.map(|length| log.record(record.offset, Some(length)));
        if !visit(record.offset, row.transpose()?.as_deref()) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The version of a transcript that an index belongs to.
#[derive(PartialEq)]
pub(super) struct Stamp {
    length: u64,
    file: u64,
    time: u64,
}

impl Stamp {
    fn of(log: &Log) -> io::Result<Self> {
        match log {
            Log::Lines(file) | Log::Packed(file, _) => Self::of_file(file),
            Log::Session(session) => Ok(Self {
                length: session.end(),
                file: 0,
                time: session.digest(u64::MAX),
            }),
        }
    }

    pub fn of_file(file: &fs::File) -> io::Result<Self> {
        let info = file.info()?;
        let time = (
            info.mtime(),
            info.mtime_nsec(),
            info.ctime(),
            info.ctime_nsec(),
        );
        Ok(Self {
            length: info.len(),
            file: info.ino(),
            time: hash(&time),
        })
    }
}

fn hash(value: &(impl Hash + ?Sized)) -> u64 {
    let mut hash = DefaultHasher::new();
    value.hash(&mut hash);
    hash.finish()
}

/// Both ends of the indexed part, to recognize a file that only grew. A
/// database gives the versions of all messages in it.
fn ends(log: &mut Log, end: u64) -> io::Result<u64> {
    let mut file = match log {
        Log::Session(session) => return Ok(session.digest(end)),
        _ => log.lines()?,
    };
    let mut bytes = [0; 8192];
    let half = end.min(4096) as usize;
    file.seek(SeekFrom::Start(0))?;
    file.read_exact(&mut bytes[..half])?;
    file.seek(SeekFrom::Start(end - half as u64))?;
    file.read_exact(&mut bytes[half..2 * half])?;
    Ok(hash(&bytes[..2 * half]))
}

pub(super) fn folder() -> Option<PathBuf> {
    Some(files::state_dir().ok()?.join("conversation-index"))
}

pub(super) struct Index {
    /// 1.0.0-alpha.1 keeps its files directly in it.
    root: PathBuf,
    dir: PathBuf,
}

impl Index {
    /// None if there is no private place for it. A search then reads the
    /// transcripts as if there were no index.
    pub fn open(root: PathBuf) -> Option<Self> {
        let dir = root.join(VERSION);
        for dir in [&root, &dir] {
            files::create_private_dir(dir).ok()?;
            if !files::private_dir(dir) {
                return None;
            }
        }
        Some(Self { root, dir })
    }

    /// The files of other versions, and when their folder last changed.
    fn others(&self) -> Vec<(fs::DirEntry, Option<SystemTime>)> {
        let mut files = vec![];
        let mut dirs = vec![self.root.clone()];
        while let Some(dir) = dirs.pop() {
            let changed = dir.metadata().and_then(|info| info.modified()).ok();
            for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
                match entry.file_type() {
                    Ok(kind) if kind.is_file() && ours(&entry) => files.push((entry, changed)),
                    Ok(kind) if kind.is_dir() && dir == self.root && entry.path() != self.dir => {
                        dirs.push(entry.path());
                    }
                    _ => {}
                }
            }
        }
        files
    }

    /// Given all transcripts and the database whose sessions are among them,
    /// remove the indexes of deleted ones.
    pub fn clean(&self, sources: &[Source], listed: Option<&Path>) {
        let gone = |path: PathBuf| match path.parent() {
            Some(database) if database.is_file() => Some(database) == listed,
            _ => path
                .symlink_metadata()
                .is_err_and(|e| e.kind() == io::ErrorKind::NotFound),
        };
        let names = sources.iter().map(|source| name(&source.path()));
        let names = names.collect::<HashSet<_>>();
        let files = fs::read_dir(&self.dir).into_iter().flatten().flatten();
        for entry in files.filter(ours) {
            let old = if building(&entry) {
                // Another process may be writing it, or have crashed.
                let modified = entry.metadata().and_then(|info| info.modified());
                modified.is_ok_and(|time| time + Duration::from_secs(3600) < SystemTime::now())
            } else {
                // It can also belong to another CLAUDE_CONFIG_DIR.
                !names.contains(&entry.file_name()) && indexed_path(&entry.path()).is_none_or(gone)
            };
            if old {
                let _ = fs::remove_file(entry.path());
            }
        }
        // Nobody else may ever remove these. Another version builds again what
        // it misses.
        for (entry, _) in self.others() {
            if !building(&entry) && !names.contains(&entry.file_name()) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    /// What is saved about the transcript and still true.
    pub fn load(&self, source: &Source, log: &mut Log) -> Option<Rows> {
        let path = source.path();
        let mut data = vec![];
        open_index(&self.dir.join(name(&path)))?
            .take((TEXT_LIMIT + 2 * RECORD_LIMIT) as u64)
            .read_to_end(&mut data)
            .ok()?;
        let input = &mut data.as_slice();
        let saved = u64::from_le_bytes(take(input)?);
        let mut header = take_bytes(input)?;
        if saved != hash(&(header, *input))
            || take_bytes(&mut header)? != path.as_os_str().as_encoded_bytes()
        {
            return None;
        }
        let mut number = || Some(u64::from_le_bytes(take(&mut header)?));
        let stamp = Stamp {
            length: number()?,
            file: number()?,
            time: number()?,
        };
        let range = number()?..number()?;
        let (ends_then, digest) = (number()?, number()?);
        let head = serde_json::from_slice(take_bytes(&mut header)?).ok()?;
        let now = Stamp::of(log).ok()?;
        let same = now.length == stamp.length && now.time == stamp.time;
        // The last message in a database can change without a new one.
        // A compressed file is always complete.
        let grew = match log {
            Log::Lines(_) => now.length > stamp.length,
            Log::Packed(..) => false,
            Log::Session(_) => true,
        };
        if now.file != stamp.file || !(same || grew && ends(log, range.end).ok()? == ends_then) {
            return None;
        }
        let start = data.len() - input.len();
        data.drain(..start);
        Some(Rows {
            range,
            digest,
            head,
            records: data,
        })
    }
}

/// Whether this transcript should get a new index.
pub(super) fn outdated(rows: Option<&Rows>, log: &Log) -> io::Result<bool> {
    if rows.is_some() && matches!(log, Log::Packed(..)) {
        return Ok(false);
    }
    let (end, limit) = rows.map_or((0, 0), |rows| (rows.range.end, TAIL_LIMIT));
    Ok(log.bytes_from(end)? > limit)
}

struct Saved {
    /// When the transcript changed.
    modified: SystemTime,
    size: u64,
    path: PathBuf,
}

pub(super) struct Builder {
    index: Index,
    /// The oldest transcript is last.
    saved: Vec<Saved>,
    pub limit: u64,
}

impl Builder {
    pub fn open(dir: PathBuf) -> Option<Self> {
        let index = Index::open(dir)?;
        let mut saved = vec![];
        for entry in fs::read_dir(&index.dir).ok()?.flatten().filter(ours) {
            let path = entry.path();
            // Another version may have left it.
            if !building(&entry) && open_index(&path).is_none() && fs::remove_file(&path).is_ok() {
                continue;
            }
            if let Ok(info) = entry.metadata() {
                saved.push(Saved {
                    modified: info.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                    size: info.len(),
                    path,
                });
            }
        }
        for (entry, changed) in index.others() {
            let unused = changed.is_some_and(|time| time + UNUSED < SystemTime::now());
            if unused && fs::remove_file(entry.path()).is_ok() {
                // This keeps the folder if it still holds another one.
                let _ = entry.path().parent().map(fs::remove_dir);
            } else if let Ok(info) = entry.metadata() {
                // They count, and they are the first to make room.
                saved.push(Saved {
                    modified: SystemTime::UNIX_EPOCH,
                    size: info.len(),
                    path: entry.path(),
                });
            }
        }
        saved.sort_unstable_by_key(|file| std::cmp::Reverse(file.modified));
        Some(Self {
            index,
            saved,
            limit: TOTAL_LIMIT,
        })
    }

    /// Read what is new in the transcript and save the result. An error means
    /// that nothing can be saved.
    pub fn update(&mut self, source: &Source) -> io::Result<()> {
        // A transcript that cannot be read is searched directly.
        let Ok(mut log) = source.open() else {
            return Ok(());
        };
        let modified = match &log {
            Log::Lines(file) | Log::Packed(file, _) => match file.metadata() {
                Ok(info) => info.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                Err(_) => return Ok(()),
            },
            Log::Session(_) => source.modified,
        };
        match self.read(source, &mut log) {
            Some((stamp, rows, ends)) => self.save(source, modified, &stamp, rows, ends),
            None => Ok(()),
        }
    }

    /// None if there is nothing to do or the transcript cannot be read.
    fn read(&self, source: &Source, log: &mut Log) -> Option<(Stamp, Rows, u64)> {
        let stamp = Stamp::of(log).ok()?;
        let saved = self.index.load(source, log);
        if !outdated(saved.as_ref(), log).ok()? {
            return None;
        }
        // Without room only its place was saved. There may be room now.
        let saved = saved.filter(|rows| !rows.range.is_empty());
        let from = saved.as_ref().map_or(0, |rows| rows.range.end);
        let end = match log {
            Log::Packed(..) => log.end().ok()?,
            _ => stamp.length,
        };
        let mut rows = build(source.agent, log, from..end)?;
        let (old, new) = digests(log, from, rows.range.end).ok()?;
        if let Some(saved) = saved {
            let fits = rows.records.len() + saved.records.len() <= TEXT_LIMIT;
            if old == saved.digest && rows.range.start == from && fits {
                rows.range.start = saved.range.start;
                rows.records.extend(saved.records);
            } else if old != saved.digest || rows.range.start == from {
                // The indexed part changed too, or the oldest text has to go.
                rows = build(source.agent, log, 0..end)?;
            }
        }
        rows.digest = new;
        if source.packed() {
            let head = codex_header(log).ok()?;
            rows.head = json!({"id": head["id"], "cwd": head["cwd"], "source": head["source"]});
        }
        let ends = ends(log, rows.range.end).ok()?;
        Some((stamp, rows, ends))
    }

    fn save(
        &mut self,
        source: &Source,
        modified: SystemTime,
        stamp: &Stamp,
        mut rows: Rows,
        ends: u64,
    ) -> io::Result<()> {
        let path = source.path();
        let target = self.index.dir.join(name(&path));
        // Comparing the parts of the paths takes far longer, and this runs for
        // each of up to tens of thousands of transcripts.
        self.saved
            .retain(|saved| saved.path.as_os_str() != target.as_os_str());
        if !self.make_room(modified, rows.records.len() as u64) {
            // Remember that this one is read directly, or every search would
            // lead to another build.
            rows.range.start = rows.range.end;
            rows.records = vec![];
        }
        let mut header = vec![];
        put_bytes(&mut header, path.as_os_str().as_encoded_bytes());
        for number in [
            stamp.length,
            stamp.file,
            stamp.time,
            rows.range.start,
            rows.range.end,
            ends,
            rows.digest,
        ] {
            header.extend(number.to_le_bytes());
        }
        put_bytes(&mut header, rows.head.to_string().as_bytes());
        let mut start = MAGIC.to_vec();
        start.extend(hash(&(header.as_slice(), rows.records.as_slice())).to_le_bytes());
        put_bytes(&mut start, &header);
        let mut staged = tempfile::Builder::new()
            .suffix(BUILDING)
            .tempfile_in(&self.index.dir)?;
        staged.write_all(&start)?;
        staged.write_all(&rows.records)?;
        // The age of the transcript decides which index has to go.
        staged.as_file().set_modified(modified)?;
        files::publish(staged, &target)?;
        let saved = Saved {
            modified,
            size: (start.len() + rows.records.len()) as u64,
            path: target,
        };
        let place = self
            .saved
            .partition_point(|other| other.modified > modified);
        self.saved.insert(place, saved);
        Ok(())
    }

    /// Remove the indexes of older transcripts if that is enough. Another
    /// process can add files meanwhile, but the next builder counts them.
    fn make_room(&mut self, modified: SystemTime, size: u64) -> bool {
        let older = |saved: &Saved| saved.modified < modified && saved.size > SMALL;
        let mut used = self.saved.iter().map(|saved| saved.size).sum::<u64>() + size;
        let free = self.saved.iter().filter(|saved| older(saved));
        if used - free.map(|saved| saved.size).sum::<u64>() > self.limit {
            return false;
        }
        while used > self.limit {
            let Some(place) = self.saved.iter().rposition(older) else {
                return false;
            };
            let old = self.saved.remove(place);
            if fs::remove_file(old.path).is_ok() {
                used -= old.size;
            }
        }
        true
    }
}

/// The transcripts that the last search read without an index. One thread at a
/// time works on them.
struct Work {
    running: bool,
    sources: Vec<Source>,
    stops: usize,
}

static WORK: Mutex<Work> = Mutex::new(Work {
    running: false,
    sources: vec![],
    stops: 0,
});

/// Index these transcripts with low priority, the first one first. A newer
/// search replaces those that have not started. The current one is always
/// finished, so a large transcript gets its index while the user types. Nothing
/// starts if `stops` has changed since the search began: closing its window also
/// cancels the search, which comes here only later.
pub(super) fn build_later(dir: PathBuf, mut sources: Vec<Source>, stops: usize) {
    if sources.is_empty() {
        return;
    }
    sources.reverse();
    let mut work = WORK.lock().unwrap();
    if work.stops != stops {
        return;
    }
    work.sources = sources;
    if work.running {
        return;
    }
    let thread = thread::Builder::new().name("history-index".into());
    work.running = thread
        .spawn(move || {
            process::lower_priority();
            let mut builder = Builder::open(dir);
            loop {
                let mut work = WORK.lock().unwrap();
                if builder.is_none() {
                    work.sources.clear();
                }
                let Some(source) = work.sources.pop() else {
                    work.running = false;
                    break;
                };
                drop(work);
                if let Some(ready) = &mut builder
                    && ready.update(&source).is_err()
                {
                    builder = None;
                }
            }
            process::trim_heap();
        })
        .is_ok();
}

/// Leave out everything that has not started.
pub fn stop_indexing() {
    let mut work = WORK.lock().unwrap();
    work.sources.clear();
    work.stops += 1;
}

/// How often that happened.
pub(super) fn stops() -> usize {
    WORK.lock().unwrap().stops
}

/// Whether GladTerm made this file. Nothing else here may be removed.
fn ours(entry: &fs::DirEntry) -> bool {
    building(entry) || entry.path().extension().is_some_and(|e| e == "messages")
}

fn building(entry: &fs::DirEntry) -> bool {
    let name = entry.file_name();
    name.as_encoded_bytes().ends_with(BUILDING.as_bytes())
}

/// Hash the transcript up to both places, to recognize a change in the part
/// that is already indexed.
fn digests(log: &mut Log, old: u64, new: u64) -> io::Result<(u64, u64)> {
    let mut file = match log {
        Log::Session(session) => return Ok((session.digest(old), session.digest(new))),
        _ => log.lines()?,
    };
    let mut hash = DefaultHasher::new();
    let mut buffer = vec![0; 64 * 1024];
    file.seek(SeekFrom::Start(0))?;
    let mut until = |hash: &mut DefaultHasher, length: u64| {
        let mut left = length;
        while left > 0 {
            let part = &mut buffer[..left.min(64 * 1024) as usize];
            file.read_exact(part)?;
            hash.write(part);
            left -= part.len() as u64;
        }
        Ok::<_, io::Error>(hash.finish())
    };
    Ok((until(&mut hash, old)?, until(&mut hash, new - old)?))
}

fn name(transcript: &Path) -> OsString {
    format!("{}.messages", path_key(transcript)).into()
}

/// An index of this version, after its first line.
fn open_index(path: &Path) -> Option<fs::File> {
    let mut file = files::open_no_follow(path).ok()?;
    let info = file.info().ok()?;
    let mut magic = [0; MAGIC.len()];
    file.read_exact(&mut magic).ok()?;
    (info.is_file() && info.mode() & 0o077 == 0 && magic == MAGIC).then_some(file)
}

fn indexed_path(index: &Path) -> Option<PathBuf> {
    let mut start = vec![];
    open_index(index)?
        .take(64 * 1024)
        .read_to_end(&mut start)
        .ok()?;
    let path = files::os_str(take_bytes(&mut start.get(12..)?)?).ok()?;
    Some(path.into())
}

/// None if the transcript cannot be read.
fn build(agent: Agent, log: &mut Log, range: Range<u64>) -> Option<Rows> {
    let mut unfinished = log.unfinished(range.end).ok()?;
    let mut rows = Rows {
        range: range.clone(),
        digest: 0,
        head: Value::Null,
        records: vec![],
    };
    // A broken record only matters between an edit and its prompt. A newer part
    // of the index can end with an edit.
    let mut pending = true;
    let mut full = false;
    let finished = log.recent(
        range,
        &mut Scratch::default(),
        &AtomicBool::new(false),
        |offset, bytes| {
            if std::mem::take(&mut unfinished) {
                rows.range.end = offset;
                return true;
            }
            let mut add = |kind, text: &str| {
                Record {
                    kind,
                    offset,
                    length: bytes.map_or(0, <[u8]>::len),
                    text,
                }
                .write(&mut rows.records);
            };
            let row = bytes.map(gladterm_control::json::parse::<Value>);
            match row {
                None => {
                    add(Kind::Oversized, "");
                    pending = false;
                }
                Some(Err(_)) => {
                    if std::mem::take(&mut pending) {
                        add(Kind::Broken, "");
                    }
                }
                Some(Ok(row)) => {
                    let mut paths = String::new();
                    edits::any(agent, &row, |path| {
                        paths.push_str(path);
                        paths.push('\n');
                        false
                    });
                    if !paths.is_empty() {
                        add(Kind::Edit, &paths);
                        pending = true;
                    }
                    if let Some((role, text)) = message(agent, &row) {
                        let kind = match role {
                            Role::User => Kind::User,
                            Role::Assistant => Kind::Assistant,
                        };
                        add(kind, &text);
                        pending &= role == Role::Assistant;
                    }
                }
            }
            full = rows.records.len() > TEXT_LIMIT;
            if full {
                rows.range.start = offset;
            }
            !full
        },
    );
    (finished.ok()? || full).then_some(rows)
}
