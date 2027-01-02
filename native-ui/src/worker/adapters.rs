//! Protocol details stop here. All sources share one transcript, approval set,
//! draft reconciliation and renderer. Preserve source-specific ordering.
use super::{claude_session::Row, *};
use crate::platform::transcript::Claude;

/// Phases of a permission request from a subagent. The call is not the parent's.
pub(super) const ASKED: &str = "SubagentRequest";
pub(super) const SETTLED: &str = "SubagentSettled";

fn field<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v[key]
        .as_str()
        .ok_or_else(|| msg("Missing {} in event. Check the adapter.", &[&key]))
}

fn id<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    let value = field(v, key)?;
    if value.is_empty() {
        return Err(msg("Empty {}. Check the adapter.", &[&key]));
    }
    Ok(value)
}

/// What OpenCode and our launcher of Codex call a question to the user.
const QUESTION: &str = "question";

impl EventLog {
    pub(super) fn native_record(&mut self, r: Value) -> Result<(), String> {
        let name = r["event"].as_str().unwrap_or("");
        if name == "observer/listening"
            && self.source.is_none()
            && self.expected.is_none_or(|s| s == Source::Codex)
        {
            self.source = Some(Source::Codex);
            self.status = "Ready";
            self.apply(Event::Idle)?;
            return Ok(());
        }
        let (source, session) = match name {
            "submitted" | "message" | "tool" | "interrupt" | "hook" | "ready" => {
                (Source::Claude, id(&r, "session_id")?)
            }
            // The launcher follows the TUI to this conversation.
            "observer/changed" => {
                self.turn = None;
                self.ended = false;
                self.messages = Default::default();
                self.approvals.clear();
                self.apply(Event::Idle)?;
                self.begin_session();
                // Without a name nobody can tell which one is on screen.
                self.unsure = r["threadId"].is_null();
                if self.unsure {
                    return Ok(());
                }
                return self.bind(Source::Codex, id(&r, "threadId")?);
            }
            "observer/error" => {
                return Err(tr("Observer disconnected. Continue in Terminal.").into());
            }
            "observer/ready"
            | "item/started"
            | "item/completed"
            | "item/agentMessage/delta"
            | "turn/started"
            | "turn/completed"
            | "thread/status/changed"
            | "serverRequest/resolved"
            | "error"
            | "item/commandExecution/requestApproval"
            | "item/fileChange/requestApproval"
            | "item/permissions/requestApproval" => (Source::Codex, id(&r, "threadId")?),
            _ if r["method"] == "session/update" => (Source::Acp, id(&r["params"], "sessionId")?),
            _ => {
                return Err(tr("Invalid host event stream. Use F6 for Terminal.").into());
            }
        };
        if source == Source::Claude {
            match self.sessions.follow(&r) {
                Some(Row::Switched) => self.begin_session(),
                // A subagent can go on and still ask for approval.
                Some(Row::Late) if r["agent"].is_string() => return self.claude(name, &r),
                Some(Row::Late) => return Ok(()),
                Some(Row::Own) => {}
                Some(Row::Copy) if self.group.is_some_and(Claude::known) => {
                    self.conversation.copied = true;
                    return Ok(());
                }
                // It may be on screen, but nothing shows that it follows.
                Some(Row::Copy) | None => {
                    return Err(tr(crate::chat::ANOTHER_CLAUDE).into());
                }
            }
        }
        self.bind(source, session)?;
        match source {
            Source::Claude => {
                self.claude(name, &r)?;
                self.note_places(r["at"].as_u64());
            }
            Source::Codex => self.codex(name, &r)?,
            Source::Adapter | Source::OpenCode | Source::Agy => unreachable!(),
            Source::Acp => self.acp(&r["params"]["update"])?,
        }
        Ok(())
    }

    /// The program shows another conversation. Numbers of prompts and entries go
    /// on, so nothing that this window sent can appear in it.
    fn begin_session(&mut self) {
        self.tasks = Default::default();
        self.session = None;
        self.discard(self.entries.len());
        self.script.leave();
        self.event_line(tr("Session started"));
    }

