//! Read-only search of visible messages in local CLI histories. Called only
//! from the history scope on a worker. Results hold snippets and byte offsets.
use crate::{
    chat::Harness,
    platform::{files, transcript::claude_message},
    project_search,
};
use jiff::Timestamp;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    borrow::Cow,
    env, fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom},
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, SystemTime},
};
mod antigravity;
mod database;
mod edits;
mod filter;
mod index;
mod locate;
mod log;
mod opencode;
pub mod saved;
mod session;
mod transcript;
use crate::worker::profile::Detector;
pub use database::Problem;
use filter::Newest;
pub use filter::{Filter, Period, newest_first};
use index::Index;
pub use index::stop_indexing;
pub use locate::locate;
use log::{Log, Scratch};
pub(crate) use opencode::tools as opencode_calls;
pub use session::{Entry, Info, Page, Reader, local_time};
pub use transcript::{Held, Message, Shown, Transcript, codex_log};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
}

impl Role {
    pub const ALL: [Self; 2] = [Self::User, Self::Assistant];
}

#[derive(Clone, Default)]
pub struct Query {
    pub text: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub filter: Filter,
}

/// The part of a message shown in the results.
#[derive(Clone, Debug)]
pub struct Excerpt {
    pub text: String,
    pub matched: Option<Range<usize>>,
    /// The whole line, if the results list lines.
    pub line: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub agent: Cow<'static, str>,
    pub role: Role,
    pub session: String,
    pub timestamp: String,
    /// Its place in the results. A message without a timestamp counts as old
    /// as the result after it, or the last change of the file.
    pub time: Timestamp,
    pub cwd: Option<PathBuf>,
    pub excerpt: Excerpt,
    transcript: Transcript,
    /// An offset in a saved transcript or the number of a held message.
    at: u64,
    length: usize,
    fingerprint: u64,
}

#[derive(Default)]
pub struct Report {
    pub scanned: usize,
    pub skipped: usize,
    /// Older results were left out.
    pub limited: bool,
    /// Why the results have nothing of an agent.
    pub problem: Option<Problem>,
    /// The database whose sessions are all known.
    listed: Option<PathBuf>,
    /// Read directly, and worth an index for the next search.
    unindexed: Vec<Source>,
}

impl Report {
    fn failed(&mut self, error: &io::Error) {
        let problem = Problem::of(error);
        self.skipped += usize::from(problem.is_none());
        self.problem = self.problem.or(problem);
    }
}

/// A program that saves its conversations on this computer.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Agent {
    Claude,
    Codex,
    OpenCode,
    #[serde(rename = "agy")]
    Antigravity,
}

impl Agent {
    pub const ALL: [Self; 4] = [Self::Claude, Self::Codex, Self::OpenCode, Self::Antigravity];

    /// The name of its program, also in the command line.
    pub fn program(self) -> &'static str {
        match self {
            Self::Claude => Harness::Claude.program(),
            Self::Codex => Harness::Codex.program(),
            Self::OpenCode => "opencode",
            Self::Antigravity => "agy",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Claude => Harness::Claude.title(),
            Self::Codex => Harness::Codex.title(),
            Self::OpenCode => "OpenCode",
            Self::Antigravity => "Antigravity",
        }
    }

    /// How Chat recognizes it. It also decides on the logo.
    pub fn detector(self) -> Detector {
        match self {
            Self::Claude => Detector::Native(Harness::Claude),
            Self::Codex => Detector::Native(Harness::Codex),
            Self::OpenCode | Self::Antigravity => Detector::Acp(self.program().into()),
        }
    }

    /// The agent whose own history has the sessions of this ACP program.
    pub fn over_acp(name: &str) -> Option<Self> {
        [Self::OpenCode, Self::Antigravity]
            .into_iter()
            .find(|agent| agent.program() == name)
    }
}

#[derive(Clone, Debug)]
pub struct Source {
    agent: Agent,
    root: PathBuf,
    file: PathBuf,
    modified: SystemTime,
    known: Option<Arc<Known>>,
}

