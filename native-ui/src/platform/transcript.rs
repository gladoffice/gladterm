//! Claude Code advertises one interactive session per process, and Antigravity
//! locks its conversation. Never choose a transcript by recency or directory
//! alone, even if only one file is present.
mod agy;
pub(crate) mod edits;
pub(crate) mod patch;
pub(crate) mod picture;
use super::{
    files::{self, Inspect, MetadataExt, open_no_follow},
    log::Revision,
    process::{Processes, started_at},
};
use crate::chat::form::claude::Call;
use crate::history;
use crate::i18n::tr;
use crate::worker::{
    SessionKey, calls, notice,
    profile::Harness,
    summary,
    told::{self, Chain, Told, Typed},
};
#[cfg(target_os = "linux")]
pub(crate) use agy::locked_id;
#[cfg(test)]
pub(crate) use agy::tests as agy_rows;
pub(crate) use agy::{Agy, Phase, pending as agy_pending};
use anyhow::{Context as _, Result, ensure};
use gladterm_plugin::harness::Event;
use picture::Picture;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashMap},
    env,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// What Claude Code writes about its interactive session.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Advert {
    pid: u32,
    proc_start: String,
    session_id: String,
    cwd: String,
    status: String,
    #[serde(default)]
    waiting_for: String,
    /// The process moved its conversation to a background job and shows another
    /// one, which it does not name.
    #[serde(default)]
    parked_job_id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    /// Claude Code also names a conversation itself.
    #[serde(default)]
    name_source: String,
}

impl Advert {
    /// Claude Code writes the file again in place. The end of a longer one can
    /// follow the object, and a read can find nothing or only a part. That is an
    /// error. Another version can have other fields, which is none.
    fn read(file: impl Read) -> Result<Option<Self>> {
        // serde_json reads one byte at a time.
        let input = BufReader::new(file.take(65536));
        let mut found = serde_json::Deserializer::from_reader(input).into_iter();
        let object: serde_json::Value = found.next().context("Empty file")??;
        ensure!(object.is_object());
        Ok(serde_json::from_value(object).ok())
    }
}

/// Claude Code finishes its session file long before.
const WRITING: Duration = Duration::from_secs(1);

/// What a waiting agent asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    Question,
    Approval,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claude {
    session: PathBuf,
    stamp: Revision,
    log: PathBuf,
    revision: Option<Revision>,
    status: String,
    waiting_for: String,
    /// The name that the user gave the conversation.
    name: Option<String>,
    parked: bool,
}

// A local Claude hook identifies a submission but has no corresponding
// withdrawal hook. Only inspect bytes appended after that particular write.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct QueueBookmark {
    group: u32,
    log: PathBuf,
    file: (u64, u64),
    offset: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum QueueResult {
    Waiting,
    Withdrawn,
    Finished,
}

impl QueueBookmark {
    pub fn capture(group: u32) -> Option<Self> {
        let log = Claude::locate(group)?.log;
        let meta = files::link_info(&log).ok()?;
        meta.is_file().then_some(Self {
            group,
            log,
            file: (meta.dev(), meta.ino()),
            offset: meta.len(),
        })
    }

    pub fn check(&self, text: &str) -> QueueResult {
        match Claude::advertised(self.group) {
            Err(_) => return QueueResult::Waiting,
            Ok(Some((claude, _))) if claude.log == self.log => {}
            Ok(_) => return QueueResult::Finished,
        }
        self.tail(text).unwrap_or(QueueResult::Finished)
    }

    fn tail(&self, text: &str) -> Option<QueueResult> {
        let mut file = open_no_follow(&self.log).ok()?;
        let meta = file.info().ok()?;
        let len = meta.len().checked_sub(self.offset)?;
        // A missing, replaced or long inactive transcript proves nothing.
        // Retire this bookmark instead of scanning unrelated history.
        if (meta.dev(), meta.ino()) != self.file || len > 256 * 1024 {
            return None;
        }
        file.seek(SeekFrom::Start(self.offset)).ok()?;
        let session = self.log.file_stem()?.to_str()?;
        let same =
            |row: &serde_json::Value, text| row.as_str().is_some_and(|row| notice::same(row, text));
        let mut enqueued = false;
        let mut reader = BufReader::new(file.take(len));
        let mut buf = String::new();
        while reader.read_line(&mut buf).ok()? != 0 && buf.ends_with('\n') {
            let row: serde_json::Value = gladterm_control::json::parse(buf.as_bytes()).ok()?;
            buf.clear();
            if row["type"] == "user" {
                // Calls go on while the message waits.
                if claude_message(&row).is_none() {
                    continue;
                }
                return Some(QueueResult::Finished);
            }
            if row["type"] != "queue-operation" {
                continue;
            }
            if row["sessionId"] != session {
                return None;
            }
            match row["operation"].as_str()? {
                "enqueue" if !enqueued && same(&row["content"], text) => enqueued = true,
                "enqueue" if enqueued => {}
                "popAll" if enqueued && same(&row["content"], text) => {
                    return Some(QueueResult::Withdrawn);
                }
                "popAll" if enqueued => {}
                // Never match a later edit of a prompt already consumed.
                _ => return Some(QueueResult::Finished),
            }
        }
        Some(QueueResult::Waiting)
    }
}

/// Prompts Claude holds until it can read them, in the order it lists them.
#[derive(Default)]
pub(crate) struct Queue {
    log: PathBuf,
    offset: Option<u64>,
    items: Vec<String>,
    home: Option<PathBuf>,
    /// Since when no session file names the conversation of the program.
    missing: Option<Instant>,
    /// The program shows a conversation that Chat does not know.
    pub parked: bool,
    /// The program waits in a dialog that a hook may not report. It can ask for
    /// the input of an MCP server or for access to the network.
    pub dialog: bool,
    /// The name that the user gave the conversation.
    pub name: Option<String>,
}

impl Queue {
    /// Return the list only when it changed.
    pub fn poll(&mut self, group: u32) -> Option<Vec<String>> {
        let found = Claude::advertised_near(self.home.as_deref(), group);
        self.update(found.as_ref().map(Option::as_ref).map_err(drop))
    }

    /// Whether the session file is missing for longer than a message waits. The
    /// program can go on in another process, which nobody watches.
    pub fn lost(&self, now: Instant) -> bool {
        self.missing
            .is_some_and(|since| now.duration_since(since) > crate::chat::PATIENCE)
    }

    /// Read what the same look as that of Chat found.
    pub fn update(&mut self, found: Result<Option<&Claude>, ()>) -> Option<Vec<String>> {
        let before = self.visible();
        self.missing = matches!(found, Ok(None)).then(|| self.missing.unwrap_or_else(Instant::now));
        if let Ok(found) = found {
            self.dialog = found.is_some_and(|claude| {
                matches!(claude.dialog(), Some(Dialog::Question | Dialog::Other))
            });
        }
        match found {
            Ok(Some(claude)) => {
                self.name.clone_from(&claude.name);
                let (idle, parked) = (claude.idle(), claude.parked);
                if self.log != claude.log {
                    *self = Self {
                        log: claude.log.clone(),
                        home: claude.home().map(Into::into),
                        dialog: self.dialog,
                        name: self.name.take(),
                        ..Default::default()
                    };
                }
                self.parked = parked;
                // Another process may be writing the last line. Try it later.
                let _ = self.read();
                if idle {
                    self.items.clear();
                }
            }
            Ok(None) => self.items.clear(),
            // The next look tells more.
            Err(_) => {}
        }
        let after = self.visible();
        (before != after).then_some(after)
    }

    // Agents and background tasks report through the same queue. The items are
    // as Claude Code recorded them.
    fn visible(&self) -> Vec<String> {
        self.items
            .iter()
            .filter(|s| !s.trim().is_empty() && !notice::internal(s))
            .cloned()
            .collect()
    }

    fn read(&mut self) -> Result<()> {
        if self.offset > Some(files::link_info(&self.log)?.len()) {
            self.offset = None;
            self.items.clear();
        }
        let log = self.log.clone();
        let mut offset = self.offset;
        let result = tail(&log, &mut offset, &["\"queue-operation\""], |row, _| {
            if row["type"] == "queue-operation" {
                self.apply(
                    row["operation"].as_str().unwrap_or_default(),
                    row["content"].as_str(),
                );
            }
        });
        self.offset = offset;
        result
    }

    fn apply(&mut self, operation: &str, text: Option<&str>) {
        let found = text.and_then(|text| self.items.iter().position(|item| item == text));
        match operation {
            "enqueue" => self.items.push(text.unwrap_or_default().to_owned()),
            // Claude Code takes what somebody typed before its own reports.
            "dequeue" if !self.items.is_empty() => {
                let typed = self.items.iter().position(|item| !notice::internal(item));
                self.items.remove(typed.unwrap_or(0));
            }
            "remove" | "popAll" if found.is_some() => {
                self.items.remove(found.unwrap());
            }
            "popAll" => self.items.clear(),
            _ => {}
        }
    }
}

/// Follow the rows of a transcript that contain some text. Tool results can be
/// large, so no other row is parsed.
fn tail(
    log: &Path,
    offset: &mut Option<u64>,
    texts: &[&str],
    mut each: impl FnMut(serde_json::Value, std::ops::Range<u64>),
) -> Result<()> {
    let file = open_no_follow(log)?;
    let info = file.info()?;
    ensure!(info.is_file());
    if *offset > Some(info.len()) {
        *offset = None;
    }
    scan(file, info.len(), offset, |line, end| {
        if let Some(line) = line
            && std::str::from_utf8(line).is_ok_and(|s| texts.iter().any(|text| s.contains(text)))
            && let Ok(row) = gladterm_control::json::parse(line)
        {
            each(row, end - line.len() as u64..end);
        }
    })
}

/// The launchers only record the name and ID of a call and the ID or a check of a
/// prompt. Read the rest from the transcript, so the event file never holds it.
pub(crate) struct Calls {
    writer: Writer,
    log: PathBuf,
    offset: Option<u64>,
    /// Where the part starts that was read.
    start: u64,
    /// The calls up to here are known.
    described: u64,
    chain: Chain,
}

enum Writer {
    /// The process group of Claude Code.
    Claude(u32),
    Codex {
        /// The folder with the note of the launcher.
        events: PathBuf,
        thread: String,
        searched: Option<Instant>,
        /// The questions to the user without an answer, by the ID of their call.
        questions: BTreeMap<String, serde_json::Value>,
    },
}

/// The transcripts of Codex by thread. Each switch of tabs starts another reader.
static FOUND: Mutex<BTreeMap<String, PathBuf>> = Mutex::new(BTreeMap::new());
/// Codex can keep them in a folder that this window does not know. Do not look
/// there again for each part of a reply.
const SEARCH: Duration = Duration::from_millis(250);

impl Calls {
    pub fn claude(group: u32) -> Self {
        Self::new(Writer::Claude(group))
    }

    pub fn codex(events: &Path) -> Self {
        Self::new(Writer::Codex {
            events: events.to_owned(),
            thread: String::new(),
            searched: None,
            questions: BTreeMap::new(),
        })
    }

    fn new(writer: Writer) -> Self {
        Self {
            writer,
            log: PathBuf::new(),
            offset: None,
            start: 0,
            described: 0,
            chain: Chain::default(),
        }
    }

    /// Chat starts again with a shortened event file. It still knows the calls.
    pub fn again(&mut self) {
        if let Writer::Claude(_) = self.writer {
            self.offset = None;
        }
    }

    pub fn read(&mut self) -> Result<Added> {
        let log = match &mut self.writer {
            Writer::Claude(group) => Claude::locate(*group).context("No Claude session")?.log,
            Writer::Codex {
                events,
                thread,
                searched,
                ..
            } => {
                let note = gladterm_control::Note::read(events);
                *thread = note.and_then(|note| note.id).context("No Codex thread")?;
                let found = FOUND.lock().unwrap().get(thread).cloned();
                if let Some(log) = found {
                    log
                } else {
                    // The first document of Chat does not wait for a search.
                    let first = searched.is_none();
                    let last = searched.get_or_insert_with(Instant::now);
                    ensure!(!first && last.elapsed() >= SEARCH);
                    *last = Instant::now();
                    let log = history::codex_log(thread).context("No Codex transcript")?;
                    FOUND.lock().unwrap().insert(thread.clone(), log.clone());
                    log
                }
            }
        };
        if self.log != log {
            self.log = log;
            self.offset = None;
            self.described = 0;
        }
        self.follow()
    }

