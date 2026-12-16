//! Project managed logs only when an overview is requested. Read the original
//! file descriptor off the PTY reactor. A log record can never authorize input.
use crate::{
    event_log::{Batch, LIMIT, Revision},
    overview::State,
};
use serde_json::Value;
use std::{collections::HashSet, fs::File, io, os::unix::fs::FileExt};

pub struct Activity {
    file: File,
    offset: u64,
    state: State,
    notice: Option<(u64, State)>,
    pending: HashSet<String>,
}

impl Activity {
    pub fn new(file: File) -> Self {
        Self {
            file,
            offset: 0,
            state: State::Unknown,
            notice: None,
            pending: HashSet::new(),
        }
    }

    pub fn read(&mut self) -> (State, Option<(u64, State)>) {
        if self.state != State::Unavailable && self.advance().is_err() {
            self.finish(State::Unavailable);
        }
        let state = if self.pending.is_empty() {
            self.state
        } else {
            State::Approval
        };
        let notice = self
            .notice
            .filter(|&(_, kind)| kind != State::Approval || state == State::Approval);
        (state, notice)
    }

    // Read only from the file opened at spawn. The client never supplies a path.
    fn suffix(&self, after: u64) -> io::Result<(Revision, Vec<u8>)> {
        let revision = Revision::new(&self.file.metadata()?);
        if revision.bytes < after || revision.bytes > LIMIT {
            return Err(io::Error::other("Event stream replaced or too large"));
        }
        let mut bytes = vec![0; (revision.bytes - after) as usize];
        self.file.read_exact_at(&mut bytes, after)?;
        Ok((revision, bytes))
    }

    pub fn chat_events(&self, after: u64) -> io::Result<Batch> {
        let (revision, mut bytes) = self.suffix(after)?;
        // A producer can be halfway through a UTF-8 character or record.
        bytes.truncate(bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1));
        let text = String::from_utf8(bytes).map_err(io::Error::other)?;
        Ok(Batch { revision, text })
    }

    fn advance(&mut self) -> io::Result<()> {
        let (_, bytes) = self.suffix(self.offset)?;
        for line in bytes.split_inclusive(|b| *b == b'\n') {
            if !line.ends_with(b"\n") {
                break;
            }
            self.offset += line.len() as u64;
            let event: Value = serde_json::from_slice(line)?;
            self.apply(&event);
            if self.state == State::Unavailable {
                break;
            }
        }
        Ok(())
    }

    fn finish(&mut self, state: State) {
        self.pending.clear();
        self.state = state;
        if state != State::Unknown {
            self.notice = Some((self.offset, state));
        }
    }

    fn apply(&mut self, e: &Value) {
        use State::*;
        let kind = e["event"].as_str().unwrap_or_default();
        let phase = e["phase"].as_str().unwrap_or_default();
        match kind {
            "observer/error" | "observer/changed" => self.finish(Unavailable),
            "ready" => self.state = Ready,
            "submitted" | "turn/started" => {
                self.pending.clear();
                self.state = Working;
            }
            "observer/ready" | "thread/status/changed" => match e["status"].as_str() {
                Some("active") => self.state = Working,
                Some("idle") if self.state == Unknown => self.state = Ready,
                _ => {}
            },
            "permission"
            | "item/permissions/requestApproval"
            | "item/fileChange/requestApproval"
            | "item/commandExecution/requestApproval" => {
                let key = if kind == "permission" {
                    &e["data"]
                } else {
                    &e["requestId"]
                };
                if self.pending.insert(key.to_string()) {
                    self.notice = Some((self.offset, Approval));
                }
            }
            "resolved" | "serverRequest/resolved" => {
                let key = if kind == "resolved" {
                    &e["data"]
                } else {
                    &e["requestId"]
                };
                self.pending.remove(&key.to_string());
            }
            "tool" if phase == "PermissionRequest" => {
                self.pending.insert(e["name"].to_string());
                self.notice = Some((self.offset, Approval));
            }
            "tool"
                if matches!(
                    phase,
                    "PostToolUse" | "PostToolUseFailure" | "PermissionDenied"
                ) =>
            {
                self.pending.remove(&e["name"].to_string());
            }
            "interrupt" => self.finish(Interrupted),
            "hook" if e["name"] == "StopFailure" => self.finish(Failed),
            "hook" if e["name"] == "Stop" => self.finish(Completed),
            "turn/completed" => self.finish(match e["status"].as_str() {
                Some("completed") => Completed,
                Some("interrupted") => Interrupted,
                Some("failed") => Failed,
                _ => Unknown,
            }),
            "finished" => self.finish(match e["data"].as_str() {
                Some("end_turn") => Completed,
                Some("cancelled" | "max_tokens" | "max_turn_requests" | "refusal") => Interrupted,
                _ => Unknown,
            }),
            "failed" | "error" => self.finish(Failed),
            _ => {}
        }
    }
}

use crate::{overview::Summary, session::Session};
use std::sync::{Arc, Mutex};

type Report = (Summary, Option<Arc<Mutex<Activity>>>);