/// What a database says about a conversation before anyone reads it.
#[derive(Debug, Default)]
struct Known {
    title: Option<String>,
    folders: Vec<PathBuf>,
    subagent: bool,
}

/// Where the agents keep their conversations.
#[derive(Default)]
struct Homes {
    claude: Option<PathBuf>,
    codex: Option<PathBuf>,
    opencode: Option<PathBuf>,
    antigravity: Option<PathBuf>,
}

impl Homes {
    fn new() -> Self {
        Self {
            claude: configured("CLAUDE_CONFIG_DIR", ".claude"),
            codex: configured("CODEX_HOME", ".codex"),
            opencode: configured("XDG_DATA_HOME", ".local/share").map(|dir| dir.join("opencode")),
            antigravity: env::home_dir().map(|dir| dir.join(".gemini/antigravity-cli")),
        }
    }

    /// Leave out every other agent.
    fn only(self, agent: Agent) -> Self {
        let none = Self::default();
        match agent {
            Agent::Claude => Self {
                claude: self.claude,
                ..none
            },
            Agent::Codex => Self {
                codex: self.codex,
                ..none
            },
            Agent::OpenCode => Self {
                opencode: self.opencode,
                ..none
            },
            Agent::Antigravity => Self {
                antigravity: self.antigravity,
                ..none
            },
        }
    }
}

impl Query {
    pub fn pattern(&self) -> Result<Regex, regex::Error> {
        project_search::pattern(&self.text, self.case_sensitive, self.whole_word, self.regex)
    }
}

impl Source {
    /// Unique, but not a file if a database has the conversation.
    fn path(&self) -> PathBuf {
        self.root.join(&self.file)
    }

    fn folders(&self) -> &[PathBuf] {
        self.known.as_ref().map_or(&[], |known| &known.folders)
    }

    /// Codex can compress the transcripts of older conversations.
    fn packed(&self) -> bool {
        compressed(self.agent, &self.file)
    }

    fn file(&self) -> io::Result<fs::File> {
        // The user can keep the whole folder elsewhere and leave a link.
        let root = files::canonicalize(&self.root)?;
        files::with_project_file(&root, &self.file, |path| {
            let file = files::open_no_follow(path)?;
            if !file.metadata()?.is_file() {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            Ok(file)
        })
    }
}

fn compressed(agent: Agent, file: &Path) -> bool {
    agent == Agent::Codex && file.extension().is_some_and(|ext| ext == "zst")
}

fn configured(name: &str, fallback: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|dir| dir.join(fallback)))
}

/// Find the newest results. They arrive in the order of the files, so the
/// caller sorts them with `newest_first`. Without a text, a session ID lists
/// every line of its messages.
pub fn search(
    query: &Query,
    root: Option<&Path>,
    limit: usize,
    cancelled: &AtomicBool,
    emit: impl FnMut(Hit) -> bool,
) -> Result<Report, regex::Error> {
    let target = if !query.text.trim().is_empty() {
        Target::text(query, root, false)?
    } else if query.filter.session().is_some() {
        let every = Query {
            filter: query.filter.clone(),
            ..Query::default()
        };
        Target::text(&every, root, false)?
    } else {
        return Ok(Report::default());
    };
    Ok(target.search(limit, cancelled, emit))
}

/// Find the user turns that requested an edit of this path. Tool requests
/// reveal intent, not whether the agent actually changed a file.
pub fn related_file(
    file: &Path,
    limit: usize,
    cancelled: &AtomicBool,
    emit: impl FnMut(Hit) -> bool,
) -> Report {
    Target::related(file).search(limit, cancelled, emit)
}

/// How agents can have recorded a folder or file: as given and without links.
/// This asks the disk, so call it once for a search and only on a worker.
fn places(path: &Path) -> Vec<PathBuf> {
    let mut places = vec![path.to_owned(), files::resolve(path)];
    if files::slow(path) {
        let path = path.to_owned();
        places.extend(in_time(move || Some(files::ask(&path))));
    }
    places.dedup();
    places
}