    fn follow(&mut self) -> Result<Added> {
        let mut found = Vec::new();
        if let Writer::Codex {
            thread, questions, ..
        } = &mut self.writer
        {
            let texts = [
                "\"UserMessage\"",
                "\"McpToolCall\"",
                "\"CollabAgentToolCall\"",
                "\"request_user_input\"",
                // The start of the answers, as text in a string.
                r#""{\"answers\":"#,
            ];
            tail(&self.log, &mut self.offset, &texts, |row, _| {
                found.extend(item(&row, thread));
                found.extend(question(&row, questions));
            })?;
            return Ok((found, Told::default()));
        }
        let log: Arc<Path> = self.log.as_path().into();
        let mut rows = Vec::new();
        let first = self.offset.is_none();
        if first {
            self.chain = Chain::default();
        }
        let chain = &mut self.chain;
        let (before, described) = (self.offset, self.described);
        let mut start = None;
        // The first also matches the ID in a result.
        let texts = [
            "\"tool_use",
            "\"type\":\"user\"",
            "\"type\":\"system\"",
            "\"queue-operation\"",
            // Any row can be the one before a message.
            "\"uuid\"",
        ];
        tail(&self.log, &mut self.offset, &texts, |row, place| {
            start.get_or_insert(place.start);
            let shown = shown(&row, &place, &log);
            for (event, detail) in &shown {
                if let Event::Tool { id, .. } = event
                    && place.end > described
                {
                    found.push((id.clone(), detail.clone()));
                }
            }
            let gone = chain.add(&row, place.end, submits(&shown));
            let typed = typed(&row);
            if typed.is_some() || !shown.is_empty() {
                rows.push(told::Row {
                    time: row["timestamp"].as_str().and_then(|time| time.parse().ok()),
                    unreported: unreported(&row),
                    back: gone.first().copied(),
                    place,
                    typed,
                    shown,
                });
            }
        })?;
        let end = self.offset.unwrap_or(0);
        if first {
            // Only the end of a long file is read at first.
            self.start = if end > WINDOW {
                start.unwrap_or(end)
            } else {
                0
            };
        }
        self.described = described.max(end);
        if before == self.offset {
            return Ok((found, Told::default()));
        }
        let told = Told {
            session: log_id(&self.log).into(),
            read: self.start..end,
            rows,
        };
        Ok((found, told))
    }
}

/// What a transcript adds to an event file: what calls do, and what the hooks of
/// Claude Code do not report.
pub(crate) type Added = (Vec<(String, calls::Detail)>, Told);

/// A message to Claude, by its check. Those without a hook, such as shell commands,
/// are here too.
fn typed(row: &serde_json::Value) -> Option<Typed> {
    use told::Step;
    let (text, step) = match row["type"].as_str()? {
        "queue-operation" => (
            row["content"].as_str()?.to_owned(),
            match row["operation"].as_str()? {
                "enqueue" => Step::Queued,
                "popAll" => Step::Withdrawn,
                _ => return None,
            },
        ),
        "attachment" if row["attachment"]["type"] == "queued_command" => {
            (words(&row["attachment"]["prompt"])?, Step::Read)
        }
        "user" => {
            let text = words(&row["message"]["content"])?;
            // What a command printed is no message, and neither is Esc.
            if row["origin"].is_null() && (notice::printed(&text) || notice::interrupted(&text)) {
                return None;
            }
            let queued = row["promptSource"] == "queued";
            let step = if queued { Step::Read } else { Step::Sent };
            let human = row["origin"]["kind"] == "human" && row["promptSource"].is_string();
            let command = notice::typed(&text).filter(|_| !human);
            (command.unwrap_or(text), step)
        }
        _ => return None,
    };
    let text = if text.is_empty() {
        picture::labels(row)
    } else {
        text
    };
    let check = notice::check(row["sessionId"].as_str().unwrap_or_default(), &text);
    let text = notice::pasted(&text);
    let typed = row["promptSource"] == "typed";
    let turn = row["promptId"].as_str().filter(|_| typed);
    (!text.trim().is_empty()).then(|| Typed {
        check,
        turn: turn.map(Into::into),
        text,
        step,
    })
}

fn log_id(log: &Path) -> &str {
    log.file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
}

/// A message to Codex or more about a call, by the ID that its launcher records.
fn item(row: &serde_json::Value, thread: &str) -> Option<(String, calls::Detail)> {
    let (event, item) = (&row["payload"], &row["payload"]["item"]);
    if event["type"] != "item_completed" || event["thread_id"] != thread {
        return None;
    }
    let id = item["id"].as_str()?;
    if item["type"] != "UserMessage" {
        return Some((id.to_owned(), calls::codex(item)?));
    }
    let text = words(&item["content"]).filter(|text| !text.is_empty())?;
    Some((calls::prompt(id), calls::Detail::written(text)))
}

/// The questions of Codex to the user, and later the answers to them.
fn question(
    row: &serde_json::Value,
    open: &mut BTreeMap<String, serde_json::Value>,
) -> Option<(String, calls::Detail)> {
    let call = &row["payload"];
    let id = call["call_id"].as_str()?;
    let read =
        |text: &serde_json::Value| serde_json::from_str::<serde_json::Value>(text.as_str()?).ok();
    let detail = if call["name"] == "request_user_input" {
        let questions = read(&call["arguments"])?["questions"].take();
        let detail = calls::asked(&questions);
        open.insert(id.to_owned(), questions);
        detail
    } else {
        let questions = open.remove(id)?;
        calls::codex_answers(&questions, &read(&call["output"])?["answers"])
    };
    Some((id.to_owned(), detail))
}

/// New events, what the calls in them do and queued prompts.
pub(crate) type Batch = (Vec<Event>, Vec<(String, calls::Detail)>, Vec<String>);

/// What was already read of a transcript.
#[derive(Default)]
pub(crate) struct Reader {
    /// None before the first look, which can also find nothing yet.
    offset: Option<u64>,
    /// The calls of Claude Code without a result.
    open: Vec<String>,
    chain: Chain,
    calls: agy::Calls,
}

/// The conversation that a program shows, as it was at one moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Session {
    Claude(Claude),
    Agy(Agy),
}

impl Session {
    /// The conversation of exactly this process. An error says nothing about it,
    /// because the program was just writing.
    pub fn locate(harness: Harness, group: u32, phase: Phase) -> Result<Option<Self>> {
        Self::locate_again(harness, group, phase, None)
    }

    /// Look first where the last look found the program.
    pub fn locate_again(
        harness: Harness,
        group: u32,
        phase: Phase,
        home: Option<&Path>,
    ) -> Result<Option<Self>> {
        Ok(match harness {
            Harness::Claude => Claude::advertised_near(home, group)?.map(Self::Claude),
            Harness::Agy => Agy::locate(group, phase).map(Self::Agy),
            Harness::Codex | Harness::OpenCode => None,
        })
    }

    pub fn source(&self) -> &'static str {
        match self {
            Self::Claude(_) => "Claude Code · JSONL",
            Self::Agy(_) => "Antigravity CLI · JSONL",
        }
    }

    pub fn same_session(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Claude(a), Self::Claude(b)) => a.log == b.log,
            (Self::Agy(a), Self::Agy(b)) => a.same_session(b),
            _ => false,
        }
    }

    pub fn current(&self) -> bool {
        match self {
            Self::Claude(claude) => claude.current(),
            Self::Agy(agy) => agy.current(),
        }
    }

    pub fn dialog(&self) -> Option<Dialog> {
        match self {
            Self::Claude(claude) => claude.dialog(),
            Self::Agy(agy) => agy.dialog(),
        }
    }

    /// The transcript tells neither its own name nor whether there is one yet.
    pub fn key(&self) -> SessionKey {
        match self {
            Self::Claude(claude) => SessionKey::new(claude.id()),
            Self::Agy(agy) => agy.id().map_or(SessionKey::FIRST, SessionKey::new),
        }
    }

    /// Whether Claude opened a dialog after this earlier look. The screen says
    /// so for Antigravity. A dialog of another conversation is new as well.
    pub fn asks_since(&self, old: Option<&Self>) -> bool {
        let Some(old) = old else {
            return self.dialog().is_some();
        };
        // One dialog can follow another between two looks. Claude writes its
        // status again for each.
        matches!((self, old), (Self::Claude(now), Self::Claude(old))
            if now.dialog().is_some() && now.stamp != old.stamp)
    }

    /// Whether a message can be sent before the turn ends.
    pub fn can_queue(&self, reader: &Reader) -> bool {
        match self {
            Self::Claude(claude) => claude.can_queue(reader.offset.unwrap_or(0)),
            // Nothing but the screen would show a waiting message.
            Self::Agy(_) => false,
        }
    }

    pub fn events(&self, reader: &mut Reader) -> Result<Batch> {
        match self {
            Self::Claude(claude) => {
                // Commit the offset only when the entire batch can be delivered.
                let (mut offset, mut open) = (reader.offset, reader.open.clone());
                let batch = claude.events(&mut offset, &mut open, &mut reader.chain)?;
                (reader.offset, reader.open) = (offset, open);
                Ok(batch)
            }
            Self::Agy(agy) => agy.events(reader),
        }
    }
}

/// The first look at a transcript reads only its end. A longer row is always
/// left out.
const WINDOW: u64 = 4 * 1024 * 1024;

/// A later look reads all that is new, unless nobody looked for a long time. A
/// row can hold a picture, so one look can find several times the window.
const GAP: u64 = 8 * WINDOW;

/// Pass the rest of a row without keeping it. None if nobody has finished it
/// yet, however long it is.
fn skip_row(reader: &mut impl BufRead) -> Result<Option<u64>> {
    let mut passed = 0;
    loop {
        let bytes = reader.fill_buf()?;
        if bytes.is_empty() {
            return Ok(None);
        }
        let end = bytes.iter().position(|&c| c == b'\n');
        let len = end.map_or(bytes.len(), |end| end + 1);
        reader.consume(len);
        passed += len as u64;
        if end.is_some() {
            return Ok(Some(passed));
        }
    }
}

/// Read the rows that are complete before `end` and were not read yet. None
/// stands for rows that are left out. Never hold more than one window. Without
/// an offset this is the first look.
fn scan(
    mut file: std::fs::File,
    end: u64,
    offset: &mut Option<u64>,
    mut each: impl FnMut(Option<&[u8]>, u64),
) -> Result<()> {
    let mut at = offset.unwrap_or(0);
    let mut start = at;
    if offset.is_none() || end - at > GAP {
        start = at.max(end.saturating_sub(WINDOW));
    }
    file.seek(SeekFrom::Start(start))?;
    let mut reader = BufReader::new(file.take(end - start));
    if start > at {
        let Some(cut) = skip_row(&mut reader)? else {
            return Ok(());
        };
        at = start + cut;
        each(None, at);
    }
    *offset = Some(at);
    let mut row = Vec::new();
    loop {
        row.clear();
        let mut len = reader.by_ref().take(WINDOW).read_until(b'\n', &mut row)? as u64;
        let whole = row.ends_with(b"\n");
        if !whole {
            // Either somebody is still writing this row, or it is too long.
            let Some(rest) = skip_row(&mut reader)? else {
                return Ok(());
            };
            len += rest;
        }
        at += len;
        *offset = Some(at);
        each(whole.then_some(&row[..]), at);
    }
}

/// Read the new rows of a conversation. Keep only recent history on first
/// attachment. None stands for rows that are left out.
fn rows(
    log: &Path,
    end: u64,
    offset: &mut Option<u64>,
    mut each: impl FnMut(Option<&serde_json::Value>, u64),
) -> Result<()> {
    let file = open_no_follow(log)?;
    ensure!(
        file.info()?.is_file() && Some(end) >= *offset,
        "Conversation changed. Check the latest message before sending."
    );
    scan(file, end, offset, |row, offset| {
        // A process that was killed can leave half a row, to which the next
        // one appends. The original programs skip such a row too.
        let row = row.map(|row| gladterm_control::json::parse(row).unwrap_or_default());
        each(row.as_ref(), offset);
    })
}

