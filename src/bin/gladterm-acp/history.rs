//! Saved sessions are discovered only by explicit request. Loading a session
//! can stream historical events before its response. Buffer displayable text
//! separately until the agent confirms success, without advancing live turns.
use super::{Agent, Event, Log, Result, diagnostic, status};
use gladterm_control::json::LOST;
use serde_json::{Value, json};
use std::collections::{HashSet, VecDeque};
use std::io::{self, Write};

impl Agent {
    pub(super) async fn list_sessions(&mut self, query: &str) -> Result<()> {
        let caps = self.initialize().await?;
        if !caps["sessionCapabilities"]["list"].is_object() {
            return Err("This agent cannot list ACP sessions. Use its original CLI.".into());
        }
        let cwd = std::env::current_dir()?;
        let mut params = json!({"cwd": cwd});
        let mut cursors = HashSet::new();
        let mut any = false;
        let mut out = io::stdout();
        loop {
            let page = self
                .setup(2 + cursors.len() as u64, "session/list", params.clone())
                .await?;
            let sessions = page["sessions"]
                .as_array()
                .ok_or("Missing ACP sessions. Check the agent version.")?;
            for row in sessions {
                if row["cwd"].as_str().map(std::path::Path::new) != Some(cwd.as_path()) {
                    continue;
                }
                let id = row["sessionId"]
                    .as_str()
                    .filter(|id| !id.trim().is_empty())
                    .filter(|id| !id.contains(|c: char| c.is_control() || c == LOST))
                    .ok_or("Invalid ACP session ID. Check the agent version.")?;
                let field = |key: &str| diagnostic(row[key].as_str().unwrap_or_default());
                let title = field("title");
                if !query.is_empty()
                    && !id.to_lowercase().contains(query)
                    && !title.to_lowercase().contains(query)
                {
                    continue;
                }
                if !any {
                    writeln!(out, "SESSION ID\tUPDATED\tTITLE")?;
                    any = true;
                }
                writeln!(out, "{id}\t{}\t{title}", field("updatedAt"))?;
            }
            if page["nextCursor"].is_null() {
                break;
            }
            let cursor = page["nextCursor"]
                .as_str()
                .filter(|cursor| !cursor.contains(LOST))
                .ok_or("Invalid ACP cursor. Check the agent version.")?;
            if !cursors.insert(cursor.to_owned()) {
                return Err(
                    "The agent repeated a page cursor. The session list may be incomplete.".into(),
                );
            }
            params["cursor"] = json!(cursor);
        }
        if !any {
            if query.is_empty() {
                writeln!(out, "No saved ACP sessions in this directory.")?;
            } else {
                writeln!(out, "No matching ACP sessions. Try another title or ID.")?;
            }
        }
        Ok(())
    }
}

// Limit each reply even after JSON escaping. Retain the newest replies and
// release the buffer on either startup failure or successful handoff to Chat.
const REPLY_BYTES: usize = 64 * 1024;
const REPLIES: usize = 32;

#[derive(Default)]
pub(super) struct Replay {
    replies: VecDeque<String>,
    message: Option<String>,
    clipped: bool,
}

impl Replay {
    pub(super) fn update(&mut self, update: &Value) {
        if status::from_child(update) {
            return;
        }
        match update["sessionUpdate"].as_str() {
            Some("user_message_chunk" | "tool_call") => self.message = None,
            Some("agent_message_chunk") if update["content"]["type"] == "text" => {
                let Some(text) = update["content"]["text"].as_str().filter(|s| !s.is_empty())
                else {
                    return;
                };
                let id = update["messageId"].as_str().unwrap_or_default();
                if self.message.as_deref() != Some(id) {
                    self.message = Some(id.to_owned());
                    self.clipped = false;
                    if self.replies.len() == REPLIES {
                        self.replies.pop_front();
                    }
                    self.replies.push_back(String::new());
                }
                if self.clipped {
                    return;
                }
                let reply = self.replies.back_mut().unwrap();
                let remaining = REPLY_BYTES - reply.len();
                if text.len() <= remaining {
                    reply.push_str(text);
                } else {
                    reply.push_str(&text[..text.floor_char_boundary(remaining)]);
                    reply.push('…');
                    self.clipped = true;
                }
            }
            _ => {}
        }
    }

    pub(super) fn publish(self, log: &mut Log) -> Result<()> {
        for (i, text) in self.replies.into_iter().enumerate() {
            log.append(Event::Text {
                id: format!("history-{i}"),
                text,
            })?;
        }
        Ok(())
    }
}
