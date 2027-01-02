//! Read-only projections of selected, user-provided event streams.
//! Never classify text as a command, permission request or lifecycle event.
use super::{Height, MAX_BLOCKS, MAX_PAGES, Screen, paragraph, profile::Harness};
use crate::{
    history::{self, Held},
    i18n::{msg, tr},
    platform::transcript::picture::{MOST, Picture},
};
use gladterm_plugin::harness::{Event, Record};
use gladterm_plugin::{ActivityState, Section, SectionKind};
use serde_json::Value;
use std::sync::Arc;
#[path = "worker/adapters.rs"]
mod adapters;
#[path = "../../shared/approvals.rs"]
mod approvals;
#[path = "worker/calls.rs"]
pub(crate) mod calls;
#[path = "../../shared/claude_session.rs"]
mod claude_session;
#[path = "../../shared/codex_messages.rs"]
mod codex_messages;
#[path = "../../shared/claude_notice.rs"]
pub(crate) mod notice;
#[cfg(test)]
#[path = "worker/replay.rs"]
mod replay;
#[path = "../../shared/claude_summary.rs"]
pub(crate) mod summary;
#[path = "worker/tasks.rs"]
pub(crate) mod tasks;
#[path = "worker/told.rs"]
pub(crate) mod told;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Source {
    Claude,
    Codex,
    OpenCode,
    Agy,
    Acp,
    Adapter,
}

impl From<Harness> for Source {
    fn from(h: Harness) -> Self {
        match h {
            Harness::Claude => Self::Claude,
            Harness::Codex => Self::Codex,
            Harness::OpenCode => Self::OpenCode,
            Harness::Agy => Self::Agy,
        }
    }
}

// Bytes of transcript text on screen, below the document limit in validate().
pub(crate) const MAX_TEXT: usize = 65000;
// A folded run of calls takes one line, so many more of them can stay.
pub(crate) const MAX_ENTRIES: usize = 1000;
/// As many as the sending tab keeps of its own.
const WRITTEN: usize = 32;
/// The task list of an agent.
pub(crate) const PLAN: &str = "plan-";
/// What the user answered to questions of an agent.
pub(crate) const ANSWERS: &str = "answers-";
/// A call that the program shows as a message of the agent.
const SAID: &str = "said-";

/// The pictures below the text of a section, by its ID.
pub type Pictures = std::collections::HashMap<String, Arc<[Picture]>>;

enum Entry {
    /// The number and, if the log has it, the text of a prompt.
    User(usize, Option<String>),
    Message {
        /// Never used twice by one worker, unlike the ID that a program gives.
        serial: usize,
        id: String,
        body: String,
        display: Option<String>,
        next: Option<u64>,
    },
    Tool {
        id: String,
        name: String,
        phase: String,
    },
}

/// A message whose section does not have all of its text.
pub(crate) enum Wanted {
    /// The one that `Conversation::partial` names.
    Message(usize),
    /// Checked by what the user sees, because a reload can number prompts anew.
    Prompt { id: String, shown: String },
}

/// Instead of a prompt whose text is not known, in a live session and in others.
const NO_TEXT: [&str; 2] = [
    "Prompt sent · text kept in the sending tab",
    "Sent from terminal",
];

pub(crate) fn is_placeholder(text: &str) -> bool {
    NO_TEXT.iter().any(|missing| text == tr(missing))
}

/// The title of a message that the program never got.
pub(crate) fn not_sent() -> String {
    msg("Not sent   ·   {}", &[&tr("You")])
}

/// A prompt in the view with its lines. One typed in the terminal has no size limit.
/// It gets no more rows than the longest reply can show.
pub(crate) fn prompt_text(full: &str) -> String {
    let shown = &full[..full.floor_char_boundary(MAX_TEXT)];
    let mut text = shown.replace("\r\n", "\n");
    text = text.replace(['\r', '\u{2029}'], "\n").replace('\0', " ");
    let rest = text.match_indices('\n').nth(MAX_BLOCKS * MAX_PAGES - 1);
    let end = rest.map_or(text.len(), |(end, _)| end);
    if shown.len() < full.len() || end < text.len() {
        text.truncate(end);
        text.push_str(" …");
    }
    text
}

impl Entry {
    fn is_call(&self, key: &str) -> bool {
        matches!(self, Self::Tool { id, .. } if !key.is_empty() && id == key)
    }

    fn retained_bytes(&self) -> usize {
        match self {
            Self::User(_, text) => text.as_ref().map_or(0, String::capacity),
            Self::Message {
                id, body, display, ..
            } => id.capacity() + body.capacity() + display.as_ref().map_or(0, String::capacity),
            Self::Tool { id, name, phase } => id.capacity() + name.capacity() + phase.capacity(),
        }
    }
}

fn is_open(state: ActivityState) -> bool {
    !matches!(state, ActivityState::Finished | ActivityState::Failed)
}

/// Derived from semantic events. A separate live foreground and prompt check
/// is required for every write, including after reload.
#[derive(Clone, Copy, Default, Debug)]
pub struct Conversation {
    pub status: &'static str,
    /// Another tab shows the same conversation.
    pub elsewhere: bool,
    pub prompts: usize,
    /// User messages and replies, including those above the loaded pages.
    pub messages: usize,
    /// Turns that Claude started by itself, such as for a background task.
    pub notices: usize,
    pub permission: bool,
    /// Claude itself says what it waits for. Unknown when only hooks report.
    pub dialog: Option<crate::platform::transcript::Dialog>,
    /// A new request arrived since the previous projection.
    pub asked: bool,
    pub idle: bool,
    pub session: Option<SessionKey>,
    /// Claude Code started a copy of a conversation, so `session` can be one
    /// that Terminal no longer shows.
    pub copied: bool,
    /// Which view of the OpenCode TUI this is, or 0. Commands name it. Its home
    /// screen has no session, only this number.
    pub view: usize,
    /// The view starts later than the conversation.
    pub cut: bool,
    /// Another page would show some of the missing part.
    pub more: bool,
    /// How many pages the view could fill.
    pub pages: usize,
    /// Lines of the first message that have no place in the view.
    pub hidden: usize,
    /// The first message, if the view leaves out its start.
    pub partial: Option<usize>,
    /// What the last open call does.
    pub tool: Option<calls::Kind>,
}

/// Tells conversations of one program apart. A reload gives the same key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SessionKey(u64);

impl SessionKey {
    /// Stands for the conversation that the first message will create.
    pub const FIRST: Self = Self(0);

    pub fn new(id: &str) -> Self {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        id.hash(&mut hasher);
        Self(hasher.finish())
    }
}

/// What the program showed when the user sent a message.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub session: Option<SessionKey>,
    pub view: usize,
    /// The conversation of a plain Codex, whose screen does not name it.
    pub thread: Option<SessionKey>,
}

impl Conversation {
    pub fn place(&self) -> Place {
        Place {
            session: self.session,
            view: self.view,
            thread: None,
        }
    }

    /// Whether a message that waits could now reach another conversation than
    /// the one it was meant for.
    pub fn moved(&self, from: Place) -> bool {
        self.left(from.session)
            || from.session.is_none()
                && self.view != from.view
                // The first report can name the screen that the user saw.
                && (from.view != 0 || self.session.is_some())
    }

    /// Whether the program left the conversation that a message was meant for.
    /// Before the first event there was none to leave.
    pub fn left(&self, meant: Option<SessionKey>) -> bool {
        meant.is_some() && meant != self.session
    }

    /// The conversation that the session file of Claude Code has to name for
    /// each write. None if no copy started, because its hooks tell enough then.
    pub fn named(&self) -> Option<SessionKey> {
        self.copied
            .then(|| self.session.unwrap_or(SessionKey::FIRST))
    }

    /// Changes with every turn that starts.
    pub fn turn(&self) -> (usize, usize) {
        (self.prompts, self.notices)
    }

    /// Whether a message can be checked against this point of the log. For a
    /// Claude with a log the prompt on screen decides whether it still waits for an
    /// answer. See Chat::permission_blocks.
    pub fn reviewable(&self, readonly: bool, logged_claude: bool) -> bool {
        !readonly || logged_claude && self.permission
    }

    /// Whether the program took a text that was sent when it had reported this
    /// many prompts and notices. A pasted notice is reported as one.
    pub fn took(&self, text: &str, prompts: usize, notices: usize) -> bool {
        self.prompts > prompts || self.notices > notices && notice::submitted(text)
    }
}

#[derive(Default, Debug, Clone)]
pub struct Live {
    pub metrics: Option<std::sync::Arc<super::acp::Status>>,
    pub running: bool,
    pub cancelling: bool,
    pub review: Option<u64>,
    /// Requests that wait, together with that one.
    pub waiting: usize,
    pub issue: Option<String>,
    /// Everything that was there before is loaded.
    pub ready: bool,
    /// The conversation of a subagent takes no message.
    pub readonly: bool,
    /// Where the conversation works, if its program says so.
    pub directory: Option<String>,
    /// The entries that say that it moved, each with the folder before.
    pub moves: Vec<(usize, String)>,
    pub queue: Vec<String>,
}

impl Live {
    /// The folder in which the first of these sections was written.
    pub fn folder<'a>(&'a self, mut sections: impl Iterator<Item = &'a str>) -> Option<&'a str> {
        let from = sections.find_map(|id| {
            let line = id.strip_prefix(notice::ID)?.parse::<usize>().ok()?;
            self.moves.iter().find(|(entry, _)| *entry == line)
        });
        from.map(|(_, from)| &**from).or(self.directory.as_deref())
    }
}

#[derive(Default)]
pub(super) struct EventLog {
    pub(super) tasks: tasks::Tasks,
    pub(super) live: Option<Live>,
    pub(super) hooks: Option<super::hooks::Chain>,
    pub(super) initial: bool,
    pub(super) pages: usize,
    pub(super) conversation: Conversation,
    // Hook processes append in completion order, not necessarily display order.
    waiting: std::collections::BTreeMap<(String, u64), (String, bool)>,
    // Incomplete Claude messages that no longer accept a late batch.
    closed: std::collections::HashSet<String>,
    source: Option<Source>,
    expected: Option<Source>,
    pub(super) session: Option<String>,
    pub(super) edits: std::collections::HashMap<usize, String>,
    // The conversations that Claude showed in this process.
    sessions: claude_session::Sessions,
    /// The Claude Code on this computer that writes the journal.
    pub(super) group: Option<u32>,
    turn: Option<String>,
    // The Codex turn is over.
    ended: bool,
    /// The launcher of Codex does not know which conversation is on screen. A
    /// later event can name it, so only the end of the log counts.
    pub(super) unsure: bool,
    messages: codex_messages::Messages,
    // Where the last Claude turn began, also one without a prompt.
    began: Option<usize>,
    // Where Claude was idle last. Messages since then wait for the running turn.
    turn_from: usize,
    // Calls of the running Claude batch start at this absolute number.
    batch: usize,
    entries: Vec<Entry>,
    // Keep section identities distinct when Codex replaces an entire turn
    // between two redraws, even if the same tool runs again.
    first_entry: usize,
    /// The first entry of the conversation that OpenCode shows now.
    start: usize,
    /// The last serial of a message.
    serial: usize,
    discarded_messages: usize,
    // When entries arrived, by the same absolute numbers. All below `timed`
    // were looked at.
    times: std::collections::BTreeMap<usize, jiff::Timestamp>,
    timed: usize,
    // Where the run of calls at the front began, even if its start is gone.
    first_run: usize,
    // What a call does can arrive before or after the call itself.
    details: std::collections::HashMap<String, calls::Detail>,
    /// What the transcript of Claude Code adds.
    script: told::Script,
    /// Messages to Codex that wait for their text, by the ID of their item.
    unwritten: Vec<(String, usize)>,
    /// The last texts from the transcript. One can come before its event is read,
    /// and a shortened journal repeats the events.
    written: std::collections::VecDeque<(String, String)>,
    // By the name of a prompt or the ID of a message, until that goes away.
    pictures: std::collections::HashMap<String, Arc<[Picture]>>,
    /// The same by the section of the last projection.
    pub(super) shown: Pictures,
    status: &'static str,
    approvals: std::collections::HashSet<String>,
    requests: approvals::Approvals,
    asked: bool,
    mapped_bytes: usize,
}

impl EventLog {
    pub(super) fn direct(&mut self, batch: super::Direct) -> Result<Screen, String> {
        match batch {
            super::Direct::Transcript(events, mut details) => {
                let pasted: std::collections::HashMap<_, _> = details
                    .extract_if(.., |(id, _)| id.starts_with(calls::PROMPT))
                    .collect();
                self.describe(details);
                let mut prompts = 0;
                for event in events {
                    if let Event::Submitted { .. } = event {
                        if let Some(detail) = pasted.get(&calls::prompt(prompts)) {
                            self.take_back(detail.back);
                            let prompt = format!("user-{}", self.conversation.prompts);
                            self.pictures
                                .insert(prompt, detail.pictures.as_slice().into());
                        }
                        prompts += 1;
                    }
                    self.apply(event)?;
                    self.trim();
                }
            }
            super::Direct::Viewport(text) => {
                // This is a view of the current TUI only. No lifecycle,
                // permission or delivery decisions come from its text.
                self.entries.clear();
                self.apply(Event::Message {
                    id: "viewport".into(),
                    text,
                })?;
                self.conversation.idle = true;
                self.status = "Check Terminal";
            }
        }
        self.render()
    }

    pub fn update(&mut self, records: Vec<Value>) -> Result<Screen, String> {
        self.consume(records)?;
        self.render()
    }

    pub(super) fn consume(&mut self, records: Vec<Value>) -> Result<(), String> {
        for r in records {
            if self.expected == Some(Source::OpenCode) {
                self.opencode_event(
                    serde_json::from_value(r)
                        .map_err(|e| msg("Invalid OpenCode event. {}", &[&e]))?,
                )?;
            } else if self.live.is_some() {
                let error = r["error"].as_str().map(str::to_owned);
                let event =
                    serde_json::from_value(r).map_err(|e| msg("Invalid ACP event. {}", &[&e]))?;
                match (event, error) {
                    (super::acp::Event::Finished(_), Some(error)) => self.refused(error)?,
                    (event, _) => self.live_event(event)?,
                }
            } else {
                self.native_record(r)?;
            }
            self.trim();
        }
        Ok(())
    }

