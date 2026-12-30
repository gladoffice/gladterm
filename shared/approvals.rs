//! Claude omits the call ID from PermissionRequest. Another call to the same
//! tool may finish without asking, so only a batch or lifecycle boundary can
//! settle a request. Chat and Sessions must agree on that boundary.
use serde_json::Value;
use std::collections::HashSet;

#[derive(Default)]
pub struct Approvals(HashSet<(String, String)>);

impl Approvals {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    // The desktop also checks the kind of dialog against the hook.
    #[allow(dead_code)]
    pub fn tools(&self) -> impl Iterator<Item = &String> {
        self.0.iter().map(|(_, tool)| tool)
    }

    fn settle(&mut self, agent: &str) {
        self.0.retain(|(owner, _)| owner != agent);
    }

    pub fn apply(&mut self, row: &Value) {
        let agent = row["agent"].as_str().unwrap_or_default();
        match row["event"].as_str() {
            // A background task can report while a dialog waits. A subagent
            // that was stopped sends no other event.
            Some("submitted") if row["notice"].is_string() => {
                if let Some(task) = row["task"].as_str() {
                    self.settle(task);
                }
            }
            // An open dialog keeps the user from changing the conversation.
            Some("submitted" | "interrupt" | "ready") => self.0.clear(),
            Some("tool") if row["phase"] == "PermissionRequest" => {
                let tool = row["name"].as_str().unwrap_or_default();
                self.0.insert((agent.to_owned(), tool.to_owned()));
            }
            // Background subagents may still be waiting when the parent stops.
            Some("hook") => match row["name"].as_str() {
                Some("PostToolBatch" | "Stop" | "StopFailure") => {
                    self.settle(agent);
                }
                Some("SubagentStop") if !agent.is_empty() => {
                    self.settle(agent);
                }
                _ => {}
            },
            _ => {}
        }
    }
}