    fn codex(&mut self, name: &str, r: &Value) -> Result<(), String> {
        if name.starts_with("turn/")
            || name.starts_with("item/") && !name.ends_with("/requestApproval")
        {
            let id = id(r, "turnId")?;
            let started = name == "turn/started";
            // The TUI starts the first turn before a new persistent thread
            // can be observed. Its first item may be our first turn event.
            let first = self.turn.is_none();
            if first || started && self.turn.as_deref() != Some(id) {
                self.trim_history();
                self.conversation.prompts += 1;
                self.status = "Thinking";
                self.turn = Some(id.into());
                self.ended = false;
                self.messages.turn();
            }
            if let Some(steers) = self.messages.read(name, r, first) {
                // The number is also what a sending tab knows.
                self.conversation.prompts += usize::from(steers);
                let number = self.conversation.prompts - 1;
                // Something else can show that the message of a turn was missed.
                let message = r["itemId"].as_str().filter(|_| r["item"] == "userMessage");
                let text = message.and_then(|id| self.text_of(calls::prompt(id), number));
                self.entries.push(Entry::User(number, text));
            }
            let current = self.turn.as_deref() == Some(id);
            if !current && !name.starts_with("item/") {
                return Err(tr("Out-of-order Codex turn. Check the original terminal.").into());
            }
            // A command can end after its turn did, even while the next one
            // runs. Show its result, but only a turn decides what happens now.
            // A review can report its start before its turn.
            let review = r["item"] == "enteredReviewMode";
            if (!current || self.ended) && !started && name != "item/started" && !review {
                let state = (self.status, self.conversation.idle);
                self.codex_event(name, r)?;
                (self.status, self.conversation.idle) = state;
                return Ok(());
            }
            // Until its turn starts, a review has no number that a message could
            // come after.
            if current {
                self.ended = name == "turn/completed";
            }
            // No request outlives its turn. Sessions follows the same rule.
            if self.ended {
                self.approvals.clear();
            }
        }
        self.codex_event(name, r)
    }

