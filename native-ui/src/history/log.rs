//! The records of one conversation, in a file of lines or in a database.
//! Every record has a position that stays the same when others follow it.
use super::{database::Database, opencode::Session, *};
use std::rc::Rc;

pub(super) enum Log {
    /// A position is an offset in bytes.
    Lines(fs::File),
    /// A position is the number of a message.
    Session(Session),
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
            return self.file().map(Log::Lines);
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

impl Log {
    /// The position after the last record.
    pub fn end(&self) -> io::Result<u64> {
        match self {
            Self::Lines(file) => Ok(file.metadata()?.len()),
            Self::Session(session) => Ok(session.end()),
        }
    }

    pub fn bytes_from(&self, at: u64) -> io::Result<u64> {
        match self {
            Self::Lines(_) => Ok(self.end()?.saturating_sub(at)),
            Self::Session(session) => Ok(session.bytes_from(at)),
        }
    }

    /// The record at this position. Without its length it ends with its line.
    pub fn record(&mut self, at: u64, length: Option<usize>) -> io::Result<Vec<u8>> {
        let file = match self {
            Self::Lines(file) => file,
            Self::Session(session) => return session.record(at),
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
            Self::Lines(file) => {
                let mut last = [0];
                file.seek(SeekFrom::Start(end - 1))?;
                file.read_exact(&mut last)?;
                Ok(last != *b"\n")
            }
            Self::Session(session) => session.unfinished(end),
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
        let file = match self {
            Self::Lines(file) => file,
            Self::Session(session) => {
                session.newer(at, cancelled, |number, record| visit(number + 1, record))?;
                return Ok(());
            }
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
        match self {
            Self::Lines(file) => visit_recent(file, range, &mut scratch.buffer, cancelled, visit),
            Self::Session(session) => session.recent(range, cancelled, visit),
        }
    }
}
