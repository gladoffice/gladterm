//! Read a SQLite database that belongs to another program, which may be
//! writing it. Nothing here writes, waits long or creates a file.
use super::*;
use rusqlite::{Connection, ErrorCode, OpenFlags};
use std::{
    cell::RefCell,
    fmt,
    time::{Duration, Instant},
};

/// While a connection is open, the owner cannot remove its log files when it
/// ends. Reading many sessions opens a new one now and then.
const OPEN: Duration = Duration::from_millis(250);
/// Only a checkpoint or a recovery of the owner can make a reader wait.
const BUSY: Duration = Duration::from_millis(300);
const ATTEMPTS: usize = 3;

/// Why the history of an agent is missing in the results.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Problem {
    pub agent: Agent,
    unknown: bool,
}

impl Problem {
    /// In English, with a place for the name of the agent.
    pub fn message(self) -> &'static str {
        if self.unknown {
            "GladTerm does not know the format of the {} history."
        } else {
            "The {} history cannot be read right now. Try again."
        }
    }

    pub(super) fn of(error: &io::Error) -> Option<Self> {
        error.get_ref()?.downcast_ref().copied()
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.message().replace("{}", self.agent.title()))
    }
}

impl std::error::Error for Problem {}

pub(super) struct Database {
    agent: Agent,
    path: PathBuf,
    open: RefCell<Option<Opened>>,
}

struct Opened {
    connection: Connection,
    since: Instant,
    /// The state of the file if it was read without its log.
    alone: Option<(u64, SystemTime)>,
}

impl Database {
    /// The path has no links, because SQLite puts its log next to the file.
    pub fn new(agent: Agent, path: PathBuf) -> Self {
        Self {
            agent,
            path,
            open: RefCell::default(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Run some queries on one state of the database.
    pub fn read<T>(&self, work: impl Fn(&Connection) -> rusqlite::Result<T>) -> io::Result<T> {
        let mut open = self.open.borrow_mut();
        for _ in 0..ATTEMPTS {
            let opened = match open.take().filter(|open| open.since.elapsed() < OPEN) {
                Some(opened) => opened,
                None => self.connect()?,
            };
            let transaction = opened.connection.unchecked_transaction();
            let found = transaction.and_then(|transaction| work(&transaction));
            if opened.alone.is_some() && opened.alone != self.alone()? {
                // The owner started to write, so this can be a mix of states.
                continue;
            }
            return match found {
                Ok(found) => {
                    *open = Some(opened);
                    Ok(found)
                }
                Err(error) => Err(self.problem(!matches!(
                    error,
                    rusqlite::Error::SqliteFailure(error, _)
                        if !matches!(error.code, ErrorCode::Unknown | ErrorCode::NotADatabase)
                ))),
            };
        }
        Err(self.problem(false))
    }

    /// The state of the file if it holds everything. None if a log does.
    fn alone(&self) -> io::Result<Option<(u64, SystemTime)>> {
        let logged = ["-wal", "-journal"].into_iter().any(|suffix| {
            let mut log = self.path.clone().into_os_string();
            log.push(suffix);
            fs::metadata(log).is_ok_and(|info| info.len() > 0)
        });
        if logged {
            return Ok(None);
        }
        let info = fs::metadata(&self.path)?;
        Ok(Some((info.len(), info.modified()?)))
    }

    fn connect(&self) -> io::Result<Opened> {
        let alone = self.alone()?;
        // Without a log SQLite would create one, so tell it that the file
        // cannot change and check that afterwards. With a log, use the locks
        // of its shared memory without writing there.
        let options = if alone.is_some() {
            "mode=ro&immutable=1"
        } else {
            "mode=ro&readonly_shm=1"
        };
        let mut url = url::Url::from_file_path(&self.path).map_err(|()| self.problem(false))?;
        url.set_query(Some(options));
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let connection = Connection::open_with_flags(url.as_str(), flags)
            .and_then(|connection| connection.busy_timeout(BUSY).map(|()| connection))
            .map_err(|_| self.problem(false))?;
        Ok(Opened {
            connection,
            since: Instant::now(),
            alone,
        })
    }

    fn problem(&self, unknown: bool) -> io::Error {
        io::Error::other(Problem {
            agent: self.agent,
            unknown,
        })
    }
}
