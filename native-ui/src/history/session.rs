//! Read one saved conversation a page at a time in either direction, starting
//! at any record. A long session never has to be in memory as a whole.
use super::*;

const PAGE: usize = 40;
const PAGE_BYTES: usize = 256 * 1024;
// Claude Code repeats titles through the file. Do not read all of it for one.
const INFO_BYTES: u64 = 16 * 1024 * 1024;

pub struct Reader {
    source: Source,
    needle: Option<Regex>,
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

impl Reader {
    /// Open the conversation of a result and the page that starts with it.
    pub fn open(hit: &Hit, query: &str, cancelled: &AtomicBool) -> io::Result<(Self, Page)> {
        read_message(hit)?;
        let reader = Self {
            source: hit.source.clone(),
            needle: (!query.is_empty())
                .then(|| {
                    RegexBuilder::new(&regex::escape(query))
                        .case_insensitive(true)
                        .build()
                        .ok()
                })
                .flatten(),
        };
        let page = reader.newer(hit.offset, cancelled)?;
        Ok((reader, page))
    }

    fn entry(&self, bytes: &[u8]) -> Option<Entry> {
        let row = serde_json::from_slice::<Value>(bytes).ok()?;
        let (role, text) = message(self.source.agent, &row)?;
        Some(Entry {
            role,
            matches: self.needle.as_ref().map_or_else(Vec::new, |needle| {
                needle.find_iter(&text).map(|m| m.range()).collect()
            }),
            text: text.into(),
            time: row["timestamp"]
                .as_str()
                .map(local_time)
                .unwrap_or_default(),
        })
    }

    /// Messages from the record at this offset on.
    pub fn newer(&self, mut at: u64, cancelled: &AtomicBool) -> io::Result<Page> {
        let mut file = BufReader::with_capacity(64 * 1024, self.source.open()?);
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
            } else if let Some(entry) = self.entry(&line) {
                page.push(entry);
            }
        }
        Ok(page)
    }

    /// Messages before this offset, or the last ones, in reading order.
    pub fn older(&self, end: Option<u64>, cancelled: &AtomicBool) -> io::Result<Page> {
        let mut file = self.source.open()?;
        let end = end.map_or_else(|| file.metadata().map(|meta| meta.len()), Ok)?;
        let mut page = Page::default();
        let mut buffer = vec![0; 64 * 1024];
        visit_recent(&mut file, end, &mut buffer, cancelled, |offset, bytes| {
            if let Some(entry) = bytes.and_then(|bytes| self.entry(bytes)) {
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

    // Codex appends a line to its index whenever it names a session.
    fn codex_title(&self, id: &str) -> Option<String> {
        let index = self.source.root.with_file_name("session_index.jsonl");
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

    pub fn info(&self, cancelled: &AtomicBool) -> io::Result<Info> {
        let mut file = self.source.open()?;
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
                    .and_then(|id| self.codex_title(id));
            }
            info.started = row["timestamp"].as_str().map(local_time);
            if info.started.is_some() || cancelled.load(Ordering::Relaxed) {
                break;
            }
        }
        let end = file.metadata()?.len();
        let mut buffer = vec![0; 64 * 1024];
        let codex = matches!(self.source.agent, Agent::Codex);
        visit_recent(&mut file, end, &mut buffer, cancelled, |offset, bytes| {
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
                    info.updated = row["timestamp"].as_str().map(local_time);
                }
            }
            let found = info.updated.is_some() && info.model.is_some();
            let named = codex || info.title.is_some() && info.branch.is_some();
            !(found && named) && end - offset < INFO_BYTES
        })?;
        Ok(info)
    }
}
