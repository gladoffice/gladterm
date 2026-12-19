//! Project managed logs only when an overview is requested. Read the original
//! file descriptor off the PTY reactor. A log record can never authorize input.
use crate::{event_log::Batch, overview::State};
use serde_json::Value;
use std::{
    collections::HashSet,
    fs::File,
    io,
    sync::{Arc, Mutex},
};

#[path = "../shared/approvals.rs"]
mod approvals;
use approvals::Approvals;

type Status = (State, Option<(u64, State)>);

pub struct Activity {
    reader: Mutex<Reader>,
    latest: Mutex<Status>,
}

struct Reader {
    file: File,
    offset: u64,
    state: State,
    notice: Option<(u64, State)>,
    pending: HashSet<String>,
    requests: Approvals,
}

impl Activity {
    pub fn new(file: File) -> Self {
        Self {
            reader: Mutex::new(Reader {
                file,
                offset: 0,
                state: State::Unknown,
                notice: None,
                pending: HashSet::new(),
                requests: Approvals::default(),
            }),
            latest: Mutex::new((State::Unknown, None)),
        }
    }

    // A remote Chat read can be waiting for a writer on the same descriptor.
    // Publish only a complete update, even if a writer steps in between batches.
    fn read(&self) -> Status {
        if let Ok(mut reader) = self.reader.try_lock()
            && let Some(status) = reader.read()
        {
            *self.latest.lock().unwrap() = status;
            return status;
        }
        *self.latest.lock().unwrap()
    }

    // Read only from the file opened at spawn. The client never supplies a path.
    pub fn chat_events(&self, after: u64) -> io::Result<Batch> {
        Batch::read(&self.reader.lock().unwrap().file, after)
    }
}

impl Reader {
    fn read(&mut self) -> Option<Status> {
        if self.state != State::Unavailable
            && let Err(error) = self.advance()
        {
            if error.kind() == io::ErrorKind::WouldBlock {
                return None;
            }
            self.finish(State::Unavailable);
        }
        let state = if self.pending.is_empty() && self.requests.is_empty() {
            self.state
        } else {
            State::Approval
        };
        let notice = self
            .notice
            .filter(|&(_, kind)| kind != State::Approval || state == State::Approval);
        Some((state, notice))
    }

    fn advance(&mut self) -> io::Result<()> {
        loop {
            self.file.try_lock_shared()?;
            let batch = Batch::read_locked(&self.file, self.offset)?;
            if batch.start() != self.offset {
                self.finish(State::Unknown);
                self.notice = None;
                self.offset = batch.start();
            }
            for line in batch.text.split_inclusive('\n') {
                self.offset += line.len() as u64;
                let event: Value = serde_json::from_str(line)?;
                self.apply(&event);
                if self.state == State::Unavailable {
                    return Ok(());
                }
            }
            if !batch.more {
                return Ok(());
            }
        }
    }

    fn finish(&mut self, state: State) {
        self.pending.clear();
        // The log ended or skipped ahead. Nothing in it can settle a request.
        if matches!(state, State::Unavailable | State::Unknown) {
            self.requests = Approvals::default();
        }
        // A successful turn is a notification. The conversation can take another turn.
        self.state = if state == State::Completed {
            State::Ready
        } else {
            state
        };
        if state != State::Unknown {
            self.notice = Some((self.offset, state));
        }
    }