    fn codex_event(&mut self, name: &str, r: &Value) -> Result<(), String> {
        // A new activity, including an approval, withdraws the review hint.
        // Never derive it from a message or the displayed status label.
        // Without a turn from Codex, its own state says whether one runs.
        if self.turn.is_none() {
            match (name, r["status"].as_str()) {
                ("observer/ready", status) => {
                    self.ended = matches!(status, Some("idle" | "systemError"));
                }
                ("thread/status/changed", Some("active")) => self.ended = false,
                _ => {}
            }
        }
        // The prompt is free after every turn, however it ended.
        let over = self.ended && self.approvals.is_empty();
        self.conversation.idle = match name {
            // The observer can join late. What the turn itself reported counts.
            "turn/completed" | "error" | "observer/ready" => over,
            "thread/status/changed" => (over || self.conversation.idle) && r["status"] != "active",
            _ => false,
        };
        match name {
            "observer/ready" if self.turn.is_none() => {
                self.status = match r["status"] == "active" {
                    true => "Working",
                    false => "Observer connected",
                };
            }
            "thread/status/changed" if r["status"] == "active" => self.status = "Working",
            "turn/started" => self.status = "Working",
            // Codex enters review before announcing the new turn.
            "item/started" if r["item"] == "enteredReviewMode" => self.status = "Working",
            "item/agentMessage/delta" | "item/completed" if r["item"] == "agentMessage" => {
                let done = name == "item/completed";
                let id = id(r, "itemId")?.to_owned();
                let text = field(r, "text")?.to_owned();
                self.apply(if done {
                    Event::Message { id, text }
                } else {
                    Event::MessageDelta { id, text }
                })?;
            }
            "item/completed" if r["item"] == "contextCompaction" => {
                self.event_line(tr("Context compacted"));
            }
            "item/completed" if r["item"] == "warning" => self.event_line(field(r, "text")?),
            "item/completed" if r["item"] == "enteredReviewMode" => {
                self.status = "Working";
                self.event_line(tr("Code review started"));
            }
            "item/started" | "item/completed"
                if matches!(
                    r["item"].as_str(),
                    Some(
                        "commandExecution"
                            | "dynamicToolCall"
                            | "fileChange"
                            | "imageGeneration"
                            | "imageView"
                            | "mcpToolCall"
                            | "subAgentActivity"
                            | "webSearch"
                    )
                ) =>
            {
                // An agent reports more than its start. Older launchers do not
                // say which activity they recorded.
                if r["item"] == "subAgentActivity" && !r["line"].is_string() {
                    return Ok(());
                }
                let phase = if name == "item/started" {
                    "Started"
                } else if r["failed"] == true {
                    "Failed"
                } else {
                    "Finished"
                };
                let key = id(r, "itemId")?;
                self.describe(vec![(key.into(), calls::Detail::codex(r))]);
                self.apply(Event::Tool {
                    id: key.into(),
                    name: field(r, "item")?.into(),
                    phase: phase.into(),
                })?;
            }
            "item/completed" if r["item"] == "todoList" => {
                let steps = r["plan"]
                    .as_array()
                    .ok_or_else(|| tr("Invalid host event stream. Use F6 for Terminal."))?;
                self.tasks = tasks::codex(steps).unwrap_or_default().into();
                let text = steps
                    .iter()
                    .map(|step| {
                        let text = calls::clip(step["step"].as_str().unwrap_or_default(), 200);
                        match step["status"].as_str() {
                            Some("completed") => format!("- [x] {text}"),
                            Some("inProgress") => format!("- [ ] **{text}**"),
                            _ => format!("- [ ] {text}"),
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                // Keep the entry, because later IDs depend on its position.
                for entry in self.entries.iter_mut().rev() {
                    match entry {
                        Entry::User(..) => break,
                        Entry::Message {
                            id, body, display, ..
                        } if id.starts_with(PLAN) => {
                            *body = String::new();
                            *display = Some(String::new());
                        }
                        _ => {}
                    }
                }
                self.apply(Event::Message {
                    id: format!("{PLAN}{}", self.first_entry + self.entries.len()),
                    text,
                })?;
                self.status = "Working";
            }
            "turn/completed" => {
                self.end_questions();
                match r["status"].as_str() {
                    Some("interrupted") => self.status_line(tr("Interrupted")),
                    Some("failed") => self.status_line(tr("Failed")),
                    _ => {}
                }
                self.status = match r["status"].as_str() {
                    Some("completed") => "Completed",
                    Some("interrupted") => "Interrupted",
                    Some("failed") => "Failed",
                    _ => "Check Terminal",
                };
            }
            n if n.ends_with("/requestApproval") || n == "serverRequest/resolved" => {
                let key = &r["requestId"];
                if !key.is_string() && !key.is_number() {
                    return Err(tr("Missing request ID. Check permissions in Terminal.").into());
                }
                let id = key.to_string();
                if let Some(call) = r["itemId"].as_str().filter(|_| r["item"] == QUESTION) {
                    self.tool(call, Some(QUESTION), Some("Started"));
                }
                self.apply(if n == "serverRequest/resolved" {
                    Event::Resolved { id }
                } else {
                    Event::Permission { id }
                })?;
                self.end_questions();
                self.conversation.idle = self.ended && self.approvals.is_empty();
            }
            "error" => {
                if let Some(text) = r["text"].as_str() {
                    self.status_line(text);
                }
                self.status = "Check Terminal";
            }
            _ => {}
        }
        Ok(())
    }

    /// A question of Codex is over once nothing waits for the user.
    fn end_questions(&mut self) {
        for entry in self
            .entries
            .iter_mut()
            .filter(|_| self.approvals.is_empty())
        {
            if let Entry::Tool { name, phase, .. } = entry
                && name == QUESTION
            {
                *phase = "Finished".into();
            }
        }
    }

    fn claude(&mut self, name: &str, r: &Value) -> Result<(), String> {
        let asked = !self.requests.is_empty();
        self.requests.apply(r);
        if asked && self.requests.is_empty() {
            for entry in &mut self.entries {
                if let Entry::Tool { phase, .. } = entry {
                    match phase.as_str() {
                        "PermissionRequest" => *phase = "PreToolUse".into(),
                        ASKED => *phase = SETTLED.into(),
                        _ => {}
                    }
                }
            }
        }
        match name {
            "ready" => {
                self.script.ready(r);
                self.apply(Event::Idle)?;
                self.status = "Session started";
            }
            // Claude submits the results of background tasks by itself.
            "submitted" if r["notice"].is_string() => {
                self.begin_claude();
                self.trim_history();
                self.conversation.notices += 1;
                let text = field(r, "notice")?;
                self.event_line(if text.is_empty() { tr("Message") } else { text });
                self.conversation.idle = false;
                self.status = "Thinking";
                self.batch = self.end();
            }
            "submitted" => {
                self.begin_claude();
                self.script.submitted(r, self.conversation.prompts);
                let (waits, status) = (!self.conversation.idle, self.status);
                let works = waits && self.open_tool().is_some();
                if !waits {
                    self.turn_from = self.end();
                }
                self.apply(Event::Submitted { text: None })?;
                if works {
                    self.status = status;
                }
                self.batch = self.end();
            }
            "message"
                if r["message_id"]
                    .as_str()
                    .is_some_and(|id| id.starts_with(notice::EVENT)) =>
            {
                self.event_line(tr("Context compacted"));
            }
            "message"
                if r["message_id"]
                    .as_str()
                    .is_some_and(|id| self.closed.contains(id)) => {}
            "message" => {
                let i = r["index"]
                    .as_u64()
                    .ok_or_else(|| tr("Check the Claude batch index."))?;
                let done = r["final"]
                    .as_bool()
                    .ok_or_else(|| tr("Check the Claude final flag."))?;
                let key = id(r, "message_id")?;
                let delta = field(r, "delta")?;
                self.claude_batch(key, i, delta, done)?;
                if !self.conversation.idle || self.conversation.prompts == 0 {
                    self.status = if self.waiting.is_empty() && done {
                        "Message received"
                    } else {
                        "Writing"
                    };
                }
            }
            "tool" => {
                let phase = field(r, "phase")?;
                let name = field(r, "name")?;
                self.asked |= phase == "PermissionRequest";
                if r["agent"].is_string() {
                    // A subagent can ask while its parent is idle. Show the
                    // request without changing the state of the conversation.
                    if phase == "PermissionRequest" {
                        self.tool("", Some(name), Some(ASKED));
                    }
                    return Ok(());
                }
                self.claude_call(r["id"].as_str().unwrap_or_default(), name, phase);
                // A completion can reach the journal after Stop. Display it
                // without reopening the turn or changing its terminal status.
                if self.conversation.idle
                    && matches!(
                        phase,
                        "PostToolUse" | "PostToolUseFailure" | "PermissionDenied"
                    )
                {
                    return Ok(());
                }
                self.conversation.idle = false;
                self.status = "Tool event";
                if phase == "PermissionRequest" {
                    self.status = "Check permissions in Terminal";
                }
            }
            "interrupt" => {
                self.script.ended(r, self.conversation.prompts);
                self.apply(Event::Idle)?;
                self.status_line(tr("Interrupted"));
                self.status = "Interrupted";
                self.batch = self.end();
            }
            // An agent finishing a batch settles its requests, not the turn.
            "hook" if r["agent"].is_string() => {}
            "hook" if r["name"] == "PostToolBatch" => self.batch = self.end(),
            "hook" => {
                let over = matches!(r["name"].as_str(), Some("Stop" | "StopFailure"));
                if over {
                    self.script.ended(r, self.conversation.prompts);
                }
                self.apply(if over { Event::Idle } else { Event::Busy })?;
                if r["name"] == "StopFailure" {
                    let text = r["text"].as_str().filter(|text| !text.is_empty());
                    self.status_line(text.unwrap_or_else(|| tr("Failed")));
                }
                self.batch = self.end();
                self.status = match field(r, "name")? {
                    "Stop" => "Stopped",
                    "StopFailure" => "Failed",
                    _ => "Check Terminal",
                }
            }
            _ => unreachable!(),
        }
        Ok(())
    }

    // A hook can be lost, and Esc ends a reply without its final batch. Like
    // the journal, accept late batches for one more turn.
    fn begin_claude(&mut self) {
        let previous = self.began.replace(self.end()).unwrap_or(0);
        self.close_messages(previous.saturating_sub(self.first_entry));
    }

    // A permission request carries no call ID, and neither did any event of an
    // older launcher, which can record the start of a call before an update.
    // Match those to the open call with the same name.
    fn claude_call(&mut self, id: &str, name: &str, phase: &str) {
        let known = self.entries.iter().any(|entry| entry.is_call(id));
        let open = |entry: &&mut Entry| {
            matches!(entry, Entry::Tool { id: other, name: called, phase: now }
            if called == name && (id.is_empty() || other.is_empty()) && match phase {
                "PermissionRequest" => now == "PreToolUse",
                "PreToolUse" => false,
                _ => other.is_empty() && matches!(now.as_str(), "PreToolUse" | "PermissionRequest"),
            })
        };
        let turn = self
            .entries
            .iter()
            .rposition(|entry| matches!(entry, Entry::User(..)))
            .unwrap_or(0);
        if !known
            && let Some(Entry::Tool {
                id: other,
                phase: now,
                ..
            }) = self.entries[turn..].iter_mut().rfind(open)
        {
            phase.clone_into(now);
            if !id.is_empty() {
                id.clone_into(other);
            }
        } else {
            self.tool(id, Some(name), Some(phase));
        }
    }

    fn claude_batch(&mut self, key: &str, i: u64, delta: &str, done: bool) -> Result<(), String> {
        if !self
            .entries
            .iter()
            .rev()
            .any(|entry| matches!(entry,Entry::Message{id,..} if id==key))
        {
            // Claude writes before it calls tools, but the hook of a call can
            // finish before the hook of the text.
            let batch = self.batch.saturating_sub(self.first_entry);
            let own = |entry: &Entry| {
                matches!(entry, Entry::Tool { phase, .. }
                    if ![ASKED, SETTLED].contains(&phase.as_str()))
            };
            let other = self.entries.iter().rposition(|entry| !own(entry));
            let calls = other.map_or(0, |i| i + 1).max(batch);
            let open = self.entries[calls..].iter().any(|entry| {
                matches!(entry, Entry::Tool { phase, .. }
                    if ["PreToolUse", "PermissionRequest"].contains(&phase.as_str()))
            });
            let at = if open && !key.starts_with(summary::ID) {
                calls
            } else {
                self.entries.len()
            };
            let entry = self.new_message(key.into(), "", Some(0));
            self.insert(at, entry);
        }
        let Some(Entry::Message {
            body,
            display,
            next,
            ..
        }) = self
            .entries
            .iter_mut()
            .rfind(|entry| matches!(entry,Entry::Message{id,..} if id==key))
        else {
            unreachable!()
        };
        if next.is_none_or(|n| i < n)
            || self
                .waiting
                .insert((key.into(), i), (delta.into(), done))
                .is_some()
        {
            return Err(tr("Repeated Claude batch. Check Terminal.").into());
        }
        while let Some(n) = *next
            && let Some((text, last)) = self.waiting.remove(&(key.into(), n))
        {
            *display = None;
            body.push_str(&text);
            *next = (!last).then_some(n + 1);
        }
        Ok(())
    }

    fn chunk(&mut self, key: &str, text: &str) {
        // The agent chooses the ID. It must not look like one of ours, which
        // mark plans, answers and notices.
        if let Some(Entry::Message {
            body,
            id,
            display,
            next: Some(_),
            ..
        }) = self.entries.last_mut()
            && id.strip_prefix("acp:") == Some(key)
        {
            *display = None;
            body.push_str(text);
        } else {
            if self.live.is_some() {
                self.complete_chunk();
            }
            let entry = self.new_message(format!("acp:{key}"), text, Some(1));
            self.entries.push(entry);
        }
    }

    fn complete_chunk(&mut self) {
        if let Some(Entry::Message { next, display, .. }) = self.entries.last_mut()
            && next.take().is_some()
        {
            *display = None;
        }
    }

    // Session metadata survives the turn, unlike permissions and cancellation.
    fn reset_turn(&mut self) -> &mut Live {
        let live = self.live.as_mut().unwrap();
        *live = Live {
            metrics: live.metrics.take(),
            ..Live::default()
        };
        live
    }

    /// The agent refused the prompt or could not answer it. It takes another.
    pub(super) fn refused(&mut self, reason: String) -> Result<(), String> {
        self.source = Some(Source::Acp);
        self.complete_chunk();
        self.apply(Event::Idle)?;
        self.status_line(&reason);
        self.status = "Failed";
        // The banner goes away with the next message.
        self.reset_turn().issue = Some(reason);
        Ok(())
    }

    /// The key of a call of an ACP agent, which can use its ID again in another
    /// turn. An update can still belong to a call of an earlier turn.
    fn acp_call(&self, id: &str, started: bool) -> String {
        let new = format!("{}:{id}", self.conversation.prompts);
        if started {
            return new;
        }
        let known = self.entries.iter().rev().find_map(|entry| match entry {
            Entry::Tool { id: key, .. } => {
                let (_, own) = key.split_once(':')?;
                (own == id).then(|| key.clone())
            }
            _ => None,
        });
        known.unwrap_or(new)
    }

    pub(super) fn live_event(&mut self, event: super::super::acp::Event) -> Result<(), String> {
        use super::super::acp::Event as Wire;
        self.source = Some(Source::Acp);
        // An agent can write and call tools after its turn. That starts no new
        // one, and nothing would end it.
        let quiet = self.conversation.idle.then_some(self.status);
        match event {
            Wire::Ready => {
                // session/load may have replayed replies before startup finished.
                self.complete_chunk();
                self.apply(Event::Idle)?;
            }
            Wire::Status(info) => self.live.as_mut().unwrap().metrics = Some(info.into()),
            Wire::Submitted => {
                self.complete_chunk();
                self.reset_turn().running = true;
                self.apply(Event::Submitted { text: None })?;
            }
            Wire::Text { id, text } => {
                self.chunk(&id, &text);
                self.status = quiet.unwrap_or("Writing");
            }
            Wire::Tool {
                id,
                title,
                status,
                line,
                started,
            } => {
                self.complete_chunk();
                let id = self.acp_call(&id, started);
                if let Some(line) = line {
                    self.describe(vec![(id.clone(), calls::Detail::acp(&line))]);
                }
                self.tool(&id, title.as_deref(), status.as_deref());
                self.status = quiet.unwrap_or("Tool running");
            }
            Wire::Permission(key) => self.apply(Event::Permission {
                id: key.to_string(),
            })?,
            Wire::Resolved(key) => self.apply(Event::Resolved {
                id: key.to_string(),
            })?,
            Wire::Cancelling => {
                self.live.as_mut().unwrap().cancelling = true;
                self.status = "Stopping…";
            }
            Wire::Finished(reason) => {
                self.complete_chunk();
                self.apply(Event::Idle)?;
                self.reset_turn();
                self.status = match reason.as_str() {
                    "end_turn" => "Ready",
                    "cancelled" => "Interrupted",
                    "max_tokens" => "Token limit reached",
                    "max_turn_requests" => "Turn limit reached",
                    "refusal" => "Request declined",
                    _ => {
                        // The banner goes away with the next message.
                        self.status_line(&reason);
                        self.live.as_mut().unwrap().issue = Some(reason);
                        "Check response"
                    }
                };
            }
            Wire::Failed(message) => {
                self.complete_chunk();
                self.apply(Event::Failed)?;
                self.approvals.clear();
                self.reset_turn().issue = Some(message);
            }
        }
        Ok(())
    }

    pub(super) fn opencode_event(
        &mut self,
        event: super::super::opencode::Event,
    ) -> Result<(), String> {
        use super::super::opencode::Event as Wire;
        self.source = Some(Source::OpenCode);
        let live = self.live.as_mut().unwrap();
        match event {
            Wire::View {
                view,
                session,
                readonly,
                directory,
            } => {
                self.conversation.view = view;
                *live = Live {
                    readonly,
                    directory,
                    ..Live::default()
                };
                // Numbers of prompts and entries go on, so nothing that this
                // window sent can appear in the other conversation.
                self.discard(self.entries.len());
                self.start = self.first_entry;
                self.approvals.clear();
                self.set_session(session);
                self.status = "Connecting…";
            }
            Wire::Earlier => self.event_line(tr("Earlier messages are in Terminal")),
            Wire::Said(text) => self.apply(Event::Submitted { text: Some(text) })?,
            Wire::Submitted {
                view,
                session,
                text,
                directory,
            } => {
                self.conversation.view = view;
                live.directory = directory;
                live.ready = true;
                live.running = true;
                live.issue = None;
                self.set_session(Some(session));
                self.apply(Event::Submitted { text: Some(text) })?;
            }
            Wire::Queue(items) => live.queue = items,
            Wire::Ready | Wire::Working => {
                live.running = event == Wire::Working;
                self.status = if live.running { "Working" } else { "Ready" };
                if !std::mem::replace(&mut live.ready, true) {
                    // Nobody knows when the messages before this view came.
                    self.timed = self.end();
                }
            }
            Wire::Status(info) => live.metrics = Some(info.into()),
            Wire::Text { id, text } => self.apply(Event::MessageDelta { id, text })?,
            Wire::Reply { id, text } => self.apply(Event::Message { id, text })?,
            Wire::Tool(tool) => {
                // The user can run a command between two turns.
                let quiet = (!live.running).then_some(self.status);
                self.describe(vec![(tool.id.clone(), calls::Detail::opencode(&tool))]);
                self.apply(Event::Tool {
                    id: tool.id,
                    name: tool.name,
                    phase: tool.status,
                })?;
                self.status = quiet.unwrap_or(self.status);
            }
            Wire::Note(text) => self.event_line(&text),
            Wire::Moved { from, to } => {
                let line = format!("{}{}", notice::ID, self.first_entry + self.entries.len());
                live.moves.extend(from.map(|from| (line, from)));
                self.event_line(&format!("Moved to {to}"));
            }
            Wire::Compacted => self.event_line(tr("Context compacted")),
            Wire::Interrupted => self.status_line(tr("Interrupted")),
            // The observer leaves out repetitions, and the last one says why.
            Wire::Notice(text) => self.line(notice::STATUS, &text),
            Wire::Permission(key) => self.apply(Event::Permission {
                id: key.to_string(),
            })?,
            Wire::Resolved(key) => self.apply(Event::Resolved {
                id: key.to_string(),
            })?,
            Wire::Finished(reason) => {
                live.running = false;
                live.queue.clear();
                // An interruption ends a reply without its last part.
                for entry in &mut self.entries {
                    if let Entry::Message { next, display, .. } = entry
                        && next.take().is_some()
                    {
                        *display = None;
                    }
                }
                self.status = match reason.as_str() {
                    "cancelled" => {
                        self.status_line(tr("Interrupted"));
                        "Interrupted"
                    }
                    "failed" => {
                        self.status_line(tr("Failed"));
                        "Failed"
                    }
                    _ => "Ready",
                };
            }
            Wire::Issue(text) => {
                live.running = false;
                live.issue = Some(tr(&text).into());
                self.approvals.clear();
                self.status = "Check Terminal";
            }
        }
        let live = self.live.as_ref().unwrap();
        self.conversation.idle =
            self.approvals.is_empty() && live.ready && !live.running && live.issue.is_none();
        Ok(())
    }

    fn set_session(&mut self, session: Option<String>) {
        self.conversation.session = session.as_deref().map(SessionKey::new);
        self.session = session;
    }

    fn acp(&mut self, u: &Value) -> Result<(), String> {
        self.status = "Session updates";
        match field(u, "sessionUpdate")? {
            "agent_message_chunk" if u["content"]["type"] == "text" => {
                let text = field(&u["content"], "text")?;
                // Some agents send diagnostics on this same stream with no
                // message ID. Preserve bytes, without inferring their role.
                let key = u["messageId"].as_str().unwrap_or_default();
                self.chunk(key, text);
            }
            "tool_call" | "tool_call_update" => {
                // Some agents put a command of several lines in the title.
                let line = |key: &str| Some(calls::clip(u[key].as_str()?, calls::LINE));
                self.tool(
                    id(u, "toolCallId")?,
                    line("title").as_deref(),
                    line("status").as_deref(),
                );
            }
            "user_message_chunk" => {
                if let Some(Entry::Message { next, display, .. }) = self.entries.last_mut() {
                    *display = None;
                    *next = None;
                }
            }
            _ => {} // Thoughts, user input, raw tool arguments and results are private.
        }
        Ok(())
    }
}

pub(super) fn activity<'a>(
    source: Option<Source>,
    name: &'a str,
    phase: &str,
) -> (ActivityState, &'a str) {
    use ActivityState::*;
    let state = match (source, phase) {
        (Some(Source::Codex), "Started") => Started,
        (Some(Source::Codex), "Finished")
        | (Some(Source::Claude | Source::Agy), "PostToolUse" | SETTLED)
        | (Some(Source::Acp | Source::Adapter | Source::OpenCode), "completed") => Finished,
        (Some(Source::Claude | Source::Agy), "PreToolUse")
        | (Some(Source::Acp | Source::Adapter | Source::OpenCode), "pending") => Pending,
        (Some(Source::Claude), "PermissionRequest" | ASKED) => Attention,
        (Some(Source::Codex), "Failed")
        | (Some(Source::Claude | Source::Agy), "PostToolUseFailure" | "PermissionDenied")
        | (Some(Source::Acp | Source::Adapter | Source::OpenCode), "failed") => Failed,
        (Some(Source::Acp | Source::Adapter | Source::OpenCode), "in_progress") => Running,
        _ => Unknown,
    };
    let title = match (source, name) {
        (Some(Source::Codex), "commandExecution") | (Some(Source::Agy), "run_command") => {
            tr("Shell command")
        }
        (Some(Source::Codex), "fileChange") | (Some(Source::Agy), "edit_file" | "write_file") => {
            tr("File changes")
        }
        (Some(Source::Codex), "mcpToolCall") | (Some(Source::Agy), "call_mcp_tool") => {
            tr("MCP tool")
        }
        (Some(Source::Codex), "dynamicToolCall") => tr("Tool"),
        (Some(Source::Codex), "webSearch") | (Some(Source::Agy), "search_web") => tr("Web search"),
        (Some(Source::Codex), "imageView" | "imageGeneration") => tr("Image"),
        (Some(Source::Codex), "subAgentActivity") | (Some(Source::Agy), "invoke_subagent") => {
            tr("Agent")
        }
        (Some(Source::Agy), "grep_search" | "find_by_name") => tr("Search files"),
        (Some(Source::Agy), "list_dir") => tr("Folder"),
        (Some(Source::Agy), "read_url_content") => tr("Web page"),
        (Some(Source::Agy), "ask_question") => tr("Questions"),
        (Some(Source::OpenCode), "shell") => tr("Shell command"),
        (Some(Source::OpenCode), "subagent") => tr("Agent"),
        (Some(Source::OpenCode), "websearch") => tr("Web search"),
        (Some(Source::Codex | Source::OpenCode), QUESTION)
        | (Some(Source::Claude), "AskUserQuestion") => tr("Question"),
        (_, name) if crate::worker::caption(name, 120) => name,
        _ => tr("Tool event"),
    };
    (state, title)
}

/// The calls whose changes the program itself keeps.
pub(super) fn edits(source: Option<Source>, name: &str) -> bool {
    match source {
        Some(Source::Claude) => matches!(name, "Edit" | "MultiEdit" | "Write"),
        Some(Source::Codex) => name == "fileChange",
        Some(Source::OpenCode) => matches!(name, "edit" | "write" | "patch"),
        Some(Source::Agy) => matches!(name, "edit_file" | "write_file"),
        _ => false,
    }
}
