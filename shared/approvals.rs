//! One rule for Claude approvals, shared by Chat and Sessions.
//! Hooks name a tool and its subagent but not the call. Count the requests for
//! each name. A parallel call that needed no approval can settle one early.
use serde_json::Value;
use std::collections::HashMap;

#[derive(Default)]
pub struct Approvals(HashMap<(String, String), usize>);

impl Approvals {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn apply(&mut self, row: &Value) {
        let text = |key: &str| row[key].as_str().unwrap_or_default().to_owned();
        match row["event"].as_str() {
            Some("submitted" | "interrupt") => self.0.clear(),
            // A background subagent can still be waiting after its parent stops.
            Some("hook") if matches!(row["name"].as_str(), Some("Stop" | "StopFailure")) => {
                self.0.retain(|(agent, _), _| !agent.is_empty());
            }
            Some("hook") if row["name"] == "SubagentStop" => {
                let stopped = text("agent");
                self.0
                    .retain(|(agent, _), _| agent.is_empty() || *agent != stopped);
            }
            Some("tool") => {
                let key = (text("agent"), text("name"));
                match row["phase"].as_str() {
                    Some("PermissionRequest") => *self.0.entry(key).or_default() += 1,
                    Some("PostToolUse" | "PostToolUseFailure" | "PermissionDenied") => {
                        if let Some(count) = self.0.get_mut(&key) {
                            *count -= 1;
                            if *count == 0 {
                                self.0.remove(&key);
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}