#[cfg(test)]
thread_local! {
    /// The folder of Claude Code for a test that runs on one thread.
    pub(crate) static HOME: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

fn claude_home() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(home) = HOME.with_borrow(Clone::clone) {
        return Some(home);
    }
    gladterm_control::claude_home()
}

/// The folder that this Claude Code uses, if its shell or an alias chose another
/// one than this window has.
fn own_home(group: u32) -> Option<PathBuf> {
    let variables = Processes::new().environment(group).ok()?;
    let folder = |name: &[u8]| {
        variables
            .split(|&c| c == 0)
            .find_map(|entry| entry.strip_prefix(name))
            .map(super::conversation::path_from)
            .filter(|path| path.is_absolute())
    };
    folder(b"CLAUDE_CONFIG_DIR=").or_else(|| {
        let home: &[u8] = if cfg!(windows) {
            b"USERPROFILE="
        } else {
            b"HOME="
        };
        Some(folder(home)?.join(".claude"))
    })
}

/// The plan that the live session of this process asks to approve, with its
/// path. The dialog shows the path of the file, or only the end of it.
pub(crate) fn plan(group: u32, shown: &str) -> Option<(PathBuf, String)> {
    let claude = Claude::locate(group)?;
    read_plan(&claude.home()?.join("plans"), claude.id(), shown)
}

fn read_plan(folder: &Path, session: &str, shown: &str) -> Option<(PathBuf, String)> {
    const LIMIT: u64 = 256 * 1024;
    let name = plan_name(folder, session, shown)?;
    if name == ".md" || !name.ends_with(".md") || name.contains(['/', '\\', ':']) {
        return None;
    }
    // Some names end with the session. Then it must be this one.
    if name.contains("-of-") && !names_session(&name, session) {
        return None;
    }
    let path = folder.join(&name);
    let file = open_no_follow(&path).ok()?;
    let info = file.info().ok()?;
    if !info.is_file() || info.len() > LIMIT {
        return None;
    }
    let mut text = String::new();
    file.take(LIMIT).read_to_string(&mut text).ok()?;
    (!text.trim().is_empty()).then_some((path, text))
}

/// The tool calls without a result in one transcript, as far as it was read.
#[derive(Default)]
struct OpenCalls {
    offset: Option<u64>,
    calls: Vec<Call>,
}

/// The transcripts of a session and its subagents. Each read continues where
/// the last one ended, because agents at work write all the time.
#[derive(Default)]
pub(crate) struct Pending {
    log: Option<PathBuf>,
    open: HashMap<PathBuf, OpenCalls>,
}

impl Pending {
    /// The tool calls of this process that have no result yet. They include
    /// those that wait for a permission.
    pub fn read(&mut self, group: u32) -> Vec<Call> {
        self.look(|| Claude::advertised(group))
    }

    fn look(&mut self, find: impl Fn() -> Result<Option<(Claude, String)>>) -> Vec<Call> {
        for _ in 0..4 {
            match find() {
                Ok(found) => {
                    self.log = found.map(|(claude, _)| claude.log);
                    break;
                }
                // The conversation is still the last one that was seen.
                Err(_) if self.log.is_some() => break,
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
        match self.log.clone() {
            Some(log) => self.follow(&log),
            None => Vec::new(),
        }
    }

    fn follow(&mut self, log: &Path) -> Vec<Call> {
        /// Subagents at work at the same time are few.
        const AGENTS: usize = 16;
        let mut logs = vec![log.to_owned()];
        let folder = std::fs::read_dir(log.with_extension("").join("subagents"));
        let mut agents: Vec<_> = folder
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.path().extension().is_some_and(|e| e == "jsonl"))
            .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
            .collect();
        agents.sort();
        logs.extend(agents.into_iter().rev().take(AGENTS).map(|(_, path)| path));
        let mut calls = Vec::new();
        for (i, log) in logs.into_iter().enumerate() {
            let Ok(len) = std::fs::metadata(&log).map(|info| info.len()) else {
                continue;
            };
            let seen = self.open.entry(log.clone()).or_default();
            // Results can be in the part that is gone or too long to read.
            let read = seen.offset.unwrap_or(0);
            if len.checked_sub(read).is_none_or(|new| new > WINDOW) {
                *seen = OpenCalls::default();
            }
            let open = &mut seen.calls;
            let read = tail(&log, &mut seen.offset, &["\"message\""], |row, _| {
                // The user can only go on after every call of the turn. One that
                // is still open died with its process. A message that waits in
                // the queue has another type, and agents get none.
                let typed = |row| matches!(claude_message(row), Some(("user", _)));
                if i == 0 && row["type"] == "user" && row["isCompactSummary"] != true && typed(&row)
                {
                    open.clear();
                }
                let blocks = row["message"]["content"].as_array();
                for block in blocks.into_iter().flatten() {
                    if block["type"] == "tool_result" {
                        open.retain(|call| block["tool_use_id"] != call.id.as_str());
                    }
                    if block["type"] == "tool_use"
                        && let (Some(id), Some(name)) =
                            (block["id"].as_str(), block["name"].as_str())
                    {
                        open.push(Call {
                            id: id.to_owned(),
                            name: name.to_owned(),
                            input: block["input"].clone(),
                            folder: row["cwd"].as_str().unwrap_or_default().to_owned(),
                        });
                    }
                }
            });
            if read.is_ok() {
                calls.extend_from_slice(open);
            }
        }
        calls
    }
}

fn names_session(name: &str, session: &str) -> bool {
    !session.is_empty() && name.ends_with(&format!("-of-{session}.md"))
}

/// The name of the file at a path that can lack its start, such as `…lake.md`.
fn plan_name(folder: &Path, session: &str, shown: &str) -> Option<String> {
    let end = crate::chat::form::shown(shown);
    let (parent, name) = end.rsplit_once(['/', '\\']).unzip();
    if end.len() == shown.len() {
        // Plans can be kept elsewhere, where the same name is another file.
        let parent = parent?;
        let parent = match parent.strip_prefix('~') {
            Some(rest) => env::home_dir()?.join(rest.trim_start_matches(['/', '\\'])),
            None => parent.into(),
        };
        return (parent == folder).then(|| name.unwrap().to_owned());
    }
    // Nothing shows the folder of a cut path. Only the session can tell that
    // the file is not an old plan or that of another project.
    if !names_session(end, session) {
        return None;
    }
    if let (Some(parent), Some(name)) = (parent, name) {
        return folder.to_str()?.ends_with(parent).then(|| name.to_owned());
    }
    let mut found = None;
    for entry in std::fs::read_dir(folder).ok()? {
        let name = entry.ok()?.file_name();
        if let Some(name) = name.to_str().filter(|name| name.ends_with(end))
            && found.replace(name.to_owned()).is_some()
        {
            return None;
        }
    }
    found
}

/// Claude can keep the transcript under a previous project name.
fn project_log(projects: &Path, project: &str, id: &str) -> (PathBuf, Option<Revision>) {
    let name = format!("{id}.jsonl");
    let expected = projects.join(project).join(&name);
    let revision = |path: &Path| {
        files::link_info(path)
            .ok()
            .filter(|m| m.is_file())
            .map(|m| Revision::new(&m))
    };
    if let Some(found) = revision(&expected) {
        return (expected, Some(found));
    }
    let mut found = None;
    if let Ok(entries) = std::fs::read_dir(projects) {
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let path = entry.path().join(&name);
            if let Some(rev) = revision(&path)
                && found.replace((path, Some(rev))).is_some()
            {
                return (expected, None);
            }
        }
    }
    found.unwrap_or((expected, None))
}

impl Claude {
    pub fn locate(group: u32) -> Option<Self> {
        let (claude, _) = Self::advertised(group).ok()??;
        Some(claude)
    }

    /// Whether this Claude Code names its conversation, so that Chat can go on
    /// beside a copy. `Queue::parked` and `strays` then watch the program.
    pub fn known(group: u32) -> bool {
        !matches!(Self::advertised(group), Ok(None))
    }

    /// Whether something typed now can reach a conversation that Chat does not
    /// show. `named` is the one in Chat if a copy started, see
    /// `Conversation::named`. The hooks then no longer tell what Terminal shows,
    /// so the session file of this process has to name it.
    pub fn strays(group: u32, named: Option<SessionKey>) -> bool {
        Self::elsewhere(group, named).unwrap_or(named.is_some())
    }

    /// Whether the session file names another conversation than the one in which
    /// a dialog came. Without the file, the hooks have to tell.
    pub fn left(group: u32, asked_in: SessionKey) -> bool {
        Self::elsewhere(group, Some(asked_in)).unwrap_or(false)
    }

    fn elsewhere(group: u32, shown: Option<SessionKey>) -> Option<bool> {
        // Every write asks this. Looking for the log, as `advertised` does, could
        // read every project folder.
        let look = |home: PathBuf| match Self::advert(&home, group) {
            Ok(None) => None,
            Ok(Some((info, ..))) => {
                let now = SessionKey::new(&info.session_id);
                Some(info.parked_job_id.is_some() || shown.is_some_and(|key| key != now))
            }
            Err(_) => Some(true),
        };
        let usual = claude_home().and_then(look);
        usual.or_else(|| own_home(group).and_then(look))
    }

    /// Whether the process shows this conversation right now, without a dialog
    /// that opened since. Its screen can be late to show one. This reads only
    /// its session file.
    pub fn shown_by(&self, group: u32) -> bool {
        self.home().is_some_and(|home| {
            matches!(Self::advert(home, group), Ok(Some((now, _, stamp)))
                if now.session_id == self.id() && now.parked_job_id.is_none()
                    && (now.status != "waiting" || stamp == self.stamp))
        })
    }

    /// Whether `claude --resume` finds the conversations of this configuration
    /// folder. It looks only in the usual one, perhaps through a link.
    pub fn resumes_in(home: &Path) -> bool {
        let Some(usual) = claude_home() else {
            return false;
        };
        let real = |path: &Path| files::canonicalize(path).ok();
        usual == home || real(home).is_some_and(|home| real(&usual) == Some(home))
    }

    /// The conversation of this process, the directory it belongs to and the
    /// configuration folder, see `resumes_in`. There is nothing to continue
    /// before its first message.
    pub fn conversation(group: u32) -> Result<Option<(String, String, Option<PathBuf>)>> {
        let found = Self::advertised(group)?.filter(|(claude, _)| claude.revision.is_some());
        Ok(found.map(|(claude, directory)| {
            let home = claude.home().map(Path::to_owned);
            (claude.id().to_owned(), directory, home)
        }))
    }

    /// Whether a live process on this computer shows the conversation.
    pub fn running(id: &str) -> bool {
        let Some(sessions) = claude_home().and_then(|h| std::fs::read_dir(h.join("sessions")).ok())
        else {
            return false;
        };
        sessions.flatten().any(|entry| {
            let path = entry.path();
            path.file_stem()
                .and_then(|name| name.to_str()?.parse().ok())
                .and_then(Self::locate)
                .is_some_and(|claude| claude.id() == id)
        })
    }

    /// An error means that Claude Code is writing the file right now.
    fn advertised(group: u32) -> Result<Option<(Self, String)>> {
        let usual = claude_home();
        if let Some(home) = &usual
            && let Some(found) = Self::advertised_in(home, group)?
        {
            return Ok(Some(found));
        }
        match own_home(group).filter(|home| usual.as_ref() != Some(home)) {
            Some(home) => Self::advertised_in(&home, group),
            None => Ok(None),
        }
    }

    /// Look first where an earlier look found the program. Its variables are
    /// only read without that.
    fn advertised_near(home: Option<&Path>, group: u32) -> Result<Option<Self>> {
        let known = match home {
            Some(home) => Self::advertised_in(home, group)?,
            None => None,
        };
        let found = match known {
            Some(found) => Some(found),
            None => Self::advertised(group)?,
        };
        Ok(found.map(|(claude, _)| claude))
    }

    /// The name that the user gave the conversation of this process.
    pub fn name(group: u32) -> Result<Option<String>> {
        Ok(Self::advertised(group)?.and_then(|(claude, _)| claude.name))
    }

    /// The configuration folder of this Claude Code.
    pub fn home(&self) -> Option<&Path> {
        self.session.parent()?.parent()
    }

