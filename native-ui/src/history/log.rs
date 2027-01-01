//! The records of one conversation, in a file of lines or in a database.
//! Every record has a position that stays the same when others follow it.
use super::index::Stamp;
use super::{database::Database, opencode::Session, *};
use std::{cell::OnceCell, rc::Rc};

pub(super) enum Log {
    /// A position is an offset in bytes.
    Lines(fs::File),
    /// The same in a compressed file, which never changes, and its text once
    /// something reads it.
    Packed(fs::File, OnceCell<fs::File>),
    /// A position is the number of a message.
    Session(Session),
}

/// Larger ones are skipped and counted.
const UNPACKED_LIMIT: usize = 512 * 1024 * 1024;

#[cfg(test)]
thread_local! {
    /// How often this thread unpacked a file.
    pub static UNPACKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// What a search uses for one conversation after another.
pub(super) struct Scratch {
    buffer: Vec<u8>,
    database: Option<Rc<Database>>,
}

impl Default for Scratch {
    fn default() -> Self {
        Self {
            buffer: vec![0; 64 * 1024],
            database: None,
        }
    }
}

impl Source {
    pub(super) fn open(&self) -> io::Result<Log> {
        self.open_with(&mut Scratch::default())
    }

    pub(super) fn open_with(&self, scratch: &mut Scratch) -> io::Result<Log> {
        if self.agent != Agent::OpenCode {
            let file = self.file()?;
            return Ok(if self.packed() {
                Log::Packed(file, OnceCell::new())
            } else {
                Log::Lines(file)
            });
        }
        let last = scratch.database.take();
        let database = last
            .filter(|database| database.path() == self.root)
            .unwrap_or_else(|| Rc::new(Database::new(self.agent, self.root.clone())));
        scratch.database = Some(database.clone());
        let id = self.file.to_string_lossy().into_owned();
        Session::open(database, id).map(Log::Session)
    }
}

/// Every search comes here again for a damaged or too large file, because there is
/// no index of it. Until the window quits, only a changed one is tried again.
fn unpack(file: &fs::File) -> io::Result<fs::File> {
    static HOPELESS: Mutex<Vec<(Stamp, io::ErrorKind)>> = Mutex::new(vec![]);
    let stamp = Stamp::of_file(file)?;
    let known = HOPELESS.lock().unwrap();
    if let Some((_, kind)) = known.iter().find(|(known, _)| *known == stamp) {
        return Err((*kind).into());
    }
    drop(known);
    #[cfg(test)]
    UNPACKED.set(UNPACKED.get() + 1);
    let text = crate::platform::archive::unpack(file, UNPACKED_LIMIT);
    // Another error can have a cause that goes away, such as a full disk.
    if let Err(error) = &text
        && let kind @ (io::ErrorKind::InvalidData | io::ErrorKind::FileTooLarge) = error.kind()
    {
        HOPELESS.lock().unwrap().push((stamp, kind));
    }
    text
}

impl Log {
    /// The file of lines. A database has none.
    pub fn lines(&self) -> io::Result<&fs::File> {
        match self {
            Self::Lines(file) => Ok(file),
            Self::Packed(file, text) => {
                if text.get().is_none() {
                    let _ = text.set(unpack(file)?);
                }
                text.get().ok_or_else(|| io::ErrorKind::NotFound.into())
            }
            Self::Session(_) => Err(io::ErrorKind::Unsupported.into()),
        }
    }

    /// The position after the last record.
    pub fn end(&self) -> io::Result<u64> {
        match self {
            Self::Session(session) => Ok(session.end()),
            _ => Ok(self.lines()?.metadata()?.len()),
        }
    }

    pub fn bytes_from(&self, at: u64) -> io::Result<u64> {
        match self {
            Self::Session(session) => Ok(session.bytes_from(at)),
            _ => Ok(self.end()?.saturating_sub(at)),
        }
    }

    /// The record at this position. Without its length it ends with its line.
    pub fn record(&mut self, at: u64, length: Option<usize>) -> io::Result<Vec<u8>> {
        let mut file = match self {
            Self::Session(session) => return session.record(at),
            _ => self.lines()?,
        };
        file.seek(SeekFrom::Start(at))?;
        let mut bytes = vec![];
        if let Some(length) = length {
            bytes.resize(length, 0);
            file.read_exact(&mut bytes)?;
        } else {
            BufReader::new(file.take(RECORD_LIMIT as u64)).read_until(b'\n', &mut bytes)?;
            if bytes.last() == Some(&b'\n') {
                bytes.pop();
            }
        }
        Ok(bytes)
    }

    /// Whether the last record before this position can still change.
    pub fn unfinished(&mut self, end: u64) -> io::Result<bool> {
        match self {
            Self::Session(session) => session.unfinished(end),
            Self::Packed(..) => Ok(false),
            _ => {
                let mut last = [0];
                let mut file = self.lines()?;
                file.seek(SeekFrom::Start(end - 1))?;
                file.read_exact(&mut last)?;
                Ok(last != *b"\n")
            }
        }
    }

    /// Visit the records from this position on, each with the position after
    /// it. None stands for one that is too large. False ends the visit.
    pub fn newer(
        &mut self,
        mut at: u64,
        cancelled: &AtomicBool,
        mut visit: impl FnMut(u64, Option<&[u8]>) -> bool,
    ) -> io::Result<()> {
        let mut file = match self {
            Self::Session(session) => {
                session.newer(at, cancelled, |number, record| visit(number + 1, record))?;
                return Ok(());
            }
            _ => self.lines()?,
        };
        file.seek(SeekFrom::Start(at))?;
        let mut file = BufReader::with_capacity(64 * 1024, file);
        let mut line = vec![];
        while !cancelled.load(Ordering::Relaxed) {
            line.clear();
            let read = (&mut file)
                .take(RECORD_LIMIT as u64)
                .read_until(b'\n', &mut line)?;
            if read == 0 {
                break;
            }
            at += read as u64;
            let whole = read < RECORD_LIMIT || line.last() == Some(&b'\n');
            if !whole {
                at += file.skip_until(b'\n')? as u64;
            }
            if !visit(at, whole.then_some(&line)) {
                break;
            }
        }
        Ok(())
    }

    /// Visit the records of this range, the newest one first.
    pub fn recent(
        &mut self,
        range: Range<u64>,
        scratch: &mut Scratch,
        cancelled: &AtomicBool,
        visit: impl FnMut(u64, Option<&[u8]>) -> bool,
    ) -> io::Result<bool> {
        // Nothing to read, so a compressed file stays packed.
        if range.is_empty() {
            return Ok(true);
        }
        match self {
            Self::Session(session) => session.recent(range, cancelled, visit),
            _ => visit_recent(self.lines()?, range, &mut scratch.buffer, cancelled, visit),
        }
    }
}
