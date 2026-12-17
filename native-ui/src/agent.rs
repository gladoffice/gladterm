//! Read-only projections of selected, user-provided event streams.
//! Never classify text as a command, permission request or lifecycle event.
use super::{MAX_BLOCKS, Screen, lens::paragraph};
use crate::i18n::{msg, tr};
use gladterm_plugin::harness::{Event, Record};
use gladterm_plugin::{ActivityState, Section, SectionKind};
use serde_json::Value;
#[path = "worker/adapters.rs"]
mod adapters;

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
        *self = Self {
            live,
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
            self.discard(1)?;
        }
        Ok(())
    }

    fn unfinished_claude_message(&self, count: usize) -> bool {
        self.source == Some(Source::Claude)
            && self.entries[..count]
                .iter()
                .any(|entry| matches!(entry, Entry::Message { next: Some(_), .. }))
    }

    fn discard(&mut self, count: usize) -> Result<(), String> {
        if self.unfinished_claude_message(count) {
            return Err(tr("Missing message delta. Check Terminal.").into());
        }
        self.entries.drain(..count);
        self.first_entry += count;
        Ok(())
    }

    // An attached window can outlive many journal rotations. Reclaim old
    // payloads at a turn boundary, never while assembling the current answer.
    fn trim_history(&mut self) -> Result<(), String> {
        let mut bytes = 0;
        for (i, entry) in self.entries.iter().enumerate().rev() {
            bytes += entry.retained_bytes();
            if bytes > super::LIMIT {
                // A MessageDisplay hook may finish after the next submission.
                if self.unfinished_claude_message(i + 1) {
                    break;
                }
                return self.discard(i + 1);
            }
        }
        Ok(())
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
                    self.trim_history()?;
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
                self.approvals.insert(id);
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
        self.conversation.permission = !self.approvals.is_empty();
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
        if self.live.is_some() {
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
        let status = if !self.approvals.is_empty() {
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
                && !self.conversation.permission
                && self.waiting.is_empty()),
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
                    start_entry = if i + 1 == self.entries.len() {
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
                            .replace(['\n', '\r'], " "),
                        "body",
                    ));
                }
                Entry::Message { body, display, .. } if !body.is_empty() => {
                    let body = display.as_ref().unwrap_or(body);
                    if body.is_empty() {
                        continue;
                    }
                    let start = screen.blocks.len();
                    let body = if self.chat {
                        let tail =
                            &body[body.ceil_char_boundary(body.len().saturating_sub(65000))..];
                        tail.rmatch_indices('\n')
                            .nth(MAX_BLOCKS - 1)
                            .map_or(tail, |(at, _)| &tail[at + 1..])
                    } else {
                        body.as_str()
                    };
                    for line in body.lines() {
                        if screen.blocks.len() >= MAX_BLOCKS {
                            return Err(tr(
                                "Too many lines. Continue in Terminal or attach a shorter log.",
                            )
                            .into());
                        }
                        screen.blocks.push(paragraph(self.reply_line(line), "body"));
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
        assert_eq!(screen.blocks.len(), 121);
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
