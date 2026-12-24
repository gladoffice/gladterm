//! Claude omits the call ID from PermissionRequest. Another call to the same
//! tool may finish without asking, so only a batch or lifecycle boundary can
//! settle a request. Chat and Sessions must agree on that boundary.
use serde_json::Value;
use std::collections::HashSet;

#[derive(Default)]
pub struct Approvals(HashSet<String>);

impl Approvals {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn apply(&mut self, row: &Value) {
        let agent = row["agent"].as_str().unwrap_or_default();
        match row["event"].as_str() {
            // A background task can report while a dialog waits. A subagent
            // that was stopped sends no other event.
            Some("submitted") if row["notice"].is_string() => {
                if let Some(task) = row["task"].as_str() {
                    self.0.remove(task);
                }
            }
            // An open dialog keeps the user from changing the conversation.
            Some("submitted" | "interrupt" | "ready") => self.0.clear(),
            Some("tool") if row["phase"] == "PermissionRequest" => {
                self.0.insert(agent.to_owned());
            }
            // Background subagents may still be waiting when the parent stops.
            Some("hook") => match row["name"].as_str() {
                Some("PostToolBatch" | "Stop" | "StopFailure") => {
                    self.0.remove(agent);
                }
                Some("SubagentStop") if !agent.is_empty() => {
                    self.0.remove(agent);
                }
                _ => {}
            },
            _ => {}
        }
    }
}