/// The answer of a network folder, which alone knows its links. One that does not
/// answer can hold this search for a moment, and no more than four threads.
fn in_time<T: Send + 'static>(ask: impl FnOnce() -> Option<T> + Send + 'static) -> Option<T> {
    static ASKING: Mutex<usize> = Mutex::new(0);
    let mut asking = ASKING.lock().unwrap();
    if *asking == 4 {
        return None;
    }
    let (send, answer) = mpsc::channel();
    let asked = thread::Builder::new().spawn(move || {
        let _ = send.send(ask());
        *ASKING.lock().unwrap() -= 1;
    });
    *asking += usize::from(asked.is_ok());
    drop(asking);
    answer.recv_timeout(Duration::from_secs(1)).ok()?
}

fn within(folder: &Path, roots: &[PathBuf]) -> bool {
    roots.iter().any(|root| folder.starts_with(root))
}

enum Target {
    Text {
        regex: Regex,
        // The query as JSON may write it. None parses every record.
        raw: Option<Regex>,
        /// The `places` of the folder. None searches all of them.
        roots: Option<Vec<PathBuf>>,
        /// Search one known session, whoever started it.
        session: bool,
        lines: bool,
        filter: Filter,
    },
    /// The `places` of the file.
    Related(Vec<PathBuf>),
}

impl Target {
    fn related(file: &Path) -> Self {
        Self::Related(places(file))
    }

