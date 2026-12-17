//! Read-only projections of selected, user-provided event streams.
//! Never classify text as a command, permission request or lifecycle event.
use super::{MAX_BLOCKS, Screen, lens::paragraph};
use crate::i18n::{msg, tr};
use gladterm_plugin::harness::{Event, Record};
use gladterm_plugin::{ActivityState, Section, SectionKind};
use serde_json::Value;
#[path = "worker/adapters.rs"]
mod adapters;
#[path = "../../shared/approvals.rs"]
mod approvals;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Source {
    Claude,
    Codex,
    Acp,
    Adapter,
}

impl From<super::profile::Harness> for Source {
    fn from(h: super::profile::Harness) -> Self {
        use super::profile::Harness;
        match h {
            Harness::Claude => Self::Claude,
            Harness::Codex => Self::Codex,
        }
    }
}

enum Entry {
    User(usize, Option<String>),
    Message {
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

impl Entry {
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

/// Derived from semantic events. A separate live foreground and prompt check
/// is required for every write, including after reload.
#[derive(Clone, Copy, Default, Debug)]
pub struct Conversation {
    pub status: &'static str,
    pub prompts: usize,
    pub permission: bool,
    /// A new request arrived since the previous projection.
    pub asked: bool,
    pub idle: bool,
}

#[derive(Default, Debug, Clone)]
pub struct Live {
    pub metrics: Option<std::sync::Arc<super::acp::Status>>,
    pub running: bool,
    pub cancelling: bool,
    pub review: Option<u64>,
    pub issue: Option<String>,
}

#[derive(Default)]
pub(super) struct Reader {
    pub(super) live: Option<Live>,
    pub(super) chat: bool,
    pub(super) hooks: Option<super::hooks::Chain>,
    pub(super) initial: bool,
    pub(super) conversation: Conversation,
    // Hook processes append in completion order, not necessarily display order.
    waiting: std::collections::BTreeMap<(String, u64), (String, bool)>,
    // Incomplete Claude messages that no longer accept a late batch.
    closed: std::collections::HashSet<String>,
    source: Option<Source>,
    expected: Option<Source>,
    session: Option<String>,
    turn: Option<String>,
    entries: Vec<Entry>,
    // Keep section identities distinct when Codex replaces an entire turn
    // between two redraws, even if the same tool runs again.
    first_entry: usize,
    status: &'static str,
    approvals: std::collections::HashSet<String>,
    requests: approvals::Approvals,
    asked: bool,
    mapped_bytes: usize,
}

impl Reader {
    pub fn update(&mut self, records: Vec<Value>) -> Result<Screen, String> {
        self.consume(records)?;
        self.render()
    }

    pub(super) fn consume(&mut self, records: Vec<Value>) -> Result<(), String> {
        for r in records {
            if self.live.is_some() {
                self.live_event(
                    serde_json::from_value(r).map_err(|e| msg("Invalid ACP event. {}", &[&e]))?,
                )?;
            } else {
                self.native_record(r)?;
            }
            self.trim()?;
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
        *self = Self {
            live,
            closed,
            hooks: self.hooks.take(),
            chat: true,
            expected: self.expected,
            conversation: Conversation {
                prompts,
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
        }
        Ok(())
    }

    pub(super) fn mapped(&mut self, record: Record, bytes: usize) -> Result<(), String> {
        // A tiny source record can expand to a large Lua result. As with the
        // source log, bound a replay and release all state on Reader close.
        self.mapped_bytes += bytes;
        if self.mapped_bytes > 4 * super::LIMIT {
            return Err(
                tr("Chat data exceeds 4 MiB. Shorten the log or continue in Terminal.").into(),
            );
        }
        self.bind(Source::Adapter, &record.session)?;
        self.apply(record.event)?;
        self.trim()
    }

    fn trim(&mut self) -> Result<(), String> {
        while self.entries.len() > MAX_BLOCKS - 2 {
            if !self.chat {
                return Err(
                    tr("Too many events. Continue in Terminal or attach a shorter log.").into(),
                );
            }
            self.discard(1);
        }
        Ok(())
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

    fn discard(&mut self, count: usize) {
        self.close_messages(count);
        self.entries.drain(..count);
        self.first_entry += count;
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
                if self.chat {
                    self.trim_history();
                    self.entries
                        .push(Entry::User(self.conversation.prompts, text));
                }
                self.conversation.prompts += 1;
                self.status = "Thinking";
            }
            MessageDelta { id, text } => {
                self.message(&id, &text, None, false)?;
                self.status = "Writing";
            }
            Message { id, text } => {
                self.message(&id, &text, None, true)?;
                self.status = "Message received";
            }
            MessageEnd { id } => {
                let Some(Entry::Message { next, display, .. }) = self
                    .entries
                    .iter_mut()
                    .find(|e| matches!(e, Entry::Message{id:k,next:Some(_),..} if k == &id))
                else {
                    return Err(tr("Missing message delta. Check Terminal.").into());
                };
                *next = None;
                *display = None;
                self.status = "Message received";
            }
            Tool { id, name, phase } => {
                self.tool(&id, Some(&name), Some(&phase));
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
        if let Some(hooks) = &self.hooks {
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
                        next.is_none(),
                        self.initial,
                    )?);
                }
            }
        }
        if let Some(live) = &mut self.live {
            live.review = self.approvals.iter().filter_map(|s| s.parse().ok()).min();
        }
        self.conversation.status = self.status;
        self.conversation.permission = !self.approvals.is_empty() || !self.requests.is_empty();
        self.conversation.asked = std::mem::take(&mut self.asked);
        self.screen()
    }

    fn message(
        &mut self,
        id: &str,
        delta: &str,
        index: Option<u64>,
        final_batch: bool,
    ) -> Result<(), String> {
        let found = self
            .entries
            .iter_mut()
            .find(|e| matches!(e,Entry::Message{id:k,..} if k==id));
        if let Some(Entry::Message {
            body,
            display,
            next,
            ..
        }) = found
        {
            if next.is_none() || index.is_some_and(|i| Some(i) != *next) {
                return Err(tr("Missing or repeated message batch. Check Terminal.").into());
            }
            // Codex sends the complete item even after a late attachment.
            if index.is_none() && final_batch {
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
            if index.is_some_and(|i| i != 0) {
                return Err(tr("Missing the first Claude batch. Check Terminal.").into());
            }
            self.entries.push(Entry::Message {
                id: id.into(),
                body: delta.into(),
                display: None,
                next: (!final_batch).then_some(1),
            });
        }
        Ok(())
    }

    // Only sources with stable call IDs can update in place. A log
    // opened mid-turn may start with a completion or a partial ACP update.
    fn tool(&mut self, key: &str, title: Option<&str>, status: Option<&str>) {
        if let Some(Entry::Tool { name, phase, .. }) = self
            .entries
            .iter_mut()
            .find(|e| matches!(e,Entry::Tool{id,..} if !key.is_empty() && id==key))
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
        if self.chat {
            line.replace(['\0', '\r', '\u{2029}'], "�")
        } else {
            line.into()
        }
    }

    // Build this only on explicit search. Never substitute unfiltered text
    // while an older batch is being folded or a display hook is pending.
    pub(super) fn recent_replies(&self) -> Vec<String> {
        let mut lines = Vec::new();
        let mut remaining = super::LIMIT;
        for entry in self.entries.iter().rev() {
            let Entry::Message { body, display, .. } = entry else {
                continue;
            };
            let text = match display {
                Some(text) => text,
                None if self.hooks.is_none() => body,
                None => continue,
            };
            for line in text.lines().rev().filter(|s| !s.is_empty()) {
                let line = self.reply_line(line);
                if lines.len() == 10_000 || line.len() > remaining {
                    lines.reverse();
                    return lines;
                }
                remaining -= line.len();
                lines.push(line);
            }
        }
        lines.reverse();
        lines
    }

    fn screen(&self) -> Result<Screen, String> {
        let title = match self.source {
            None => "Session events",
            Some(Source::Claude) => "Claude Code",
            Some(Source::Codex) => "Codex",
            Some(Source::Acp) => "ACP",
            Some(Source::Adapter) => "Chat",
        };
        let status = if self.conversation.permission {
            "Check permissions in Terminal"
        } else if self.status.is_empty() {
            "Waiting for events"
        } else {
            self.status
        };
        let style = match status {
            "Completed" | "Session started" | "Message received" => "accent",
            "Failed" | "Interrupted" | "Check permissions in Terminal" => "removed",
            _ => "code",
        };
        let mut screen = Screen {
            readonly: !((self.chat || self.source == Some(Source::Codex))
                && self.conversation.idle
                && !self.conversation.permission),
            blocks: vec![
                paragraph(tr(title).into(), "title"),
                paragraph(tr(status).into(), style),
            ],
            ..Screen::default()
        };
        if self.chat {
            screen.blocks.clear();
        }
        // Keep the most recent complete messages in the virtual list. Never
        // discard the active assistant's last lines when an answer is long.
        let mut start_entry = 0;
        let mut room = None;
        let mut rows = 0;
        let mut bytes = 0;
        if self.chat {
            for (i, entry) in self.entries.iter().enumerate().rev() {
                let (n, len) = match entry {
                    Entry::Message { body, display, .. } => {
                        let view = display.as_ref().unwrap_or(body);
                        (view.lines().count(), view.len())
                    }
                    Entry::Tool { name, phase, .. } => (1, name.len() + phase.len() + 8),
                    Entry::User(_, text) => (1, text.as_ref().map_or(32, String::len)),
                };
                if rows + n > MAX_BLOCKS || bytes + len > 65000 {
                    // Show the end of a long reply in the space that is left.
                    if matches!(entry, Entry::Message { .. }) && rows < MAX_BLOCKS {
                        room = Some((MAX_BLOCKS - rows, 65000 - bytes));
                    }
                    start_entry = if room.is_some() || i + 1 == self.entries.len() {
                        i
                    } else {
                        i + 1
                    };
                    break;
                }
                rows += n;
                bytes += len;
            }
        }
        for (i, entry) in self.entries.iter().enumerate().skip(start_entry) {
            let i = self.first_entry + i;
            match entry {
                Entry::User(n, text) => {
                    screen.sections.push(Section {
                        id: format!("user-{n}"),
                        title: "You".into(),
                        kind: SectionKind::Card,
                        start: screen.blocks.len(),
                        count: 1,
                        facts: vec![],
                        actions: vec![],
                    });
                    screen.blocks.push(paragraph(
                        text.as_deref()
                            .unwrap_or_else(|| {
                                tr(if self.live.is_some() {
                                    "Prompt sent · text kept in the sending tab"
                                } else {
                                    "Sent from terminal"
                                })
                            })
                            .replace(['\n', '\r', '\0', '\u{2029}'], " "),
                        "body",
                    ));
                }
                Entry::Message { body, display, .. } if !body.is_empty() => {
                    let body = display.as_ref().unwrap_or(body);
                    let start = room.take().map_or(0, |(rows, bytes)| {
                        let start = body.ceil_char_boundary(body.len().saturating_sub(bytes));
                        let tail = &body[start..];
                        let skip = tail.lines().count().saturating_sub(rows);
                        let skipped = tail.split_inclusive('\n').take(skip);
                        start + skipped.map(str::len).sum::<usize>()
                    });
                    // Mark the rest of a fence that opened above the cut.
                    let carried = super::rich::carried(body, start);
                    let body = &body[start..];
                    if body.is_empty() {
                        continue;
                    }
                    let start = screen.blocks.len();
                    for (n, line) in body.lines().enumerate() {
                        if screen.blocks.len() >= MAX_BLOCKS {
                            return Err(tr(
                                "Too many lines. Continue in Terminal or attach a shorter log.",
                            )
                            .into());
                        }
                        let style = if n < carried { "code" } else { "body" };
                        screen.blocks.push(paragraph(self.reply_line(line), style));
                    }
                    screen.sections.push(Section {
                        id: format!("message-{i}"),
                        title: tr(if self.source == Some(Source::Acp) {
                            "Agent stream"
                        } else {
                            "Assistant"
                        })
                        .into(),
                        kind: SectionKind::Card,
                        start,
                        count: screen.blocks.len() - start,
                        facts: vec![],
                        actions: vec![],
                    });
                }
                Entry::Tool { name, phase, .. } => {
                    let (state, title) = adapters::activity(self.source, name, phase);
                    screen.sections.push(Section {
                        id: format!("tool-{i}"),
                        title: title.into(),
                        kind: SectionKind::Activity {
                            state,
                            progress: None,
                        },
                        start: screen.blocks.len(),
                        count: 1,
                        facts: vec![],
                        actions: vec![],
                    });
                    screen
                        .blocks
                        .push(paragraph(format!("{name}   ·   {phase}"), "code"));
                }
                _ => {}
            }
        }
        // Older links remain readable even when the most recent messages
        // already use all the copy buttons a document can display.
        let mut remaining = super::MAX_LINKS;
        for block in screen.blocks.iter_mut().rev() {
            block.links.truncate(remaining);
            remaining -= block.links.len();
        }
        Ok(screen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn activity(state: ActivityState) -> SectionKind {
        SectionKind::Activity {
            state,
            progress: None,
        }
    }

    #[test]
    fn large_turns_release_old_text_and_keep_latest_links_and_approval_state() {
        let mut reader = Reader {
            chat: true,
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
        super::super::validate(true, &super::super::Reply::Screen(screen)).unwrap();
    }

    #[test]
    fn cancelled_acp_turn_is_interrupted_and_accepts_a_new_draft() {
        let mut reader = Reader {
            chat: true,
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
    fn acp_checkpoint_rebuilds_status_and_preserves_absolute_turn_number() {
        let mut reader = Reader {
            chat: true,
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
    fn acp_reassembly_survives_split_lines_and_replaying_a_resolved_request() {
        let mut reader = Reader {
            chat: true,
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
        assert_eq!(reader.recent_replies(), ["line one�"]);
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
        assert_eq!(reader.recent_replies(), ["line one", "line two"]);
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
    fn late_codex_attachment_accepts_a_completed_first_turn() {
        let mut reader = Reader {
            chat: true,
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
    fn codex_tracks_parallel_calls_by_id_and_resets_cards_between_turns() {
        let mut reader = Reader::default();
        let tool = |turn: &str, item: &str, event: &str| {
            json!({
                "event":event, "turnId":turn,"threadId":"s","itemId":item,"item":"commandExecution",
                "command":"private", "aggregatedOutput":"private"
            })
        };
        let screen = reader
            .update(vec![
                tool("a", "1", "item/started"),
                tool("a", "2", "item/started"),
                tool("a", "2", "item/completed"),
            ])
            .unwrap();
        assert_eq!(screen.sections.len(), 2);
        assert_eq!(screen.sections[0].kind, activity(ActivityState::Started));
        assert_eq!(screen.sections[1].kind, activity(ActivityState::Finished));
        assert_eq!(screen.blocks[3].text, "commandExecution   ·   Finished");
        assert!(screen.readonly);
        assert!(!serde_json::to_string(&screen).unwrap().contains("private"));
        let done = reader
            .update(vec![tool("a", "1", "item/completed")])
            .unwrap();
        assert_eq!(done.sections[0].id, screen.sections[0].id);
        assert_eq!(done.sections[0].kind, activity(ActivityState::Finished));
        let later = reader
            .update(vec![
                json!({"event":"turn/started","threadId":"s","turnId":"b"}),
                tool("b", "1", "item/completed"),
            ])
            .unwrap();
        assert_eq!(later.sections.len(), 1);
        assert_ne!(later.sections[0].id, done.sections[0].id);
    }

    #[test]
    fn claude_same_name_events_stay_separate_and_permission_is_never_an_action() {
        let events = ["PreToolUse","PreToolUse","PostToolUseFailure","PermissionRequest"].map(|phase|
            json!({"event":"tool","phase":phase,"name":"Read","session_id":"one","input":"private"}));
        let screen = Reader::default().update(events.into()).unwrap();
        assert_eq!(screen.sections.len(), 4);
        assert!(screen.readonly && screen.sections.iter().all(|s| s.actions.is_empty()));
        assert_eq!(screen.sections[2].kind, activity(ActivityState::Failed));
        assert_eq!(screen.sections[3].kind, activity(ActivityState::Attention));
        assert_eq!(screen.blocks[1].text, "Check permissions in Terminal");
    }

    fn batch(i: u64, text: &str, done: bool) -> Value {
        json!({"event":"message","session_id":"one","message_id":"m","index":i,"delta":text,"final":done})
    }

    #[test]
    fn only_a_completed_codex_turn_without_pending_decisions_allows_review() {
        let mut reader = Reader::default();
        let mut locked = |event: &str, status: &str| {
            reader
                .update(vec![json!({
                    "event": event, "status": status, "threadId": "t",
                    "turnId": "turn", "requestId": 1
                })])
                .unwrap()
                .readonly
        };
        assert!(locked("observer/ready", "idle"));
        assert!(locked("turn/completed", "failed"));
        assert!(locked("turn/completed", "interrupted"));
        assert!(!locked("turn/completed", "completed"));
        assert!(!locked("thread/status/changed", "idle"));
        assert!(locked("item/permissions/requestApproval", ""));
        assert!(locked("turn/completed", "completed"));
        assert!(locked("serverRequest/resolved", ""));
        assert!(!locked("turn/completed", "completed"));
        assert!(locked("thread/status/changed", "active"));
        assert!(locked("thread/status/changed", "idle"));
    }

    #[test]
    fn chat_reassembles_concurrent_hook_writes_and_blocks_approval() {
        let mut reader = Reader {
            chat: true,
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
        let mut reader = Reader {
            chat: true,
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
            let mut reader = Reader {
                chat: true,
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
        let mut reader = Reader {
            chat: true,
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
            let mut reader = Reader {
                chat: true,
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
        let mut reader = Reader {
            chat: true,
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
        reader.consume(vec![tool; 2 * MAX_BLOCKS]).unwrap();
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
        let mut reader = Reader::default();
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
    fn claude_approvals_are_counted_and_keep_subagents_apart() {
        let tool = |phase: &str, name: &str| claude("tool", json!({"phase":phase,"name":name}));
        let child =
            |phase: &str| claude("tool", json!({"phase":phase,"name":"Bash","agent":"child"}));
        let request = || tool("PermissionRequest", "Bash");
        let done = || tool("PostToolUse", "Bash");
        let stop = || claude("hook", json!({"name":"Stop"}));
        let ended = |agent: &str| claude("hook", json!({"name":"SubagentStop","agent":agent}));
        // Events, approval pending, parent idle, transcript entries.
        for (events, permission, idle, entries) in [
            (vec![request(), tool("PreToolUse", "Bash")], true, false, 2),
            (vec![request(), tool("PostToolUse", "Read")], true, false, 2),
            (vec![request(), request(), done()], true, false, 3),
            (vec![request(), request(), done(), done()], false, false, 4),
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
                1,
            ),
            (vec![request(), stop()], false, true, 1),
            (vec![child("PermissionRequest"), done()], true, false, 2),
            (vec![child("PermissionRequest"), stop()], true, true, 1),
            (
                vec![child("PermissionRequest"), stop(), child("PostToolUse")],
                false,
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
            let mut reader = Reader {
                chat: true,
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
    fn a_long_reply_keeps_its_end_when_something_follows() {
        let lines = (0..300).map(|n| format!("line {n}\n")).collect::<String>();
        let wide = "界".repeat(40_000);
        for (text, rows, end) in [(&lines, MAX_BLOCKS - 1, "line 299"), (&wide, 1, "界")] {
            let mut reader = Reader {
                chat: true,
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
            assert_eq!(doc.blocks[rows].text, "Read   ·   PreToolUse");
            super::super::validate(true, &super::super::Reply::Screen(doc)).unwrap();
        }
        // No space is left above a reply that fills the document.
        let mut reader = Reader {
            chat: true,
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
    fn a_reply_trimmed_while_streaming_keeps_track_of_its_open_fence() {
        let mut reader = Reader {
            chat: true,
            ..Default::default()
        };
        let mut body = format!("intro\n```py\n{}", "__a__\n".repeat(MAX_BLOCKS));
        reader.consume(vec![batch(0, &body, false)]).unwrap();
        // A blank line ends the table.
        let filler = format!("\n{}", "z\n".repeat(MAX_BLOCKS - 6));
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
            assert_eq!(text, source[source.len() - MAX_BLOCKS..]);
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
            let mut reader = Reader {
                chat: true,
                ..Default::default()
            };
            let doc = reader.update(vec![record]).unwrap();
            let n = doc.blocks.len();
            assert_eq!(doc.blocks[n - 2].text, "a�b�c�d");
            assert_eq!(doc.blocks[n - 1].text, "next");
            assert_eq!(reader.recent_replies(), ["a�b�c�d", "next"]);
            super::super::validate(true, &super::super::Reply::Screen(doc)).unwrap();
        }
    }

    #[test]
    fn chat_keeps_completed_codex_turns_and_separate_approval_state() {
        let mut r = Reader {
            chat: true,
            ..Default::default()
        };
        for turn in ["a", "b"] {
            r.update(vec![
             json!({"event":"turn/started","threadId":"t","turnId":turn}),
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
    }

    #[test]
    fn claude_requires_order_and_accepts_empty_final() {
        let mut reader = Reader::default();
        let screen = reader
            .update(vec![
                batch(0, "中文\n", false),
                batch(1, "next", false),
                batch(2, "", true),
            ])
            .unwrap();
        assert_eq!(screen.sections[0].count, 2);
        assert_eq!(screen.blocks[2].text, "中文");
        assert_eq!(screen.blocks[3].text, "next");
        assert!(reader.update(vec![batch(3, "late", true)]).is_err());
        for i in [0, 2] {
            assert!(
                Reader::default()
                    .update(vec![batch(0, "a", false), batch(i, "b", true)])
                    .is_err()
            );
        }
        assert!(Reader::default().update(vec![batch(1, "b", true)]).is_err());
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
                Reader::default()
                    .update(vec![batch(0, "first", true), unexpected])
                    .is_err()
            );
        }
    }

    #[test]
    fn interleaved_codex_items_use_complete_text_and_isolate_turns() {
        let mut reader = Reader::default();
        let delta = |id: &str, text: &str| json!({"event":"item/agentMessage/delta","threadId":"t","turnId":"x","itemId":id,"item":"agentMessage","text":text});
        let screen=reader.update(vec![
            delta("a","tail"),delta("b","next"),delta("b"," item"),
            json!({"event":"item/completed","threadId":"t","turnId":"x","itemId":"a","item":"agentMessage","text":"full answer"}),
        ]).unwrap();
        assert_eq!(screen.blocks[2].text, "full answer");
        assert_eq!(screen.blocks[3].text, "next item");
        let later = reader
            .update(vec![
                json!({"event":"turn/started","threadId":"t","turnId":"y"}),
            ])
            .unwrap();
        assert!(later.sections.is_empty());
        assert!(reader.update(vec![delta("a", "late")]).is_err());
    }

    #[test]
    fn acp_groups_text_and_tools_without_displaying_private_fields() {
        let event = |update: Value| json!({"method":"session/update","params":{"sessionId":"s","update":update}});
        let chunk = |id: &str, text: &str| {
            event(
                json!({"sessionUpdate":"agent_message_chunk","messageId":id,"content":{"type":"text","text":text}}),
            )
        };
        let doc=Reader::default().update(vec![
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
            [
                "ACP",
                "Session updates",
                "12",
                "3",
                "Read   ·   completed",
                "4",
                "5"
            ]
        );
        assert_eq!(doc.sections.len(), 5);
        assert_eq!(doc.sections[2].kind, activity(ActivityState::Finished));
        assert!(doc.readonly);
    }

    #[test]
    fn line_limit_applies_before_building_cards() {
        let body = "\n".repeat(MAX_BLOCKS);
        assert!(
            Reader::default()
                .update(vec![batch(0, &body, true)])
                .is_err()
        );
    }
}
