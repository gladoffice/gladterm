//! A private copy of the visible messages of each transcript. It only decides
//! which records a search has to read. The transcript itself supplies every
//! result, so an index can never show something that is no longer there.
//! Each transcript has its own file. A search creates or extends it when it
//! gets there, and readers always see a complete file.
use super::*;
use crate::{
    file_index::path_key,
    platform::{
        files::{Inspect, MetadataExt},
        process,
    },
};
use std::{
    cell::Cell,
    collections::HashSet,
    ffi::OsString,
    io::Write,
    thread,
    time::{Duration, SystemTime},
};

/// Another version can recognize other messages.
const MAGIC: &[u8] = concat!("GladTerm messages 1 ", env!("CARGO_PKG_VERSION"), "\n").as_bytes();
/// Older messages of a transcript with more text are read from it as before.
const TEXT_LIMIT: usize = if cfg!(test) { 64 } else { 32 * 1024 } * 1024;
/// All transcripts together. The oldest ones remain without an index.
const TOTAL_LIMIT: u64 = 512 * 1024 * 1024;
/// A search reads this much new data itself instead of saving it each time.
const TAIL_LIMIT: u64 = if cfg!(test) { 1 } else { 256 } * 1024;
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
    pub fn wanted(&self, target: &Target, cancelled: &AtomicBool) -> Vec<Wanted> {
        let mut wanted = vec![];
        // An edit leads to the prompt before it.
        let mut pending = false;
        let mut input = self.records.as_slice();
        while !cancelled.load(Ordering::Relaxed)
            && let Some(record) = Record::read(&mut input)
        {
            let found = match target {
                Target::Text { .. } => {
                    matches!(record.kind, Kind::User | Kind::Assistant)
                        && !target.excerpts(record.text).is_empty()
                }
                Target::Related(path) => {
                    let edit = record.kind == Kind::Edit
                        && path
                            .file_name()
                            .and_then(|name| name.to_str())
                            .is_none_or(|name| record.text.contains(name));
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
    file: &mut fs::File,
    wanted: &[Wanted],
    cancelled: &AtomicBool,
    mut visit: impl FnMut(u64, Option<&[u8]>) -> bool,
) -> io::Result<bool> {
    let mut bytes = vec![];
    for record in wanted {
        if cancelled.load(Ordering::Relaxed) {
            return Ok(false);
        }
        let row = if let Some(length) = record.length {
            bytes.resize(length, 0);
            file.seek(SeekFrom::Start(record.offset))?;
            file.read_exact(&mut bytes)?;
            Some(bytes.as_slice())
        } else {
            None
        };
        if !visit(record.offset, row) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The version of a transcript that an index belongs to.
struct Stamp {
    length: u64,
    file: u64,
    time: u64,
}

impl Stamp {
    fn of(file: &fs::File) -> io::Result<Self> {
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

/// Both ends of the indexed part, to recognize a file that only grew.
fn ends(file: &mut fs::File, end: u64) -> io::Result<u64> {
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
    dir: PathBuf,
    /// Bytes left for new files. Zero also after a failed write.
    pub room: Cell<u64>,
}

impl Index {
    /// None if there is no private place for it. A search then reads the
    /// transcripts as if there were no index. Given all transcripts, remove the
    /// indexes of deleted ones.
    pub fn open(dir: PathBuf, sources: Option<&[Source]>) -> Option<Self> {
        files::create_private_dir(&dir).ok()?;
        if !files::private_dir(&dir) {
            return None;
        }
        let names = sources.map(|sources| {
            let names = sources.iter().map(|source| name(&source.path()));
            names.collect::<HashSet<_>>()
        });
        let mut used = 0;
        for entry in fs::read_dir(&dir).ok()?.flatten() {
            let Ok(info) = entry.metadata() else {
                continue;
            };
            let old = if entry
                .file_name()
                .as_encoded_bytes()
                .ends_with(BUILDING.as_bytes())
            {
                // Another process may be writing it, or have crashed.
                info.modified()
                    .is_ok_and(|time| time + Duration::from_secs(3600) < SystemTime::now())
            } else {
                // It can also belong to another CLAUDE_CONFIG_DIR.
                names.as_ref().is_some_and(|names| {
                    !names.contains(&entry.file_name())
                        && indexed_path(&entry.path()).is_none_or(|path| {
                            path.symlink_metadata()
                                .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
                        })
                })
            };
            if !old || fs::remove_file(entry.path()).is_err() {
                used += info.len();
            }
        }
        Some(Self {
            dir,
            room: Cell::new(TOTAL_LIMIT.saturating_sub(used)),
        })
    }

    /// What is saved about the transcript and still true.
    pub fn load(&self, source: &Source, file: &mut fs::File) -> Option<Rows> {
        let path = source.path();
        let saved = open_index(&self.dir.join(name(&path)))?;
        let mut data = vec![];
        saved
            .take((TEXT_LIMIT + 2 * RECORD_LIMIT) as u64)
            .read_to_end(&mut data)
            .ok()?;
        let input = &mut data.as_slice();
        if u64::from_le_bytes(take(input)?) != hash(*input)
            || take_bytes(input)? != path.as_os_str().as_encoded_bytes()
        {
            return None;
        }
        let mut number = || Some(u64::from_le_bytes(take(input)?));
        let stamp = Stamp {
            length: number()?,
            file: number()?,
            time: number()?,
        };
        let range = number()?..number()?;
        let ends_then = number()?;
        let now = Stamp::of(file).ok()?;
        let same = now.length == stamp.length && now.time == stamp.time;
        if now.file != stamp.file
            || !(same || now.length > stamp.length && ends(file, range.end).ok()? == ends_then)
        {
            return None;
        }
        let header = data.len() - input.len();
        data.drain(..header);
        Some(Rows {
            range,
            records: data,
        })
    }

    /// Read what is new in the transcript and save the result.
    pub fn update(
        &self,
        source: &Source,
        file: &mut fs::File,
        saved: Option<Rows>,
        cancelled: &AtomicBool,
    ) -> Option<Rows> {
        let stamp = Stamp::of(file).ok()?;
        let from = saved.as_ref().map_or(0, |rows| rows.range.end);
        if self.room.get() == 0
            || stamp.length <= from
            || saved.is_some() && stamp.length - from <= TAIL_LIMIT
        {
            return saved;
        }
        let mut build = |range| {
            // The priority belongs to a thread, and this one has other work.
            thread::scope(|scope| {
                thread::Builder::new()
                    .name("history-index".into())
                    .spawn_scoped(scope, || {
                        process::lower_priority();
                        build(source.agent, file, range, cancelled)
                    })
                    .ok()?
                    .join()
                    .ok()?
            })
        };
        let mut rows = build(from..stamp.length)?;
        if let Some(old) = saved {
            if rows.range.start == from && rows.records.len() + old.records.len() <= TEXT_LIMIT {
                rows.range.start = old.range.start;
                rows.records.extend(old.records);
            } else if rows.range.start == from {
                rows = build(0..stamp.length)?;
            }
        }
        if self.save(source, file, &stamp, &rows).is_err() {
            self.room.set(0);
        }
        Some(rows)
    }

    fn save(
        &self,
        source: &Source,
        file: &mut fs::File,
        stamp: &Stamp,
        rows: &Rows,
    ) -> io::Result<()> {
        let path = source.path();
        let mut header = vec![];
        put_bytes(&mut header, path.as_os_str().as_encoded_bytes());
        for number in [
            stamp.length,
            stamp.file,
            stamp.time,
            rows.range.start,
            rows.range.end,
            ends(file, rows.range.end)?,
        ] {
            header.extend(number.to_le_bytes());
        }
        header.extend(&rows.records);
        let size = (MAGIC.len() + 8 + header.len()) as u64;
        let target = self.dir.join(name(&path));
        let old = fs::symlink_metadata(&target).map_or(0, |info| info.len());
        let room = (self.room.get() + old).checked_sub(size);
        let room = room.ok_or(io::ErrorKind::StorageFull)?;
        let mut staged = tempfile::Builder::new()
            .suffix(BUILDING)
            .tempfile_in(&self.dir)?;
        staged.write_all(MAGIC)?;
        staged.write_all(&hash(header.as_slice()).to_le_bytes())?;
        staged.write_all(&header)?;
        files::publish(staged, &target)?;
        self.room.set(room);
        Ok(())
    }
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
    let path = files::os_str(take_bytes(&mut start.get(8..)?)?).ok()?;
    Some(path.into())
}

/// None if it was cancelled or the file cannot be read.
fn build(
    agent: Agent,
    file: &mut fs::File,
    range: Range<u64>,
    cancelled: &AtomicBool,
) -> Option<Rows> {
    let mut last = [0];
    file.seek(SeekFrom::Start(range.end - 1)).ok()?;
    file.read_exact(&mut last).ok()?;
    // The last record can still be incomplete.
    let mut unfinished = last != *b"\n";
    let mut rows = Rows {
        range: range.clone(),
        records: vec![],
    };
    let mut full = false;
    let finished = visit_recent(
        file,
        range,
        &mut vec![0; 64 * 1024],
        cancelled,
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
            let Some(bytes) = bytes else {
                add(Kind::Oversized, "");
                return true;
            };
            let Ok(row) = serde_json::from_slice::<Value>(bytes) else {
                add(Kind::Broken, "");
                return true;
            };
            let mut paths = String::new();
            edits::any(agent, &row, |path| {
                paths.push_str(path);
                paths.push('\n');
                false
            });
            if !paths.is_empty() {
                add(Kind::Edit, &paths);
            }
            if let Some((role, text)) = message(agent, &row) {
                let kind = match role {
                    Role::User => Kind::User,
                    Role::Assistant => Kind::Assistant,
                };
                add(kind, &text);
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