    fn text(query: &Query, root: Option<&Path>, session: bool) -> Result<Self, regex::Error> {
        // A line break in a message can also join two JSON strings.
        let raw = if query.regex || query.text.contains(|c| c < ' ') {
            None
        } else {
            let json = query.text.replace('\\', r"\\").replace('"', r#"\""#);
            let json = regex::escape(&json).replace('/', r"\\?/");
            Some(project_search::pattern(&json, false, false, true)?)
        };
        Ok(Self::Text {
            regex: query.pattern()?,
            raw,
            roots: root.map(places),
            session,
            // Only a whole message can contain a query with a line break.
            lines: (session || query.text.is_empty()) && !query.text.contains('\n'),
            filter: query.filter.clone(),
        })
    }

    fn filter(&self) -> Option<&Filter> {
        match self {
            Self::Text { filter, .. } => Some(filter),
            Self::Related(_) => None,
        }
    }

    fn search(
        &self,
        limit: usize,
        cancelled: &AtomicBool,
        emit: impl FnMut(Hit) -> bool,
    ) -> Report {
        // Listing whole sessions reads all of their messages anyway.
        let folder = match self {
            Self::Text { lines: true, .. } => None,
            _ => index::folder(),
        };
        let stops = index::stops();
        let mut report = self.search_roots(limit, cancelled, emit, &Homes::new(), folder.clone());
        if let Some(folder) = folder {
            index::build_later(folder, std::mem::take(&mut report.unindexed), stops);
        }
        report
    }

    fn search_roots(
        &self,
        limit: usize,
        cancelled: &AtomicBool,
        mut emit: impl FnMut(Hit) -> bool,
        homes: &Homes,
        index: Option<PathBuf>,
    ) -> Report {
        let mut report = Report::default();
        let sources = sources(homes, cancelled, &mut report);
        if cancelled.load(Ordering::Relaxed) {
            return report;
        }
        let index = index.and_then(Index::open);
        if let Some(index) = &index {
            index.clean(&sources, report.listed.as_deref());
        }
        let mut scratch = Scratch::default();
        let mut newest = Newest::new(limit);
        for source in sources {
            // All other files are older.
            if cancelled.load(Ordering::Relaxed) || newest.closed(source.changed()) {
                break;
            }
            if self
                .filter()
                .is_some_and(|filter| !filter.includes(&source))
                || !self.wants(&source)
            {
                continue;
            }
            let result = scan(
                &source,
                index.as_ref(),
                &mut scratch,
                self,
                cancelled,
                &mut report,
                &mut |hit: Hit| !newest.admit(hit.time) || emit(hit),
            );
            match result {
                Ok(more) => {
                    report.scanned += 1;
                    if !more {
                        break;
                    }
                }
                Err(error) => report.failed(&error),
            }
        }
        let agent = self.filter().and_then(|filter| filter.agent);
        report.problem = report
            .problem
            .filter(|problem| agent.is_none_or(|agent| agent == problem.agent));
        report.limited = newest.limited;
        report
    }

    // Character escapes can hide a literal in otherwise searchable JSON. Claude
    // Code stores "! command", "/command arguments" and pasted text with marks
    // in between.
    fn candidate(&self, line: &str) -> bool {
        let found = match self {
            Self::Text { raw, .. } => raw.as_ref().is_none_or(|raw| raw.is_match(line)),
            Self::Related(paths) => paths
                .iter()
                .filter_map(|path| path.file_name()?.to_str())
                .any(|name| {
                    name.chars().any(|c| c < ' ' || matches!(c, '"' | '\\')) || line.contains(name)
                }),
        };
        found
            || ["\\u", "<bash-input>", "<command-", "<pasted_content "]
                .iter()
                .any(|mark| line.contains(mark))
    }

    fn includes(&self, folders: &[PathBuf]) -> bool {
        match self {
            Self::Text {
                roots: Some(roots), ..
            } => folders.iter().any(|folder| within(folder, roots)),
            _ => true,
        }
    }

    /// Leave out what is known before a conversation is opened.
    fn wants(&self, source: &Source) -> bool {
        source.known.as_ref().is_none_or(|known| {
            (!known.subagent || matches!(self, Self::Related(_))) && self.includes(&known.folders)
        })
    }

    /// What to list for a message. Lines come in the order of the messages,
    /// so the last line is first.
    fn excerpts(&self, text: &str) -> Vec<Excerpt> {
        let Self::Text { regex, lines, .. } = self else {
            return vec![Excerpt {
                text: excerpt(text, 0),
                matched: None,
                line: None,
            }];
        };
        let show = |part: &str| {
            let at = regex.find(part)?.start();
            let text = excerpt(part, at);
            Some(Excerpt {
                matched: regex.find(&text).map(|found| found.range()),
                line: lines.then(|| part.to_owned()),
                text,
            })
        };
        if *lines {
            text.lines()
                .rev()
                .filter(|line| !line.trim().is_empty())
                .filter_map(show)
                .collect()
        } else {
            show(text).into_iter().collect()
        }
    }
}

/// Every transcript, the most recently changed one first.
fn sources(homes: &Homes, cancelled: &AtomicBool, report: &mut Report) -> Vec<Source> {
    let mut sources = Vec::new();
    if let Some(dir) = &homes.claude {
        collect(
            Agent::Claude,
            &dir.join("projects"),
            cancelled,
            &mut sources,
            report,
        );
    }
    if let Some(dir) = &homes.codex {
        for folder in ["sessions", "archived_sessions"] {
            collect(
                Agent::Codex,
                &dir.join(folder),
                cancelled,
                &mut sources,
                report,
            );
        }
    }
    if let Some(database) = homes.opencode.as_deref().and_then(opencode::database)
        && !cancelled.load(Ordering::Relaxed)
    {
        match opencode::sessions(&database) {
            Ok(mut sessions) => {
                sources.append(&mut sessions);
                report.listed = Some(database);
            }
            Err(error) => report.failed(&error),
        }
    }
    if let Some(dir) = &homes.antigravity {
        antigravity::collect(dir, cancelled, &mut sources, report);
    }
    sources.sort_unstable_by_key(|source| std::cmp::Reverse(source.modified));
    sources
}

// Claude keeps project transcripts directly under the project and unrelated
// subagent transcripts farther down. Codex groups rollouts by year/month/day.
fn collect(
    agent: Agent,
    root: &Path,
    cancelled: &AtomicBool,
    sources: &mut Vec<Source>,
    report: &mut Report,
) {
    let max_depth = if agent == Agent::Claude { 1 } else { 3 };
    let mut dirs = vec![(PathBuf::new(), 0)];
    while let Some((relative, depth)) = dirs.pop() {
        if cancelled.load(Ordering::Relaxed) {
            return;
        }
        let dir = root.join(&relative);
        // Only the top folder can be a link.
        if depth > 0 && dir.is_symlink() {
            continue;
        }
        let entries = match fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    report.skipped += 1;
                }
                continue;
            }
        };
        for entry in entries {
            if cancelled.load(Ordering::Relaxed) {
                return;
            }
            let Ok((entry, kind)) =
                entry.and_then(|entry| entry.file_type().map(|kind| (entry, kind)))
            else {
                report.skipped += 1;
                continue;
            };
            let file = relative.join(entry.file_name());
            if kind.is_dir() && depth < max_depth {
                dirs.push((file, depth + 1));
                continue;
            }
            let lines = |file: &Path| file.extension().is_some_and(|ext| ext == "jsonl");
            // While Codex compresses a transcript, both files can exist.
            let packed = || {
                let plain = file.with_extension("");
                lines(&plain) && !root.join(plain).exists()
            };
            if kind.is_file() && (lines(&file) || compressed(agent, &file) && packed()) {
                // On Windows the entry of the folder can have an old time while
                // another program keeps the file open.
                let modified = fs::symlink_metadata(entry.path())
                    .and_then(|meta| meta.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                sources.push(Source {
                    agent,
                    root: root.into(),
                    file,
                    modified,
                    known: None,
                });
            }
        }
    }
}