    fn advert(home: &Path, group: u32) -> Result<Option<(Advert, PathBuf, Revision)>> {
        let session = home.join("sessions").join(format!("{group}.json"));
        let Ok(file) = open_no_follow(&session) else {
            return Ok(None);
        };
        let meta = file.info()?;
        if !meta.is_file() {
            return Ok(None);
        }
        let info = match Advert::read(&file) {
            Ok(Some(info)) => info,
            // The write can have started after the first look at the file.
            Err(e)
                if file
                    .info()?
                    .modified()?
                    .elapsed()
                    .is_ok_and(|age| age < WRITING) =>
            {
                return Err(e);
            }
            // Nobody finishes this file. It must not block Chat for good.
            Ok(None) | Err(_) => return Ok(None),
        };
        if info.pid != group
            || !started_at(group, &info.proc_start)
            || info.session_id.is_empty()
            || !info
                .session_id
                .bytes()
                .all(|c| c.is_ascii_hexdigit() || c == b'-')
            || !Path::new(&info.cwd).is_absolute()
        {
            return Ok(None);
        }
        Ok(Some((info, session, Revision::new(&meta))))
    }

    fn advertised_in(home: &Path, group: u32) -> Result<Option<(Self, String)>> {
        let Some((info, session, stamp)) = Self::advert(home, group)? else {
            return Ok(None);
        };
        let project = info.cwd.replace(|c: char| !c.is_ascii_alphanumeric(), "-");
        let (log, revision) = project_log(&home.join("projects"), &project, &info.session_id);
        let named = info.name.filter(|_| info.name_source == "user");
        let name = named.map(|name| name.split_whitespace().collect::<Vec<_>>().join(" "));
        let claude = Self {
            session,
            stamp,
            name: name.filter(|name| !name.is_empty()),
            log,
            revision,
            status: info.status,
            waiting_for: info.waiting_for,
            parked: info.parked_job_id.is_some(),
        };
        Ok(Some((claude, info.cwd)))
    }

    /// A new session can legitimately have no transcript yet.
    pub fn missing_transcript(&self, old: &Self) -> bool {
        self.log == old.log && old.has_transcript() && !self.has_transcript()
    }

    pub fn has_transcript(&self) -> bool {
        self.revision.is_some()
    }

    pub fn current(&self) -> bool {
        self.stamp.matches(&self.session)
            && match self.revision {
                Some(r) => r.matches(&self.log),
                None => self
                    .log
                    .symlink_metadata()
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound),
            }
    }

    /// The exact session, as the CLI names it.
    pub fn id(&self) -> &str {
        log_id(&self.log)
    }

    /// "shell" means that the turn is over and a background command still runs.
    /// The prompt is as free as without one.
    fn idle(&self) -> bool {
        matches!(self.status.as_str(), "idle" | "shell")
    }

    /// The dialog that Claude shows until the user answers.
    pub fn dialog(&self) -> Option<Dialog> {
        (self.status == "waiting").then_some(match self.waiting_for.as_str() {
            "input needed" => Dialog::Question,
            "permission prompt" => Dialog::Approval,
            _ => Dialog::Other,
        })
    }

    /// Only a dialog holds a message back. A status that a later version adds
    /// must not block Chat, and every write still needs an empty prompt.
    pub fn can_queue(&self, offset: u64) -> bool {
        self.dialog().is_none() && self.revision.is_none_or(|r| r.bytes == offset)
    }

    fn events(
        &self,
        offset: &mut Option<u64>,
        open: &mut Vec<String>,
        chain: &mut Chain,
    ) -> Result<Batch> {
        let mut events = Vec::new();
        let mut details = Vec::new();
        let mut queued = Vec::new();
        if let Some(revision) = self.revision {
            // Older transcript data, tool output and model context never enter
            // the UI.
            let log: Arc<Path> = self.log.as_path().into();
            let mut end = offset.unwrap_or(0);
            let mut prompts = 0;
            rows(&self.log, revision.bytes, offset, |row, offset| {
                let start = std::mem::replace(&mut end, offset);
                let Some(row) = row else {
                    // Their results may be among the rows that are left out.
                    events.extend(open.drain(..).map(|id| Event::Tool {
                        id,
                        name: String::new(),
                        phase: "PostToolUse".into(),
                    }));
                    return;
                };
                if row["type"] == "queue-operation" && row["operation"] == "enqueue" {
                    queued.extend(row["content"].as_str().map(str::to_owned));
                }
                let shown = shown(row, &(start..offset), &log);
                let gone = chain.add(row, offset, submits(&shown));
                for (event, mut detail) in shown {
                    match &event {
                        Event::Submitted { .. } => {
                            detail.back = gone.len();
                            if !detail.pictures.is_empty() || !gone.is_empty() {
                                details.push((calls::prompt(prompts), detail));
                            }
                            prompts += 1;
                        }
                        Event::Tool { id, phase, .. } => {
                            open.retain(|other| other != id);
                            if phase == "PreToolUse" {
                                open.push(id.clone());
                            }
                            details.push((id.clone(), detail));
                        }
                        _ => {}
                    }
                    events.push(event);
                }
            })?;
        } else {
            // All that a new conversation gets from now on is new.
            offset.get_or_insert(0);
        }
        events.push(
            if self.idle() && self.revision.is_none_or(|r| Some(r.bytes) == *offset) {
                Event::Idle
            } else {
                Event::Busy
            },
        );
        Ok((events, details, queued))
    }
}

/// What Chat shows for a row.
fn shown(
    row: &serde_json::Value,
    place: &std::ops::Range<u64>,
    log: &Arc<Path>,
) -> Vec<(Event, calls::Detail)> {
    if let Some(text) = summary::text(row) {
        let id = format!("{}{}", summary::ID, place.end);
        return vec![(Event::Message { id, text }, calls::Detail::default())];
    }
    let mut shown = Vec::new();
    if let Some(event) = message(row, place.end) {
        let numbers = match event {
            Event::Submitted { .. } => picture::numbers(row),
            _ => Vec::new(),
        };
        let pictures = if numbers.is_empty() {
            Vec::new()
        } else {
            Picture::pasted(numbers, log, place)
        };
        shown.push((event, calls::Detail::pictures(pictures)));
    }
    shown.extend(calls::claude(row).into_iter().map(|(event, mut detail)| {
        if let Event::Tool { id, .. } = &event {
            detail.pictures = Picture::returned(row, id, log, place);
        }
        (event, detail)
    }));
    shown
}

fn submits(shown: &[(Event, calls::Detail)]) -> bool {
    (shown.iter()).any(|(event, _)| matches!(event, Event::Submitted { .. }))
}

/// Whether the user typed this without any hook: a shell command or a command of
/// Claude Code. One that the user made has its message first, and a hook.
fn unreported(row: &serde_json::Value) -> bool {
    row["promptSource"].is_null()
        && match row["type"].as_str() {
            Some("system") => row["subtype"] == "local_command",
            Some("user") => words(&row["message"]["content"]).is_some_and(|text| {
                let text = text.trim_start();
                text.starts_with("<bash-input>") || text.starts_with("<command-name>")
            }),
            _ => false,
        }
}

fn message(row: &serde_json::Value, offset: u64) -> Option<Event> {
    if let Some(text) = notice::output(row) {
        let id = format!("{}{offset}", notice::OUTPUT);
        return Some(Event::Message { id, text });
    }
    if let Some(text) = notice::remark(row) {
        return Some(Event::Message {
            id: format!("{}{offset}", notice::EVENT),
            text: calls::clip(&text, calls::LINE),
        });
    }
    let (role, text, automatic) = visible_message(row)?;
    // A command that printed nothing.
    if automatic && notice::printed(&text) {
        return None;
    }
    Some(if automatic && notice::interrupted(&text) {
        Event::Message {
            id: format!("{}{offset}", notice::STATUS),
            text: tr("Interrupted").into(),
        }
    } else if automatic {
        Event::Message {
            id: format!("{}{offset}", notice::ID),
            text: notice::shorten(&text),
        }
    } else if role == "assistant" && row["isApiErrorMessage"] == true {
        Event::Message {
            id: format!("{}{offset}", notice::STATUS),
            text: calls::clip(&text, calls::LINE),
        }
    } else if role == "user" {
        Event::Submitted { text: Some(text) }
    } else {
        Event::Message {
            id: offset.to_string(),
            text,
        }
    })
}

/// A message the user or Claude wrote.
pub(crate) fn claude_message(row: &serde_json::Value) -> Option<(&str, String)> {
    let (role, text, automatic) = visible_message(row)?;
    (!automatic).then_some((role, text))
}

/// The role and what a message has: a text or several parts.
fn content(row: &serde_json::Value) -> Option<(&str, &serde_json::Value)> {
    if row["isMeta"] == true || row["isSidechain"] == true {
        return None;
    }
    Some(match row["type"].as_str()? {
        role @ ("user" | "assistant") => (role, &row["message"]["content"]),
        // A follow-up consumed between tool calls is recorded here instead
        // of a user row. Queue operations alone can be edited or canceled.
        "attachment" => {
            let a = &row["attachment"];
            if a["type"] != "queued_command"
                || a["commandMode"] != "prompt"
                || a["humanTurn"] != true
                || a["origin"]["kind"] != "human"
            {
                return None;
            }
            ("user", &a["prompt"])
        }
        // A command such as `/context` that starts no turn.
        "system" if row["subtype"] == "local_command" => ("user", &row["content"]),
        _ => return None,
    })
}

