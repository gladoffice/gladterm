//! OpenCode keeps every session in one database, for its TUI and over ACP. A
//! record is a message with its number in the session as the position. Other
//! tables hold accounts and credentials. Never read them.
use super::{database::Database, *};
use rusqlite::{Connection, OptionalExtension, params};
use std::{rc::Rc, time::Duration};

/// How much one transaction reads.
const BATCH: usize = 32;
const BATCH_BYTES: u64 = 1024 * 1024;

/// The database, if there is one.
pub(super) fn database(home: &Path) -> Option<PathBuf> {
    files::canonicalize(&home.join("opencode.db")).ok()
}

pub(super) fn sessions(database: &Path) -> io::Result<Vec<Source>> {
    Database::new(Agent::OpenCode, database.into()).read(|connection| {
        // OpenCode does not raise time_updated for every message.
        let mut sessions = connection.prepare(
            "SELECT id, directory, title, parent_id IS NOT NULL, max(time_updated, ifnull(
                (SELECT max(time_created) FROM session_message WHERE session_id = session_v2.id), 0))
            FROM session_v2",
        )?;
        let sources = sessions.query_map([], |row| {
            let modified = Duration::from_millis(row.get::<_, i64>(4)?.max(0) as u64);
            Ok(Source {
                agent: Agent::OpenCode,
                root: database.into(),
                file: row.get::<_, String>(0)?.into(),
                modified: SystemTime::UNIX_EPOCH
                    .checked_add(modified)
                    .unwrap_or(SystemTime::UNIX_EPOCH),
                known: Some(Arc::new(Known {
                    folders: vec![row.get::<_, String>(1)?.into()],
                    title: row.get(2)?,
                    subagent: row.get(3)?,
                })),
            })
        })?;
        sources.collect()
    })
}

/// A message without its text.
struct Row {
    number: u64,
    size: u64,
    /// The hash of the versions of all messages up to this one.
    digest: u64,
}

/// The messages of one session as they were when it was opened.
pub(super) struct Session {
    database: Rc<Database>,
    id: String,
    rows: Vec<Row>,
}