/// The payload of the first record, or null.
fn codex_header(log: &mut Log) -> io::Result<Value> {
    let mut header =
        gladterm_control::json::parse::<Value>(&log.record(0, None)?).unwrap_or_default();
    Ok(if header["type"] == "session_meta" {
        header["payload"].take()
    } else {
        Value::Null
    })
}

fn scan(
    source: &Source,
    index: Option<&Index>,
    scratch: &mut Scratch,
    target: &Target,
    cancelled: &AtomicBool,
    report: &mut Report,
    emit: &mut impl FnMut(Hit) -> bool,
) -> io::Result<bool> {
    let mut log = source.open_with(scratch)?;
    let rows = index.and_then(|index| index.load(source, &mut log));
    let end = match &rows {
        // Unpack a compressed transcript only to show something from it.
        Some(rows) if source.packed() => rows.range.end,
        _ => log.end()?,
    };
    let mut wanted = vec![];
    if let Some(rows) = &rows {
        wanted = rows.wanted(target, end, cancelled);
        if wanted.is_empty() && rows.range == (0..end) {
            return Ok(true);
        }
    }
    let mut session = source.name().into_owned();
    let mut cwd = source.folders().first().cloned();
    // Unpacking is the slow part, also for one that this search leaves out.
    let unindexed = index.is_some() && index::outdated(rows.as_ref(), &log)?;
    if unindexed && source.packed() {
        report.unindexed.push(source.clone());
    }
    if source.agent == Agent::Codex {
        let header = match &rows {
            Some(rows) if source.packed() => rows.head.clone(),
            _ => codex_header(&mut log)?,
        };
        if let Some(id) = header["id"].as_str() {
            session = id.to_owned();
        }
        cwd = header["cwd"].as_str().map(PathBuf::from);
        // Subagents are not conversations of the user and can start with a
        // copy of their parent's. Their edits still lead to a prompt.
        if matches!(target, Target::Text { session: false, .. })
            && header["source"]["subagent"] != Value::Null
        {
            return Ok(true);
        }
        if !target.includes(cwd.as_slice()) {
            return Ok(true);
        }
    }
    if unindexed && !source.packed() {
        report.unindexed.push(source.clone());
    }
    let indexed = rows.map_or(0..0, |rows| rows.range);
    let mut pending = false;
    let mut last = source.changed();
    let mut visit = |offset, bytes: Option<&[u8]>| {
        let Some(bytes) = bytes else {
            // An omitted row may have been the start of this turn.
            pending = false;
            report.skipped += 1;
            return true;
        };
        let Ok(line) = std::str::from_utf8(bytes) else {
            pending = false;
            return true;
        };
        // A hit in serialized data is only a candidate. Never return raw
        // JSON, hidden blocks, or tool output as a conversation.
        if !pending && !target.candidate(line) {
            return true;
        }
        let Ok(row) = gladterm_control::json::parse::<Value>(bytes) else {
            pending = false;
            return true;
        };
        // Searching newest first lets several tool calls lead to one prompt.
        if let Target::Related(path) = target {
            pending |= edits::references(source.agent, &row, cwd.as_deref(), path);
            if !pending {
                return true;
            }
        }
        let Some((role, text)) = message(source.agent, &row) else {
            return true;
        };
        if target.filter().is_some_and(|filter| !filter.takes(role)) {
            return true;
        }
        if matches!(target, Target::Related(_)) {
            if role != Role::User {
                return true;
            }
            pending = false;
        }
        let excerpts = target.excerpts(&text);
        if excerpts.is_empty() {
            return true;
        }
        let (session, cwd) = match source.agent {
            Agent::Claude => (
                row["sessionId"].as_str().unwrap_or(&session),
                row["cwd"].as_str().map(PathBuf::from),
            ),
            _ => (session.as_str(), cwd.clone()),
        };
        // The others have their folders before they are opened.
        if source.known.is_none() && !target.includes(cwd.as_slice()) {
            return true;
        }
        let timestamp = timestamp(source.agent, &row);
        last = timestamp.parse().unwrap_or(last);
        let since = target.filter().and_then(|filter| filter.since);
        if since.is_some_and(|since| last < since) {
            return true;
        }
        let hash = fingerprint(bytes);
        excerpts.into_iter().all(|excerpt| {
            emit(Hit {
                agent: source.agent.title().into(),
                role,
                session: session.to_owned(),
                cwd: cwd.clone(),
                timestamp: timestamp.clone(),
                time: last,
                excerpt,
                transcript: Transcript::Saved(source.clone()),
                at: offset,
                length: bytes.len(),
                fingerprint: hash,
            })
        })
    };
    // From the newest record to the oldest one, with or without an index.
    Ok(
        log.recent(indexed.end..end, scratch, cancelled, &mut visit)?
            && index::visit(&mut log, &wanted, cancelled, &mut visit)?
            && log.recent(0..indexed.start, scratch, cancelled, &mut visit)?,
    )
}