    // Only the managed log reader recognizes a checkpoint. Start from retained
    // turns without reusing stale permissions, pending deltas or approval keys.
    pub(super) fn resume(&mut self, header: &Value) -> Result<(), String> {
        let prompts = header["prompts"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .filter(|&n| n <= isize::MAX as usize)
            .ok_or("Invalid Chat checkpoint.")?;
        let live = if self.live.is_some() {
            Some(Live {
                metrics: serde_json::from_value::<Option<super::acp::Status>>(
                    header["status"].clone(),
                )
                .map_err(|e| msg("Invalid ACP event. {}", &[&e]))?
                .map(Into::into),
                ..Live::default()
            })
        } else {
            None
        };
        let closed = serde_json::from_value::<Option<_>>(header["closed"].clone())
            .map_err(|_| "Invalid Chat checkpoint.")?
            .unwrap_or_default();
        let left = serde_json::from_value::<Option<_>>(header["left"].clone())
            .map_err(|_| "Invalid Chat checkpoint.")?
            .unwrap_or_default();
        *self = Self {
            live,
            closed,
            sessions: claude_session::Sessions::with_left(left),
            hooks: self.hooks.take(),
            details: std::mem::take(&mut self.details),
            written: std::mem::take(&mut self.written),
            tasks: std::mem::take(&mut self.tasks),
            expected: self.expected,
            group: self.group,
            pages: self.pages,
            serial: self.serial,
            conversation: Conversation {
                prompts,
                notices: self.conversation.notices,
                copied: self.conversation.copied,
                ..Default::default()
            },
            ..Default::default()
        };
        Ok(())
    }

    pub(super) fn expect(&mut self, source: Source) {
        self.expected = Some(source);
    }

    fn bind(&mut self, source: Source, session: &str) -> Result<(), String> {
        if session.is_empty()
            || self.expected.is_some_and(|s| s != source)
            || self.source.is_some_and(|s| s != source)
            || self.session.as_deref().is_some_and(|s| s != session)
        {
            return Err(tr(
                "Mixed or missing session. Attach a separate event file for each session.",
            )
            .into());
        }
        self.source = Some(source);
        if self.session.is_none() {
            self.session = Some(session.into());
            self.conversation.session = Some(SessionKey::new(session));
        }
        Ok(())
    }

    pub(super) fn mapped(&mut self, record: Record, bytes: usize) -> Result<(), String> {
        // A tiny source record can expand to a large Lua result. As with the
        // source log, bound a replay and release all state on EventLog close.
        self.mapped_bytes += bytes;
        if self.mapped_bytes > 4 * super::LIMIT {
            return Err(
                tr("Chat data exceeds 4 MiB. Shorten the log or continue in Terminal.").into(),
            );
        }
        self.bind(Source::Adapter, &record.session)?;
        self.apply(record.event)?;
        self.trim();
        Ok(())
    }

    fn trim(&mut self) {
        let limit = MAX_BLOCKS - 2;
        while self.entries.len() > MAX_ENTRIES
            || self.entries.len() > limit
                && self.entries.iter().filter(|e| !self.is_work(e)).count() > limit
        {
            self.discard(1);
        }
    }

    pub(super) fn describe(&mut self, details: Vec<(String, calls::Detail)>) {
        for (id, detail) in details {
            if id.starts_with(calls::PROMPT) {
                for entry in &mut self.entries {
                    if let Entry::User(n, text) = entry
                        && self.unwritten.contains(&(id.clone(), *n))
                    {
                        *text = Some(detail.written.clone());
                    }
                }
                self.unwritten.retain(|(key, _)| *key != id);
                self.written.retain(|(key, _)| *key != id);
                if self.written.len() == WRITTEN {
                    self.written.pop_front();
                }
                self.written.push_back((id, detail.written));
                continue;
            }
            let call = self.details.entry(id).or_default();
            call.merge(detail, &mut self.tasks);
        }
    }

    /// The text of a new prompt, if the transcript had it already.
    pub(super) fn text_of(&mut self, prompt: String, number: usize) -> Option<String> {
        let written = self.written.iter().find(|(id, _)| *id == prompt);
        let text = written.map(|(_, text)| text.clone());
        if text.is_none() {
            self.unwritten.push((prompt, number));
        }
        text
    }

    /// The agents show a run of calls as one line. The progress updates of
    /// Claude Code between them belong to the same run.
    fn is_work(&self, entry: &Entry) -> bool {
        matches!(
            self.source.or(self.expected),
            Some(Source::Claude | Source::Codex | Source::OpenCode | Source::Agy)
        ) && match entry {
            Entry::Tool { .. } => true,
            Entry::Message { id, .. } => id.starts_with(summary::ID),
            Entry::User(..) => false,
        }
    }

    /// Show an interruption or an error once, where it happened.
    fn status_line(&mut self, text: &str) {
        let shown = matches!(self.entries.last(), Some(Entry::Message { id, .. })
            if id.starts_with(notice::STATUS) && !id.starts_with(notice::EVENT));
        if !shown {
            self.line(notice::STATUS, text);
        }
    }

    /// Show what else happened, such as the end of a background task.
    fn event_line(&mut self, text: &str) {
        self.line(notice::EVENT, text);
    }

    fn line(&mut self, kind: &str, text: &str) {
        let entry = self.new_message(format!("{kind}{}", self.end()), text, None);
        self.entries.push(entry);
    }

    fn new_message(&mut self, id: String, body: &str, next: Option<u64>) -> Entry {
        self.serial += 1;
        Entry::Message {
            serial: self.serial,
            id,
            body: body.into(),
            display: None,
            next,
        }
    }

    fn end(&self) -> usize {
        self.first_entry + self.entries.len()
    }

    /// Later entries keep their times and get the next numbers.
    fn insert(&mut self, at: usize, entry: Entry) {
        let i = self.first_entry + at;
        self.entries.insert(at, entry);
        let later = self.times.split_off(&i);
        if let Some(&time) = later.get(&i) {
            self.times.insert(i, time);
        }
        self.times
            .extend(later.into_iter().map(|(i, t)| (i + 1, t)));
        self.timed += usize::from(i < self.timed);
        self.script.insert(i);
        for (entry, _) in self.live.iter_mut().flat_map(|live| &mut live.moves) {
            *entry += usize::from(i <= *entry);
        }
        self.batch += usize::from(i < self.batch);
        self.turn_from += usize::from(i < self.turn_from);
        self.began = self.began.map(|n| n + usize::from(i < n));
    }

    /// Show the plan that Claude proposes, or the answers to its questions,
    /// below the call.
    fn show_plans(&mut self) {
        for at in (0..self.entries.len()).rev() {
            let Entry::Tool { id, .. } = &self.entries[at] else {
                continue;
            };
            let Some(detail) = self.details.get(id) else {
                continue;
            };
            let (kind, body) = if detail.plan.is_empty() {
                (ANSWERS, &detail.answers)
            } else {
                (PLAN, &detail.plan)
            };
            let shown = matches!(self.entries.get(at + 1), Some(Entry::Message { id: next, .. })
                if next.strip_prefix(kind) == Some(id));
            if body.is_empty() || shown {
                continue;
            }
            let (id, body) = (format!("{kind}{id}"), body.clone());
            let entry = self.new_message(id, &body, None);
            self.insert(at + 1, entry);
        }
    }

    /// Show a finished call as the message that it is for the user, and keep
    /// the picture that the agent looked at.
    fn show_said(&mut self) {
        for at in (0..self.entries.len()).rev() {
            let Entry::Tool { id, .. } = &self.entries[at] else {
                continue;
            };
            if self.details.get(id).is_some_and(calls::Detail::looks)
                && self.call_state(&self.entries[at]) == Some(ActivityState::Finished)
                && let Some(picture) = self.details.get_mut(id).unwrap().take_look()
            {
                self.pictures.insert(id.clone(), [picture].into());
                continue;
            }
            let speaks = self.details.get(id).filter(|detail| detail.speaks());
            let Some(detail) = speaks else {
                continue;
            };
            let shown = matches!(self.entries.get(at + 1), Some(Entry::Message { id: next, .. })
                if next.strip_prefix(SAID) == Some(id));
            if shown || self.call_state(&self.entries[at]) != Some(ActivityState::Finished) {
                continue;
            }
            let id = format!("{SAID}{id}");
            let Some((body, pictures)) = detail.said() else {
                continue;
            };
            if !pictures.is_empty() {
                self.pictures.insert(id.clone(), pictures.into());
            }
            let entry = self.new_message(id, &body, None);
            self.insert(at + 1, entry);
        }
    }

    fn unfinished_claude_message(&self, count: usize) -> bool {
        self.source == Some(Source::Claude)
            && self.entries[..count]
                .iter()
                .any(|entry| matches!(entry, Entry::Message { next: Some(_), .. }))
    }

    fn close_messages(&mut self, count: usize) {
        if self.source != Some(Source::Claude) {
            return;
        }
        for entry in &mut self.entries[..count] {
            if let Entry::Message {
                id, display, next, ..
            } = entry
                && next.take().is_some()
            {
                *display = None;
                self.waiting.retain(|(key, _), _| key != id);
                self.closed.insert(id.clone());
            }
        }
    }

    fn is_message(&self, entry: &Entry) -> bool {
        match entry {
            Entry::User(..) => true,
            Entry::Message { id, body, .. } => {
                !body.is_empty()
                    && !self.is_work(entry)
                    && ![notice::ID, PLAN, ANSWERS]
                        .iter()
                        .any(|k| id.starts_with(k))
            }
            Entry::Tool { .. } => false,
        }
    }

    fn discard(&mut self, count: usize) {
        self.discarded_messages += self.entries[..count]
            .iter()
            .filter(|entry| self.is_message(entry))
            .count();
        self.close_messages(count);
        // Keep the identity of a run that loses only its first calls.
        let kept = self.entries.get(count).is_some_and(|e| self.is_work(e));
        let lost = self.entries[..count]
            .iter()
            .rev()
            .take_while(|entry| kept && self.is_work(entry))
            .count();
        if lost < count {
            self.first_run = self.first_entry + count - lost;
        }
        for entry in self.entries.drain(..count).collect::<Vec<_>>() {
            self.forget(entry);
        }
        self.first_entry += count;
        self.times = self.times.split_off(&self.first_entry);
        self.script.discard(self.first_entry);
    }

    fn forget(&mut self, entry: Entry) {
        match entry {
            Entry::Tool { id, .. } => {
                self.details.remove(&id);
                self.pictures.remove(&id);
            }
            Entry::Message { id, .. } => drop(self.pictures.remove(&id)),
            Entry::User(n, _) => {
                self.pictures.remove(&format!("user-{n}"));
                self.script.forget(n);
                self.unwritten.retain(|(_, waits)| *waits != n);
            }
        }
    }

    /// Later entries keep their times and get the numbers before.
    fn remove(&mut self, at: usize) {
        let i = self.first_entry + at;
        let entry = self.entries.remove(at);
        self.forget(entry);
        let later = self.times.split_off(&i);
        let later = later.into_iter().filter(|(n, _)| *n > i);
        self.times.extend(later.map(|(n, time)| (n - 1, time)));
        self.script.remove(i);
        self.timed -= usize::from(i < self.timed);
        self.batch -= usize::from(i < self.batch);
        self.turn_from -= usize::from(i < self.turn_from);
        self.began = self.began.map(|n| n - usize::from(i < n));
    }

    /// The user went back to before this many messages.
    fn take_back(&mut self, messages: usize) {
        let users = self.entries.iter().enumerate().rev();
        let users = users.filter(|(_, entry)| matches!(entry, Entry::User(..)));
        let first = messages.checked_sub(1).and_then(|n| {
            let all: Vec<_> = users.map(|(i, _)| i).take(n + 1).collect();
            all.last().copied()
        });
        for at in (first.unwrap_or(self.entries.len())..self.entries.len()).rev() {
            self.remove(at);
        }
    }

    // An attached window can outlive many journal rotations. Reclaim old
    // payloads at a turn boundary, never while assembling the current answer.
    fn trim_history(&mut self) {
        let mut bytes = 0;
        for (i, entry) in self.entries.iter().enumerate().rev() {
            bytes += entry.retained_bytes();
            if bytes > super::LIMIT {
                // A MessageDisplay hook may finish after the next submission.
                if !self.unfinished_claude_message(i + 1) {
                    self.discard(i + 1);
                }
                return;
            }
        }
    }

    fn apply(&mut self, event: Event) -> Result<(), String> {
        use Event::*;
        self.conversation.idle = false;
        match event {
            Idle => {
                self.conversation.idle = self.approvals.is_empty();
                self.status = "Ready";
            }
            Busy => self.status = "Working",
            Interrupted => self.status = "Interrupted",
            Failed => self.status = "Failed",
            Submitted { text } => {
                self.trim_history();
                self.entries
                    .push(Entry::User(self.conversation.prompts, text));
                self.conversation.prompts += 1;
                self.status = "Thinking";
            }
            MessageDelta { id, text } => {
                self.message(&id, &text, false)?;
                self.status = "Writing";
            }
            Message { id, text } => {
                self.message(&id, &text, true)?;
                self.status = "Message received";
            }
            MessageEnd { id } => {
                let Some(Entry::Message { next, display, .. }) = self
                    .entries
                    .iter_mut()
                    .rfind(|e| matches!(e, Entry::Message{id:k,next:Some(_),..} if k == &id))
                else {
                    return Err(tr("Missing message delta. Check Terminal.").into());
                };
                *next = None;
                *display = None;
                self.status = "Message received";
            }
            Tool { id, name, phase } => {
                // A transcript result names no tool. Skip one without its call.
                if !name.is_empty() {
                    self.tool(&id, Some(&name), Some(&phase));
                } else if self.entries.iter().any(|entry| entry.is_call(&id)) {
                    self.tool(&id, None, Some(&phase));
                }
                self.status = "Tool event";
            }
            Permission { id } => {
                self.asked |= self.approvals.insert(id);
            }
            Resolved { id } => {
                self.approvals.remove(&id);
            }
        }
        Ok(())
    }

    pub(super) fn render(&mut self) -> Result<Screen, String> {
        if self.unsure {
            return Err(tr(
                "Conversation changed. Use Terminal or start another gladterm codex session.",
            )
            .into());
        }
        self.show_plans();
        self.show_said();
        self.note_times();
        if let Some(hooks) = &self.hooks {
            // Nobody says when the text that an ACP agent writes after its turn
            // is complete. A hook gets all of it each time.
            let over = self.live.is_some() && self.conversation.idle;
            // One projection per changed message and batch, including replay.
            // Raw deltas still assemble against the untouched original body.
            for entry in &mut self.entries {
                if let Entry::Message {
                    body,
                    display,
                    next,
                    ..
                } = entry
                    && display.is_none()
                {
                    *display = Some(hooks.apply(
                        body.clone(),
                        "before_message_display",
                        over || next.is_none(),
                        self.initial,
                    )?);
                }
            }
        }
        if let Some(live) = &mut self.live {
            live.waiting = self.approvals.len();
            live.review = self.approvals.iter().filter_map(|s| s.parse().ok()).min();
        }
        // A transcript can describe calls that never reach this view.
        if self.details.len() > 2 * MAX_ENTRIES {
            let ids: std::collections::HashSet<_> = self
                .entries
                .iter()
                .filter_map(|entry| match entry {
                    Entry::Tool { id, .. } => Some(id.as_str()),
                    _ => None,
                })
                .collect();
            self.details.retain(|id, _| ids.contains(id.as_str()));
        }
        self.conversation.status = self.status;
        self.conversation.permission = !self.approvals.is_empty() || !self.requests.is_empty();
        self.conversation.asked = std::mem::take(&mut self.asked);
        self.conversation.pages = self.pages.clamp(1, super::MAX_PAGES);
        self.conversation.tool = self.open_tool();
        self.screen()
    }

    fn message(&mut self, id: &str, delta: &str, final_batch: bool) -> Result<(), String> {
        let found = self
            .entries
            .iter_mut()
            .rfind(|e| matches!(e,Entry::Message{id:k,..} if k==id));
        if let Some(Entry::Message {
            body,
            display,
            next,
            ..
        }) = found
        {
            if next.is_none() {
                return Err(tr("Missing or repeated message batch. Check Terminal.").into());
            }
            // Codex sends the complete item even after a late attachment.
            if final_batch {
                body.clear();
            }
            *display = None;
            body.push_str(delta);
            *next = if final_batch {
                None
            } else {
                next.map(|i| i + 1)
            };
        } else {
            let entry = self.new_message(id.into(), delta, (!final_batch).then_some(1));
            self.entries.push(entry);
        }
        Ok(())
    }

    // Only sources with stable call IDs can update in place. A log
    // opened mid-turn may start with a completion or a partial ACP update.
    fn tool(&mut self, key: &str, title: Option<&str>, status: Option<&str>) {
        if let Some(Entry::Tool { name, phase, .. }) =
            self.entries.iter_mut().rfind(|entry| entry.is_call(key))
        {
            if let Some(t) = title {
                t.clone_into(name);
            }
            if let Some(s) = status {
                s.clone_into(phase);
            }
        } else {
            self.entries.push(Entry::Tool {
                id: key.into(),
                name: title.unwrap_or_else(|| tr("Tool")).into(),
                phase: status.unwrap_or_else(|| tr("Status unknown")).into(),
            });
        }
    }

    // A stream can split CRLF between frames. Keep the original chunks for
    // reassembly. Search and copy must use the same text as the visible reply.
    fn reply_line(&self, line: &str) -> String {
        line.replace(['\0', '\r', '\u{2029}'], "�")
    }

    /// What can be searched here. Never substitute unfiltered text while an
    /// older batch is being folded or a display hook is pending.
    pub(super) fn held(&self) -> Held {
        let messages = self.entries.iter().enumerate().filter_map(|(i, entry)| {
            let (prompt, text) = match entry {
                Entry::User(n, text) => (Some(*n), text.clone().unwrap_or_default()),
                Entry::Message {
                    id, body, display, ..
                } if ![notice::ID, PLAN, ANSWERS]
                    .iter()
                    .any(|kind| id.starts_with(kind)) =>
                {
                    let text = match display {
                        Some(text) => text,
                        None if self.hooks.is_none() => body,
                        None => return None,
                    };
                    let lines: Vec<_> = text.lines().map(|line| self.reply_line(line)).collect();
                    (None, lines.join("\n"))
                }
                _ => return None,
            };
            Some(history::Message {
                prompt,
                text,
                time: self.times.get(&(self.first_entry + i)).copied(),
            })
        });
        Held {
            messages: messages.collect(),
            native: match self.source {
                Some(Source::Claude) => Some(history::Agent::Claude),
                Some(Source::Codex) => Some(history::Agent::Codex),
                Some(Source::OpenCode) => Some(history::Agent::OpenCode),
                Some(Source::Agy) => Some(history::Agent::Antigravity),
                _ => None,
            },
            session: self.session.clone().unwrap_or_default(),
            view: self.conversation.view,
            ..Held::default()
        }
    }

    /// The text of a message that the view shows only in part or on one line.
    pub(super) fn whole(&self, wanted: &Wanted) -> Option<String> {
        self.entries.iter().rev().find_map(|entry| {
            let text = match (wanted, entry) {
                (
                    Wanted::Message(wanted),
                    Entry::Message {
                        serial,
                        body,
                        display,
                        ..
                    },
                ) if serial == wanted => match display {
                    None if self.hooks.is_some() => return None,
                    display => display.as_ref().unwrap_or(body),
                },
                (Wanted::Prompt { id, shown }, Entry::User(n, text))
                    if *id == format!("user-{n}")
                        && text.as_ref().is_none_or(|text| *shown == prompt_text(text)) =>
                {
                    // Nobody knows more of one that came without its text.
                    text.as_ref().unwrap_or(shown)
                }
                _ => return None,
            };
            let lines: Vec<_> = text.lines().map(|line| self.reply_line(line)).collect();
            Some(lines.join("\n"))
        })
    }

    // Events carry no time of their own. A replay cannot tell when it was.
    fn note_times(&mut self) {
        let end = self.first_entry + self.entries.len();
        if !self.initial {
            let now = jiff::Timestamp::now();
            let first = self.timed.max(self.first_entry);
            for i in first..end {
                self.times.entry(i).or_insert(now);
            }
        }
        self.timed = end;
    }

    /// Consecutive work forms one piece. Every other entry stands alone. The
    /// answers to a question repeat it, so they replace the call. So does the
    /// message that a call stands for.
    fn pieces(&mut self) -> Vec<std::ops::Range<usize>> {
        let mut pieces: Vec<std::ops::Range<usize>> = Vec::new();
        self.conversation.messages = self.discarded_messages;
        let mut before = false;
        for (i, entry) in self.entries.iter().enumerate() {
            let work = self.is_work(entry);
            if before
                && matches!(entry, Entry::Message { id, .. }
                    if id.starts_with(ANSWERS) || id.starts_with(SAID))
                && let Some(mut piece) = pieces.pop()
            {
                piece.end -= 1;
                pieces.extend((!piece.is_empty()).then_some(piece));
            }
            self.conversation.messages += usize::from(self.is_message(entry));
            match pieces.last_mut() {
                Some(piece) if work && before => piece.end = i + 1,
                _ => pieces.push(i..i + 1),
            }
            before = work;
        }
        pieces
    }

    /// Claude Code runs no hook for a declined or interrupted call. Only the
    /// result in its transcript says so.
    fn call_state(&self, entry: &Entry) -> Option<ActivityState> {
        let Entry::Tool { id, name, phase } = entry else {
            return None;
        };
        Some(
            if self.details.get(id).is_some_and(|detail| detail.failed) {
                ActivityState::Failed
            } else {
                adapters::activity(self.source.or(self.expected), name, phase).0
            },
        )
    }

    /// Calls can run in parallel. The newest open one since the last text counts.
    fn open_tool(&self) -> Option<calls::Kind> {
        self.entries
            .iter()
            .rev()
            .map_while(|entry| match entry {
                Entry::Tool { id, name, .. } => Some((entry, id, name)),
                _ => None,
            })
            .find(|(entry, ..)| self.call_state(entry).is_some_and(is_open))
            .map(|(_, id, name)| calls::kind(name, self.details.get(id)))
    }

    fn work_line(&self, entry: &Entry) -> String {
        match entry {
            Entry::Tool { id, name, phase } => {
                let title = adapters::activity(self.source.or(self.expected), name, phase).1;
                if [adapters::ASKED, adapters::SETTLED].contains(&phase.as_str()) {
                    return calls::line(&format!("{} · {title}", tr("Agent")), None, false);
                }
                let failed = self.call_state(entry) == Some(ActivityState::Failed);
                calls::line(title, self.details.get(id), failed)
            }
            Entry::Message { body, display, .. } => {
                calls::clip(display.as_ref().unwrap_or(body), calls::LINE)
            }
            Entry::User(..) => String::new(),
        }
    }

    /// Add one line that says what the agent is doing, or did, and list the
    /// calls below it.
    fn work(&mut self, piece: std::ops::Range<usize>, screen: &mut Screen) {
        let source = self.source.or(self.expected);
        let entries = &self.entries[piece.clone()];
        let mut totals = calls::Totals::default();
        let mut waiting = false;
        let mut open = false;
        // The last thing worth a title, without settled requests of subagents.
        let mut last = None;
        let mut only = entries.last();
        for entry in entries {
            let state = self.call_state(entry);
            waiting |= state == Some(ActivityState::Attention);
            open |= state.is_some_and(is_open);
            match entry {
                Entry::Tool { phase, .. } if phase == adapters::SETTLED => continue,
                Entry::Tool { phase, .. } if phase == adapters::ASKED => {}
                Entry::Tool { id, name, .. } => {
                    let failed = state == Some(ActivityState::Failed);
                    totals.add(name, self.details.get(id), failed);
                    only = Some(entry);
                }
                _ => {}
            }
            last = Some(entry);
        }
        // Claude reads a message that waits only after the call.
        let waits = open
            && source == Some(Source::Claude)
            && self.first_entry + piece.start >= self.turn_from
            && (self.entries[piece.end..].iter()).all(|entry| matches!(entry, Entry::User(..)));
        let ends = piece.end == self.entries.len() || waits;
        let live = last.filter(|_| ends && !self.conversation.idle);
        let state = if (waiting || live.is_some()) && self.conversation.permission {
            ActivityState::Attention
        } else if live.is_some() {
            ActivityState::Running
        } else if totals.failed + totals.declined > 0 {
            ActivityState::Failed
        } else if open || totals.lost > 0 {
            ActivityState::Unknown
        } else {
            ActivityState::Finished
        };
        let title = if let Some(last) = live {
            // Calls can run in parallel. One that finished says nothing about
            // now, unless it is all there is since the last progress update.
            let now = entries
                .iter()
                .rev()
                .take_while(|entry| matches!(entry, Entry::Tool { .. }))
                .find(|entry| self.call_state(entry).is_some_and(is_open))
                .unwrap_or(last);
            let mut text = match now {
                Entry::Tool { id, name, phase } => calls::doing(
                    adapters::activity(source, name, phase).1,
                    self.details.get(id),
                ),
                update => self.work_line(update),
            };
            if !text.ends_with(['.', '…', '。', '!', '?']) {
                text.push('…');
            }
            text
        } else if totals.calls > 1 {
            totals.title()
        } else {
            only.map(|entry| self.work_line(entry)).unwrap_or_default()
        };
        let title = calls::clip(&title, 119);
        let start = screen.blocks.len();
        // trim() bounds the number of entries.
        for entry in entries {
            let state = self.call_state(entry);
            let failed = state == Some(ActivityState::Failed);
            if let Entry::Tool { id, name, .. } = entry
                && adapters::edits(source, name)
                // Only a call that succeeded changed anything.
                && state == Some(ActivityState::Finished)
                && !self.details.get(id).is_some_and(|detail| detail.lost)
                && !id.is_empty()
            {
                self.edits.insert(screen.blocks.len(), id.clone());
            }
            screen.blocks.push(super::Block {
                style: if failed { "removed" } else { "code" }.into(),
                text: self.work_line(entry),
                links: Vec::new(),
            });
        }
        let first = if piece.start == 0 {
            self.first_run
        } else {
            self.first_entry + piece.start
        };
        let id = format!("{}{first}", calls::ID);
        let pictures = self.entries[piece].iter().filter_map(|entry| match entry {
            Entry::Tool { id, .. } => self.pictures.get(id),
            _ => None,
        });
        let pictures: Vec<_> = pictures
            .flat_map(|p| p.iter().cloned())
            .take(MOST)
            .collect();
        if !pictures.is_empty() {
            self.shown.insert(id.clone(), pictures.into());
        }
        screen.sections.push(Section {
            id,
            title: if title.is_empty() {
                tr("Tool event").into()
            } else {
                title
            },
            kind: SectionKind::Activity { state },
            start,
            count: screen.blocks.len() - start,
        });
    }

    /// Also notes what has no place in it.
    fn screen(&mut self) -> Result<Screen, String> {
        let pages = self.conversation.pages;
        let (max_rows, max_bytes) = (MAX_BLOCKS * pages, MAX_TEXT * pages);
        // A running native Claude turn can take another explicit message
        // through its own input box. Never enable a pending approval.
        let claude = self.expected == Some(Source::Claude)
            && self.source == Some(Source::Claude)
            && (self.conversation.prompts > 0 || self.began.is_some());
        // Codex adds a message to the running turn, or queues it by itself. Just
        // before a turn, its first message would get the number of this one.
        let codex = self.source == Some(Source::Codex)
            && self.turn.is_some()
            && !self.ended
            && self.status != "Check Terminal";
        // OpenCode queues in every turn. Its other states are not idle.
        let live = self.live.as_ref();
        let opencode = self.expected == Some(Source::OpenCode) && live.is_some_and(|l| l.running);
        let can_queue = claude || codex || opencode;
        let mut screen = Screen {
            readonly: self.conversation.permission
                || live.is_some_and(|live| live.readonly)
                || !(self.conversation.idle || can_queue),
            ..Screen::default()
        };
        // Keep the most recent complete messages in the virtual list. Never
        // discard the active assistant's last lines when an answer is long.
        self.edits.clear();
        self.shown.clear();
        let pieces = self.pieces();
        let mut first = 0;
        let mut room = None;
        let mut rows = 0;
        let mut bytes = 0;
        for (i, piece) in pieces.iter().enumerate().rev() {
            let entry = &self.entries[piece.start];
            let work = self.is_work(entry);
            let (n, len) = match entry {
                _ if work => (1, 120),
                Entry::Message { body, display, .. } => {
                    let view = display.as_ref().unwrap_or(body);
                    (Height::of(view), view.len())
                }
                Entry::Tool { id, name, phase } => {
                    let line = self.details.get(id).map_or(0, |detail| detail.line().len());
                    (1, name.len() + line + phase.len() + 16)
                }
                // A longer prompt is cut below, with a mark.
                Entry::User(_, text) => {
                    let len = text.as_ref().map_or(32, String::len);
                    (1, len.min(MAX_TEXT + 1))
                }
            };
            if rows + n > max_rows || bytes + len > max_bytes {
                // Show the end of a long reply in the space that is left.
                if matches!(entry, Entry::Message { .. }) && !work && rows < max_rows {
                    room = Some((max_rows - rows, max_bytes - bytes));
                }
                first = if room.is_some() || i + 1 == pieces.len() {
                    i
                } else {
                    i + 1
                };
                break;
            }
            rows += n;
            bytes += len;
        }
        let above = first > 0 || room.is_some();
        let mut hidden = 0;
        let mut partial = None;
        let pieces = &pieces[first..];
        for piece in pieces {
            let entry = &self.entries[piece.start];
            if self.is_work(entry) {
                self.work(piece.clone(), &mut screen);
                continue;
            }
            let i = self.first_entry + piece.start;
            match entry {
                Entry::User(n, text) => {
                    let id = format!("user-{n}");
                    if let Some(pictures) = self.pictures.get(&id) {
                        self.shown.insert(id, pictures.clone());
                    }
                    let start = screen.blocks.len();
                    let missing = NO_TEXT[usize::from(self.live.is_none())];
                    let full = text.as_deref().unwrap_or_else(|| tr(missing));
                    let text = prompt_text(full);
                    let lines = text.split('\n').map(|line| paragraph(line.into(), "body"));
                    screen.blocks.extend(lines);
                    screen.sections.push(Section {
                        id: format!("user-{n}"),
                        title: if self.script.unsent(*n) {
                            not_sent()
                        } else {
                            "You".into()
                        },
                        kind: SectionKind::Card,
                        start,
                        count: screen.blocks.len() - start,
                    });
                }
                Entry::Message {
                    serial,
                    id,
                    body,
                    display,
                    ..
                } if !body.is_empty() => {
                    let kind = [notice::ID, PLAN, ANSWERS]
                        .into_iter()
                        .find(|kind| id.starts_with(kind))
                        .unwrap_or("message-");
                    let body = display.as_ref().unwrap_or(body);
                    let output = id.starts_with(notice::OUTPUT);
                    let kind = if output { notice::OUTPUT } else { kind };
                    let title = if id.starts_with(notice::STATUS) || output && !body.contains('\n')
                    {
                        Some(body.clone())
                    } else if kind == notice::ID {
                        notice::title(body)
                    } else {
                        None
                    };
                    // One invisible control in a title would reject the document.
                    let title = title
                        .map(|title| calls::clip(&title, 119))
                        .filter(|title| !title.is_empty());
                    let plan = kind == PLAN;
                    let answers = kind == ANSWERS;
                    let reply = kind == "message-";
                    let start = room.take().map_or(0, |(rows, bytes)| {
                        let start = body.ceil_char_boundary(body.len().saturating_sub(bytes));
                        let tail = &body[start..];
                        let mut height = Height::default();
                        let shown = tail.split_inclusive('\n').rev().take_while(|line| {
                            height.add(line);
                            height.rows() <= rows
                        });
                        let start = start + tail.len() - shown.map(str::len).sum::<usize>();
                        // The next page returns whole lines, so part of one would
                        // lose its place. Only a last line can stay without its start.
                        match body[start..].find('\n') {
                            Some(end)
                                if !body[..start].is_empty()
                                    && !body[..start].ends_with('\n')
                                    && start + end + 1 < body.len() =>
                            {
                                start + end + 1
                            }
                            _ => start,
                        }
                    });
                    if start > 0 && start < body.len() {
                        partial = Some(*serial);
                        hidden = body[..start].matches('\n').count();
                    }
                    // Mark the rest of a fence that opened above the cut.
                    let carried = super::rich::carried(body, start);
                    let body = &body[start..];
                    if body.is_empty() {
                        continue;
                    }
                    let start = screen.blocks.len();
                    for (n, line) in body.lines().enumerate() {
                        if n >= 2 * max_rows {
                            return Err(tr(
                                "Too many lines. Continue in Terminal or attach a shorter log.",
                            )
                            .into());
                        }
                        let style = if n < carried || output {
                            "code"
                        } else if answers {
                            // The words of a dialog are not Markdown.
                            "accent"
                        } else {
                            "body"
                        };
                        screen.blocks.push(paragraph(self.reply_line(line), style));
                    }
                    if let Some(pictures) = self.pictures.get(id) {
                        self.shown.insert(format!("{kind}{i}"), pictures.clone());
                    }
                    screen.sections.push(Section {
                        id: format!("{kind}{i}"),
                        title: title.unwrap_or_else(|| {
                            tr(if kind == notice::ID && notice::internal(body) {
                                "Message"
                            } else if plan {
                                "Plan"
                            } else if answers {
                                "Your answers"
                            } else if output {
                                "Command output"
                            } else if !reply {
                                "Summary"
                            } else if self.source == Some(Source::Acp) {
                                "Agent stream"
                            } else {
                                "Assistant"
                            })
                            .into()
                        }),
                        kind: SectionKind::Card,
                        start,
                        count: screen.blocks.len() - start,
                    });
                }
                Entry::Tool { id, name, phase } => {
                    let (state, title) = adapters::activity(self.source, name, phase);
                    let line = self.details.get(id).map_or("", calls::Detail::line);
                    let (title, text) = if line.is_empty() {
                        (title.to_owned(), format!("{name}   ·   {phase}"))
                    } else {
                        (
                            calls::clip(&format!("{title} · {line}"), 119),
                            format!("{name}   ·   {line}   ·   {phase}"),
                        )
                    };
                    screen.sections.push(Section {
                        id: format!("tool-{i}"),
                        title,
                        kind: SectionKind::Activity { state },
                        start: screen.blocks.len(),
                        count: 1,
                    });
                    screen.blocks.push(paragraph(text, "code"));
                }
                _ => {}
            }
        }
        super::limit_links(&mut screen, pages);
        self.conversation.cut = self.first_entry > self.start || above;
        self.conversation.more = above && pages < super::MAX_PAGES;
        self.conversation.hidden = hidden;
        self.conversation.partial = partial;
        Ok(screen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn replies(reader: &EventLog) -> Vec<String> {
        let messages = reader.held().messages;
        let replies = messages.iter().filter(|m| m.prompt.is_none());
        replies
            .flat_map(|m| m.text.lines().map(str::to_owned))
            .collect()
    }

    #[test]
    fn a_whole_message_is_there_when_the_view_cuts_it() {
        let mut log = EventLog::default();
        log.entries.push(Entry::User(0, Some("a\nb".into())));
        let prompt = |id: &str, shown: &str| Wanted::Prompt {
            id: id.into(),
            shown: shown.into(),
        };
        log.render().unwrap();
        assert_eq!(log.conversation.partial, None);
        assert_eq!(log.whole(&prompt("user-0", "a\nb")).unwrap(), "a\nb");
        // A replay can give the number to another prompt.
        assert_eq!(log.whole(&prompt("user-0", "a")), None);
        assert_eq!(log.whole(&prompt("user-1", "a\nb")), None);
        log.entries.push(Entry::User(1, None));
        let unknown = log.whole(&prompt("user-1", "Sent from terminal"));
        assert_eq!(unknown.unwrap(), "Sent from terminal");

        let lines: Vec<_> = (0..2100).map(|n| format!("**line** {n}")).collect();
        let reply = lines.join("\n");
        log.message("reply", &reply, true).unwrap();
        log.pages = super::super::MAX_PAGES;
        let screen = log.render().unwrap();
        assert!(screen.sections[0].count < 2100 && !log.conversation.more);
        let cut = Wanted::Message(log.conversation.partial.unwrap());
        // Entries that move and a message with the same ID change nothing.
        let other = log.new_message("reply".into(), &reply.replace("line", "row"), None);
        log.insert(0, other);
        assert_eq!(log.whole(&cut).unwrap(), reply);
        log.resume(&json!({"prompts": 0})).unwrap();
        log.message("reply", "Another one", true).unwrap();
        assert_eq!(log.whole(&cut), None);

        // One line without an end is cut too.
        let line = "字".repeat(MAX_TEXT);
        log.message("line", &line, true).unwrap();
        log.pages = 1;
        log.render().unwrap();
        let cut = Wanted::Message(log.conversation.partial.unwrap());
        assert_eq!(log.whole(&cut).unwrap(), line);
        // Older messages above a whole one do not make it a part.
        log.message("short", "Done", true).unwrap();
        log.message("full", &"x\n".repeat(199), true).unwrap();
        log.render().unwrap();
        assert!(log.conversation.cut);
        assert_eq!(log.conversation.partial, None);
    }

    fn activity(state: ActivityState) -> SectionKind {
        SectionKind::Activity { state }
    }

    #[test]
    fn chat_reading_counts_a_stream_once_across_history_trimming() {
        let mut log = EventLog::default();
        log.entries.push(Entry::User(0, Some("Hello".into())));
        log.message("reply", "Hi", false).unwrap();
        log.render().unwrap();
        assert_eq!(log.conversation.messages, 2);
        log.discard(1);
        log.message("reply", " there", false).unwrap();
        log.tool("call", Some("Read"), None);
        log.render().unwrap();
        assert_eq!(log.conversation.messages, 2);
        log.message("second", "Done", true).unwrap();
        log.render().unwrap();
        assert_eq!(log.conversation.messages, 3);
    }

    #[test]
    fn recorded_cli_approvals_block_input_and_keep_rejection_visible_on_reload() {
        use crate::overview::State;
        for (h, sample) in crate::chat::CAPTURES {
            let sample: Value = serde_json::from_str(sample).unwrap();
            let records = sample["events"].as_array().unwrap();
            let mut reader = EventLog::default();
            reader.expect(h.into());
            let mut requests = 0;
            for record in records {
                let screen = reader.update(vec![record.clone()]).unwrap();
                if reader.conversation.asked {
                    requests += 1;
                    assert!(screen.readonly);
                    assert_eq!(reader.conversation.activity(), State::Approval);
                    assert!(!reader.render().unwrap().sections.is_empty());
                    assert!(!reader.conversation.asked);
                    assert!(reader.conversation.permission);
                }
            }
            assert_eq!(requests, 1, "{h:?}");
            assert_eq!(reader.conversation.prompts, 1, "{h:?}");
            assert_eq!(reader.conversation.activity(), State::Interrupted, "{h:?}");
            assert!(!reader.conversation.permission);
            let mut reopened = EventLog::default();
            reopened.expect(h.into());
            let snapshot = reopened.update(records.clone()).unwrap();
            let live = reader.render().unwrap();
            assert_eq!(reopened.conversation.activity(), State::Interrupted);
            assert_eq!(snapshot.readonly, live.readonly);
            assert_eq!(snapshot.blocks, live.blocks);
            assert_eq!(snapshot.sections, live.sections);
        }
    }

    #[test]
    fn large_turns_release_old_text_and_keep_latest_links_and_approval_state() {
        let mut reader = EventLog {
            ..Default::default()
        };
        reader.apply(Event::Permission { id: "1".into() }).unwrap();
        for n in 0..50 {
            reader.apply(Event::Submitted { text: None }).unwrap();
            reader
                .apply(Event::Message {
                    id: n.to_string(),
                    text: "x".repeat(256 * 1024),
                })
                .unwrap();
            assert!(
                reader
                    .entries
                    .iter()
                    .map(Entry::retained_bytes)
                    .sum::<usize>()
                    <= super::super::LIMIT + 260 * 1024
            );
        }
        reader.apply(Event::Submitted { text: None }).unwrap();
        reader
            .apply(Event::Message {
                id: "links".into(),
                text: "https://example.test/\n".repeat(120),
            })
            .unwrap();
        let screen = reader.render().unwrap();
        // The end of the previous answer fills the space above this turn.
        assert_eq!(screen.blocks.len(), 122);
        assert!(screen.readonly && reader.conversation.permission);
        assert!(!screen.blocks.last().unwrap().links.is_empty());
        super::super::validate(&screen, 1).unwrap();
    }

    #[test]
    fn a_prompt_from_a_transcript_keeps_its_lines() {
        let mut reader = EventLog::default();
        let text = "src/one.rs\r\n\rsrc/two.rs\nsrc/three.rs";
        let submitted = vec![Event::Submitted {
            text: Some(text.into()),
        }];
        let direct = super::super::Direct::Transcript(submitted, vec![]);
        let screen = reader.direct(direct).unwrap();
        super::super::validate(&screen, 1).unwrap();
        let lines: Vec<_> = screen.blocks.iter().map(|b| &*b.text).collect();
        assert_eq!(lines, ["src/one.rs", "", "src/two.rs", "src/three.rs"]);
        // Only a prompt can have more rows than a page.
        let text = Some("a\n".repeat(1000));
        let direct = super::super::Direct::Transcript(vec![Event::Submitted { text }], vec![]);
        let mut screen = reader.direct(direct).unwrap();
        super::super::validate(&screen, 1).unwrap();
        screen.sections.last_mut().unwrap().id = "message-0".into();
        assert!(super::super::validate(&screen, 1).is_err());
    }

    #[test]
    fn a_prompt_has_no_more_rows_than_the_longest_reply() {
        let most = MAX_BLOCKS * MAX_PAGES;
        let whole = "x\n".repeat(most - 1) + "x";
        assert_eq!(prompt_text(&whole), whole);
        assert_eq!(prompt_text(&"x\n".repeat(32767)), whole + " …");
    }

    #[test]
    fn an_oversized_prompt_is_cut_with_a_visible_mark() {
        for unit in ["x", "中"] {
            let mut reader = EventLog::default();
            let screen = reader
                .direct(super::super::Direct::Transcript(
                    vec![Event::Submitted {
                        text: Some(unit.repeat(70_000)),
                    }],
                    vec![],
                ))
                .unwrap();
            super::super::validate(&screen, 1).unwrap();
            let shown = screen.blocks[0].text.strip_suffix(" …").unwrap();
            assert_eq!(shown, unit.repeat(MAX_TEXT / unit.len()));
        }
    }

    #[test]
    fn the_output_of_a_command_keeps_its_columns() {
        let mut log = EventLog::default();
        for (id, text) in [("1", "# a\n  * b"), ("2", "Kept model as `Opus`")] {
            let id = format!("{}{id}", notice::OUTPUT);
            log.apply(Event::Message {
                id,
                text: text.into(),
            })
            .unwrap();
        }
        let screen = log.render().unwrap();
        let [grid, line] = &screen.sections[..] else {
            panic!("{:?}", screen.sections)
        };
        assert_eq!((grid.title.as_str(), grid.count), ("Command output", 2));
        assert!(screen.blocks[..2].iter().all(|block| block.style == "code"));
        assert_eq!(screen.blocks[1].text, "  * b");
        assert_eq!(
            (line.title.as_str(), line.count),
            ("Kept model as `Opus`", 1)
        );
    }

    #[test]
    fn controls_in_the_title_of_a_notice_do_not_stop_chat() {
        for (summary, title) in [
            ("Build \u{1b}[1m\u{202e}done", "Build [1mdone"),
            ("\u{202e}", "Message"),
        ] {
            let text = format!("<task-notification><summary>{summary}</summary>");
            let id = format!("{}1", notice::ID);
            let events = vec![Event::Message { id, text }];
            let screen = EventLog::default()
                .direct(super::super::Direct::Transcript(events, vec![]))
                .unwrap();
            super::super::validate(&screen, 1).unwrap();
            assert_eq!(screen.sections[0].title, title);
        }
    }

    #[test]
    fn cancelled_acp_turn_is_interrupted_and_accepts_a_new_draft() {
        let mut reader = EventLog {
            live: Some(Live::default()),
            ..Default::default()
        };
        let doc = reader
            .update(vec![
                json!({"event":"submitted"}),
                json!({"event":"finished","data":"cancelled"}),
            ])
            .unwrap();
        assert_eq!(reader.conversation.status, "Interrupted");
        assert_eq!(
            reader.conversation.activity(),
            crate::overview::State::Interrupted
        );
        assert!(!doc.readonly);
    }

    #[test]
    fn a_failed_acp_turn_stays_in_the_history() {
        let mut reader = EventLog {
            live: Some(Live::default()),
            ..Default::default()
        };
        let failed =
            json!({"event":"finished","data":"failed","error":"Rate limit reached. Wait."});
        let doc = reader
            .update(vec![json!({"event":"submitted"}), failed])
            .unwrap();
        assert_eq!(doc.sections[1].title, "Rate limit reached. Wait.");
        let state = reader.conversation;
        assert_eq!(state.activity(), crate::overview::State::Failed);
        assert!(state.idle && !doc.readonly);
        let issue = |reader: &EventLog| reader.live.as_ref().unwrap().issue.clone();
        assert_eq!(issue(&reader).unwrap(), "Rate limit reached. Wait.");
        let doc = reader
            .update(vec![
                json!({"event":"submitted"}),
                json!({"event":"finished","data":"end_turn"}),
            ])
            .unwrap();
        assert_eq!(issue(&reader), None);
        assert_eq!(doc.sections.len(), 3);
        assert_eq!(doc.sections[1].title, "Rate limit reached. Wait.");
    }

    #[test]
    fn acp_checkpoint_rebuilds_status_and_preserves_absolute_turn_number() {
        let mut reader = EventLog {
            live: Some(Live::default()),
            ..Default::default()
        };
        reader
            .live_event(super::super::acp::Event::Permission(7))
            .unwrap();
        reader
            .resume(&json!({"event":"checkpoint","prompts":700,"status":{"model":"local/tiny"}}))
            .unwrap();
        let doc = reader
            .update(vec![
                json!({"event":"submitted"}),
                json!({"event":"finished","data":"end_turn"}),
            ])
            .unwrap();
        assert_eq!(reader.conversation.prompts, 701);
        assert_eq!(doc.sections[0].id, "user-700");
        assert!(!doc.readonly);
        let live = reader.live.unwrap();
        assert_eq!(live.review, None);
        assert_eq!(live.metrics.unwrap().model.as_deref(), Some("local/tiny"));
    }

    #[test]
    fn loaded_acp_replies_are_searchable_without_starting_a_live_turn() {
        let mut reader = EventLog {
            live: Some(Live::default()),
            ..Default::default()
        };
        let screen = reader
            .update(vec![
                json!({"event":"text","data":{"id":"history-0","text":"Earlier response"}}),
                json!({"event":"ready"}),
            ])
            .unwrap();
        assert_eq!(screen.blocks.last().unwrap().text, "Earlier response");
        assert_eq!(replies(&reader), ["Earlier response"]);
        assert_eq!(reader.conversation.prompts, 0);
        assert!(reader.conversation.idle && !screen.readonly);
    }

    #[test]
    fn acp_reassembly_survives_split_lines_and_replaying_a_resolved_request() {
        let mut reader = EventLog {
            live: Some(Live::default()),
            ..Default::default()
        };
        use super::super::acp::Event::*;
        let frame = |e| serde_json::to_value(e).unwrap();
        let delta = |t: &str| {
            frame(Text {
                id: "".into(),
                text: t.into(),
            })
        };
        let partial = reader
            .update(vec![
                frame(Ready),
                frame(Status(super::super::acp::Status {
                    model: Some("example/test".into()),
                    ..Default::default()
                })),
                frame(Submitted),
                delta("line one\r"),
            ])
            .unwrap();
        assert_eq!(partial.blocks.last().unwrap().text, "line one�");
        assert_eq!(replies(&reader), ["line one�"]);
        let done = reader
            .update(vec![
                delta("\nline two"),
                frame(Permission(9)),
                frame(Resolved(9)),
                frame(Finished("end_turn".into())),
            ])
            .unwrap();
        assert_eq!(done.blocks[1].text, "line one");
        assert_eq!(done.blocks[2].text, "line two");
        assert_eq!(replies(&reader), ["line one", "line two"]);
        // A prompt from another tab has a number and no text.
        let held = reader.held();
        assert_eq!(held.messages[0].prompt, Some(0));
        assert_eq!(held.messages[0].text, "");
        assert!(held.native.is_none() && held.messages.iter().all(|m| m.time.is_some()));
        assert!(reader.conversation.idle && !reader.conversation.permission);
        let live = reader.live.as_ref().unwrap();
        assert!(live.review.is_none());
        assert_eq!(
            live.metrics.as_ref().unwrap().model.as_deref(),
            Some("example/test")
        );
        assert_eq!(reader.conversation.prompts, 1);
    }

    #[test]
    fn an_acp_agent_can_go_on_after_its_turn_without_looking_busy() {
        let text = |text: &str| json!({"event":"text","data":{"id":"m","text":text}});
        let tool = |status: &str| json!({"event":"tool","data":{"id":"a","title":"execute","status":status}});
        for (reason, status) in [("end_turn", "Ready"), ("cancelled", "Interrupted")] {
            let mut reader = EventLog {
                live: Some(Live::default()),
                ..Default::default()
            };
            let late = [text("Build "), text("done"), tool("in_progress")];
            for row in [
                json!({"event":"ready"}),
                json!({"event":"submitted"}),
                tool("pending"),
                text("Started"),
                json!({"event":"finished","data":reason}),
            ]
            .into_iter()
            .chain(late)
            {
                reader.update(vec![row]).unwrap();
            }
            assert_eq!(replies(&reader), ["Started", "Build done"]);
            assert_eq!(reader.conversation.status, status);
            assert!(reader.conversation.idle);
            assert!(!reader.live.as_ref().unwrap().running);
            // The next turn starts a paragraph of its own.
            reader.update(vec![text("More")]).unwrap();
            let next = vec![json!({"event":"submitted"}), text("Next")];
            let screen = reader.update(next).unwrap();
            assert_eq!(replies(&reader), ["Started", "Build done", "More", "Next"]);
            assert_eq!(reader.conversation.status, "Writing");
            assert!(screen.readonly);
        }
    }

    #[test]
    fn an_acp_agent_can_name_its_messages_like_ours() {
        for id in ["plan-1", "answers-1", "notice-status-1"] {
            let mut reader = EventLog {
                live: Some(Live::default()),
                ..Default::default()
            };
            let text = json!({"event":"text","data":{"id":id,"text":"A reply"}});
            let screen = reader.update(vec![text]).unwrap();
            assert!(screen.sections[0].id.starts_with("message-"), "{id}");
            assert_eq!(replies(&reader), ["A reply"], "{id}");
        }
    }

    #[test]
    fn an_acp_call_shows_its_line_and_old_records_still_work() {
        let mut reader = EventLog {
            live: Some(Live::default()),
            ..Default::default()
        };
        let tool = |data: Value| json!({"event":"tool","data":data});
        let screen = reader
            .update(vec![
                tool(json!({"id":"a","title":"execute","status":"pending"})),
                tool(json!({"id":"b","title":null,"status":"completed","line":"x ".repeat(200)})),
            ])
            .unwrap();
        crate::worker::validate(&screen, 1).unwrap();
        assert_eq!(screen.sections[0].title, "execute");
        assert_eq!(screen.blocks[0].text, "execute   ·   pending");
        assert_eq!(screen.sections[1].title.chars().count(), 119);
        let screen = reader
            .update(vec![
                tool(json!({"id":"a","title":null,"status":"in_progress","line":"make\n\u{202e}test"})),
                tool(json!({"id":"a","title":null,"status":"completed"})),
            ])
            .unwrap();
        assert_eq!(screen.sections[0].title, "execute · make test");
        assert_eq!(
            screen.blocks[0].text,
            "execute   ·   make test   ·   completed"
        );
        assert_eq!(screen.sections[0].kind, activity(ActivityState::Finished));
    }

    #[test]
    fn an_acp_call_id_can_come_back_in_another_turn() {
        let tool = |data: Value| json!({"event":"tool","data":data});
        let lines = |started: bool| {
            let mut reader = EventLog {
                live: Some(Live::default()),
                ..Default::default()
            };
            let start = |id: &str, line: &str| {
                let mut data = json!({"id":id,"title":"execute","status":"pending","line":line});
                if started {
                    data["started"] = true.into();
                }
                tool(data)
            };
            let done = |id: &str| tool(json!({"id":id,"title":null,"status":"completed"}));
            let screen = reader
                .update(vec![
                    json!({"event":"submitted"}),
                    start("background", "serve"),
                    json!({"event":"finished","data":"end_turn"}),
                    start("a", "one"),
                    json!({"event":"submitted"}),
                    start("a", "two"),
                    done("a"),
                    // This one began in the turn before.
                    done("background"),
                ])
                .unwrap();
            let calls = screen.blocks.into_iter().map(|block| block.text);
            calls
                .filter(|text| text.starts_with("execute"))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            lines(true),
            [
                "execute   ·   serve   ·   completed",
                "execute   ·   one   ·   pending",
                "execute   ·   two   ·   completed",
            ]
        );
        // Records of an older helper look as before.
        assert_eq!(
            lines(false),
            [
                "execute   ·   serve   ·   completed",
                "execute   ·   two   ·   completed",
            ]
        );
    }

    #[test]
    fn claude_chat_keeps_call_ids_even_when_edit_labels_match() {
        let mut reader = EventLog::default();
        reader.expect(Source::Claude);
        let events = ["Edit", "Read", "Edit", "MultiEdit", "Write"]
            .into_iter()
            .enumerate()
            .map(|(i, name)| Event::Tool {
                id: format!("call-{i}"),
                name: name.into(),
                phase: "PostToolUse".into(),
            })
            .collect();
        let doc = reader
            .direct(super::super::Direct::Transcript(events, vec![]))
            .unwrap();
        assert_eq!(doc.blocks[0].text, doc.blocks[2].text);
        assert_eq!(reader.edits.len(), 4);
        for i in [0, 2, 3, 4] {
            assert_eq!(reader.edits[&i], format!("call-{i}"));
        }
    }

    #[test]
    fn an_edit_of_each_program_can_show_its_changes() {
        for (source, edit, other, [start, end, failed]) in [
            (
                Source::Claude,
                "Write",
                "Bash",
                ["PreToolUse", "PostToolUse", "PostToolUseFailure"],
            ),
            (
                Source::Codex,
                "fileChange",
                "commandExecution",
                ["Started", "Finished", "Failed"],
            ),
            (
                Source::OpenCode,
                "edit",
                "shell",
                ["pending", "completed", "failed"],
            ),
            (
                Source::Agy,
                "write_file",
                "run_command",
                ["PreToolUse", "PostToolUse", "PostToolUseFailure"],
            ),
        ] {
            let mut reader = EventLog::default();
            reader.expect(source);
            let mut all = |phase: &str, details| {
                let events = [other, edit].map(|name| Event::Tool {
                    id: format!("id-{name}"),
                    name: name.into(),
                    phase: phase.into(),
                });
                let events = super::super::Direct::Transcript(events.into(), details);
                reader.direct(events).unwrap();
                std::mem::take(&mut reader.edits)
            };
            // Nothing changed before the end of the call, or if it failed.
            assert!(all(start, vec![]).is_empty());
            assert!(all(failed, vec![]).is_empty());
            assert_eq!(all(end, vec![]), [(1, format!("id-{edit}"))].into());
            let lost = vec![(format!("id-{edit}"), calls::Detail::lost())];
            assert!(all(end, lost).is_empty());
        }
    }

    #[test]
    fn a_steering_message_after_much_work_has_the_next_number() {
        let mut reader = EventLog::default();
        let row = |event: &str, item: &str, id: String| json!({"event":event,"threadId":"s","turnId":"1","item":item,"itemId":id});
        let mut rows = vec![row("turn/started", "", "".into())];
        rows.push(row("item/completed", "userMessage", "first".into()));
        let work = |n: usize| row("item/completed", "commandExecution", n.to_string());
        rows.extend((0..MAX_ENTRIES + 100).map(work));
        rows.push(row("item/completed", "userMessage", "second".into()));
        reader.consume(rows).unwrap();
        assert!(matches!(reader.entries.last(), Some(Entry::User(1, _))));
        assert_eq!(reader.conversation.prompts, 2);
    }

    #[test]
    fn a_message_to_codex_gets_the_text_of_its_own_item() {
        let row = |id: &str, turn: &str| {
            json!({"event":"item/completed","item":"userMessage","threadId":"s",
                "turnId":turn,"itemId":id})
        };
        let text = |id: &str, text: &str| (calls::prompt(id), calls::Detail::written(text.into()));
        let shown = |reader: &mut EventLog| {
            let doc = reader.render().unwrap();
            doc.blocks.into_iter().map(|b| b.text).collect::<Vec<_>>()
        };
        let unknown = tr("Sent from terminal");
        let mut reader = EventLog::default();
        let mut automatic = row("auto", "1");
        automatic["automatic"] = true.into();
        // The second steers the first turn.
        let rows = vec![row("a", "1"), automatic, row("b", "1"), row("c", "2")];
        reader.consume(rows).unwrap();
        assert_eq!(shown(&mut reader), [unknown; 3]);
        // Two rows can be there before their events.
        let texts = [
            ("auto", "Hidden"),
            ("c", "same"),
            ("d", "same"),
            ("e", "last"),
        ];
        reader.describe(texts.map(|(id, words)| text(id, words)).into());
        reader.consume(vec![row("d", "2"), row("e", "2")]).unwrap();
        let known = [unknown, unknown, "same", "same", "last"];
        assert_eq!(shown(&mut reader), known);
        // The journal keeps its last turn.
        reader
            .resume(&json!({"event":"checkpoint","prompts":2}))
            .unwrap();
        let rows = vec![row("c", "2"), row("d", "2"), row("f", "2")];
        reader.consume(rows).unwrap();
        assert_eq!(shown(&mut reader), ["same", "same", unknown]);
    }

    #[test]
    fn a_plan_stays_after_the_journal_rolls() {
        let row = json!({"event":"tool","session_id":"s","phase":"PermissionRequest",
            "name":"ExitPlanMode","id":"p"});
        let mut reader = EventLog::default();
        reader.expect(Source::Claude);
        reader.consume(vec![row.clone()]).unwrap();
        let mut plan = calls::Detail::default();
        plan.plan = "Step one".into();
        reader.describe(vec![("p".into(), plan)]);
        let plans = |reader: &mut EventLog| {
            let screen = reader.render().unwrap();
            let blocks = screen.blocks.iter();
            blocks.filter(|b| b.text.contains("Step one")).count()
        };
        assert_eq!(plans(&mut reader), 1);
        reader
            .resume(&json!({"event":"checkpoint","prompts":0}))
            .unwrap();
        reader.update(vec![row]).unwrap();
        assert_eq!(plans(&mut reader), 1);
        reader.update(vec![]).unwrap();
        assert_eq!(plans(&mut reader), 1);
    }

    #[test]
    fn answers_follow_their_question_without_markdown() {
        let row = json!({"event":"tool","session_id":"s","phase":"PermissionRequest",
            "name":"AskUserQuestion","id":"q"});
        let mut reader = EventLog::default();
        reader.expect(Source::Claude);
        reader.consume(vec![row]).unwrap();
        // A canceled question has no answers and keeps its line.
        let mut canceled = calls::Detail::acp("Which color?");
        canceled.failed = true;
        reader.describe(vec![("q".into(), canceled)]);
        reader.conversation.idle = true;
        let title = reader.render().unwrap().sections[0].title.clone();
        assert!(title.starts_with("Question · Which color?"), "{title}");
        let mut answers = calls::Detail::default();
        answers.answers = "Which *color*?\n→ Dark".into();
        reader.describe(vec![("q".into(), answers)]);
        for _ in 0..2 {
            let screen = reader.render().unwrap();
            let [section] = &screen.sections[..] else {
                panic!("{:?}", screen.sections);
            };
            assert!(section.id.starts_with(ANSWERS));
            assert_eq!((section.title.as_str(), section.count), ("Your answers", 2));
            let blocks = &screen.blocks[section.start..];
            assert!(blocks.iter().all(|b| b.style == "accent"));
            assert_eq!(blocks[0].text, "Which *color*?");
        }
    }

    #[test]
    fn answers_to_codex_follow_their_question() {
        let row = |event: &str| {
            json!({"event":event,"threadId":"t","turnId":"1","requestId":"r",
            "item":"question","itemId":"q"})
        };
        let mut reader = EventLog::default();
        reader.expect(Source::Codex);
        let ask = row("item/permissions/requestApproval");
        reader
            .update(vec![row("turn/started"), ask.clone(), ask])
            .unwrap();
        let mut answered = row("serverRequest/resolved");
        answered.as_object_mut().unwrap().remove("itemId");
        let screen = reader.update(vec![answered]).unwrap();
        let title = screen.sections.last().unwrap().title.clone();
        assert!(title.starts_with(tr("Question")), "{title}");
        assert!(
            !reader
                .entries
                .iter()
                .any(|entry| reader.call_state(entry).is_some_and(is_open))
        );
        let questions = json!([{"id":"a","question":"Which?"}]);
        let answers = json!({"a":{"answers":["Blue"]}});
        reader.describe(vec![(
            "q".into(),
            calls::codex_answers(&questions, &answers),
        )]);
        let screen = reader.render().unwrap();
        let section = screen.sections.last().unwrap();
        assert!(section.id.starts_with(ANSWERS));
        assert_eq!(screen.blocks.last().unwrap().text, "→ Blue");
    }

    #[test]
    fn a_pasted_notice_confirms_only_its_own_draft() {
        let mut reader = EventLog::default();
        let row = json!({"event":"submitted","session_id":"s","notice":"Done"});
        reader.consume(vec![row]).unwrap();
        let state = reader.conversation;
        assert_eq!((state.prompts, state.notices), (0, 1));
        assert!(state.took("<task-notification>x</task-notification>", 0, 0));
        assert!(!state.took("<task-notification>x</task-notification>", 0, 1));
        assert!(!state.took("Continue", 0, 0));
    }

    #[test]
    fn late_codex_attachment_accepts_a_completed_first_turn() {
        let mut reader = EventLog {
            ..Default::default()
        };
        reader.expect(Source::Codex);
        let doc = reader
            .update(vec![
                json!({"event":"observer/ready","threadId":"t","status":"active"}),
                json!({"event":"turn/completed","threadId":"t","turnId":"x","status":"completed"}),
            ])
            .unwrap();
        assert!(!doc.readonly);
        assert_eq!(reader.conversation.prompts, 1);
    }

    #[test]
    fn chat_follows_codex_to_another_conversation() {
        let row = |thread: &str, event: &str| {
            json!({"event":event,"threadId":thread,"turnId":thread,"item":"userMessage",
                "itemId":thread,"status":"active"})
        };
        let mut reader = EventLog::default();
        reader.expect(Source::Codex);
        let ask = json!({"event":"item/fileChange/requestApproval","threadId":"one","requestId":1});
        let begin = ["observer/ready", "turn/started", "item/completed"];
        let mut rows: Vec<_> = begin.map(|event| row("one", event)).into();
        rows.push(ask);
        reader.update(rows).unwrap();
        let meant = reader.conversation.session;
        let screen = reader
            .update(vec![json!({"event":"observer/changed","threadId":"two"})])
            .unwrap();
        assert!(!screen.readonly && reader.conversation.idle);
        assert!(reader.conversation.left(meant));
        assert!(reader.approvals.is_empty() && reader.conversation.prompts == 1);
        reader
            .update(begin.map(|event| row("two", event)).into())
            .unwrap();
        // The number of a prompt sent earlier is never used again.
        assert_eq!(reader.conversation.prompts, 2);
        assert!(!reader.conversation.idle);
        // Nobody can tell which one is on screen, until a later event does.
        let end = reader.update(vec![json!({"event":"observer/changed"})]);
        assert!(end.is_err_and(|e| e.starts_with("Conversation changed")));
        let named = json!({"event":"observer/changed","threadId":"two"});
        assert!(reader.update(vec![named]).is_ok());
    }

    #[test]
    fn a_request_of_a_subagent_leaves_the_main_turn_of_codex_as_it_was() {
        // The conversation is shown again, so its turn is not in the log.
        for (status, over) in [("idle", true), ("systemError", true), ("active", false)] {
            let mut reader = EventLog::default();
            reader.expect(Source::Codex);
            let row = |event: &str, thread: &str| json!({"event":event,"threadId":thread,"turnId":thread,"requestId":"agent","status":status});
            let begin = row("turn/started", "other");
            let back = ["observer/changed", "observer/ready"].map(|event| row(event, "main"));
            reader.update([&[begin][..], &back].concat()).unwrap();
            assert_eq!(reader.conversation.idle, over, "{status}");
            let ask = row("item/permissions/requestApproval", "main");
            assert!(reader.update(vec![ask]).unwrap().readonly);
            let answered = row("serverRequest/resolved", "main");
            let screen = reader.update(vec![answered]).unwrap();
            assert_eq!((reader.conversation.idle, screen.readonly), (over, !over));
            let mut end = row("turn/completed", "main");
            end["status"] = "completed".into();
            reader.update(vec![end]).unwrap();
            assert!(reader.conversation.idle);
        }
    }

    #[test]
    fn a_late_codex_observer_does_not_end_a_running_turn() {
        let mut reader = EventLog::default();
        reader.expect(Source::Codex);
        let ready = json!({"event":"observer/ready","threadId":"t","status":"idle"});
        let turn = |event: &str, status: &str| json!({"event":event,"threadId":"t","turnId":"x","status":status});
        reader
            .update(vec![turn("turn/started", "inProgress"), ready.clone()])
            .unwrap();
        let working = crate::overview::State::Working;
        assert!(!reader.conversation.idle);
        assert_eq!(reader.conversation.activity(), working);
        reader
            .update(vec![turn("turn/completed", "failed")])
            .unwrap();
        let failed = crate::overview::State::Failed;
        for status in ["idle", "active", "systemError"] {
            let ready = json!({"event":"observer/ready","threadId":"t","status":status});
            reader.update(vec![ready]).unwrap();
            assert!(reader.conversation.idle, "{status}");
            assert_eq!(reader.conversation.activity(), failed, "{status}");
        }
    }

    fn batch(i: u64, text: &str, done: bool) -> Value {
        json!({"event":"message","session_id":"one","message_id":"m","index":i,"delta":text,"final":done})
    }

    #[test]
    fn chat_reassembles_concurrent_hook_writes_and_blocks_approval() {
        let mut reader = EventLog {
            ..Default::default()
        };
        let doc = reader
            .update(vec![
                json!({"event":"ready","session_id":"one"}),
                json!({"event":"submitted","session_id":"one"}),
                batch(1, "world", true),
            ])
            .unwrap();
        assert!(doc.readonly);
        assert_eq!(doc.blocks.len(), 1);
        let doc = reader
            .update(vec![
                batch(0, "Hello ", false),
                json!({"event":"hook","name":"Stop","session_id":"one"}),
            ])
            .unwrap();
        assert_eq!(doc.blocks[1].text, "Hello world");
        assert!(!doc.readonly);
        assert_eq!(reader.conversation.prompts, 1);
        let doc=reader.update(vec![json!({"event":"tool","phase":"PermissionRequest","name":"Bash","session_id":"one"})]).unwrap();
        assert!(doc.readonly && reader.conversation.permission);
        assert!(reader.update(vec![batch(0, "late", true)]).is_err());
    }
    #[test]
    fn late_claude_batch_completes_after_history_cleanup() {
        let mut reader = EventLog {
            ..Default::default()
        };
        let submit = json!({"event":"submitted","session_id":"one"});
        let stop = json!({"event":"hook","name":"Stop","session_id":"one"});
        let part = "a".repeat(600 * 1024);
        reader
            .consume(vec![
                submit.clone(),
                batch(0, &part, false),
                batch(1, &part, false),
                stop.clone(),
                submit,
            ])
            .unwrap();
        let reply = reader.update(vec![batch(2, " tail", true), stop]).unwrap();
        assert!(!reply.readonly);
        assert!(
            matches!(&reader.entries[1], Entry::Message {body, next: None, ..} if body.ends_with("a tail"))
        );
    }

    fn claude(event: &str, mut fields: Value) -> Value {
        fields["event"] = event.into();
        fields["session_id"] = "one".into();
        fields
    }

    #[test]
    fn lost_claude_batches_close_after_the_next_turn() {
        let submit = || claude("submitted", json!({}));
        let stop = || claude("hook", json!({"name":"Stop"}));
        // Lose a middle batch, or the final one after Esc.
        for lost in [
            vec![batch(0, "start", false), batch(2, "end", true), stop()],
            vec![batch(0, "start", false), claude("interrupt", json!({}))],
        ] {
            let mut reader = EventLog {
                ..Default::default()
            };
            reader.consume(vec![submit()]).unwrap();
            assert!(!reader.update(lost).unwrap().readonly);
            for n in 0..60 {
                let mut turn = vec![submit()];
                if n > 0 {
                    turn.push(batch(1, "late", false));
                }
                for phase in ["PreToolUse", "PostToolUse"].repeat(3) {
                    turn.push(claude("tool", json!({"phase":phase,"name":"Read"})));
                }
                let text = format!("answer {n}");
                turn.push(claude(
                    "message",
                    json!({"message_id":n.to_string(),"index":0,"delta":text,"final":true}),
                ));
                turn.push(stop());
                let doc = reader.update(turn).unwrap();
                assert_eq!(doc.blocks.last().unwrap().text, text);
                assert!(doc.blocks.iter().all(|block| !block.text.contains("late")));
                assert!(!doc.readonly, "turn {n}");
            }
            assert!(reader.waiting.is_empty() && reader.conversation.idle);
        }
    }

    #[test]
    fn a_missing_claude_batch_allows_sending_and_is_shown_when_it_arrives() {
        let mut reader = EventLog {
            ..Default::default()
        };
        let doc = reader
            .update(vec![
                claude("submitted", json!({})),
                batch(0, "start ", false),
                batch(2, " end", true),
                claude("hook", json!({"name":"Stop"})),
            ])
            .unwrap();
        assert!(!doc.readonly);
        assert_eq!(doc.blocks[1].text, "start ");
        let doc = reader.update(vec![batch(1, "middle", false)]).unwrap();
        assert!(!doc.readonly);
        assert_eq!(doc.blocks[1].text, "start middle end");
    }

    #[test]
    fn late_tool_results_do_not_reopen_a_stopped_claude_turn() {
        for phase in ["PostToolUse", "PostToolUseFailure", "PermissionDenied"] {
            let mut reader = EventLog::default();
            let doc = reader
                .update(vec![
                    claude("submitted", json!({})),
                    batch(0, "partial", false),
                    claude("hook", json!({"name":"Stop"})),
                    claude("tool", json!({"phase":phase,"name":"Read"})),
                    claude("hook", json!({"name":"PostToolBatch"})),
                ])
                .unwrap();
            assert!(!doc.readonly);
            assert_eq!(reader.conversation.status, "Stopped");
            let shown = if phase == "PostToolUse" {
                "Read"
            } else {
                "Read · Failed"
            };
            assert_eq!(doc.blocks.last().unwrap().text, shown);
            let started = claude("tool", json!({"phase":"PreToolUse","name":"Read"}));
            assert!(reader.update(vec![started]).unwrap().readonly);
        }
    }

    #[test]
    fn every_new_approval_request_is_reported_once() {
        let tool = |phase: &str| claude("tool", json!({"phase":phase,"name":"Bash"}));
        let request = || tool("PermissionRequest");
        let child = claude(
            "tool",
            json!({"phase":"PermissionRequest","name":"Bash","agent":"child"}),
        );
        let codex = |id: u64| json!({"event":"item/permissions/requestApproval","threadId":"t","requestId":id});
        for steps in [
            vec![
                (request(), true),
                (tool("PreToolUse"), false),
                (request(), true),
                (tool("PostToolUse"), false),
                (child, true),
            ],
            vec![(codex(1), true), (codex(1), false), (codex(2), true)],
        ] {
            let mut reader = EventLog {
                ..Default::default()
            };
            for (event, asked) in steps {
                let label = event.to_string();
                reader.update(vec![event]).unwrap();
                assert_eq!(reader.conversation.asked, asked, "{label}");
                assert!(reader.conversation.permission, "{label}");
            }
            reader.update(vec![]).unwrap();
            assert!(!reader.conversation.asked);
        }
    }

    #[test]
    fn one_long_turn_can_outgrow_an_incomplete_claude_message() {
        let mut reader = EventLog {
            ..Default::default()
        };
        let tool = claude("tool", json!({"phase":"PostToolUse","name":"Read"}));
        reader
            .consume(vec![
                claude("submitted", json!({})),
                batch(0, "start", false),
                batch(2, "end", true),
            ])
            .unwrap();
        reader.consume(vec![tool; MAX_ENTRIES + 1]).unwrap();
        let doc = reader
            .update(vec![
                batch(1, "late", false),
                claude("hook", json!({"name":"Stop"})),
            ])
            .unwrap();
        assert!(!doc.readonly);
        assert!(doc.blocks.iter().all(|block| !block.text.contains("late")));
    }

    #[test]
    fn a_checkpoint_keeps_old_claude_messages_closed() {
        let mut reader = EventLog::default();
        reader
            .resume(&json!({"event":"checkpoint","prompts":9,"closed":["m"]}))
            .unwrap();
        let next = json!({"message_id":"next","index":1,"delta":"world","final":true});
        let first = json!({"message_id":"next","index":0,"delta":"Hello ","final":false});
        let doc = reader
            .update(vec![
                claude("submitted", json!({})),
                batch(1, "late", true),
                batch(1, "late", true),
                claude("message", next),
                claude("message", first),
                claude("hook", json!({"name":"Stop"})),
            ])
            .unwrap();
        assert_eq!(doc.blocks.len(), 2);
        assert_eq!(doc.blocks[1].text, "Hello world");
        assert!(!doc.readonly);
    }

    #[test]
    fn claude_approvals_wait_for_the_matching_agent_batch() {
        let tool = |phase: &str, name: &str| claude("tool", json!({"phase":phase,"name":name}));
        let child =
            |phase: &str| claude("tool", json!({"phase":phase,"name":"Bash","agent":"child"}));
        let request = || tool("PermissionRequest", "Bash");
        let done = || tool("PostToolUse", "Bash");
        let stop = || claude("hook", json!({"name":"Stop"}));
        let batch = || claude("hook", json!({"name":"PostToolBatch"}));
        let child_batch = || claude("hook", json!({"name":"PostToolBatch","agent":"child"}));
        let ended = |agent: &str| claude("hook", json!({"name":"SubagentStop","agent":agent}));
        // Events, approval pending, parent idle, sections. A run of calls is one section.
        for (events, permission, idle, entries) in [
            (vec![request(), tool("PreToolUse", "Bash")], true, false, 1),
            (vec![request(), tool("PostToolUse", "Read")], true, false, 1),
            (vec![request(), request(), done()], true, false, 1),
            (vec![request(), request(), done(), done()], true, false, 1),
            (vec![request(), done(), batch()], false, false, 1),
            (vec![request(), child_batch()], true, false, 1),
            (vec![child("PermissionRequest"), batch()], true, false, 1),
            (
                vec![child("PermissionRequest"), stop(), child_batch()],
                false,
                true,
                1,
            ),
            (
                vec![request(), claude("submitted", json!({}))],
                false,
                false,
                2,
            ),
            (
                vec![request(), claude("interrupt", json!({}))],
                false,
                true,
                2,
            ),
            (vec![request(), stop()], false, true, 1),
            (vec![child("PermissionRequest"), done()], true, false, 1),
            (vec![child("PermissionRequest"), stop()], true, true, 1),
            (
                vec![child("PermissionRequest"), stop(), child("PostToolUse")],
                true,
                true,
                1,
            ),
            (vec![stop(), child("PostToolUse")], false, true, 0),
            (
                vec![child("PermissionRequest"), stop(), ended("child")],
                false,
                true,
                1,
            ),
            (
                vec![stop(), child("PermissionRequest"), ended("other")],
                true,
                true,
                1,
            ),
            (vec![request(), ended("child")], true, false, 1),
        ] {
            let mut reader = EventLog {
                ..Default::default()
            };
            let label = json!(events).to_string();
            let doc = reader.update(events).unwrap();
            assert_eq!(reader.conversation.permission, permission, "{label}");
            assert_eq!(reader.conversation.idle, idle, "{label}");
            assert_eq!(doc.readonly, permission || !idle, "{label}");
            assert_eq!(doc.sections.len(), entries, "{label}");
        }
    }

    #[test]
    fn a_run_of_claude_calls_takes_one_line_and_says_what_happens_now() {
        let row = |kind: &str, block: Value| {
            calls::claude(&json!({"type":kind,"message":{"content":[block]}}))
                .into_iter()
                .map(|(event, detail)| match event {
                    Event::Tool { id, .. } => (id, detail),
                    _ => unreachable!(),
                })
                .collect::<Vec<_>>()
        };
        let tool = |phase: &str, id: &str, name: &str| {
            claude("tool", json!({"phase":phase,"id":id,"name":name}))
        };
        let mut reader = EventLog::default();
        // What a call does can arrive before or after its hook.
        reader.describe(row(
            "assistant",
            json!({"type":"tool_use","id":"a","name":"Bash","input":{"description":"Run tests"}}),
        ));
        let doc = reader
            .update(vec![
                claude("submitted", json!({})),
                tool("PreToolUse", "a", "Bash"),
            ])
            .unwrap();
        assert_eq!(doc.sections[1].title, "Run tests…");
        assert_eq!(doc.sections[1].kind, activity(ActivityState::Running));
        let update =
            json!({"message_id":"summary-1","index":0,"delta":"Reading the result","final":true});
        let doc = reader
            .update(vec![
                tool("PostToolUseFailure", "a", "Bash"),
                claude("message", update),
            ])
            .unwrap();
        assert_eq!(doc.sections.len(), 2);
        assert_eq!(doc.sections[1].title, "Reading the result…");
        reader.describe(row(
            "user",
            json!({"type":"tool_result","tool_use_id":"a","is_error":true,"content":"Exit code 1"}),
        ));
        let doc = reader
            .update(vec![
                tool("PreToolUse", "b", "Read"),
                tool("PermissionRequest", "", "Read"),
            ])
            .unwrap();
        assert_eq!(doc.sections[1].kind, activity(ActivityState::Attention));
        let doc = reader
            .update(vec![
                tool("PostToolUse", "b", "Read"),
                claude("hook", json!({"name":"PostToolBatch"})),
                batch(0, "Done", true),
            ])
            .unwrap();
        assert_eq!(doc.sections.len(), 3);
        assert_eq!(
            doc.sections[1].title,
            "Ran 1 command, read 1 file, 1 failed"
        );
        assert_eq!(doc.sections[1].kind, activity(ActivityState::Failed));
        let lines: Vec<_> = doc.blocks[1..4].iter().map(|b| b.text.as_str()).collect();
        assert_eq!(
            lines,
            [
                "Bash · Run tests · Failed · Exit code 1",
                "Reading the result",
                "Read"
            ]
        );
        super::super::validate(&doc, 1).unwrap();
    }

    #[test]
    fn many_calls_leave_earlier_replies_on_screen() {
        let mut reader = EventLog::default();
        reader
            .consume(vec![batch(0, "Earlier reply", true)])
            .unwrap();
        let calls = (0..500).map(|n| {
            claude(
                "tool",
                json!({"phase":"PostToolUse","id":n.to_string(),"name":"Read"}),
            )
        });
        let doc = reader.update(calls.collect()).unwrap();
        assert_eq!(doc.blocks[0].text, "Earlier reply");
        assert_eq!(doc.sections[1].count, 500);
        super::super::validate(&doc, 1).unwrap();
        // A run keeps its identity when its first calls are dropped.
        let mut runs = std::collections::HashSet::new();
        for n in 500..MAX_ENTRIES + 300 {
            let id = n.to_string();
            let call = json!({"phase":"PostToolUse","id":id,"name":"Read"});
            let doc = reader.update(vec![claude("tool", call)]).unwrap();
            let run = doc.sections.last().unwrap();
            assert!(run.count <= MAX_ENTRIES);
            runs.insert(run.id.clone());
        }
        assert_eq!(runs.len(), 1);
        super::super::validate(&reader.render().unwrap(), 1).unwrap();
    }

    #[test]
    fn a_call_goes_on_while_a_message_waits() {
        let tool = |phase: &str| claude("tool", json!({"id":"a","name":"Bash","phase":phase}));
        let submit = || claude("submitted", json!({}));
        let state = |reader: &mut EventLog| {
            let doc = reader.render().unwrap();
            let work = |s: &Section| match s.kind {
                SectionKind::Activity { state } => Some(state),
                _ => None,
            };
            (doc.sections.iter().find_map(work).unwrap(), reader.status)
        };
        let mut reader = EventLog::default();
        reader.expect(Source::Claude);
        let rows = vec![submit(), tool("PreToolUse"), submit()];
        reader.consume(rows).unwrap();
        assert_eq!(state(&mut reader), (ActivityState::Running, "Tool event"));
        reader.consume(vec![tool("PostToolUse")]).unwrap();
        assert_eq!(state(&mut reader).0, ActivityState::Finished);
        // Nobody says that a call ended with its turn.
        let mut reader = EventLog::default();
        reader.expect(Source::Claude);
        let stop = claude("hook", json!({"name":"Stop"}));
        let rows = vec![submit(), tool("PreToolUse"), stop, submit()];
        reader.consume(rows).unwrap();
        assert_eq!(state(&mut reader), (ActivityState::Unknown, "Thinking"));
    }

    #[test]
    fn a_declined_call_without_a_failure_hook_is_marked_from_the_transcript() {
        let mut reader = EventLog::default();
        reader
            .consume(vec![
                claude("submitted", json!({})),
                claude("tool", json!({"phase":"PreToolUse","id":"a","name":"Bash"})),
            ])
            .unwrap();
        let row = json!({"type":"user","message":{"content":[
            {"type":"tool_result","tool_use_id":"a","is_error":true,"content":"Declined"}]}});
        let details = calls::claude(&row)
            .into_iter()
            .map(|(_, detail)| ("a".to_owned(), detail));
        reader.describe(details.collect());
        let doc = reader
            .update(vec![claude("hook", json!({"name":"Stop"}))])
            .unwrap();
        assert_eq!(doc.sections[1].title, "Bash · Failed · Declined");
        assert_eq!(doc.sections[1].kind, activity(ActivityState::Failed));
        assert_eq!(doc.blocks[1].style, "removed");
    }

    #[test]
    fn a_message_has_its_pictures_until_it_goes_away() {
        use crate::platform::transcript::read_log;
        use base64::prelude::*;
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("log.jsonl");
        let image = |byte: u8| {
            json!({"type":"image","source":{"type":"base64","media_type":"image/png",
                "data":BASE64_STANDARD.encode([byte; 3])}})
        };
        let text = |text: &str| json!({"type":"text","text":text});
        let rows = [
            json!({"type":"user","message":{"content":"No picture"}}),
            json!({"type":"user","imagePasteIds":[4,7],"message":{"content":[
                text("[Image #4] and [Image #7]\nsecond line"), image(4), image(7)]}}),
            json!({"type":"assistant","cwd":dir.path(),"message":{"content":[
                {"type":"tool_use","id":"a","name":"Read","input":{"file_path":"one.png"}}]}}),
            json!({"type":"assistant","cwd":dir.path(),"message":{"content":[
                {"type":"tool_use","id":"c","name":"Read","input":{"file_path":"gone.png"}},
                {"type":"tool_use","id":"b","name":"SendUserFile",
                 "input":{"caption":"Look","files":["one.png"]}}]}}),
            json!({"type":"attachment","attachment":{"type":"queued_command",
                "commandMode":"prompt","humanTurn":true,"origin":{"kind":"human"},
                "imagePasteIds":[9],"prompt":[image(9)]}}),
            json!({"type":"user","message":{"content":[
                {"type":"tool_result","tool_use_id":"a","content":[image(1)]},
                {"type":"tool_result","tool_use_id":"c","content":"ok"},
                {"type":"tool_result","tool_use_id":"b","content":"ok"}]}}),
            json!({"type":"assistant","message":{"content":[text("one\ntwo")]}}),
        ];
        std::fs::write(dir.path().join("one.png"), "x").unwrap();
        let mut file = std::fs::File::create(&log).unwrap();
        let mut reader = EventLog::default();
        reader.expect(Source::Claude);
        let (mut offset, mut screen) = (None, None);
        for part in rows.chunks(3) {
            for row in part {
                writeln!(file, "{row}").unwrap();
            }
            let (events, details, _) = read_log(&log, &mut offset).unwrap();
            let batch = super::super::Direct::Transcript(events, details);
            screen = Some(reader.direct(batch).unwrap());
        }
        let screen = screen.unwrap();
        super::super::validate(&screen, 1).unwrap();
        let ids: Vec<_> = screen.sections.iter().map(|s| s.id.as_str()).collect();
        let [_, pasted, calls, sent, queued, reply] = ids[..] else {
            panic!("{ids:?}");
        };
        assert!(calls.starts_with(calls::ID) && screen.sections[2].count == 2);
        let bytes = |id: &str| -> Vec<_> {
            let pictures = reader.shown[id].iter();
            pictures.map(|p| (p.name(), p.bytes())).collect()
        };
        let shown = |n: u8| (format!("[Image #{n}]"), Some(vec![n; 3]));
        assert_eq!(bytes(pasted), [shown(4), shown(7)]);
        assert_eq!(bytes(queued), [shown(9)]);
        assert_eq!(bytes(sent), [("one.png".into(), None)]);
        // The agent saw this picture, whatever the file holds now. A missing
        // one is only a name in its row.
        assert_eq!(bytes(calls), [("one.png".into(), Some(vec![1; 3]))]);
        assert_eq!(reader.shown.len(), 4);
        let lines = |i: usize| {
            let s = &screen.sections[i];
            let blocks = screen.blocks[s.start..s.start + s.count].iter();
            blocks.map(|b| b.text.as_str()).collect::<Vec<_>>()
        };
        assert_eq!(lines(1), ["[Image #4] and [Image #7]", "second line"]);
        assert_eq!(lines(3)[..2], ["Look", ""]);
        assert!(lines(3)[2].ends_with("one.png` (1 B)"));
        assert_eq!(screen.blocks[screen.sections[3].start + 2].links.len(), 1);
        assert_eq!(lines(4), ["[Image #9]"]);
        // The programs start a new line here, as Markdown alone would not.
        assert_eq!(
            (reply.starts_with("message-"), lines(5)),
            (true, vec!["one", "two"])
        );
        // What Chat shows can be found too.
        let found = replies(&reader);
        assert!(found.contains(&"Look".to_owned()), "{found:?}");
        // A file that changed shows no other picture.
        std::fs::write(&log, "{}\n").unwrap();
        let mut kept = reader.shown[pasted].iter().chain(&*reader.shown[calls]);
        assert!(kept.all(|p| p.bytes().is_none()));
        reader.discard(reader.entries.len());
        assert!(reader.pictures.is_empty());
    }

    #[test]
    fn the_live_line_follows_open_calls_of_the_parent() {
        let tool = |phase: &str, id: &str, name: &str| {
            claude("tool", json!({"phase":phase,"id":id,"name":name}))
        };
        let child = |event: &str, fields: Value| {
            let mut row = claude(event, fields);
            row["agent"] = "child".into();
            row
        };
        let mut reader = EventLog::default();
        let doc = reader
            .update(vec![
                claude("submitted", json!({})),
                tool("PreToolUse", "a", "Bash"),
                tool("PreToolUse", "b", "Read"),
                tool("PostToolUse", "b", "Read"),
            ])
            .unwrap();
        assert_eq!(doc.sections[1].title, "Bash…");
        let ask = child("tool", json!({"phase":"PermissionRequest","name":"Write"}));
        let doc = reader.update(vec![ask]).unwrap();
        assert_eq!(doc.sections[1].kind, activity(ActivityState::Attention));
        assert_eq!(doc.sections[1].title, "Write…");
        let doc = reader
            .update(vec![
                child("hook", json!({"name":"PostToolBatch"})),
                tool("PostToolUse", "a", "Bash"),
            ])
            .unwrap();
        assert_eq!(doc.sections[1].kind, activity(ActivityState::Running));
        assert_eq!(doc.sections[1].title, "Read…");
        let doc = reader
            .update(vec![claude("hook", json!({"name":"Stop"}))])
            .unwrap();
        assert_eq!(doc.sections[1].title, "Ran 1 command, read 1 file");
        assert_eq!(doc.blocks.last().unwrap().text, "Agent · Write");
    }

    #[test]
    fn a_call_from_before_an_update_finishes_once() {
        let mut reader = EventLog::default();
        let doc = reader
            .update(vec![
                claude("submitted", json!({})),
                claude("tool", json!({"phase":"PreToolUse","name":"Bash"})),
                claude(
                    "tool",
                    json!({"phase":"PostToolUse","id":"a","name":"Bash"}),
                ),
                claude("hook", json!({"name":"Stop"})),
            ])
            .unwrap();
        assert_eq!(doc.sections[1].count, 1);
        assert_eq!(doc.sections[1].kind, activity(ActivityState::Finished));
    }

    #[test]
    fn claude_tasks_follow_successful_calls_across_transcript_batches() {
        let mut reader = EventLog::default();
        let mut call = |id: &str, name: &str, input: Value, result: Value, failed: bool| {
            let rows = [
                json!({"type":"assistant","message":{"content":[
                    {"type":"tool_use","id":id,"name":name,"input":input}]}}),
                json!({"type":"user","message":{"content":[
                    {"type":"tool_result","tool_use_id":id,"is_error":failed}]},
                    "toolUseResult":result}),
            ];
            for (events, details, _) in crate::platform::transcript::replay(rows.chunks(1)) {
                reader
                    .direct(super::super::Direct::Transcript(events, details))
                    .unwrap();
            }
            reader.tasks.clone()
        };
        let todos = json!({"todos":[{"content":"Read","status":"completed"},
            {"content":"Write","status":"in_progress"}]});
        let tasks = call("a", "TodoWrite", todos, Value::Null, false);
        assert_eq!(tasks::progress(&tasks), Some((1, Some("Write"))));
        let empty = json!({"todos":[]});
        assert_eq!(
            call("b", "TodoWrite", empty.clone(), Value::Null, true),
            tasks
        );
        assert!(call("c", "TodoWrite", empty, Value::Null, false).is_empty());

        let create = json!({"subject":"Review"});
        assert!(call("d", "TaskCreate", create.clone(), Value::Null, false).is_empty());
        // Chat reads only the end of a long transcript, which can lack the first ones.
        let later = json!({"task":{"id":"5"}});
        assert!(call("l", "TaskCreate", create.clone(), later, false).is_empty());
        let tasks = call("e", "TaskCreate", create, json!({"task":{"id":"1"}}), false);
        assert_eq!(tasks::progress(&tasks), Some((0, None)));
        let update = json!({"taskId":"1","subject":"Review tests","status":"in_progress"});
        let tasks = call("f", "TaskUpdate", update, Value::Null, false);
        assert_eq!(tasks::progress(&tasks), Some((0, Some("Review tests"))));
        let list = json!({"tasks":[{"id":"1","subject":"Review tests","status":"in_progress"},
            {"id":"9","subject":"Ship","status":"pending"}]});
        assert_eq!(call("g", "TaskList", json!({}), list, false).len(), 2);
        let delete = json!({"taskId":"9","status":"deleted"});
        assert_eq!(call("h", "TaskUpdate", delete, Value::Null, false).len(), 1);
        let finish = json!({"taskId":"1","status":"completed"});
        let tasks = call("i", "TaskUpdate", finish, Value::Null, false);
        assert_eq!(tasks::progress(&tasks), None);
    }

    #[test]
    fn claude_tasks_survive_journal_rotation_but_leave_with_the_session() {
        let rows = [
            json!({"type":"assistant","message":{"content":[
                {"type":"tool_use","id":"a","name":"TodoWrite",
                 "input":{"todos":[{"status":"in_progress","content":"Review"}]}}]}}),
            json!({"type":"user","message":{"content":[
                {"type":"tool_result","tool_use_id":"a"}]}}),
        ];
        let mut reader = EventLog::default();
        let (_, details, _) = crate::platform::transcript::replay(rows.chunks(2))
            .pop()
            .unwrap();
        reader.describe(details);
        reader.resume(&json!({"prompts":0})).unwrap();
        reader
            .update(vec![json!({"event":"ready","session_id":"one"})])
            .unwrap();
        assert_eq!(tasks::progress(&reader.tasks), Some((0, Some("Review"))));
        reader
            .update(vec![
                json!({"event":"ready","session_id":"two","source":"clear"}),
            ])
            .unwrap();
        assert!(reader.tasks.is_empty());
    }

    #[test]
    fn codex_shows_calls_its_plan_and_errors() {
        let item = |event: &str, id: &str, mut fields: Value| {
            fields["event"] = event.into();
            fields["itemId"] = id.into();
            fields["threadId"] = "t".into();
            fields["turnId"] = "x".into();
            fields
        };
        let mut reader = EventLog::default();
        let run = json!({"item":"commandExecution","line":"make test"});
        let doc = reader
            .update(vec![item("item/started", "a", run.clone())])
            .unwrap();
        assert_eq!(doc.sections[1].title, "make test…");
        let mut failed = run;
        failed["failed"] = true.into();
        let doc = reader
            .update(vec![
                item("item/completed", "a", failed),
                item(
                    "item/completed",
                    "p",
                    json!({"item":"todoList","plan":[
                    {"step":"Read","status":"completed"},{"step":"Fix","status":"inProgress"}]}),
                ),
                json!({"event":"error","threadId":"t","text":"Usage limit"}),
                item("turn/completed", "", json!({"status":"failed"})),
            ])
            .unwrap();
        let titles: Vec<_> = doc.sections[1..].iter().map(|s| s.title.as_str()).collect();
        assert_eq!(
            titles,
            ["Shell command · make test · Failed", "Plan", "Usage limit"]
        );
        assert_eq!(doc.blocks[2].text, "- [x] Read");
        assert_eq!(doc.blocks[3].text, "- [ ] **Fix**");
        assert_eq!(tasks::progress(&reader.tasks), Some((1, Some("Fix"))));
        assert!(!replies(&reader).iter().any(|line| line.contains("Fix")));

        // Only the latest plan of a turn stays.
        let mut reader = EventLog::default();
        let plans = ["pending", "inProgress", "completed"].map(|status| {
            item(
                "item/completed",
                "p",
                json!({"item":"todoList","plan":[
                {"step":"Read","status":status}]}),
            )
        });
        let doc = reader.update(plans.to_vec()).unwrap();
        assert_eq!(doc.sections.len(), 2);
        assert_eq!(doc.blocks[1].text, "- [x] Read");
        assert_eq!(tasks::progress(&reader.tasks), None);
    }

    #[test]
    fn a_long_reply_keeps_its_end_when_something_follows() {
        let lines = (0..300).map(|n| format!("line {n}\n")).collect::<String>();
        let wide = "界".repeat(40_000);
        for (text, rows, end) in [(&lines, MAX_BLOCKS - 1, "line 299"), (&wide, 1, "界")] {
            let mut reader = EventLog {
                ..Default::default()
            };
            reader.consume(vec![batch(0, text, true)]).unwrap();
            assert!(!reader.render().unwrap().blocks.is_empty());
            let doc = reader
                .update(vec![claude(
                    "tool",
                    json!({"phase":"PreToolUse","name":"Read"}),
                )])
                .unwrap();
            assert_eq!(doc.sections.len(), 2);
            assert_eq!(doc.sections[0].count, rows);
            assert!(doc.blocks[rows - 1].text.ends_with(end));
            assert_eq!(doc.blocks[rows].text, "Read");
            super::super::validate(&doc, 1).unwrap();
        }
        // No space is left above a reply that fills the document.
        let mut reader = EventLog {
            ..Default::default()
        };
        let full = "x\n".repeat(MAX_BLOCKS);
        let next = json!({"message_id":"next","index":0,"delta":full,"final":true});
        let doc = reader
            .update(vec![batch(0, &lines, true), claude("message", next)])
            .unwrap();
        assert_eq!((doc.sections.len(), doc.blocks.len()), (1, MAX_BLOCKS));
    }

    #[test]
    fn blank_lines_take_no_space_from_the_history() {
        let mut reader = EventLog::default();
        let spaced = "line\n\n".repeat(MAX_BLOCKS - 1);
        let doc = reader
            .update(vec![batch(0, "Earlier reply", true)])
            .unwrap();
        assert_eq!(doc.blocks.len(), 1);
        assert!(!reader.conversation.cut);
        let next = json!({"message_id":"next","index":0,"delta":spaced,"final":true});
        let doc = reader.update(vec![claude("message", next)]).unwrap();
        assert_eq!(doc.blocks[0].text, "Earlier reply");
        assert_eq!(doc.blocks.len(), 2 * MAX_BLOCKS - 1);
        assert!(!reader.conversation.cut);
        super::super::validate(&doc, 1).unwrap();
        // Nothing but blank lines is still bounded, and Chat says what is missing.
        let blank = format!("{}end", "\n".repeat(5000));
        let last = json!({"message_id":"last","index":0,"delta":blank,"final":true});
        let doc = reader.update(vec![claude("message", last)]).unwrap();
        assert_eq!(doc.blocks.len(), 2 * MAX_BLOCKS);
        assert_eq!(doc.blocks.last().unwrap().text, "end");
        assert!(reader.conversation.cut);
        super::super::validate(&doc, 1).unwrap();
    }

    #[test]
    fn earlier_pages_extend_the_view_without_changing_what_it_showed() {
        let reply = |i: usize| Event::Message {
            id: format!("reply-{i}"),
            text: (0..90)
                .map(|n| format!("{i}.{n} https://example.test/\n"))
                .collect(),
        };
        let mut reader = EventLog::default();
        let batch = super::super::Direct::Transcript((0..10).map(reply).collect(), vec![]);
        let mut before = reader.direct(batch).unwrap();
        assert_eq!(before.blocks.len(), MAX_BLOCKS);
        // Two whole replies, then the last 20 lines of the one above them.
        let state = reader.conversation;
        assert!(state.cut && state.more);
        assert_eq!((state.pages, state.hidden), (1, 70));
        for pages in 2..=5 {
            reader.pages = pages;
            let next = reader.render().unwrap();
            super::super::validate(&next, pages).unwrap();
            assert_eq!(next.blocks.len(), (MAX_BLOCKS * pages).min(900));
            assert!(
                next.blocks
                    .iter()
                    .rev()
                    .zip(before.blocks.iter().rev())
                    .all(
                        // An older line can only gain its link.
                        |(a, b)| a.text == b.text && (b.links.is_empty() || a.links == b.links)
                    )
            );
            let ids = next.sections.iter().rev().map(|s| &s.id);
            assert!(
                ids.zip(before.sections.iter().rev())
                    .all(|(a, b)| *a == b.id)
            );
            assert!(next.blocks.last().unwrap().links.len() == 1);
            before = next;
        }
        let state = reader.conversation;
        assert!(!state.cut && !state.more);
        assert_eq!(state.hidden, 0);
        // The end again, exactly as before.
        reader.pages = 1;
        assert_eq!(reader.render().unwrap().blocks.len(), MAX_BLOCKS);
        assert!(reader.conversation.more);
    }

    /// The first row then has the same text on the next page.
    #[test]
    fn a_page_of_long_lines_starts_with_a_whole_line() {
        let line = |n: usize| format!("{n} {}", "字".repeat(1000));
        let text = (0..50).map(|n| line(n) + "\n").collect();
        let id = "long".to_owned();
        let batch = super::super::Direct::Transcript(vec![Event::Message { id, text }], vec![]);
        let mut reader = EventLog::default();
        reader.direct(batch).unwrap();
        for pages in 1..=3 {
            reader.pages = pages;
            let screen = reader.render().unwrap();
            let hidden = reader.conversation.hidden;
            assert_eq!(screen.blocks.len() + hidden, 50);
            assert_eq!(screen.blocks[0].text, line(hidden));
        }
    }

    #[test]
    fn a_message_for_a_new_conversation_never_goes_to_a_resumed_one() {
        let at = |session| Conversation {
            session,
            ..Default::default()
        };
        let resumed = Some(SessionKey::new("a"));
        assert!(!at(Some(SessionKey::FIRST)).left(Some(SessionKey::FIRST)));
        assert!(at(resumed).left(Some(SessionKey::FIRST)));
        assert!(!at(resumed).left(None));
    }

    #[test]
    fn a_message_for_the_home_screen_never_goes_to_a_conversation_opened_since() {
        use super::super::opencode::Event::{Ready, View};
        let mut reader = EventLog {
            live: Some(Live::default()),
            ..Default::default()
        };
        reader.expect(Source::OpenCode);
        let mut show = |view, session: Option<&str>| {
            let session = session.map(str::to_owned);
            for event in [
                View {
                    view,
                    session,
                    readonly: false,
                    directory: None,
                },
                Ready,
            ] {
                reader.opencode_event(event).unwrap();
            }
            reader.conversation
        };
        let start = Conversation::default();
        let home = show(1, None);
        assert!(!home.moved(home.place()) && !home.moved(start.place()));
        let opened = show(2, Some("ses_a"));
        assert!(opened.moved(home.place()) && opened.moved(start.place()));
        // Loading the same conversation again changes only the number.
        let again = show(3, Some("ses_a"));
        assert!(!again.moved(opened.place()));
        assert!(show(4, None).moved(opened.place()));
    }

    #[test]
    fn another_conversation_of_opencode_has_no_earlier_messages() {
        use super::super::opencode::Event::{Said, View};
        let mut reader = EventLog {
            live: Some(Live::default()),
            ..Default::default()
        };
        reader.expect(Source::OpenCode);
        for view in 1..=2 {
            let shown = View {
                view,
                session: Some(format!("ses_{view}")),
                readonly: false,
                directory: None,
            };
            reader.opencode_event(shown).unwrap();
            reader.opencode_event(Said("one".into())).unwrap();
            reader.opencode_event(Said("two".into())).unwrap();
            reader.render().unwrap();
            assert!(!reader.conversation.cut, "view {view}");
        }
        reader.discard(1);
        reader.render().unwrap();
        assert!(reader.conversation.cut);
    }

    #[test]
    fn a_reply_of_opencode_keeps_the_folder_it_was_written_in() {
        use super::super::opencode::Event::{Moved, Reply, View};
        let mut reader = EventLog {
            live: Some(Live::default()),
            ..Default::default()
        };
        reader.expect(Source::OpenCode);
        let reply = |id: &str| Reply {
            id: id.into(),
            text: "See README.md".into(),
        };
        let moved = |from: &str, to: &str| Moved {
            from: Some(from.into()),
            to: to.into(),
        };
        for event in [
            View {
                view: 1,
                session: Some("ses_a".into()),
                readonly: false,
                directory: Some("/b".into()),
            },
            reply("1"),
            moved("/a", "/a/src"),
            reply("2"),
            moved("/a/src", "/b"),
            reply("3"),
        ] {
            reader.opencode_event(event).unwrap();
        }
        let screen = reader.render().unwrap();
        let live = reader.live.unwrap();
        let folder = |at: usize| live.folder(screen.sections[at..].iter().map(|s| &*s.id));
        assert_eq!(screen.sections.len(), 5);
        assert_eq!(folder(0), Some("/a"));
        assert_eq!(folder(2), Some("/a/src"));
        assert_eq!(folder(4), Some("/b"));
    }

    #[test]
    fn answers_above_a_folder_change_of_opencode_keep_the_folder() {
        use super::super::opencode::Event::{Moved, Reply, Tool, View};
        let mut reader = EventLog {
            live: Some(Live::default()),
            ..Default::default()
        };
        reader.expect(Source::OpenCode);
        let reply = |id: &str| Reply {
            id: id.into(),
            text: "See README.md".into(),
        };
        let question = serde_json::from_value(serde_json::json!({
            "id":"q","name":"question","status":"completed",
            "answers":"Which color?\nBlue"}));
        for event in [
            View {
                view: 1,
                session: Some("ses_a".into()),
                readonly: false,
                directory: Some("/a/src".into()),
            },
            Tool(question.unwrap()),
            reply("1"),
            Moved {
                from: Some("/a".into()),
                to: "/a/src".into(),
            },
            reply("2"),
        ] {
            reader.opencode_event(event).unwrap();
        }
        // The answers get their place only when Chat shows the conversation.
        let screen = reader.render().unwrap();
        let live = reader.live.unwrap();
        let ids: Vec<_> = screen.sections.iter().map(|s| &*s.id).collect();
        assert!(ids.iter().any(|id| id.starts_with(ANSWERS)), "{ids:?}");
        let at = |id: &str| ids.iter().position(|other| *other == id).unwrap();
        let folder = |at: usize| live.folder(ids[at..].iter().copied());
        assert_eq!(folder(at("message-2")), Some("/a"), "{ids:?}");
        assert_eq!(folder(at("message-4")), Some("/a/src"));
    }

    #[test]
    fn another_error_of_opencode_shows_below_the_first() {
        use super::super::opencode::Event::{Finished, Notice, Working};
        let mut reader = EventLog {
            live: Some(Live::default()),
            ..Default::default()
        };
        reader.expect(Source::OpenCode);
        let errors = ["Busy.", "No credit."];
        reader.opencode_event(Working).unwrap();
        for text in errors {
            reader.opencode_event(Notice(text.into())).unwrap();
        }
        // They already say that the turn failed.
        reader.opencode_event(Finished("failed".into())).unwrap();
        let screen = reader.render().unwrap();
        let shown: Vec<_> = screen.blocks.iter().map(|b| b.text.trim()).collect();
        assert_eq!(shown, errors);
    }

    #[test]
    fn earlier_pages_end_at_the_limit_or_with_what_chat_holds() {
        let mut reader = EventLog::default();
        let text = "line\n".repeat(MAX_BLOCKS * (super::super::MAX_PAGES + 1));
        let id = "long".to_owned();
        let batch = super::super::Direct::Transcript(vec![Event::Message { id, text }], vec![]);
        reader.pages = 99;
        let screen = reader.direct(batch).unwrap();
        assert_eq!(screen.blocks.len(), MAX_BLOCKS * super::super::MAX_PAGES);
        let state = reader.conversation;
        assert!(state.cut && !state.more);
        assert_eq!((state.pages, state.hidden), (10, MAX_BLOCKS));

        // Older messages than Chat holds are left to search.
        let mut reader = EventLog::default();
        for i in 0..300 {
            let (id, text) = (i.to_string(), "short".into());
            reader.apply(Event::Message { id, text }).unwrap();
            reader.trim();
        }
        reader.render().unwrap();
        assert!(reader.conversation.cut && !reader.conversation.more);
    }

    #[test]
    fn a_reply_trimmed_while_streaming_keeps_track_of_its_open_fence() {
        let mut reader = EventLog {
            ..Default::default()
        };
        let mut body = format!("intro\n```py\n{}", "__a__\n".repeat(MAX_BLOCKS));
        reader.consume(vec![batch(0, &body, false)]).unwrap();
        // A blank line ends the table.
        let filler = format!("\n{}", "z\n".repeat(MAX_BLOCKS - 5));
        for (index, delta, code) in [
            (1, "x\n", MAX_BLOCKS),
            (2, "```\n**b**\n", MAX_BLOCKS - 1),
            (3, "| a | b |\n|---|---|\n| 1 | 2 |\n", MAX_BLOCKS - 4),
            // Only the closing fence is left, then nothing.
            (4, filler.as_str(), 1),
            (5, "z\n", 0),
        ] {
            body.push_str(delta);
            let doc = reader.update(vec![batch(index, delta, false)]).unwrap();
            let text: Vec<_> = doc.blocks.iter().map(|b| b.text.as_str()).collect();
            let source: Vec<_> = body.lines().collect();
            // The blank line does not count.
            let shown = MAX_BLOCKS + usize::from(index > 3);
            assert_eq!(text, source[source.len() - shown..]);
            let styled = doc.blocks.iter().take_while(|b| b.style == "code").count();
            assert_eq!(styled, code, "batch {index}");
            let lines = super::super::rich::Painter::default().chat(&doc);
            for (i, line) in lines.iter().enumerate() {
                let shown = line.display.as_ref().map(|b| b.text.as_str());
                let expected = match text[i] {
                    "**b**" => Some("b"),
                    "| a | b |" => Some("a\tb"),
                    "| 1 | 2 |" => Some("1\t2"),
                    "|---|---|" => Some(""),
                    _ => None,
                };
                assert_eq!(shown, expected, "batch {index}, row {i}");
                assert!(i >= code || line.gutter.is_some());
            }
        }
    }

    #[test]
    fn control_characters_in_any_chat_reply_are_replaced() {
        let text = "a\rb\0c\u{2029}d\r\nnext";
        let codex = json!({"event":"item/completed","item":"agentMessage","itemId":"i",
            "threadId":"t","turnId":"x","text":text});
        for record in [batch(0, text, true), codex] {
            let mut reader = EventLog {
                ..Default::default()
            };
            let doc = reader.update(vec![record]).unwrap();
            let n = doc.blocks.len();
            assert_eq!(doc.blocks[n - 2].text, "a�b�c�d");
            assert_eq!(doc.blocks[n - 1].text, "next");
            assert_eq!(replies(&reader), ["a�b�c�d", "next"]);
            super::super::validate(&doc, 1).unwrap();
        }
    }

    #[test]
    fn chat_keeps_completed_codex_turns_and_separate_approval_state() {
        let mut r = EventLog {
            ..Default::default()
        };
        for turn in ["a", "b"] {
            r.update(vec![
             json!({"event":"turn/started","threadId":"t","turnId":turn}),
             json!({"event":"item/completed","item":"userMessage","itemId":turn.repeat(2),"threadId":"t","turnId":turn}),
             json!({"event":"item/completed","item":"agentMessage","itemId":turn,"threadId":"t","turnId":turn,"text":turn}),
             json!({"event":"turn/completed","status":"completed","threadId":"t","turnId":turn})
            ]).unwrap();
        }
        let doc = r.update(vec![]).unwrap();
        assert_eq!(doc.blocks[1].text, "a");
        assert_eq!(doc.blocks[3].text, "b");
        assert_eq!(r.conversation.prompts, 2);
        assert!(r.conversation.idle);
        assert_eq!(r.conversation.activity(), crate::overview::State::Ready);
        r.update(vec![
            json!({"event":"thread/status/changed","threadId":"t","status":"active"}),
        ])
        .unwrap();
        assert_eq!(r.conversation.activity(), crate::overview::State::Working);
        assert!(!r.conversation.idle);
        r.update(vec![
            json!({"event":"item/permissions/requestApproval","threadId":"t","requestId":"req"}),
        ])
        .unwrap();
        assert!(r.conversation.permission && !r.conversation.idle);
        // A turn can end before its request is resolved.
        let end = json!({"event":"turn/completed","status":"failed","threadId":"t","turnId":"b"});
        r.update(vec![end]).unwrap();
        assert!(r.conversation.permission && !r.conversation.idle);
        let resolved = json!({"event":"serverRequest/resolved","threadId":"t","requestId":"req"});
        r.update(vec![resolved]).unwrap();
        assert!(r.conversation.idle);
    }

    #[test]
    fn mixed_or_missing_session_stops_projection() {
        for unexpected in [
            json!({"event":"ready","session_id":"two"}),
            json!({"event":"ready"}),
            json!({"event":"observer/ready","threadId":"one"}),
            json!({"event":"observer/error"}),
            json!({"event":"unrecognized"}),
        ] {
            assert!(
                EventLog::default()
                    .update(vec![batch(0, "first", true), unexpected])
                    .is_err()
            );
        }
    }

    #[test]
    fn chat_follows_another_conversation_of_the_same_program() {
        let row = |id: &str, event: &str| json!({"event":event,"session_id":id});
        let start = |id: &str| {
            let mut row = row(id, "ready");
            row["source"] = "resume".into();
            row
        };
        let mut reader = EventLog::default();
        reader.expect(Source::Claude);
        reader
            .consume(vec![
                row("one", "ready"),
                row("one", "submitted"),
                batch(0, "Before", true),
            ])
            .unwrap();
        let meant = reader.conversation.session;
        assert!(meant.is_some() && !reader.conversation.left(meant));
        assert!(!reader.conversation.left(None));
        let screen = reader.update(vec![start("two")]).unwrap();
        assert!(!screen.readonly && reader.conversation.idle);
        // A message for the first conversation must not go to this one.
        assert!(reader.conversation.left(meant));
        assert_eq!(replies(&reader), Vec::<String>::new());
        assert_eq!(reader.held().session, "two");
        // A late hook changes nothing.
        reader.update(vec![row("one", "interrupt")]).unwrap();
        assert_eq!(reader.conversation.status, "Session started");
        reader.update(vec![row("two", "submitted")]).unwrap();
        // The number of a prompt sent earlier is never used again.
        assert_eq!(reader.conversation.prompts, 2);
        // And back.
        reader.update(vec![start("one")]).unwrap();
        assert_eq!(reader.held().session, "one");
        reader.update(vec![row("two", "interrupt")]).unwrap();
        assert!(!reader.conversation.left(meant));
        // `/branch` goes on in the same program. An unknown one has no source.
        let mut branch = row("branch", "ready");
        branch["source"] = "fork".into();
        reader.update(vec![branch]).unwrap();
        assert_eq!(reader.held().session, "branch");
        let copy = reader.update(vec![row("three", "ready")]);
        assert!(copy.is_err_and(|e| e.starts_with("Another Claude Code")));
        let mut late = EventLog::default();
        late.resume(&json!({"event":"checkpoint","prompts":2,"left":["two"]}))
            .unwrap();
        late.update(vec![row("one", "submitted"), row("two", "interrupt")])
            .unwrap();
        // A rolled journal names the same conversation.
        assert!(!late.conversation.left(meant));
        assert!(!late.conversation.idle);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn chat_goes_on_beside_a_copy_only_if_the_program_can_be_watched() {
        use crate::platform::transcript::HOME;
        let row = |id: &str, event: &str| json!({"event":event,"session_id":id});
        let mut copy = row("copy", "ready");
        copy["copy"] = true.into();
        let home = tempfile::tempdir().unwrap();
        let me = std::process::id();
        let stat = std::fs::read_to_string("/proc/self/stat").unwrap();
        let start = stat.rsplit_once(')').unwrap().1.split_whitespace().nth(19);
        let info = json!({"pid":me,"procStart":start,"sessionId":"f00",
            "cwd":"/work","status":"idle"})
        .to_string();
        std::fs::create_dir(home.path().join("sessions")).unwrap();
        HOME.set(Some(home.path().into()));
        for (group, file, goes_on) in [
            // Over SSH nobody notices what Terminal shows after `/background`.
            (None, None, false),
            // The program in front has no session file.
            (Some(me), None, false),
            (Some(me), Some(info.as_str()), true),
            // Claude Code is writing it.
            (Some(me), Some(&info[..20]), true),
        ] {
            if let Some(text) = file {
                let path = home.path().join(format!("sessions/{me}.json"));
                std::fs::write(path, text).unwrap();
            }
            let mut reader = EventLog {
                group,
                ..Default::default()
            };
            reader.expect(Source::Claude);
            let read = reader.update(vec![row("one", "submitted"), copy.clone()]);
            if goes_on {
                assert!(read.is_ok());
                assert_eq!(reader.held().session, "one");
                assert_eq!(reader.conversation.status, "Thinking");
                assert_eq!(reader.conversation.named(), reader.conversation.session);
            } else {
                assert!(read.is_err_and(|e| e.starts_with("Another Claude Code")));
            }
            // The journal repeats the row after a checkpoint.
            reader
                .resume(&json!({"event":"checkpoint","prompts":2}))
                .unwrap();
            let read = reader.update(vec![copy.clone(), row("one", "submitted")]);
            assert_eq!(read.is_ok(), goes_on);
            if goes_on {
                // `/branch` stays in the program, whose file names it then.
                let mut branch = row("two", "ready");
                branch["source"] = "fork".into();
                reader.update(vec![branch]).unwrap();
                let two = Some(SessionKey::new("two"));
                assert_eq!(reader.conversation.named(), two);
            }
        }
        HOME.set(None);
    }

    #[test]
    fn an_acp_title_of_several_lines_stays_one_paragraph() {
        let update = json!({"sessionUpdate":"tool_call","toolCallId":"a","status":"pending",
            "title":format!("cd app\n  make\r\n{}", "x".repeat(70_000))});
        let row = json!({"method":"session/update","params":{"sessionId":"s","update":update}});
        let screen = EventLog::default().update(vec![row]).unwrap();
        crate::worker::validate(&screen, 1).unwrap();
        assert!(screen.blocks[0].text.starts_with("cd app make xxx"));
    }

    #[test]
    fn acp_groups_text_and_tools_without_displaying_private_fields() {
        let event = |update: Value| json!({"method":"session/update","params":{"sessionId":"s","update":update}});
        let chunk = |id: &str, text: &str| {
            event(
                json!({"sessionUpdate":"agent_message_chunk","messageId":id,"content":{"type":"text","text":text}}),
            )
        };
        let doc=EventLog::default().update(vec![
            chunk("a","1"),chunk("a","2"),chunk("b","3"),
            event(json!({"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"private"}})),
            event(json!({"sessionUpdate":"tool_call","title":"Read","status":"pending","toolCallId":"a","rawInput":"file"})),
            event(json!({"sessionUpdate":"tool_call_update","toolCallId":"a","status":"completed","rawOutput":"data"})),
            chunk("b","4"),
            event(json!({"sessionUpdate":"user_message_chunk","content":{"type":"text","text":"private"}})),
            chunk("b","5"),
        ]).unwrap();
        assert_eq!(
            doc.blocks
                .iter()
                .map(|b| b.text.as_str())
                .collect::<Vec<_>>(),
            ["12", "3", "Read   ·   completed", "4", "5"]
        );
        assert_eq!(doc.sections.len(), 5);
        assert_eq!(doc.sections[2].kind, activity(ActivityState::Finished));
        assert!(doc.readonly);
    }
}