/// The text of a message, which can have several parts.
fn words(content: &serde_json::Value) -> Option<String> {
    Some(match content.as_str() {
        Some(s) => s.to_owned(),
        None => content
            .as_array()?
            .iter()
            .filter(|b| b["type"] == "text")
            .filter_map(|b| b["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
    })
}

/// The role, the text and whether Claude Code wrote it for the user.
fn visible_message(row: &serde_json::Value) -> Option<(&str, String, bool)> {
    let (role, content) = content(row)?;
    let mut text = words(content)?;
    if text.is_empty() && role == "user" {
        text = picture::labels(row);
    }
    // The tags around a paste say that the user wrote what is between them.
    let automatic = role == "user" && notice::automatic(row, &text);
    let text = if role == "user" && !automatic {
        notice::written(&text)
    } else {
        text
    };
    (!text.is_empty()).then_some((role, text, automatic))
}

/// Read what a transcript has behind `offset`, for tests of Chat.
#[cfg(test)]
pub(crate) fn read_log(log: &Path, offset: &mut Option<u64>) -> Result<Batch> {
    let stamp = Revision::new(&log.metadata()?);
    let claude = Claude {
        session: log.into(),
        stamp,
        log: log.into(),
        revision: Some(stamp),
        status: "idle".into(),
        waiting_for: String::new(),
        name: None,
        parked: false,
    };
    claude.events(offset, &mut Vec::new(), &mut Chain::default())
}

/// A transcript beside an event file, for tests of Chat.
#[cfg(test)]
pub(crate) struct Growing {
    home: tempfile::TempDir,
    calls: Calls,
}

#[cfg(test)]
impl Growing {
    pub fn new(session: &str) -> Self {
        let mut log = Self {
            home: tempfile::tempdir().unwrap(),
            calls: Calls::claude(0),
        };
        log.open(session);
        log
    }

    pub fn open(&mut self, session: &str) {
        self.calls.log = self.home.path().join(format!("{session}.jsonl"));
        self.calls.offset = None;
        self.calls.described = 0;
    }

    /// Add a row and return the size before it, as a hook finds it.
    pub fn add(&self, row: serde_json::Value) -> u64 {
        use std::io::Write;
        let file = std::fs::File::options()
            .append(true)
            .create(true)
            .open(&self.calls.log);
        let mut file = file.unwrap();
        let size = file.metadata().unwrap().len();
        writeln!(file, "{row}").unwrap();
        size
    }

    pub fn look(&mut self) -> Added {
        self.calls.follow().unwrap()
    }

    pub fn again(&mut self) -> Added {
        self.calls.again();
        self.look()
    }

    pub fn direct(&self) -> Batch {
        read_log(&self.calls.log, &mut None).unwrap()
    }
}

/// Read a transcript that grows by some rows at a time, for tests of Chat.
#[cfg(test)]
pub(crate) fn replay<'a>(chunks: impl Iterator<Item = &'a [serde_json::Value]>) -> Vec<Batch> {
    replay_bytes(chunks.map(|rows| {
        rows.iter()
            .map(|row| format!("{row}\n"))
            .collect::<String>()
    }))
}

#[cfg(test)]
pub(crate) fn replay_bytes(chunks: impl Iterator<Item = impl AsRef<[u8]>>) -> Vec<Batch> {
    use std::io::Write;
    let home = tempfile::tempdir().unwrap();
    let log = home.path().join("f00.jsonl");
    let mut file = std::fs::File::create(&log).unwrap();
    let mut offset = None;
    chunks
        .map(|bytes| {
            file.write_all(bytes.as_ref()).unwrap();
            read_log(&log, &mut offset).unwrap()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs::File, io::Write};

    #[test]
    fn claude_chat_uses_only_a_unique_exact_session_outside_the_expected_folder() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path();
        for dir in ["old", "new", "other"] {
            std::fs::create_dir(root.join(dir)).unwrap();
        }
        let find = || project_log(root, "new", "abcd-1234");
        let write = |path: &str| std::fs::write(root.join(path), "{}\n").unwrap();
        write("old/abcd-12345.jsonl");
        assert!(find().1.is_none());
        write("old/abcd-1234.jsonl");
        assert_eq!(find().0, root.join("old/abcd-1234.jsonl"));
        write("other/abcd-1234.jsonl");
        assert!(find().1.is_none());
        write("new/abcd-1234.jsonl");
        assert_eq!(find().0, root.join("new/abcd-1234.jsonl"));
        assert!(find().1.is_some());
    }

    #[test]
    fn a_long_row_counts_only_when_it_is_complete() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        let first = "{\"n\":1}\n";
        file.write_all(first.as_bytes()).unwrap();
        let mut offset = None;
        let read = |offset: &mut Option<u64>| {
            let end = file.as_file().metadata().unwrap().len();
            let mut found = Vec::new();
            rows(file.path(), end, offset, |row, _| found.push(row.cloned())).unwrap();
            found
        };
        assert_eq!(read(&mut offset).len(), 1);
        let add = |text: &str| {
            let end = file.as_file().metadata().unwrap().len();
            gladterm_control::file::write_all_at(file.as_file(), text.as_bytes(), end).unwrap();
        };
        add("{\"text\":\"");
        add(&"a".repeat(WINDOW as usize + 9));
        assert!(read(&mut offset).is_empty());
        // The start of the row is not lost, although nobody can read it whole.
        assert_eq!(offset, Some(first.len() as u64));
        add("\"}\n{\"n\":2}\n");
        let row = |n: u64| Some(serde_json::json!({"n":n}));
        assert_eq!(read(&mut offset), [None, row(2)]);
        // A look finds a picture together with the rows around it.
        let picture = format!("{{\"text\":\"{}\"}}\n", "a".repeat(WINDOW as usize));
        add(&format!("{{\"n\":3}}\n{picture}{{\"n\":4}}\n"));
        assert_eq!(read(&mut offset), [row(3), None, row(4)]);
        // The first look and one after a very long time start near the end.
        assert_eq!(read(&mut None), [None, row(4)]);
        for _ in 0..8 {
            add(&picture);
        }
        add("{\"n\":5}\n");
        assert_eq!(read(&mut offset), [None, row(5)]);
    }

    #[test]
    fn a_picture_hides_neither_the_message_before_it_nor_the_end_of_its_call() {
        let home = tempfile::tempdir().unwrap();
        let log = home.path().join("f00.jsonl");
        let assistant = |block: serde_json::Value| serde_json::json!({"type":"assistant","message":{"role":"assistant","content":[block]}});
        let call = |id: &str| {
            assistant(serde_json::json!({"type":"tool_use","id":id,"name":"Read","input":{}}))
        };
        let picture = serde_json::json!({"type":"user","message":{"role":"user","content":[
            {"type":"tool_result","tool_use_id":"b","content":"a".repeat(WINDOW as usize)}]}});
        let text = assistant(serde_json::json!({"type":"text","text":"I look at it"}));
        let first = format!("{}\n", call("a"));
        // A new conversation has no transcript yet, or an empty one.
        for (before, calls) in [
            (Some(first.as_str()), &["a", "b"][..]),
            (Some(""), &["b"][..]),
            (None, &["b"][..]),
        ] {
            let _ = std::fs::remove_file(&log);
            if let Some(before) = before {
                std::fs::write(&log, before).unwrap();
            }
            let (mut offset, mut open) = (None, Vec::new());
            let mut look = || {
                let revision = log.metadata().ok().map(|info| Revision::new(&info));
                let claude = Claude {
                    session: home.path().into(),
                    stamp: Revision::new(&home.path().metadata().unwrap()),
                    log: log.clone(),
                    revision,
                    status: "idle".into(),
                    waiting_for: String::new(),
                    name: None,
                    parked: false,
                };
                claude
                    .events(&mut offset, &mut open, &mut Chain::default())
                    .unwrap()
                    .0
            };
            look();
            let mut file = File::options()
                .create(true)
                .append(true)
                .open(&log)
                .unwrap();
            writeln!(file, "{text}\n{}\n{picture}", call("b")).unwrap();
            let events = look();
            let said = |event: &Event| matches!(event, Event::Message { text, .. } if text == "I look at it");
            assert!(events.iter().any(said), "{before:?}");
            for wanted in calls {
                let ends = |event: &Event| matches!(event, Event::Tool { id, phase, .. } if id == wanted && phase == "PostToolUse");
                assert!(events.iter().any(ends), "{wanted}");
            }
        }
    }

    #[test]
    fn half_a_character_does_not_hide_a_reply() {
        let row = r#"{"type":"assistant","uuid":"a","message":{"role":"assistant","content":[{"type":"text","text":"Done \ud83d"}]}}"#;
        let batches = replay_bytes([format!("{row}\n")].iter());
        assert!(batches[0].0.iter().any(|event| {
            matches!(event, Event::Message { text, .. } if text == "Done \u{fffd}")
        }));
    }

    #[test]
    fn queue_follows_every_operation_and_hides_internal_messages() {
        let home = tempfile::tempdir().unwrap();
        let log = home.path().join("f00.jsonl");
        let mut file = File::create(&log).unwrap();
        let mut queue = Queue {
            log,
            ..Default::default()
        };
        let mut step = |operation: &str, content: Option<&str>| {
            let row = serde_json::json!({"type":"queue-operation","operation":operation,
                "content":content});
            writeln!(file, "{row}").unwrap();
            queue.read().unwrap();
            queue.visible()
        };
        assert_eq!(step("enqueue", Some("one")), ["one"]);
        assert_eq!(
            step("enqueue", Some("<task-notification>x</task-notification>")),
            ["one"]
        );
        assert_eq!(step("enqueue", Some("two")), ["one", "two"]);
        assert_eq!(step("dequeue", None), ["two"]);
        assert_eq!(step("enqueue", Some("two")), ["two", "two"]);
        assert_eq!(step("remove", Some("two")), ["two"]);
        assert_eq!(step("remove", Some("unknown")), ["two"]);
        assert!(step("popAll", Some("two")).is_empty());
    }

    #[test]
    fn a_typed_message_leaves_the_queue_before_reports() {
        let report = "<task-notification>x</task-notification>";
        let mut queue = Queue::default();
        for text in [report, "one", report, "two"] {
            queue.apply("enqueue", Some(text));
        }
        queue.apply("dequeue", None);
        assert_eq!(queue.visible(), ["two"]);
        queue.apply("dequeue", None);
        assert_eq!(queue.items, [report, report]);
        queue.apply("dequeue", None);
        assert_eq!(queue.items, [report]);
    }

    /// A row as Claude Code 2.1.358 records it. The ID is made up.
    fn wrapped(text: &str) -> String {
        format!("<pasted_content id=\"0a1b\">\n{text}\n</pasted_content id=\"0a1b\">")
    }

    #[test]
    fn pasted_text_comes_without_its_tags() {
        let long = "one\n\n  two <b>\nthree";
        let tags = wrapped(long);
        for (recorded, text) in [
            (format!("\n\n{tags}\n"), long.to_owned()),
            (tags.clone(), long.to_owned()),
            (
                format!("See\n\n{tags}\n\n and\n\n{tags}\n\nthis"),
                format!("See{long} and{long}this"),
            ),
            // The user pasted a message that already had tags.
            (
                format!("\n\n{}\n", wrapped(&tags.replace("0a1b", "ffff"))),
                tags.replace("0a1b", "ffff"),
            ),
        ] {
            assert_eq!(notice::pasted(&recorded), text);
            assert!(notice::same(&recorded, &format!("{text}\n")));
        }
        for other in [
            "<pasted_content id=\"0a1b\">".to_owned(),
            format!("Why does it write {tags}?"),
            format!("Two IDs:\n\n{}", tags.replacen("0a1b", "0a1c", 1)),
            tags.replace("</pasted_content id=\"0a1b\">", "</pasted_content>"),
            "`<pasted_content id=\"x\">a</pasted_content id=\"x\">`".to_owned(),
            tags.replace("0a1b", "0A1B"),
            tags.replace("0a1b", "0a1b2"),
            // This takes minutes if each tag looks for its partner alone.
            "\n\n<pasted_content id=\"0a1b\">\n".repeat(200_000),
        ] {
            assert_eq!(notice::pasted(&other), other);
        }

        let row = |text: &str| serde_json::json!({"type":"user","message":{"content":text}});
        let recorded = row(&format!("\n\n{tags}\n"));
        assert_eq!(claude_message(&recorded).unwrap().1, long);
        assert!(matches!(message(&recorded, 1),
            Some(Event::Submitted { text: Some(text) }) if text == long));
        // Whoever pastes a report wrote that message.
        let report = "<task-notification>\nx\n</task-notification>";
        let pasted = row(&format!("\n\n{}\n", wrapped(report)));
        assert_eq!(claude_message(&pasted).unwrap().1, report);

        // Short text with tags of its own is recorded as it is.
        let own = format!("Look:\n\n{tags}\n\nWhy?");
        assert!(notice::same(&own, &own));
        assert!(!notice::same(&own, "Look:Why?"));
        // The tags are removed once, also in the arguments of a command.
        let nested = wrapped(&own.replace("0a1b", "ffff"));
        let command = |args: &str| {
            let text = format!(
                "<command-message>go</command-message>\n<command-name>/go</command-name>\n\
                 <command-args>{args}</command-args>"
            );
            claude_message(&row(&text)).unwrap().1
        };
        assert_eq!(command(&tags), format!("/go {long}"));
        assert_eq!(command(&format!("now\n\n{tags}")), format!("/go now{long}"));
        assert_eq!(
            command(&nested),
            format!("/go {}", own.replace("0a1b", "ffff"))
        );

        let mut queue = Queue::default();
        queue.apply("enqueue", Some(&tags));
        assert_eq!(queue.visible(), [tags.as_str()]);
        queue.apply("remove", Some(&tags));
        assert!(queue.items.is_empty());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_session_file_can_be_read_while_claude_writes_it() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir(home.path().join("sessions")).unwrap();
        let me = std::process::id();
        let file = home.path().join(format!("sessions/{me}.json"));
        let stat = std::fs::read_to_string("/proc/self/stat").unwrap();
        let start = stat.rsplit_once(')').unwrap().1.split_whitespace().nth(19);
        let info = serde_json::json!({"pid":me, "procStart":start, "sessionId":"f00",
            "cwd":"/work", "status":"idle"});
        let find = || Claude::advertised_in(home.path(), me);
        assert!(find().unwrap().is_none());
        for tail in ["", "\n", "}", "\"}\n", " {\"pid\":1}"] {
            std::fs::write(&file, format!("{info}{tail}")).unwrap();
            let (claude, folder) = find().unwrap().unwrap();
            assert_eq!((claude.id(), folder.as_str()), ("f00", "/work"));
            assert!(!claude.parked);
        }
        // Nothing is known yet, which is not the same as another program.
        let whole = info.to_string();
        for part in ["", " ", &whole[..whole.len() - 1], &whole[1..]] {
            std::fs::write(&file, part).unwrap();
            assert!(find().is_err(), "{part}");
        }
        for (key, value) in [
            ("pid", serde_json::json!(me + 1)),
            ("procStart", "1".into()),
            ("sessionId", "../f00".into()),
            ("cwd", "work".into()),
        ] {
            let mut other = info.clone();
            other[key] = value;
            std::fs::write(&file, other.to_string()).unwrap();
            assert!(find().unwrap().is_none(), "{key}");
        }
        // Another version. It is no reason to block Chat.
        for (key, value) in [
            ("status", serde_json::Value::Null),
            ("procStart", serde_json::json!(1)),
        ] {
            let mut other = info.clone();
            other[key] = value;
            std::fs::write(&file, other.to_string()).unwrap();
            assert!(find().unwrap().is_none(), "{key}");
            other.as_object_mut().unwrap().remove(key);
            std::fs::write(&file, other.to_string()).unwrap();
            assert!(find().unwrap().is_none(), "no {key}");
        }
        // Claude Code ended while it wrote, or something broke the file.
        for part in ["", &whole[1..]] {
            std::fs::write(&file, part).unwrap();
            assert!(find().is_err());
            let old = std::time::SystemTime::now() - 2 * WRITING;
            let open = File::options().write(true).open(&file).unwrap();
            open.set_modified(old).unwrap();
            assert!(find().unwrap().is_none(), "{part}");
        }
        // After /resume opened a background session here.
        HOME.replace(Some(home.path().into()));
        std::fs::write(&file, info.to_string()).unwrap();
        assert!(!Claude::strays(me, None));
        // Beside a copy only this conversation takes a message.
        let named = |id: &str| Some(SessionKey::new(id));
        assert!(!Claude::strays(me, named("f00")));
        assert!(Claude::strays(me, named("b00")));
        let left = |id| Claude::left(me, SessionKey::new(id));
        assert!(!left("f00") && left("b00"));
        std::fs::write(&file, "{}").unwrap();
        assert!(!Claude::strays(me, None) && Claude::strays(me, named("f00")));
        let mut queue = Queue::default();
        let later = || Instant::now() + 2 * crate::chat::PATIENCE;
        std::fs::write(&file, info.to_string()).unwrap();
        queue.poll(me);
        assert!(!queue.lost(later()));
        // `/tui` can go on in another process, whose file has another name.
        std::fs::remove_file(&file).unwrap();
        assert!(!Claude::strays(me, None) && Claude::strays(me, named("f00")));
        queue.poll(me);
        assert!(!queue.lost(Instant::now()) && queue.lost(later()));
        // Another look does not start the wait again.
        let since = queue.missing;
        queue.poll(me);
        assert_eq!(queue.missing, since);
        std::fs::write(&file, info.to_string()).unwrap();
        queue.poll(me);
        assert!(!queue.lost(later()));
        let mut parked = info;
        parked["parkedJobId"] = "0a1b2c3d".into();
        std::fs::write(&file, parked.to_string()).unwrap();
        assert!(find().unwrap().unwrap().0.parked);
        assert!(Claude::strays(me, None) && Claude::strays(me, named("f00")));
        HOME.take();
    }

    #[test]
    fn one_failed_look_forgets_neither_calls_nor_prompts() {
        let home = tempfile::tempdir().unwrap();
        let log = home.path().join("f00.jsonl");
        let rows = [
            serde_json::json!({"cwd":"/work","message":{"content":[
                {"type":"tool_use","id":"one","name":"Bash","input":{}}]}}),
            serde_json::json!({"type":"queue-operation","operation":"enqueue","content":"next"}),
        ];
        std::fs::write(&log, rows.map(|row| format!("{row}\n")).concat()).unwrap();
        let stamp = Revision::new(&log.metadata().unwrap());
        let claude = Claude {
            session: log.clone(),
            stamp,
            log,
            revision: Some(stamp),
            status: "busy".into(),
            waiting_for: String::new(),
            name: None,
            parked: false,
        };
        let found = || Ok(Some((claude.clone(), String::new())));
        let failed = || Err(anyhow::anyhow!("half a file"));

        let mut queue = Queue::default();
        assert_eq!(queue.update(Ok(Some(&claude))).unwrap(), ["next"]);
        assert_eq!(queue.update(Err(())), None);
        assert_eq!(queue.visible(), ["next"]);
        assert!(queue.update(Ok(None)).unwrap().is_empty());

        let mut parked = claude.clone();
        parked.parked = true;
        let mut queue = Queue::default();
        queue.update(Ok(Some(&parked)));
        assert!(queue.parked);

        // A hook reports each permission prompt.
        let mut asking = claude.clone();
        asking.status = "waiting".into();
        for (what, dialog) in [
            ("permission prompt", false),
            ("input needed", true),
            ("sandbox request", true),
            ("worker request", true),
            ("dialog open", true),
        ] {
            asking.waiting_for = what.into();
            queue.update(Ok(Some(&asking)));
            assert_eq!(queue.dialog, dialog, "{what}");
            queue.update(Err(()));
            assert_eq!(queue.dialog, dialog, "{what}");
        }
        queue.update(Ok(Some(&claude)));
        assert!(!queue.dialog);

        let mut pending = Pending::default();
        assert_eq!(pending.look(found).len(), 1);
        assert_eq!(pending.look(failed).len(), 1);
        assert!(pending.look(|| Ok(None)).is_empty());
        // The first look of all tries again.
        let first = std::cell::Cell::new(true);
        let look = || {
            if first.replace(false) {
                failed()
            } else {
                found()
            }
        };
        assert_eq!(Pending::default().look(look).len(), 1);
    }

    #[test]
    fn a_call_waits_until_its_result() {
        let home = tempfile::tempdir().unwrap();
        let log = home.path().join("f00.jsonl");
        let agents = home.path().join("f00/subagents");
        std::fs::create_dir_all(&agents).unwrap();
        let write = |path: &Path, ids: &[&str], done: &str| {
            let calls: Vec<_> = ids
                .iter()
                .map(|id| {
                    serde_json::json!({"type":"tool_use","id":id,"name":"Bash",
                        "input":{"command":id}})
                })
                .collect();
            let rows = [
                serde_json::json!({"cwd":"/work","message":{"content":calls}}),
                serde_json::json!({"message":{"content":[
                    {"type":"tool_result","tool_use_id":done}]}}),
            ];
            std::fs::write(path, rows.map(|row| format!("{row}\n")).concat()).unwrap();
        };
        write(&log, &["one", "two"], "one");
        write(&agents.join("agent-a.jsonl"), &["three"], "other");
        std::fs::write(agents.join("agent-a.meta.json"), "{}").unwrap();
        let mut pending = Pending::default();
        let calls = pending.follow(&log);
        let ids: Vec<_> = calls.iter().map(|call| call.id.as_str()).collect();
        assert_eq!(ids, ["two", "three"]);
        assert_eq!(calls[0].input["command"], "two");
        assert_eq!(calls[0].folder, "/work");

        // Rows that were read are not read again, so nobody misses them.
        let ids = |calls: Vec<Call>| calls.into_iter().map(|call| call.id).collect::<Vec<_>>();
        let len = std::fs::metadata(&log).unwrap().len() as usize;
        let row = serde_json::json!({"message":{"content":[
            {"type":"tool_use","id":"four","name":"Bash","input":{}}]}});
        std::fs::write(&log, format!("{}\n{row}\n", "x".repeat(len - 1))).unwrap();
        assert_eq!(ids(pending.follow(&log)), ["two", "four", "three"]);
        assert_eq!(ids(Pending::default().follow(&log)), ["four", "three"]);
        // A call without a result is over once the user goes on. Messages in
        // the queue, notices and results say nothing about it.
        let add = |path: &Path, row: serde_json::Value| {
            let text = std::fs::read_to_string(path).unwrap();
            std::fs::write(path, format!("{text}{row}\n")).unwrap();
        };
        let said = |text: &str| serde_json::json!({"type":"user","message":{"content":text}});
        let mut summary = said("Summary");
        summary["isCompactSummary"] = true.into();
        let mut meta = said("Meta");
        meta["isMeta"] = true.into();
        for row in [
            serde_json::json!({"type":"queue-operation","operation":"enqueue","content":"Next"}),
            serde_json::json!({"type":"attachment","message":{},"attachment":{
                "type":"queued_command","commandMode":"prompt","humanTurn":true,
                "origin":{"kind":"human"},"prompt":"Next"}}),
            serde_json::json!({"type":"user","message":{"content":[
                {"type":"tool_result","tool_use_id":"other","content":"ok"}]}}),
            said("[Request interrupted by user]"),
            said("<task-notification><summary>Done</summary></task-notification>"),
            summary,
            meta,
        ] {
            add(&log, row.clone());
            assert_eq!(ids(pending.follow(&log)), ["two", "four", "three"], "{row}");
        }
        add(&agents.join("agent-a.jsonl"), said("Go on"));
        assert_eq!(ids(pending.follow(&log)), ["two", "four", "three"]);
        add(&log, said("Go on"));
        assert_eq!(ids(pending.follow(&log)), ["three"]);
        assert_eq!(ids(Pending::default().follow(&log)), ["three"]);
        // A shorter file is a new one.
        std::fs::write(&log, "").unwrap();
        pending.follow(&log);
        write(&log, &["five"], "other");
        assert_eq!(ids(pending.follow(&log)), ["five", "three"]);
    }

    #[test]
    fn only_prompts_the_user_wrote_count_as_theirs() {
        let task =
            "<task-notification> <summary>Agent \"A\"\n finished</summary> <result>ok</result>";
        let row = |text: &str, extra: serde_json::Value| {
            let mut row = serde_json::json!({"type":"user","message":{"content":text}});
            for (key, value) in extra.as_object().unwrap() {
                row[key] = value.clone();
            }
            row
        };
        let human = serde_json::json!({"origin":{"kind":"human"}});
        for own in [
            row("hi", serde_json::json!({})),
            row("hi", human.clone()),
            row(task, human),
            row("<svg> is blurry", serde_json::json!({})),
        ] {
            assert!(claude_message(&own).is_some());
            assert!(matches!(message(&own, 1), Some(Event::Submitted { .. })));
        }
        let long = "Earlier work.\n".repeat(9000);
        for (text, extra) in [
            (
                task,
                serde_json::json!({"origin":{"kind":"task-notification"}}),
            ),
            (task, serde_json::json!({})),
            (&long, serde_json::json!({"isCompactSummary":true})),
        ] {
            let row = row(text, extra);
            assert!(claude_message(&row).is_none());
            let Some(Event::Message { id, text }) = message(&row, 7) else {
                panic!("not a notice")
            };
            assert_eq!(id, "notice-7");
            assert!(text.lines().count() <= 40 && text.len() < 4200);
        }
        assert_eq!(notice::title(task).unwrap(), "Agent \"A\" finished");
        assert_eq!(notice::title("Earlier work"), None);
    }

    #[test]
    fn calls_are_read_as_the_transcript_grows() {
        let home = tempfile::tempdir().unwrap();
        let log = home.path().join("f00.jsonl");
        let mut file = File::create(&log).unwrap();
        let mut follow = Calls::claude(0);
        follow.log = log.clone();
        let request = serde_json::json!({"type":"assistant","message":{"content":[
            {"type":"tool_use","id":"a","name":"Bash","input":{"description":"Build"}}]}});
        let result = serde_json::json!({"type":"user","message":{"content":[
            {"type":"tool_result","tool_use_id":"a","content":"ok"}]}});
        write!(file, "{request}\n{{\"type\":\"user\"}}\n{result}").unwrap();
        let ids = |(found, _): Added| found.into_iter().map(|(id, _)| id).collect::<Vec<_>>();
        assert_eq!(ids(follow.follow().unwrap()), ["a"]);
        // The last row is still being written.
        let (found, told) = follow.follow().unwrap();
        assert!(found.is_empty() && told.session.is_empty());
        writeln!(file).unwrap();
        assert_eq!(ids(follow.follow().unwrap()), ["a"]);
        // Tags that somebody typed stay. Reports of tasks get no text from here.
        let human = serde_json::json!({"kind":"human"});
        let command = "<command-message>greet</command-message>\n\
            <command-name>/greet</command-name>\n<command-args>Ann</command-args>";
        for (row, text) in [
            (
                serde_json::json!({"type":"user","promptSource":"typed","origin":human,
                    "message":{"content":"<bash-input>ls</bash-input> Why?"}}),
                Some("<bash-input>ls</bash-input> Why?"),
            ),
            (
                serde_json::json!({"type":"queue-operation","operation":"enqueue",
                    "sessionId":"s","content":"Then  this\none"}),
                Some("Then  this\none"),
            ),
            (
                serde_json::json!({"type":"user","message":{"content":command}}),
                Some("/greet Ann"),
            ),
            (
                serde_json::json!({"type":"queue-operation","operation":"dequeue"}),
                None,
            ),
            (
                serde_json::json!({"type":"user","promptSource":"system",
                    "origin":{"kind":"task-notification"},"message":{"content":"Done"}}),
                Some("Done"),
            ),
        ] {
            writeln!(file, "{row}").unwrap();
            let session = row["sessionId"].as_str().unwrap_or_default();
            let (_, told) = follow.follow().unwrap();
            let found = told
                .rows
                .into_iter()
                .filter_map(|row| row.typed)
                .map(|typed| (typed.check, typed.text));
            let named = text.map(|text| (notice::check(session, text), text.to_owned()));
            assert_eq!(found.collect::<Vec<_>>(), Vec::from_iter(named));
        }
        let esc = serde_json::json!({"type":"user",
            "message":{"content":[{"type":"text","text":"[Request interrupted by user]"}]}});
        writeln!(file, "{esc}").unwrap();
        let stamp = Revision::new(&file.metadata().unwrap());
        let claude = Claude {
            session: log.clone(),
            stamp,
            log,
            revision: Some(stamp),
            status: "idle".into(),
            waiting_for: String::new(),
            name: None,
            parked: false,
        };
        let (events, details, _) = claude
            .events(&mut None, &mut Vec::new(), &mut Chain::default())
            .unwrap();
        assert_eq!(details.len(), 2);
        assert!(matches!(&events[..], [
            Event::Tool { phase: before, .. },
            Event::Tool { phase: after, .. },
            Event::Submitted { .. },
            Event::Submitted { .. },
            Event::Message { .. },
            Event::Message { id, .. },
            Event::Idle,
        ] if before == "PreToolUse" && after == "PostToolUse" && id.starts_with(notice::STATUS)));
    }

    #[test]
    fn a_message_to_codex_has_the_id_of_its_item() {
        let home = tempfile::tempdir().unwrap();
        let mut codex = Calls::codex(home.path());
        // The launcher has not noted a thread yet.
        assert!(codex.read().is_err());
        let Writer::Codex { thread, .. } = &mut codex.writer else {
            unreachable!()
        };
        "t".clone_into(thread);
        codex.log = home.path().join("rollout.jsonl");
        let mut file = File::create(&codex.log).unwrap();
        let row = |thread: &str, kind: &str, id: &str, content: serde_json::Value| {
            serde_json::json!({"type":"event_msg","payload":{"type":"item_completed",
                "thread_id":thread,"item":{"type":kind,"id":id,"content":content}}})
        };
        let text = |text: &str| serde_json::json!([{"type":"text","text":text}]);
        let picture = serde_json::json!({"type":"local_image","path":"/a.png"});
        for row in [
            row("t", "UserMessage", "a", text(" same")),
            row("t", "AgentMessage", "b", text("\"UserMessage\"")),
            row("other", "UserMessage", "c", text("same")),
            row("t", "UserMessage", "d", serde_json::json!([picture])),
        ] {
            writeln!(file, "{row}").unwrap();
        }
        let mut last = text("same");
        last.as_array_mut().unwrap().push(picture);
        let last = row("t", "UserMessage", "e", last).to_string();
        let (start, end) = last.split_at(90);
        write!(file, "{start}").unwrap();
        let found = |id: &str, text: &str| (calls::prompt(id), calls::Detail::written(text.into()));
        assert_eq!(codex.follow().unwrap().0, [found("a", " same")]);
        // The event log leaves out what can be private.
        let call = |id: &str, item: serde_json::Value| {
            let mut row = row("t", "McpToolCall", id, serde_json::Value::Null);
            let fields = item.as_object().unwrap().clone();
            let target = &mut row["payload"]["item"];
            target.as_object_mut().unwrap().extend(fields);
            row
        };
        // Codex was still writing the last row.
        assert!(codex.follow().unwrap().0.is_empty());
        writeln!(file, "{end}").unwrap();
        assert_eq!(codex.follow().unwrap().0, [found("e", "same")]);
        for row in [
            call("f", serde_json::json!({"status":"completed"})),
            call(
                "g",
                serde_json::json!({"status":"failed","result":
                {"content":[{"type":"text","text":"\nNo access\nAsk"}]}}),
            ),
            call(
                "h",
                serde_json::json!({"status":"failed","error":
                {"message":"failed\n\nCaused by:\n    No index"}}),
            ),
            call(
                "i",
                serde_json::json!({"type":"CollabAgentToolCall","tool":"spawn_agent",
                "receiver_agents":[{"agent_nickname":"Popper"}],"prompt":"Look\naround"}),
            ),
        ] {
            writeln!(file, "{row}").unwrap();
        }
        let found = codex.follow().unwrap().0;
        let ids: Vec<_> = found.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["g", "h", "i"]);
        let line = |i: usize| calls::line("x", Some(&found[i].1), found[i].1.failed);
        let failed = crate::i18n::tr("Failed");
        assert_eq!(line(0), format!("x · {failed} · No access"));
        assert_eq!(line(1), format!("x · {failed} · No index"));
        assert_eq!(line(2), "x · Popper · Look around");
        // Only the transcript has the answers to a question.
        let output = |kind: &str, key: &str, value: serde_json::Value| {
            serde_json::json!({"type":"response_item","payload":{"type":kind,
                "name":"request_user_input","call_id":"q",key:value.to_string()}})
        };
        let ask = |id: &str| serde_json::json!({"id":id,"question":format!("Which {id}?")});
        let mut secret = ask("word");
        secret["isSecret"] = true.into();
        let questions =
            serde_json::json!({"questions":[ask("color"), ask("size"), ask("name"), secret]});
        let answers = serde_json::json!({"answers":{"size":{"answers":["None of the above",
            "user_note: big,\nor so"]},"color":{"answers":["Blue, dark"]},"name":{"answers":[]},
            "word":{"answers":["user_note: secret"]}}});
        let question = output("function_call", "arguments", questions);
        let mut answer = output("function_call_output", "output", answers);
        answer["payload"].as_object_mut().unwrap().remove("name");
        writeln!(file, "{question}").unwrap();
        let (id, asked) = codex.follow().unwrap().0.remove(0);
        assert_eq!(
            (id.as_str(), asked.line()),
            (
                "q",
                "Which color? · Which size? · Which name? · Which word?"
            )
        );
        writeln!(file, "{answer}").unwrap();
        let (id, answered) = codex.follow().unwrap().0.remove(0);
        let lines = "Which color?\n→ Blue, dark\nWhich size?\n→ None of the above\n→ big, or so";
        assert_eq!((id.as_str(), answered.answers.as_str()), ("q", lines));
    }

    #[test]
    fn commands_of_claude_itself_show_what_they_printed() {
        let local = |text: &str| {
            serde_json::json!({"type":"system","subtype":"local_command",
            "content":text,"level":"info","isMeta":false})
        };
        let user = |text: &str| serde_json::json!({"type":"user","message":{"content":text}});
        let command = "<command-name>/context</command-name>\n            \
            <command-message>context</command-message>\n            <command-args></command-args>";
        let Some(Event::Submitted { text: Some(text) }) = message(&local(command), 1) else {
            panic!("not a command")
        };
        assert_eq!(text, "/context");
        assert_eq!(claude_message(&local(command)).unwrap().1, "/context");
        let grid = "<local-command-stdout> \u{1b}[1mContext usage\u{1b}[22m\n\
            \u{1b}[38;5;244m⛀ \u{1b}]8;;https://a.test\u{7}Free\u{1b}]8;;\u{1b}\\ space\u{1b}[39m\n\
            </local-command-stdout>";
        for row in [local(grid), user(grid)] {
            assert!(claude_message(&row).is_none());
            let Some(Event::Message { id, text }) = message(&row, 7) else {
                panic!("no output")
            };
            assert_eq!(id, "notice-output-7");
            assert_eq!(text, " Context usage\n⛀ Free space");
        }
        for (text, expected) in [
            (
                "Set model to `Opus 5` and `high`",
                "Set model to Opus 5 and high",
            ),
            ("one ` mark", "one ` mark"),
            ("```\na\n```", "```\na\n```"),
        ] {
            let row = local(&format!(
                "<local-command-stdout>{text}</local-command-stdout>"
            ));
            assert!(
                matches!(message(&row, 1), Some(Event::Message { text, .. }) if text == expected)
            );
        }
        // A program can print them.
        let bash = user("<bash-stdout>`a`</bash-stdout>");
        assert!(matches!(message(&bash, 1), Some(Event::Message { text, .. }) if text == "`a`"));
        let bash = user("<bash-stdout>hi</bash-stdout><bash-stderr>oh</bash-stderr>");
        assert!(matches!(message(&bash, 1), Some(Event::Message { text, .. }) if text == "hi\noh"));
        // The user can send such tags as a message. Its row ends the wait for it.
        let mut typed = user("<bash-stdout>hello</bash-stdout>");
        typed["origin"] = serde_json::json!({"kind":"human"});
        assert!(
            matches!(message(&typed, 1), Some(Event::Submitted { text: Some(text) })
            if text == "<bash-stdout>hello</bash-stdout>")
        );
        for empty in [
            user("<local-command-stdout></local-command-stdout>"),
            user("<bash-stdout></bash-stdout><bash-stderr></bash-stderr>"),
            local("<local-command-stdout>\u{1b}[0m</local-command-stdout>"),
        ] {
            assert!(message(&empty, 1).is_none(), "{empty}");
        }
        let warning = |subtype: &str, meta: bool| {
            serde_json::json!({"type":"system",
            "subtype":subtype,"content":"Unknown command:\n/nonsense","isMeta":meta})
        };
        let Some(Event::Message { id, text }) = message(&warning("informational", false), 9) else {
            panic!("no remark")
        };
        assert_eq!(
            (id.as_str(), text.as_str()),
            ("notice-status-event-9", "Unknown command: /nonsense")
        );
        assert!(message(&warning("informational", true), 9).is_none());
        assert!(message(&warning("turn_duration", false), 9).is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn claude_with_a_folder_of_its_own_is_found_and_followed() {
        let usual = tempfile::tempdir().unwrap();
        let own = tempfile::tempdir().unwrap();
        HOME.set(Some(usual.path().into()));
        struct Ended(std::process::Child);
        impl Drop for Ended {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let start = |own: Option<&Path>| {
            let mut command = std::process::Command::new("sleep");
            command.arg("60").env_remove("CLAUDE_CONFIG_DIR");
            command.env("HOME", usual.path());
            if let Some(own) = own {
                command.env("CLAUDE_CONFIG_DIR", own);
            }
            Ended(command.spawn().unwrap())
        };
        let list = |home: &Path, pid: u32, id: &str| {
            let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
            let start = stat
                .rsplit_once(')')
                .unwrap()
                .1
                .split_whitespace()
                .nth(19)
                .unwrap();
            let info = serde_json::json!({"pid":pid,"procStart":start,"sessionId":id,
                "cwd":"/work","status":"idle"});
            std::fs::create_dir_all(home.join("sessions")).unwrap();
            std::fs::create_dir_all(home.join("projects/-work")).unwrap();
            std::fs::write(home.join(format!("projects/-work/{id}.jsonl")), "{}\n").unwrap();
            std::fs::write(home.join(format!("sessions/{pid}.json")), info.to_string()).unwrap();
        };
        let child = start(Some(own.path()));
        let pid = child.0.id();
        // Its variables appear at the end of exec.
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while own_home(pid).as_deref() != Some(own.path()) {
            assert!(std::time::Instant::now() < until, "no variables");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        list(own.path(), pid, "a1");
        let first = Claude::locate(pid).unwrap();
        assert_eq!((first.id(), first.home()), ("a1", Some(own.path())));
        // `claude --resume` would look in the usual folder.
        let (id, _, home) = Claude::conversation(pid).unwrap().unwrap();
        assert_eq!((id.as_str(), home.as_deref()), ("a1", Some(own.path())));
        assert!(!Claude::resumes_in(own.path()));
        assert!(first.shown_by(pid));
        // The user enters /clear or /resume.
        list(own.path(), pid, "b2");
        assert!(!first.shown_by(pid));
        // A background conversation belongs to no log that Chat knows.
        assert!(!Claude::strays(pid, None));
        let file = own.path().join(format!("sessions/{pid}.json"));
        let known = std::fs::read_to_string(&file).unwrap();
        let mut parked: serde_json::Value = serde_json::from_str(&known).unwrap();
        parked["parkedJobId"] = "0a1b2c3d".into();
        std::fs::write(&file, parked.to_string()).unwrap();
        assert!(Claude::strays(pid, None));
        std::fs::write(&file, &known).unwrap();
        let second = Claude::locate(pid).unwrap();
        assert!(second.id() == "b2" && second.shown_by(pid));
        // A request is known before the screen shows it.
        std::fs::write(&file, known.replace("idle", "waiting")).unwrap();
        assert!(!second.shown_by(pid) && Claude::locate(pid).unwrap().shown_by(pid));
        let child = start(None);
        list(usual.path(), child.0.id(), "c3");
        let found = Claude::conversation(child.0.id()).unwrap();
        let home = Some(usual.path().to_owned());
        assert_eq!(found, Some(("c3".into(), "/work".into(), home)));
        HOME.set(None);
    }

    #[test]
    fn a_damaged_row_hides_only_itself() {
        let home = tempfile::tempdir().unwrap();
        let log = home.path().join("f00.jsonl");
        let mut file = File::create(&log).unwrap();
        let row = |text: &str| serde_json::json!({"type":"user","message":{"content":text}});
        writeln!(file, "{}", row("before")).unwrap();
        writeln!(file, "{{\"type\":\"assis{}", row("lost")).unwrap();
        file.write_all(b"\xff\n").unwrap();
        writeln!(file, "{}", row("after")).unwrap();
        let stamp = Revision::new(&file.metadata().unwrap());
        let claude = Claude {
            session: log.clone(),
            stamp,
            log,
            revision: Some(stamp),
            status: "idle".into(),
            waiting_for: String::new(),
            name: None,
            parked: false,
        };
        let (events, ..) = claude
            .events(&mut None, &mut Vec::new(), &mut Chain::default())
            .unwrap();
        assert!(matches!(&events[..], [
            Event::Submitted { text: Some(before) },
            Event::Submitted { text: Some(after) },
            Event::Idle,
        ] if before == "before" && after == "after"));
    }

    #[test]
    fn a_background_command_leaves_the_prompt_free() {
        let home = tempfile::tempdir().unwrap();
        let log = home.path().join("f00.jsonl");
        let mut file = File::create(&log).unwrap();
        writeln!(file, "{{\"type\":\"user\"}}").unwrap();
        let stamp = Revision::new(&file.metadata().unwrap());
        for (status, free, accepts) in [
            ("idle", true, true),
            ("shell", true, true),
            ("busy", false, true),
            ("a later status", false, true),
            ("waiting", false, false),
        ] {
            let claude = Claude {
                session: log.clone(),
                stamp,
                log: log.clone(),
                revision: Some(stamp),
                status: status.into(),
                waiting_for: String::new(),
                name: None,
                parked: false,
            };
            let mut offset = None;
            let (events, ..) = claude
                .events(&mut offset, &mut Vec::new(), &mut Chain::default())
                .unwrap();
            assert_eq!(matches!(events[..], [Event::Idle]), free, "{status}");
            assert_eq!(claude.can_queue(offset.unwrap()), accepts, "{status}");
        }
    }

    #[test]
    fn a_failed_transcript_read_resumes_at_the_last_delivered_row() {
        let home = tempfile::tempdir().unwrap();
        let log = home.path().join("f00.jsonl");
        let row = |text: &str| {
            let item = serde_json::json!({"type":"queue-operation","operation":"enqueue",
                "content":text});
            format!("{item}\n")
        };
        std::fs::write(&log, row("first")).unwrap();
        let snapshot = || {
            let stamp = Revision::new(&log.metadata().unwrap());
            Session::Claude(Claude {
                session: log.clone(),
                stamp,
                log: log.clone(),
                revision: Some(stamp),
                status: "busy".into(),
                waiting_for: String::new(),
                name: None,
                parked: false,
            })
        };
        let mut reader = Reader::default();
        assert_eq!(snapshot().events(&mut reader).unwrap().2, ["first"]);
        std::fs::write(&log, row("first") + &row("second")).unwrap();
        let next = snapshot();
        let Session::Claude(old) = &next else {
            unreachable!()
        };
        let mut missing = old.clone();
        missing.revision = None;
        assert!(missing.missing_transcript(old));
        missing.log = home.path().join("b00.jsonl");
        assert!(!missing.missing_transcript(old));
        assert!(!next.same_session(&Session::Claude(missing)));
        let away = home.path().join("away");
        std::fs::rename(&log, &away).unwrap();
        assert!(next.events(&mut reader).unwrap_err().is::<std::io::Error>());
        std::fs::rename(&away, &log).unwrap();
        assert_eq!(next.events(&mut reader).unwrap().2, ["second"]);
        std::fs::write(&log, "").unwrap();
        assert!(
            !snapshot()
                .events(&mut reader)
                .unwrap_err()
                .is::<std::io::Error>()
        );
    }

    #[test]
    fn one_read_reports_every_queued_prompt() {
        let home = tempfile::tempdir().unwrap();
        let log = home.path().join("f00.jsonl");
        let mut file = File::create(&log).unwrap();
        let queue = ["mine", "<task-notification>x</task-notification>"];
        for text in queue {
            let row = serde_json::json!({"type":"queue-operation","operation":"enqueue",
                "content":text});
            writeln!(file, "{row}").unwrap();
        }
        let stamp = Revision::new(&file.metadata().unwrap());
        let claude = Claude {
            session: log.clone(),
            stamp,
            log,
            revision: Some(stamp),
            status: "busy".into(),
            waiting_for: String::new(),
            name: None,
            parked: false,
        };
        let (.., queued) = claude
            .events(&mut None, &mut Vec::new(), &mut Chain::default())
            .unwrap();
        assert_eq!(queued, queue);
    }

    #[test]
    fn only_a_matching_withdrawal_after_the_local_submission_counts() {
        let home = tempfile::tempdir().unwrap();
        let log = home.path().join("f00.jsonl");
        let mut file = File::create(&log).unwrap();
        let event = |op: &str, text: &str| {
            format!(
                "{}\n",
                serde_json::json!({"type":"queue-operation","operation":op,
                    "sessionId":"f00","content":text})
            )
        };
        let queue = event("enqueue", "Please explain");
        let edit = event("popAll", "Please explain");
        write!(file, "{queue}{edit}").unwrap();
        let info = file.info().unwrap();
        let mark = QueueBookmark {
            log,
            file: (info.dev(), info.ino()),
            group: 0,
            offset: info.len(),
        };
        let check = || mark.tail("Please explain").unwrap();
        assert_eq!(check(), QueueResult::Waiting);
        write!(file, "{queue}{}", event("enqueue", "second")).unwrap();
        write!(file, "{}{}", event("popAll", "second"), edit.trim_end()).unwrap();
        assert_eq!(check(), QueueResult::Waiting);
        writeln!(file).unwrap();
        assert_eq!(check(), QueueResult::Withdrawn);
        assert_eq!(mark.tail("second"), Some(QueueResult::Finished));
        let row = |content| serde_json::json!({"type":"user","message":{"content":content}});
        let result = row(serde_json::json!([{"type":"tool_result","tool_use_id":"a"}]));
        let typed = row(serde_json::json!("Other"));
        let both = row(serde_json::json!([
            {"type":"tool_result","tool_use_id":"a"}, {"type":"text","text":"Other"}
        ]));
        // Claude Code takes a message between two calls. It was not withdrawn.
        let taken = event("remove", "Please explain");
        for (rows, expected) in [
            (format!("{queue}{result}\n"), QueueResult::Waiting),
            (format!("{queue}{result}\n{edit}"), QueueResult::Withdrawn),
            (
                format!("{queue}{result}\n{taken}{edit}"),
                QueueResult::Finished,
            ),
            (format!("{queue}{typed}\n{edit}"), QueueResult::Finished),
            (format!("{queue}{both}\n{edit}"), QueueResult::Finished),
        ] {
            file.set_len(mark.offset).unwrap();
            file.seek(SeekFrom::Start(mark.offset)).unwrap();
            file.write_all(rows.as_bytes()).unwrap();
            assert_eq!(check(), expected, "{rows}");
        }

        for other in [
            format!("{queue}{}{queue}{edit}", event("dequeue", "")),
            format!("{queue}{}", edit.replace("f00", "f01")),
            format!("{queue}{}", event("popAll", "Please explain more")),
        ] {
            file.set_len(mark.offset).unwrap();
            file.seek(SeekFrom::Start(mark.offset)).unwrap();
            file.write_all(other.as_bytes()).unwrap();
            assert_ne!(mark.tail("Please explain"), Some(QueueResult::Withdrawn));
        }
    }

    #[test]
    fn a_waiting_session_names_its_dialog() {
        let folder = tempfile::tempdir().unwrap();
        let log = folder.path().join("f00.jsonl");
        let mut before: Option<Session> = None;
        let mut time = std::time::UNIX_EPOCH;
        for (status, waiting_for, dialog) in [
            ("waiting", "input needed", Some(Dialog::Question)),
            ("waiting", "permission prompt", Some(Dialog::Approval)),
            ("waiting", "permission prompt", Some(Dialog::Approval)),
            ("waiting", "", Some(Dialog::Other)),
            ("busy", "input needed", None),
        ] {
            // Two writes in a row can have the same time, two dialogs never do.
            time += std::time::Duration::from_secs(1);
            std::fs::File::create(&log)
                .unwrap()
                .set_modified(time)
                .unwrap();
            let stamp = Revision::new(&log.metadata().unwrap());
            let claude = Claude {
                session: log.clone(),
                stamp,
                log: log.clone(),
                revision: Some(stamp),
                status: status.into(),
                waiting_for: waiting_for.into(),
                name: None,
                parked: false,
            };
            assert_eq!(claude.dialog(), dialog, "{status} {waiting_for}");
            let now = Session::Claude(claude);
            assert!(!now.asks_since(Some(&now)));
            assert_eq!(now.asks_since(None), dialog.is_some());
            if let Some(old) = &before {
                assert_eq!(now.asks_since(Some(old)), dialog.is_some());
            }
            before = Some(now);
        }
    }

    #[test]
    fn a_plan_must_belong_to_the_session() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("plans");
        std::fs::create_dir(&folder).unwrap();
        for (name, text) in [
            ("calm-lake-of-f00.md", "# Plan"),
            ("calm-lake-of-f01.md", "# Other"),
            ("cold-pond-of-f00.md", "# Pond"),
            ("make-plan-old-boat.md", "# Boat"),
            ("make-plan-new-boat.md", "# New"),
        ] {
            std::fs::write(folder.join(name), text).unwrap();
        }
        let read = |shown: &str| read_plan(&folder, "f00", shown).map(|(_, text)| text);
        let whole = |name: &str| read(&format!("{}/{name}", folder.display()));
        assert_eq!(whole("calm-lake-of-f00.md").as_deref(), Some("# Plan"));
        assert_eq!(whole("make-plan-old-boat.md").as_deref(), Some("# Boat"));
        assert_eq!(whole("calm-lake-of-f01.md"), None);
        for (shown, text) in [
            ("~…/calm-lake-of-f00.md", Some("# Plan")),
            ("~…lans/calm-lake-of-f00.md", Some("# Plan")),
            ("…lake-of-f00.md", Some("# Plan")),
            // Two files end like this.
            ("…-of-f00.md", None),
            // The file could be in another folder.
            ("…f00.md", None),
            ("…old-boat.md", None),
            ("…/make-plan-old-boat.md", None),
            ("…plans/make-plan-old-boat.md", None),
            ("~…/other/calm-lake-of-f00.md", None),
            ("…f01.md", None),
            ("….md", None),
            ("…lost.md", None),
            ("…/../calm-lake-of-f00.md", None),
            ("~…/other/make-plan-old-boat.md", None),
            ("/other/plans/make-plan-old-boat.md", None),
            ("make-plan-old-boat.md", None),
            ("…/no-of-f00.md", None),
        ] {
            assert_eq!(read(shown).as_deref(), text, "{shown}");
        }
        #[cfg(unix)]
        {
            let link = folder.join("link.md");
            std::os::unix::fs::symlink(folder.join("make-plan-old-boat.md"), link).unwrap();
            assert_eq!((whole("link.md"), read("…link.md")), (None, None));
        }
    }
}
