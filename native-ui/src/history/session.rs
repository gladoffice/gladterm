//! Read one saved conversation a page at a time in either direction, starting
//! at any record. A long session never has to be in memory as a whole.
use super::*;

const PAGE: usize = 40;
const PAGE_BYTES: usize = 256 * 1024;
// Claude Code repeats titles through the file. Do not read all of it for one.
const INFO_BYTES: u64 = 16 * 1024 * 1024;

pub struct Reader {
    transcript: Transcript,
    needle: Option<Regex>,
    time: fn(&str) -> String,
    /// The text of a compressed conversation, between two reads.
    text: Mutex<Option<fs::File>>,
}

pub struct Entry {
    pub role: Role,
    pub text: Arc<str>,
    pub time: String,
    pub matches: Vec<Range<usize>>,
}

#[derive(Default)]
pub struct Page {
    pub entries: Vec<Entry>,
    /// Where the next page in the same direction starts. None at the end.
    pub next: Option<u64>,
    /// Where the page before a just opened one ends.
    pub before: Option<u64>,
    /// The opened message.
    pub selected: usize,
    bytes: usize,
}

#[derive(Default)]
pub struct Info {
    pub title: Option<String>,
    pub model: Option<String>,
    pub branch: Option<String>,
    pub started: Option<String>,
    pub updated: Option<String>,
}

impl Page {
    fn push(&mut self, entry: Entry) {
        self.bytes += entry.text.len();
        self.entries.push(entry);
    }

    fn full(&self) -> bool {
        self.entries.len() >= PAGE || self.bytes >= PAGE_BYTES
    }
}

/// The time in the user's time zone, to the second.
pub fn local_time(timestamp: &str) -> String {
    timestamp.parse::<jiff::Timestamp>().map_or_else(
        |_| timestamp.to_owned(),
        |time| {
            time.to_zoned(jiff::tz::TimeZone::system())
                .strftime("%Y-%m-%d %H:%M:%S")
                .to_string()
        },
    )
}

impl Source {
    // Codex appends a line to its index whenever it names a session.
    fn codex_title(&self, id: &str) -> Option<String> {
        let index = self.root.with_file_name("session_index.jsonl");
        let mut bytes = Vec::new();
        files::open_no_follow(&index)
            .ok()?
            .take(RECORD_LIMIT as u64)
            .read_to_end(&mut bytes)
            .ok()?;
        bytes
            .split(|b| *b == b'\n')
            .filter_map(|line| gladterm_control::json::parse::<Value>(line).ok())
            .filter(|row| row["id"] == id)
            .filter_map(|row| row["thread_name"].as_str().map(str::to_owned))
            .next_back()
            .filter(|name| !name.is_empty())
    }
}

impl Reader {
    /// Open the conversation of a result and the page that shows it.
    pub fn open(
        hit: &Hit,
        needle: Option<Regex>,
        cancelled: &AtomicBool,
    ) -> io::Result<(Self, Page)> {
        let reader = Self {
            transcript: hit.transcript.clone(),
            needle,
            time: local_time,
            text: Default::default(),
        };
        let page = match &hit.transcript {
            Transcript::Saved(source) => {
                reader.with_log(source, |log| read_message(log, source.agent, hit))?;
                Page {
                    before: Some(hit.at),
                    ..reader.newer(hit.at, cancelled)?
                }
            }
            Transcript::Held(held) => Page {
                selected: hit.at as usize,
                ..reader.held(held)
            },
        };
        Ok((reader, page))
    }

    /// Read a whole conversation, with the times as they were saved.
    pub fn whole(transcript: Transcript) -> Self {
        Self {
            transcript,
            needle: None,
            time: str::to_owned,
            text: Default::default(),
        }
    }

    /// Read from the file. What was unpacked once serves the next page too.
    fn with_log<T>(
        &self,
        source: &Source,
        read: impl FnOnce(&mut Log) -> io::Result<T>,
    ) -> io::Result<T> {
        let mut log = source.open()?;
        if let Log::Packed(_, text) = &log
            && let Some(file) = self.text.lock().unwrap().take()
        {
            let _ = text.set(file);
        }
        let result = read(&mut log);
        if let Log::Packed(_, text) = log
            && let Some(file) = text.into_inner()
        {
            *self.text.lock().unwrap() = Some(file);
        }
        result
    }

    /// Chat keeps few enough messages to show them all.
    fn held(&self, held: &Held) -> Page {
        Page {
            entries: held
                .messages
                .iter()
                .map(|m| self.show(m.role(), m.text.clone(), &m.timestamp()))
                .collect(),
            ..Page::default()
        }
    }

    fn show(&self, role: Role, text: String, timestamp: &str) -> Entry {
        let needle = self.needle.iter();
        Entry {
            role,
            matches: needle
                .flat_map(|needle| needle.find_iter(&text))
                .map(|m| m.range())
                .filter(|range| !range.is_empty())
                .collect(),
            text: text.into(),
            time: (self.time)(timestamp),
        }
    }