fn message(agent: Agent, row: &Value) -> Option<(Role, String)> {
    let (role, text) = match agent {
        Agent::Claude => claude_message(row)?,
        Agent::Codex => {
            // event_msg mirrors response_item. Only the latter carries the
            // original text blocks, including the distinction from tool output.
            let payload = &row["payload"];
            if row["type"] != "response_item" || payload["type"] != "message" {
                return None;
            }
            let role = payload["role"].as_str()?;
            let text = payload["content"]
                .as_array()?
                .iter()
                .filter(|block| {
                    matches!(
                        block["type"].as_str(),
                        Some("input_text" | "output_text" | "text")
                    )
                })
                .filter_map(|block| block["text"].as_str())
                .filter(|text| {
                    role != "user"
                        || ![
                            "<environment_context>",
                            "<user_instructions>",
                            "# AGENTS.md",
                            "<permissions ",
                            "<turn_aborted>",
                            "<collaboration_mode>",
                        ]
                        .iter()
                        .any(|tag| text.trim_start().starts_with(*tag))
                })
                .collect::<Vec<_>>()
                .join("\n");
            (role, text)
        }
        Agent::OpenCode => opencode::message(row)?,
        Agent::Antigravity => antigravity::message(row)?,
    };
    let role = match role {
        "user" => Role::User,
        "assistant" => Role::Assistant,
        _ => return None,
    };
    (!text.trim().is_empty()).then_some((role, text))
}

