//! Test expectations from the CLI input and the operator's observations.
//! Do not infer success or permission from the journal under test.
use crate::overview::State::{self, *};
use serde_json::Value;

pub fn states(case: &Value) -> impl Iterator<Item = State> {
    let (mut idle, mut waits, mut end) = (false, false, Ready);
    case["steps"].as_array().unwrap().iter().map(move |step| {
        idle = step["idle"].as_bool().unwrap_or(idle);
        waits = step["waits"].as_bool().unwrap_or(waits);
        let input = &step["in"];
        let log = &step["log"];
        let params = &input["params"];
        if step["idle"] == true {
            end = match input["hook_event_name"].as_str().or(log["name"].as_str()) {
                _ if input["type"] == "session.execution.interrupted" => Interrupted,
                _ if input["type"] == "session.execution.failed" => Failed,
                _ if input["type"] == "session.execution.succeeded" => Completed,
                Some("Stop") => Completed,
                Some("StopFailure") => Failed,
                Some("Interrupt") => Interrupted,
                Some("SessionStart") => Ready,
                _ if input["method"] == "turn/completed" || log["event"] == "turn/completed" => {
                    match params["turn"]["status"].as_str().or(log["status"].as_str()) {
                        Some("completed") => Completed,
                        Some("interrupted") => Interrupted,
                        Some("failed") => Failed,
                        other => panic!("Unknown outcome {other:?}"),
                    }
                }
                _ => end,
            };
        }
        if waits {
            Approval
        } else if idle {
            end
        } else if input["method"] == "error" && params["willRetry"] == false {
            Unavailable
        } else {
            Working
        }
    })
}
