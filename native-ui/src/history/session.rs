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
            .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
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
        };
        let page = match &hit.transcript {
            Transcript::Saved(source) => {
                read_message(source, hit)?;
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
        }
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
        let row = serde_json::from_slice::<Value>(bytes).ok()?;
        let (role, text) = message(agent, &row)?;
        Some(self.show(role, text, row["timestamp"].as_str().unwrap_or_default()))
    }

    /// Messages from the record at this offset on.
    pub fn newer(&self, mut at: u64, cancelled: &AtomicBool) -> io::Result<Page> {
        let source = match &self.transcript {
            Transcript::Saved(source) => source,
            Transcript::Held(held) => return Ok(self.held(held)),
        };
        let mut file = BufReader::with_capacity(64 * 1024, source.open()?);
        file.seek(SeekFrom::Start(at))?;
        let mut page = Page::default();
        let mut line = Vec::new();
        while !cancelled.load(Ordering::Relaxed) {
            if page.full() {
                page.next = Some(at);
                break;
            }
            line.clear();
            let read = (&mut file)
                .take(RECORD_LIMIT as u64)
                .read_until(b'\n', &mut line)?;
            if read == 0 {
                break;
            }
            at += read as u64;
            if read == RECORD_LIMIT && line.last() != Some(&b'\n') {
                at += file.skip_until(b'\n')? as u64;
            } else if let Some(entry) = self.entry(source.agent, &line) {
                page.push(entry);
            }
        }
        Ok(page)
    }

    /// Messages before this offset, or the last ones, in reading order.
    pub fn older(&self, end: Option<u64>, cancelled: &AtomicBool) -> io::Result<Page> {
        let source = match &self.transcript {
            Transcript::Saved(source) => source,
            Transcript::Held(held) => return Ok(self.held(held)),
        };
        let mut file = source.open()?;
        let end = end.map_or_else(|| file.metadata().map(|meta| meta.len()), Ok)?;
        let mut page = Page::default();
        let mut buffer = vec![0; 64 * 1024];
        let all = 0..end;
        visit_recent(&mut file, all, &mut buffer, cancelled, |offset, bytes| {
            if let Some(entry) = bytes.and_then(|bytes| self.entry(source.agent, bytes)) {
                page.push(entry);
            }
            if page.full() {
                page.next = Some(offset);
            }
            page.next.is_none()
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
        let mut file = source.open()?;
        let mut info = Info::default();
        let text = |value: &Value| value.as_str().filter(|s| !s.is_empty()).map(str::to_owned);
        for line in BufReader::new((&mut file).take(RECORD_LIMIT as u64)).split(b'\n') {
            let Ok(row) = serde_json::from_slice::<Value>(&line?) else {
                continue;
            };
            if row["type"] == "session_meta" {
                info.branch = text(&row["payload"]["git"]["branch"]);
                info.title = row["payload"]["id"]
                    .as_str()
                    .and_then(|id| source.codex_title(id));
            }
            info.started = row["timestamp"].as_str().map(self.time);
            if info.started.is_some() || cancelled.load(Ordering::Relaxed) {
                break;
            }
        }
        let end = file.metadata()?.len();
        let mut buffer = vec![0; 64 * 1024];
        let codex = matches!(source.agent, Agent::Codex);
        let all = 0..end;
        visit_recent(&mut file, all, &mut buffer, cancelled, |offset, bytes| {
            if let Some(bytes) = bytes
                && let Ok(row) = serde_json::from_slice::<Value>(bytes)
            {
                let model = if codex {
                    &row["payload"]["model"]
                } else {
                    &row["message"]["model"]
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
                    info.updated = row["timestamp"].as_str().map(self.time);
                }
            }
            let found = info.updated.is_some() && info.model.is_some();
            let named = codex || info.title.is_some() && info.branch.is_some();
            !(found && named) && end - offset < INFO_BYTES
        })?;
        Ok(info)
    }
}