    fn apply(&mut self, e: &Value) {
        use State::*;
        let kind = e["event"].as_str().unwrap_or_default();
        self.requests.apply(e);
        match kind {
            "observer/error" | "observer/changed" => self.finish(Unavailable),
            "observer/listening" if self.state == Unknown => self.state = Ready,
            "ready" => self.state = Ready,
            "turn/started" => self.state = Working,
            "submitted" => {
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
            "tool" if e["phase"] == "PermissionRequest" => {
                self.notice = Some((self.offset, Approval));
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

type Report = (Summary, Option<Arc<Activity>>);

pub fn summary(id: u64, session: &Session) -> Report {
    let exited = session.exit.borrow().is_some();
    let program = if exited {
        None
    } else {
        session.foreground().map(|f| f.program)
    };
    let events = session.events.borrow();
    let reader = events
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
    let tracker = events
        .as_ref()
        .filter(|_| managed.is_some() && !exited)
        .map(|e| e.activity.clone());
    let (reported, notice) = session.reported_activity();
    let state = if exited {
        State::Exited
    } else if let Some(state) = reported {
        state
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
            directory: events
                .as_ref()
                .and_then(|e| e.inline_cwd.clone())
                .or_else(|| {
                    session
                        .cwd
                        .as_ref()
                        .map(|p| p.to_string_lossy().into_owned())
                }),
            workspace: session.workspace.clone(),
            program,
            agent,
            state,
            notice: if exited { None } else { notice },
        },
        tracker,
    )
}

pub fn collect(jobs: Vec<Report>) -> Vec<Summary> {
    let mut sessions: Vec<_> = jobs
        .into_iter()
        .map(|(mut entry, tracker)| {
            if let Some(tracker) = tracker {
                (entry.state, entry.notice) = tracker.read();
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
    fn codex_listening_is_ready_before_the_first_turn() {
        let (tracker, mut file) = log();
        writeln!(file, r#"{{"event":"observer/listening"}}"#).unwrap();
        assert_eq!(tracker.read(), (Ready, None));
        writeln!(file, r#"{{"event":"turn/started"}}"#).unwrap();
        assert_eq!(tracker.read(), (Working, None));
    }

    #[test]
    fn a_new_codex_turn_does_not_resolve_a_pending_request() {
        let (tracker, mut file) = log();
        writeln!(
            file,
            r#"{{"event":"item/permissions/requestApproval","requestId":1}}"#
        )
        .unwrap();
        writeln!(file, r#"{{"event":"turn/started"}}"#).unwrap();
        assert_eq!(tracker.read().0, Approval);
        writeln!(
            file,
            r#"{{"event":"serverRequest/resolved","requestId":1}}"#
        )
        .unwrap();
        assert_eq!(tracker.read().0, Working);
    }

    #[test]
    fn compacted_history_resumes_at_the_next_turn_or_from_a_checkpoint() {
        use std::os::unix::fs::FileExt;
        let (tracker, mut file) = log();
        writeln!(file, r#"{{"event":"submitted"}}"#).unwrap();
        let line = format!(
            "{{\"event\":\"ignored\",\"text\":\"{}\"}}\n",
            "好".repeat(32_768)
        );
        write!(file, "{line}").unwrap();
        writeln!(file, r#"{{"event":"hook","name":"Stop"}}"#).unwrap();
        let after = tracker.read().1.unwrap().0;
        assert_eq!(file.metadata().unwrap().len(), after);
        let mut header = format!(r#"{{"base":"{:020}","event":"checkpoint","prompts":1}}"#, 0);
        let base = after - header.len() as u64 - 1;
        header.replace_range(9..29, &format!("{base:020}"));
        let submitted = "{\"event\":\"submitted\"}\n";
        let compacted = format!("{header}\n{submitted}");
        file.write_all_at(compacted.as_bytes(), 0).unwrap();
        file.set_len(compacted.len() as u64).unwrap();
        assert_eq!(tracker.chat_events(after).unwrap().text, submitted);
        assert_eq!(tracker.chat_events(0).unwrap().text, compacted);
        assert_eq!(tracker.chat_events(after - 1).unwrap().text, compacted);
        assert_eq!(tracker.read().0, Working);
        assert_eq!(
            tracker.reader.lock().unwrap().offset,
            after + submitted.len() as u64
        );
    }

    #[test]
    fn codex_concurrent_requests_and_split_records() {
        let (tracker, mut file) = log();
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
            let (tracker, mut file) = log();
            writeln!(file, "{request}").unwrap();
            assert_eq!(tracker.read().0, Approval);
            writeln!(file, "{finish}").unwrap();
            assert_eq!(tracker.read(), (Unknown, None));
        }
    }

    #[test]
    fn acp_finished_and_log_loss_do_not_leave_pending_permission() {
        let (tracker, mut file) = log();
        file.write_all(
            br#"{"event":"submitted"}
{"event":"permission","data":5}
{"event":"resolved","data":5}
{"event":"finished","data":"end_turn"}
"#,
        )
        .unwrap();
        assert!(matches!(tracker.read(), (Ready, Some((_, Completed)))));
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
    fn claude_approvals_wait_for_their_own_batch_or_turn_to_finish() {
        let request = r#"{"event":"tool","phase":"PermissionRequest","name":"Bash"}"#;
        let child = r#"{"event":"tool","phase":"PermissionRequest","name":"Bash","agent":"a"}"#;
        let done = r#"{"event":"tool","phase":"PostToolUse","name":"Bash"}"#;
        let failed = r#"{"event":"tool","phase":"PostToolUseFailure","name":"Bash"}"#;
        let denied = r#"{"event":"tool","phase":"PermissionDenied","name":"Bash","agent":"a"}"#;
        let batch = r#"{"event":"hook","name":"PostToolBatch"}"#;
        let child_batch = r#"{"event":"hook","name":"PostToolBatch","agent":"a"}"#;
        let pre = r#"{"event":"tool","phase":"PreToolUse","name":"Bash"}"#;
        let other = r#"{"event":"tool","phase":"PostToolUse","name":"Read"}"#;
        let submitted = r#"{"event":"submitted"}"#;
        let interrupt = r#"{"event":"interrupt"}"#;
        let stop = r#"{"event":"hook","name":"Stop"}"#;
        let failure = r#"{"event":"hook","name":"StopFailure"}"#;
        let ended = r#"{"event":"hook","name":"SubagentStop","agent":"a"}"#;
        let another = r#"{"event":"hook","name":"SubagentStop","agent":"b"}"#;
        for (events, expected) in [
            (&[request, pre, other][..], Approval),
            (&[request, done], Approval),
            (&[pre, pre, request, done], Approval),
            (&[pre, pre, request, done, failed, batch], Working),
            (&[request, child, batch], Approval),
            (&[request, child, child_batch], Approval),
            (&[request, request, done], Approval),
            (&[request, request, done, failed], Approval),
            (&[done, request], Approval),
            (&[request, submitted], Working),
            (&[request, interrupt], Interrupted),
            (&[request, stop], Ready),
            (&[request, failure], Failed),
            (&[request, denied], Approval),
            (&[child, done], Approval),
            (&[child, denied], Approval),
            (&[child, stop], Approval),
            (&[child, stop, denied, child_batch], Ready),
            (&[child, child, ended], Working),
            (&[child, stop, ended], Ready),
            (&[child, another], Approval),
            (&[request, ended], Approval),
            (&[child, submitted], Working),
            (&[child, interrupt], Interrupted),
            (&[child, r#"{"event":"observer/error"}"#], Unavailable),
        ] {
            let (tracker, mut file) = log();
            writeln!(file, "{submitted}\n{}", events.join("\n")).unwrap();
            assert_eq!(tracker.read().0, expected, "{events:?}");
        }
    }

    #[test]
    fn claude_hook_clears_review_and_distinguishes_fast_turns() {
        let (tracker, mut file) = log();
        file.write_all(
            br#"{"event":"submitted"}
{"event":"tool","phase":"PermissionRequest","name":"Read"}
"#,
        )
        .unwrap();
        assert_eq!(tracker.read().0, Approval);
        file.write_all(
            br#"{"event":"tool","phase":"PermissionDenied","name":"Read"}
{"event":"hook","name":"PostToolBatch"}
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
        assert!(matches!(second, (Ready, Some((_, Completed)))));
        assert_ne!(first.1, second.1);
    }
}
