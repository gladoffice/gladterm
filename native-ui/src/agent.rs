//! Read-only projections of selected, user-provided event streams.
//! Never classify text as a command, permission request or lifecycle event.
use super::{MAX_BLOCKS, Screen, lens::paragraph};
use gladterm_plugin::{ActivityState, Section, SectionKind};
use serde_json::Value;

#[derive(Clone, Copy, PartialEq)]
enum Source {
    Claude,
    Codex,
    Acp,
}

enum Entry {
    Message {
        id: String,
        body: String,
        next: Option<u64>,
    },
    Tool {
        id: String,
        name: String,
        phase: String,
    },
}

#[derive(Default)]
pub(super) struct Reader {
    source: Option<Source>,
    session: Option<String>,
    turn: Option<String>,
    entries: Vec<Entry>,
    // Keep section identities distinct when Codex replaces an entire turn
    // between two redraws, even if the same tool runs again.
    first_entry: usize,
    status: &'static str,
    approvals: std::collections::HashSet<Value>,
    codex_completed: bool,
}

fn field<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v[key]
        .as_str()
        .ok_or_else(|| format!("Missing {key} in event. Check the adapter."))
}

fn id<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    let value = field(v, key)?;
    if value.is_empty() {
        return Err(format!("Empty {key}. Check the adapter."));
    }
    Ok(value)
}

impl Reader {
    pub fn update(&mut self, records: Vec<Value>) -> Result<Screen, String> {
        for r in records {
            let name = r["event"].as_str().unwrap_or("");
            let (source, session) = match name {
                "message" | "tool" | "interrupt" | "hook" | "ready" => {
                    (Source::Claude, id(&r, "session_id")?)
                }
                "observer/changed" => {
                    return Err("Conversation changed. Use Terminal or start another gladterm codex session.".into());
                }
                "observer/error" => {
                    return Err("Observer disconnected. Continue in Terminal.".into());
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
                _ if r["method"] == "session/update" => {
                    (Source::Acp, id(&r["params"], "sessionId")?)
                }
                _ => {
                    return Err(
                        "Unknown record. Select a matching --plugin or check the event log.".into(),
                    );
                }
            };
            if self.source.is_some_and(|s| s != source)
                || self.session.as_deref().is_some_and(|s| s != session)
            {
                return Err(
                    "Mixed sessions. Attach a separate event file for each session.".into(),
                );
            }
            self.source = Some(source);
            if self.session.is_none() {
                self.session = Some(session.into());
            }
            match source {
                Source::Claude => self.claude(name, &r)?,
                Source::Codex => self.codex(name, &r)?,
                Source::Acp => self.acp(&r["params"]["update"])?,
            }
            if self.entries.len() > MAX_BLOCKS - 2 {
                return Err(
                    "Too many events. Continue in Terminal or attach a shorter log.".into(),
                );
            }
        }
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
        if let Some(Entry::Message { body, next, .. }) = found {
            if next.is_none() || index.is_some_and(|i| Some(i) != *next) {
                return Err("Missing or repeated message batch. Check Terminal.".into());
            }
            // Codex sends the complete item even after a late attachment.
            if index.is_none() && final_batch {
                body.clear();
            }
            body.push_str(delta);
            *next = if final_batch {
                None
            } else {
                next.map(|i| i + 1)
            };
        } else {
            if index.is_some_and(|i| i != 0) {
                return Err("Missing the first Claude batch. Check Terminal.".into());
            }
            self.entries.push(Entry::Message {
                id: id.into(),
                body: delta.into(),
                next: (!final_batch).then_some(1),
            });
        }
        Ok(())
    }

    fn codex(&mut self, name: &str, r: &Value) -> Result<(), String> {
        // A new activity, including an approval, withdraws the review hint.
        // Never derive it from a message or the displayed status label.
        self.codex_completed = match name {
            "turn/completed" => r["status"] == "completed" && self.approvals.is_empty(),
            "thread/status/changed" => self.codex_completed && r["status"] == "idle",
            _ => false,
        };
        if name.starts_with("turn/")
            || name.starts_with("item/") && !name.ends_with("/requestApproval")
        {
            let id = id(r, "turnId")?;
            if name == "turn/started" && self.turn.as_deref() != Some(id) {
                self.first_entry += self.entries.len();
                self.entries.clear();
                self.approvals.clear();
                self.turn = Some(id.into());
            }
            if self.turn.get_or_insert_with(|| id.into()) != id {
                return Err("Out-of-order Codex turn. Check the original terminal.".into());
            }
        }
        match name {
            "observer/ready" => {
                self.status = if r["status"] == "active" {
                    "Working"
                } else {
                    "Observer connected"
                }
            }
            "turn/started" => self.status = "Working",
            "item/agentMessage/delta" | "item/completed" if r["item"] == "agentMessage" => {
                let done = name == "item/completed";
                self.message(id(r, "itemId")?, field(r, "text")?, None, done)?;
                self.status = if done { "Message received" } else { "Writing" };
            }
            "item/started" | "item/completed"
                if matches!(
                    r["item"].as_str(),
                    Some("commandExecution" | "fileChange" | "mcpToolCall" | "webSearch")
                ) =>
            {
                let phase = if name == "item/started" {
                    "Started"
                } else {
                    "Finished"
                };
                self.tool(id(r, "itemId")?, r["item"].as_str(), Some(phase));
            }
            "turn/completed" => {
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
                    return Err("Missing request ID. Check permissions in Terminal.".into());
                }
                if n == "serverRequest/resolved" {
                    self.approvals.remove(key);
                } else {
                    self.approvals.insert(key.clone());
                }
            }
            "error" => self.status = "Check Terminal",
            _ => {}
        }
        Ok(())
    }