impl Session {
    pub fn open(database: Rc<Database>, id: String) -> io::Result<Self> {
        let rows = database.read(|connection| {
            // The parts of a message can be in rows of their own.
            let mut rows = connection.prepare(
                "SELECT m.seq, m.time_updated, octet_length(m.data),
                    count(p.ordinal), total(p.time_updated), ifnull(sum(octet_length(p.data)), 0)
                FROM session_message m LEFT JOIN session_part p ON p.message_id = m.id
                WHERE m.session_id = ?1 AND m.type IN ('user', 'assistant') AND m.seq >= 0
                GROUP BY m.seq ORDER BY m.seq",
            )?;
            let mut hash = DefaultHasher::new();
            let rows = rows.query_map([&id], |row| {
                let number = row.get::<_, i64>(0)? as u64;
                let sizes = [row.get::<_, i64>(2)?, row.get(5)?];
                let versions = (row.get::<_, i64>(1)?, row.get::<_, f64>(4)?.to_bits());
                (number, sizes, versions, row.get::<_, i64>(3)?).hash(&mut hash);
                Ok(Row {
                    number,
                    size: sizes.into_iter().sum::<i64>() as u64,
                    digest: hash.finish(),
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?;
        Ok(Self { database, id, rows })
    }

    fn place(&self, at: u64) -> usize {
        self.rows.partition_point(|row| row.number < at)
    }

    pub fn end(&self) -> u64 {
        self.rows.last().map_or(0, |row| row.number + 1)
    }

    pub fn bytes_from(&self, at: u64) -> u64 {
        self.rows[self.place(at)..].iter().map(|row| row.size).sum()
    }

    /// Changes with every message before this position.
    pub fn digest(&self, end: u64) -> u64 {
        let before = self.place(end).checked_sub(1);
        before.map_or(0, |last| self.rows[last].digest)
    }

    pub fn record(&self, at: u64) -> io::Result<Vec<u8>> {
        let row = self.rows.get(self.place(at)).filter(|row| row.number == at);
        let found = self.read(row.as_slice())?.pop();
        Ok(found.and_then(|(_, record)| record).unwrap_or_default())
    }

    /// Whether OpenCode is still writing the last message before this position.
    pub fn unfinished(&self, end: u64) -> io::Result<bool> {
        let Some(last) = self.rows[..self.place(end)].last() else {
            return Ok(false);
        };
        let row =
            gladterm_control::json::parse::<Value>(&self.record(last.number)?).unwrap_or_default();
        Ok(row["type"] == "assistant" && row["data"]["time"]["completed"].is_null())
    }

    pub fn newer(
        &self,
        at: u64,
        cancelled: &AtomicBool,
        visit: impl FnMut(u64, Option<&[u8]>) -> bool,
    ) -> io::Result<bool> {
        self.visit(self.rows[self.place(at)..].iter(), cancelled, visit)
    }

    pub fn recent(
        &self,
        range: Range<u64>,
        cancelled: &AtomicBool,
        visit: impl FnMut(u64, Option<&[u8]>) -> bool,
    ) -> io::Result<bool> {
        let end = self.place(range.end);
        let rows = &self.rows[self.place(range.start).min(end)..end];
        self.visit(rows.iter().rev(), cancelled, visit)
    }

    fn visit<'a>(
        &self,
        rows: impl Iterator<Item = &'a Row>,
        cancelled: &AtomicBool,
        mut visit: impl FnMut(u64, Option<&[u8]>) -> bool,
    ) -> io::Result<bool> {
        let mut rows = rows.peekable();
        while rows.peek().is_some() {
            let mut batch = vec![];
            let mut bytes = 0;
            while batch.len() < BATCH
                && let Some(row) = rows.next_if(|row| bytes == 0 || bytes + row.size <= BATCH_BYTES)
            {
                bytes += row.size;
                batch.push(row);
            }
            if cancelled.load(Ordering::Relaxed) {
                return Ok(false);
            }
            for (number, record) in self.read(&batch)? {
                if cancelled.load(Ordering::Relaxed) || !visit(number, record.as_deref()) {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    /// None stands for a record that is too large. One that was deleted in the
    /// meantime is left out.
    fn read(&self, rows: &[&Row]) -> io::Result<Vec<(u64, Option<Vec<u8>>)>> {
        self.database.read(|connection| {
            let mut found = Vec::with_capacity(rows.len());
            for row in rows {
                if row.size > RECORD_LIMIT as u64 {
                    found.push((row.number, None));
                } else if let Some(record) = record(connection, &self.id, row.number)? {
                    found.push((row.number, Some(record)));
                }
            }
            Ok(found)
        })
    }
}

/// `{"type":"user","data":{…}}`, for an assistant also with its parts.
fn record(
    connection: &Connection,
    session: &str,
    number: u64,
) -> rusqlite::Result<Option<Vec<u8>>> {
    let mut messages = connection.prepare(
        "SELECT id, type, data FROM session_message
        WHERE session_id = ?1 AND seq = ?2 AND type IN ('user', 'assistant')",
    )?;
    let message = messages.query_row(params![session, number as i64], |row| {
        let mut record = format!(r#"{{"type":"{}","data":"#, row.get::<_, String>(1)?).into_bytes();
        record.extend(row.get_ref(2)?.as_bytes()?);
        Ok((row.get::<_, String>(0)?, record))
    });
    let Some((id, mut record)) = message.optional()? else {
        return Ok(None);
    };
    record.extend(br#","parts":["#);
    let mut parts = connection.prepare(
        "SELECT data FROM session_part
        WHERE message_id = ?1 AND type IN ('text', 'tool') ORDER BY ordinal",
    )?;
    let mut parts = parts.query([&id])?;
    let mut first = true;
    while let Some(part) = parts.next()? {
        if !std::mem::take(&mut first) {
            record.push(b',');
        }
        record.extend(part.get_ref(0)?.as_bytes()?);
    }
    record.extend(b"]}");
    Ok(Some(record))
}

/// The text, reasoning and tool calls of a reply.
fn blocks(row: &Value) -> &[Value] {
    let blocks = |value: &'_ Value| value.as_array().is_some_and(|blocks| !blocks.is_empty());
    let content = &row["data"]["content"];
    let blocks = if blocks(content) {
        content
    } else {
        &row["parts"]
    };
    blocks.as_array().map_or(&[], Vec::as_slice)
}

/// Text that OpenCode adds itself has another type and no record here.
pub(super) fn message(row: &Value) -> Option<(&str, String)> {
    let role = row["type"].as_str()?;
    let text = if role == "user" {
        row["data"]["text"].as_str()?.to_owned()
    } else {
        let texts = blocks(row).iter().filter(|block| block["type"] == "text");
        let texts = texts.filter_map(|block| block["text"].as_str());
        texts.collect::<Vec<_>>().join("\n")
    };
    Some((role, text))
}

pub(super) fn timestamp(row: &Value) -> String {
    let created = row["data"]["time"]["created"].as_i64();
    let time = created.and_then(|time| Timestamp::from_millisecond(time).ok());
    time.map_or_else(String::new, |time| time.to_string())
}

/// The name and the input of each tool call.
pub(super) fn calls(row: &Value) -> impl Iterator<Item = (&str, &Value)> {
    let tools = blocks(row).iter().filter(|block| block["type"] == "tool");
    tools.filter_map(|tool| Some((tool["name"].as_str()?, &tool["state"]["input"])))
}

/// Some tool calls of a session, as OpenCode keeps them.
pub(crate) fn tools(session: &str, ids: &[String]) -> Option<Vec<Option<Value>>> {
    tools_in(&database(&Homes::new().opencode?)?, session, ids).ok()
}

pub(super) fn tools_in(
    database: &Path,
    session: &str,
    ids: &[String],
) -> io::Result<Vec<Option<Value>>> {
    let database = Rc::new(Database::new(Agent::OpenCode, database.into()));
    let session = Session::open(database, session.into())?;
    let mut found = vec![None; ids.len()];
    let end = session.end();
    session.recent(0..end, &AtomicBool::new(false), |_, record| {
        let row: Value = record
            .and_then(|record| gladterm_control::json::parse(record).ok())
            .unwrap_or_default();
        for block in blocks(&row).iter().filter(|block| block["type"] == "tool") {
            if let Some(i) = ids.iter().position(|id| block["id"] == **id) {
                found[i] = Some(block.clone());
            }
        }
        found.contains(&None)
    })?;
    Ok(found)
}