    fn entry(&self, agent: Agent, bytes: &[u8]) -> Option<Entry> {
        let row = gladterm_control::json::parse::<Value>(bytes).ok()?;
        let (role, text) = message(agent, &row)?;
        Some(self.show(role, text, &timestamp(agent, &row)))
    }

    /// Where the next record will be.
    pub fn end(&self) -> io::Result<u64> {
        match &self.transcript {
            Transcript::Saved(source) => source.open()?.end(),
            Transcript::Held(held) => Ok(held.messages.len() as u64),
        }
    }

    /// Messages from the record at this offset on.
    pub fn newer(&self, at: u64, cancelled: &AtomicBool) -> io::Result<Page> {
        let source = match &self.transcript {
            Transcript::Saved(source) => source,
            Transcript::Held(held) => return Ok(self.held(held)),
        };
        let mut page = Page::default();
        self.with_log(source, |log| {
            log.newer(at, cancelled, |next, bytes| {
                if let Some(entry) = bytes.and_then(|bytes| self.entry(source.agent, bytes)) {
                    page.push(entry);
                }
                page.next = page.full().then_some(next);
                page.next.is_none()
            })
        })?;
        Ok(page)
    }

    /// Messages before this offset, or the last ones, in reading order.
    pub fn older(&self, end: Option<u64>, cancelled: &AtomicBool) -> io::Result<Page> {
        let source = match &self.transcript {
            Transcript::Saved(source) => source,
            Transcript::Held(held) => return Ok(self.held(held)),
        };
        let mut page = Page::default();
        self.with_log(source, |log| {
            let all = 0..end.map_or_else(|| log.end(), Ok)?;
            log.recent(all, &mut Scratch::default(), cancelled, |offset, bytes| {
                if let Some(entry) = bytes.and_then(|bytes| self.entry(source.agent, bytes)) {
                    page.push(entry);
                }
                if page.full() {
                    page.next = Some(offset);
                }
                page.next.is_none()
            })
        })?;
        page.entries.reverse();
        Ok(page)
    }

    pub fn info(&self, cancelled: &AtomicBool) -> io::Result<Info> {
        let source = match &self.transcript {
            Transcript::Saved(source) => source,
            Transcript::Held(held) => {
                let mut times = held.messages.iter().filter_map(|m| m.time);
                let started = times.next();
                let show = |time: jiff::Timestamp| (self.time)(&time.to_string());
                return Ok(Info {
                    updated: times.next_back().or(started).map(show),
                    started: started.map(show),
                    ..Info::default()
                });
            }
        };
        self.with_log(source, |log| self.describe(source, log, cancelled))
    }

    fn describe(&self, source: &Source, log: &mut Log, cancelled: &AtomicBool) -> io::Result<Info> {
        let known = source.known.as_ref();
        let mut info = Info {
            title: known.and_then(|known| known.title.clone()),
            ..Info::default()
        };
        let time = |row: &Value| {
            Some(timestamp(source.agent, row))
                .filter(|time| !time.is_empty())
                .map(|time| (self.time)(&time))
        };
        let text = |value: &Value| value.as_str().filter(|s| !s.is_empty()).map(str::to_owned);
        log.newer(0, cancelled, |next, bytes| {
            let row = bytes.and_then(|bytes| gladterm_control::json::parse::<Value>(bytes).ok());
            let row = row.unwrap_or_default();
            if row["type"] == "session_meta" {
                info.branch = text(&row["payload"]["git"]["branch"]);
                info.title = row["payload"]["id"]
                    .as_str()
                    .and_then(|id| source.codex_title(id));
            }
            info.started = time(&row);
            info.started.is_none() && next < RECORD_LIMIT as u64
        })?;
        let end = log.end()?;
        log.recent(
            0..end,
            &mut Scratch::default(),
            cancelled,
            |offset, bytes| {
                if let Some(bytes) = bytes
                    && let Ok(row) = gladterm_control::json::parse::<Value>(bytes)
                {
                    let model = match source.agent {
                        Agent::Claude => &row["message"]["model"],
                        Agent::Codex => &row["payload"]["model"],
                        Agent::OpenCode => &row["data"]["model"]["id"],
                        Agent::Antigravity => &row["model"],
                    };
                    info.model = info
                        .model
                        .take()
                        .or_else(|| text(model).filter(|name| !name.starts_with('<')));
                    info.branch = info.branch.take().or_else(|| text(&row["gitBranch"]));
                    info.title = info
                        .title
                        .take()
                        .or_else(|| text(&row["customTitle"]))
                        .or_else(|| text(&row["aiTitle"]));
                    if info.updated.is_none() {
                        info.updated = time(&row);
                    }
                }
                let found = info.updated.is_some() && info.model.is_some();
                // Only Claude Code repeats these through the file.
                let named =
                    source.agent != Agent::Claude || info.title.is_some() && info.branch.is_some();
                !(found && named) && end - offset < INFO_BYTES
            },
        )?;
        Ok(info)
    }
}