    fn claude(&mut self, name: &str, r: &Value) -> Result<(), String> {
        match name {
            "ready" => self.status = "Session started",
            "message" => {
                let i = r["index"].as_u64().ok_or("Check the Claude batch index.")?;
                let done = r["final"].as_bool().ok_or("Check the Claude final flag.")?;
                self.message(id(r, "message_id")?, field(r, "delta")?, Some(i), done)?;
                self.status = if done { "Message received" } else { "Writing" };
            }
            "tool" => {
                let phase = field(r, "phase")?;
                self.status = if phase == "PermissionRequest" {
                    "Check permissions in Terminal"
                } else {
                    "Tool event"
                };
                self.entries.push(Entry::Tool {
                    id: String::new(),
                    name: field(r, "name")?.into(),
                    phase: phase.into(),
                });
            }
            "interrupt" => self.status = "Interrupted",
            "hook" => {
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

    fn acp(&mut self, u: &Value) -> Result<(), String> {
        self.status = "Session updates";
        match field(u, "sessionUpdate")? {
            "agent_message_chunk" if u["content"]["type"] == "text" => {
                let text = field(&u["content"], "text")?;
                // Some agents send diagnostics on this same stream with no
                // message ID. Preserve bytes, without inferring their role.
                let key = u["messageId"].as_str().unwrap_or_default();
                if let Some(Entry::Message {
                    body,
                    id,
                    next: Some(_),
                }) = self.entries.last_mut()
                    && id == key
                {
                    body.push_str(text);
                } else {
                    self.entries.push(Entry::Message {
                        id: key.into(),
                        body: text.into(),
                        next: Some(1),
                    });
                }
            }
            "tool_call" | "tool_call_update" => {
                self.tool(
                    id(u, "toolCallId")?,
                    u["title"].as_str(),
                    u["status"].as_str(),
                );
            }
            "user_message_chunk" => {
                if let Some(Entry::Message { next, .. }) = self.entries.last_mut() {
                    *next = None;
                }
            }
            _ => {} // Thoughts, user input, raw tool arguments and results are private.
        }
        Ok(())
    }

    // Only the two sources with stable call IDs can update in place. A log
    // opened mid-turn may start with a completion or a partial ACP update.
    fn tool(&mut self, key: &str, title: Option<&str>, status: Option<&str>) {
        if let Some(Entry::Tool { name, phase, .. }) = self
            .entries
            .iter_mut()
            .find(|e| matches!(e,Entry::Tool{id,..} if id==key))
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
                name: title.unwrap_or("Tool").into(),
                phase: status.unwrap_or("Status unknown").into(),
            });
        }
    }

    fn screen(&self) -> Result<Screen, String> {
        let title = match self.source {
            None => "Session events",
            Some(Source::Claude) => "Claude Code",
            Some(Source::Codex) => "Codex",
            Some(Source::Acp) => "ACP",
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
            readonly: !self.codex_completed,
            blocks: vec![
                paragraph(title.into(), "title"),
                paragraph(status.into(), style),
            ],
            ..Screen::default()
        };
        for (i, entry) in self.entries.iter().enumerate() {
            let i = self.first_entry + i;
            match entry {
                Entry::Message { body, .. } if !body.is_empty() => {
                    let start = screen.blocks.len();
                    for line in body.lines() {
                        if screen.blocks.len() >= MAX_BLOCKS {
                            return Err(
                                "Too many lines. Continue in Terminal or attach a shorter log."
                                    .into(),
                            );
                        }
                        screen.blocks.push(paragraph(line.into(), "body"));
                    }
                    screen.sections.push(Section {
                        id: format!("message-{i}"),
                        title: if self.source == Some(Source::Acp) {
                            "Agent stream"
                        } else {
                            "Assistant"
                        }
                        .into(),
                        kind: SectionKind::Card,
                        start,
                        count: screen.blocks.len() - start,
                        facts: vec![],
                        actions: vec![],
                    });
                }
                Entry::Tool { name, phase, .. } => {
                    use ActivityState::*;
                    let state = match (self.source, phase.as_str()) {
                        (Some(Source::Codex), "Started") => Started,
                        (Some(Source::Codex), "Finished")
                        | (Some(Source::Claude), "PostToolUse")
                        | (Some(Source::Acp), "completed") => Finished,
                        (Some(Source::Claude), "PreToolUse") | (Some(Source::Acp), "pending") => {
                            Pending
                        }
                        (Some(Source::Claude), "PermissionRequest" | "PermissionDenied") => {
                            Attention
                        }
                        (Some(Source::Claude), "PostToolUseFailure")
                        | (Some(Source::Acp), "failed") => Failed,
                        (Some(Source::Acp), "in_progress") => Running,
                        _ => Unknown,
                    };
                    let title = match (self.source, name.as_str()) {
                        (Some(Source::Codex), "commandExecution") => "Shell command",
                        (Some(Source::Codex), "fileChange") => "File changes",
                        (Some(Source::Codex), "mcpToolCall") => "MCP tool",
                        (Some(Source::Codex), "webSearch") => "Web search",
                        (_, name) if super::caption(name, 120) => name,
                        _ => "Tool event",
                    };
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