pub fn summary(id: u64, session: &Session) -> Report {
    let exited = session.exit.borrow().is_some();
    let program = if exited {
        None
    } else {
        session.foreground().map(|f| f.program)
    };
    let reader = session
        .events
        .as_ref()
        .map(|e| e.reader.as_str())
        .unwrap_or_default();
    let managed = match reader {
        "claude" | "codex" => Some(reader),
        _ => reader.strip_prefix("acp:"),
    };
    let agent = managed
        .or_else(|| reader.strip_suffix(".chat.lua"))
        .or_else(|| {
            program
                .as_deref()
                .filter(|name| matches!(*name, "claude" | "codex" | "opencode"))
        })
        .map(str::to_owned);
    let tracker = session
        .events
        .as_ref()
        .filter(|_| managed.is_some() && !exited)
        .map(|e| e.activity.clone());
    let state = if exited {
        State::Exited
    } else if agent.is_some() || program.is_none() {
        State::Unknown
    } else {
        State::Running
    };
    (
        Summary {
            id,
            pid: session.pid,
            controlled: session.controlled(),
            directory: session
                .cwd
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            workspace: session.workspace.clone(),
            program,
            agent,
            state,
            notice: None,
        },
        tracker,
    )
}

pub fn collect(jobs: Vec<Report>) -> Vec<Summary> {
    let mut sessions: Vec<_> = jobs
        .into_iter()
        .map(|(mut entry, tracker)| {
            if let Some(tracker) = tracker {
                (entry.state, entry.notice) = tracker.lock().unwrap().read();
            }
            entry
        })
        .collect();
    sessions.sort_by_key(|s| s.id);
    sessions
}

#[cfg(test)]
mod tests {
    use super::*;
    use State::*;
    use std::io::Write;

    fn log() -> (Activity, File) {
        let file = tempfile::tempfile().unwrap();
        (Activity::new(file.try_clone().unwrap()), file)
    }

    #[test]
    fn codex_concurrent_requests_and_split_records() {
        let (mut tracker, mut file) = log();
        file.write_all(
            br#"{"event":"turn/started"}
{"event":"item/commandExecution/requestApproval","requestId":1}
{"event":"item/fileChange/requestApproval","requestId":"two"}
{"event":"serverRequest/resolved","requestId":1}
{"event":"serverRequest/resolved","requestId":"#,
        )
        .unwrap();
        let first = tracker.read();
        assert_eq!(first.0, Approval);
        assert_eq!(tracker.read(), first);
        file.write_all(b"\"two\"}\n").unwrap();
        assert_eq!(tracker.read(), (Working, None));
        file.write_all(
            br#"{"event":"turn/completed","status":"failed"}
"#,
        )
        .unwrap();
        assert_eq!(tracker.read().0, Failed);
    }

    #[test]
    fn unknown_turn_outcomes_clear_approvals_without_announcing_completion() {
        for (request, finish) in [
            (
                r#"{"event":"item/permissions/requestApproval","requestId":1}"#,
                r#"{"event":"turn/completed","status":"other"}"#,
            ),
            (
                r#"{"event":"permission","data":1}"#,
                r#"{"event":"finished","data":"other"}"#,
            ),
        ] {
            let (mut tracker, mut file) = log();
            writeln!(file, "{request}").unwrap();
            assert_eq!(tracker.read().0, Approval);
            writeln!(file, "{finish}").unwrap();
            assert_eq!(tracker.read(), (Unknown, None));
        }
    }

    #[test]
    fn acp_finished_and_log_loss_do_not_leave_pending_permission() {
        let (mut tracker, mut file) = log();
        file.write_all(
            br#"{"event":"submitted"}
{"event":"permission","data":5}
{"event":"resolved","data":5}
{"event":"finished","data":"end_turn"}
"#,
        )
        .unwrap();
        assert_eq!(tracker.read().0, Completed);
        file.write_all(
            br#"{"event":"submitted"}
{"event":"permission","data":6}
"#,
        )
        .unwrap();
        assert_eq!(tracker.read().0, Approval);
        file.set_len(0).unwrap();
        assert_eq!(tracker.read().0, Unavailable);
    }

    #[test]
    fn claude_hook_clears_review_and_distinguishes_fast_turns() {
        let (mut tracker, mut file) = log();
        file.write_all(
            br#"{"event":"submitted"}
{"event":"tool","phase":"PermissionRequest","name":"Read"}
"#,
        )
        .unwrap();
        assert_eq!(tracker.read().0, Approval);
        file.write_all(
            br#"{"event":"tool","phase":"PermissionDenied","name":"Read"}
"#,
        )
        .unwrap();
        assert_eq!(tracker.read(), (Working, None));
        let stop = b"{\"event\":\"hook\",\"name\":\"Stop\"}\n";
        file.write_all(stop).unwrap();
        let first = tracker.read();
        file.write_all(b"{\"event\":\"submitted\"}\n").unwrap();
        file.write_all(stop).unwrap();
        let second = tracker.read();
        assert_eq!(second.0, Completed);
        assert_ne!(first.1, second.1);
    }
}