/// In UTC, or empty.
fn timestamp(agent: Agent, row: &Value) -> String {
    let time = match agent {
        Agent::Claude | Agent::Codex => &row["timestamp"],
        Agent::Antigravity => &row["created_at"],
        Agent::OpenCode => return opencode::timestamp(row),
    };
    time.as_str().unwrap_or_default().to_owned()
}

fn excerpt(text: &str, at: usize) -> String {
    let start = text[..at]
        .char_indices()
        .rev()
        .nth(47)
        .map_or(0, |(pos, _)| pos);
    let slice = &text[start..];
    let end = slice
        .char_indices()
        .nth(180)
        .map_or(slice.len(), |(pos, _)| pos);
    let mut snippet = slice[..end]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if start > 0 {
        snippet.insert(0, '…');
    }
    if end < slice.len() {
        snippet.push('…');
    }
    snippet
}

fn fingerprint(bytes: &[u8]) -> u64 {
    let mut hash = DefaultHasher::new();
    bytes.hash(&mut hash);
    hash.finish()
}

// A new turn may have been appended. Only require the selected record itself
// to still match, including its role and all text outside the preview.
fn read_message(log: &mut Log, agent: Agent, hit: &Hit) -> io::Result<String> {
    let bytes = log.record(hit.at, Some(hit.length))?;
    if fingerprint(&bytes) == hit.fingerprint
        && let Ok(row) = gladterm_control::json::parse(&bytes)
        && let Some((_, text)) = message(agent, &row)
    {
        return Ok(text);
    }
    Err(io::Error::other(
        "Conversation changed. Search again to read the latest message.",
    ))
}

const RECORD_LIMIT: usize = 8 * 1024 * 1024;

// Read a range of whole records backward for prompt access to recent turns in
// large, active sessions. Drop oversized rows (e.g. embedded screenshots) and resume at the next
// delimiter. No offsets for unrelated rows need to be retained.
fn visit_recent(
    mut file: &fs::File,
    range: Range<u64>,
    buffer: &mut [u8],
    cancelled: &AtomicBool,
    mut visit: impl FnMut(u64, Option<&[u8]>) -> bool,
) -> io::Result<bool> {
    let mut offset = range.end;
    let mut tail = Vec::new();
    let mut oversized = false;
    while offset > range.start {
        if cancelled.load(Ordering::Relaxed) {
            return Ok(false);
        }
        let n = (offset - range.start).min(buffer.len() as u64) as usize;
        offset -= n as u64;
        file.seek(SeekFrom::Start(offset))?;
        file.read_exact(&mut buffer[..n])?;
        let mut end = n;
        loop {
            let start = buffer[..end]
                .iter()
                .rposition(|b| *b == b'\n')
                .map_or(0, |p| p + 1);
            let block = &buffer[start..end];
            oversized |= block.len() + tail.len() > RECORD_LIMIT;
            if start == 0 && offset > range.start {
                if !oversized {
                    tail.extend(block.iter().rev().copied());
                }
                break;
            }
            if oversized || !tail.is_empty() || !block.is_empty() {
                let row = if oversized {
                    None
                } else if tail.is_empty() {
                    Some(block)
                } else {
                    tail.extend(block.iter().rev().copied());
                    tail.reverse();
                    Some(tail.as_slice())
                };
                if cancelled.load(Ordering::Relaxed) || !visit(offset + start as u64, row) {
                    return Ok(false);
                }
            }
            oversized = false;
            tail.clear();
            if start == 0 {
                break;
            }
            end = start - 1;
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests;
