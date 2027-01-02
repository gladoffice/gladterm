//! Project managed logs only when an overview is requested. Read the original
//! file descriptor off the PTY reactor. A log record can never authorize input.
use crate::{
    event_log::{Batch, Revision},
    overview::State,
};
use gladterm_control::file;
use serde_json::Value;
use std::{
    collections::HashSet,
    fs::File,
    io,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

#[path = "../shared/approvals.rs"]
mod approvals;
use approvals::Approvals;
#[path = "../shared/claude_session.rs"]
mod claude_session;
use claude_session::{Row, Sessions};

type Status = (State, Option<(u64, State)>);

/// How long input for an agent waits for its log.
const PATIENCE: Duration = Duration::from_secs(1);

pub struct Activity {
    reader: Mutex<Reader>,
    latest: Mutex<Status>,
}

struct Reader {
    file: File,
    offset: u64,
    /// The log at the last complete reading.
    revision: Option<Revision>,
    state: State,
    notice: Option<(u64, State)>,
    pending: HashSet<String>,
    /// The observer of OpenCode settles each request itself. One of a subagent
    /// can wait longer than the turn.
    settles: bool,
    requests: Approvals,
    sessions: Sessions,
}

impl Activity {
    pub fn new(file: File) -> Self {
        Self {
            reader: Mutex::new(Reader {
                file,
                offset: 0,
                revision: None,
                state: State::Unknown,
                notice: None,
                pending: HashSet::new(),
                settles: false,
                requests: Approvals::default(),
                sessions: Sessions::default(),
            }),
            latest: Mutex::new((State::Unknown, None)),
        }
    }

    // A remote Chat read can be waiting for a writer on the same descriptor.
    // Publish only a complete update, even if a writer steps in between batches.
    fn update(&self) -> Option<(Status, Option<Revision>)> {
        let mut reader = self.reader.try_lock().ok()?;
        let status = reader.read()?;
        *self.latest.lock().unwrap() = status;
        Some((status, reader.revision))
    }

    fn read(&self) -> Status {
        match self.update() {
            Some((status, _)) => status,
            None => *self.latest.lock().unwrap(),
        }
    }

    /// Wait a moment for whoever has the log, and never answer with an earlier
    /// state. Also tells which log this was.
    fn fresh(&self) -> io::Result<(State, Option<Revision>)> {
        let busy = "The log of this agent is busy. Nothing was sent. Try again.";
        let ((state, _), log) = until_free(PATIENCE, busy, || self.update())?;
        Ok((state, log))
    }

    // Read only from the file opened at spawn. The client never supplies a path.
    // A writer can be stopped while it holds the lock. The client gives up after
    // four seconds, so answer before that.
    pub fn chat_events(&self, after: u64) -> io::Result<Batch> {
        let busy = "The Chat log is busy. Check the original program.";
        until_free(Duration::from_secs(3), busy, || {
            let reader = self.reader.try_lock().ok()?;
            file::try_lock_shared(&reader.file).ok()?;
            Some(Batch::read_locked(&reader.file, after))
        })?
    }
}

/// Try again until nobody else has the log, or fail with `busy`.
fn until_free<T>(limit: Duration, busy: &str, attempt: impl Fn() -> Option<T>) -> io::Result<T> {
    let start = Instant::now();
    loop {
        if let Some(result) = attempt() {
            return Ok(result);
        }
        if start.elapsed() > limit {
            return Err(io::Error::other(busy));
        }
        thread::sleep(Duration::from_millis(10));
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
            file::try_lock_shared(&self.file)?;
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
                self.revision = Some(batch.revision);
                return Ok(());
            }
        }
    }

    fn finish(&mut self, state: State) {
        self.revision = None;
        if !self.settles || state == State::Unknown || state == State::Unavailable {
            self.pending.clear();
        }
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
        if state != State::Unknown && self.pending.is_empty() {
            self.notice = Some((self.offset, state));
        }
    }

    fn apply(&mut self, e: &Value) {
        use State::*;
        let kind = e["event"].as_str().unwrap_or_default();
        if kind == "checkpoint" {
            let left = e["left"].as_array().into_iter().flatten();
            let left = left.filter_map(|id| id.as_str().map(str::to_owned));
            self.sessions = Sessions::with_left(left.collect());
        }
        // A subagent of the conversation before can go on and ask for approval.
        match self.sessions.follow(e) {
            Some(Row::Copy) => return,
            Some(Row::Late) if !e["agent"].is_string() => return,
            _ => {}
        }
        self.requests.apply(e);
        self.settles |= e["data"]["view"].is_number();
        match kind {
            // The launcher follows the TUI to this conversation.
            "observer/changed" if e["threadId"].is_string() => {
                self.finish(Ready);
                self.notice = None;
            }
            "observer/error" | "observer/changed" => self.finish(Unavailable),
            "observer/listening" if self.state == Unknown => self.state = Ready,
            "ready" => self.state = Ready,
            "turn/started" | "working" => self.state = Working,
            "item/started" | "item/completed" if e["item"] == "enteredReviewMode" => {
                self.state = Working
            }
            // The TUI shows another conversation, or nobody can tell which.
            "view" | "issue" => self.finish(Unknown),
            "submitted" => {
                if !self.settles {
                    self.pending.clear();
                }
                self.state = Working;
            }
            // The observer can join after the first turn ended.
            "observer/ready" if self.notice.is_some_and(|(_, kind)| kind != Approval) => {}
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
                Some("failed") => Failed,
                _ => Unknown,
            }),
            "failed" | "error" => self.finish(Failed),
            _ => {}
        }
    }
}

use crate::{agents::Check, overview::Summary, session::Session};

/// Where the state of a session comes from. The first source that applies
/// wins: our own events, a report by the program, then rules for its screen.
enum Source {
    Summary(&'static str),
    Events(Arc<Activity>),
    Screen(Check),
}

pub struct Job {
    summary: Summary,
    source: Source,
    /// The rules for the screen beside a report of the program. The output of a
    /// tool can contain such a report, so it never says alone that nobody waits.
    screen: Option<Check>,
}

pub fn summary(id: u64, session: &Session) -> Summary {
    job(id, session, None).summary
}

/// Collect what needs the session. `look` permits reading the screen and says
/// whether to do that at once.
pub fn job(id: u64, session: &Session, look: Option<bool>) -> Job {
    let exited = session.exit.borrow().is_some();
    let foreground = if exited { None } else { session.foreground() };
    let program = foreground.as_ref().map(|f| f.program.clone());
    let events = session.events.borrow();
    let reader = events
        .as_ref()
        .map(|e| e.reader.as_str())
        .unwrap_or_default();
    let managed = match reader {
        "claude" | "codex" | "opencode" => Some(reader),
        _ => reader.strip_prefix("acp:"),
    };
    let recognized = foreground.and_then(|job| session.agent(job));
    if exited {
        // Compiled rules live as long as a session needs them.
        session.watch.take();
    }
    let agent = managed
        .or_else(|| reader.strip_suffix(".chat.lua"))
        .or_else(|| recognized.map(|agent| agent.name))
        .map(str::to_owned);
    let reported = session.reported_activity();
    // A shell knows that a command runs, not what an agent in it does.
    let shell = reported
        .shell
        .filter(|_| events.is_some() || agent.is_none());
    let mut state = State::Unknown;
    let mut screen = None;
    let source = if exited {
        state = State::Exited;
        Source::Summary("exit")
    } else if let Some(events) = events.as_ref().filter(|_| managed.is_some()) {
        Source::Events(events.activity.clone())
    } else if let Some(known) = reported.program {
        state = known;
        if look == Some(true) && events.is_none() {
            screen = session.check(true, reported.notice);
        }
        Source::Summary("program")
    } else if let Some(known) = shell {
        state = known;
        Source::Summary("shell")
    } else if let Some(check) = look
        .filter(|_| events.is_none())
        .and_then(|now| session.check(now, reported.notice))
    {
        Source::Screen(check)
    } else {
        if agent.is_none() && program.is_some() {
            state = State::Running;
        }
        Source::Summary("none")
    };
    Job {
        summary: Summary {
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
            notice: if exited { None } else { reported.notice },
            certain: matches!(source, Source::Events(_) | Source::Summary("program")),
        },
        source,
        screen,
    }
}

fn asks(state: State) -> bool {
    matches!(state, State::Approval | State::Blocked)
}

impl Job {
    pub fn source(&self) -> &'static str {
        match &self.source {
            Source::Summary(name) => name,
            Source::Events(_) => "events",
            Source::Screen(_) => "screen",
        }
    }

    /// Read logs and match rules. This can take a moment.
    pub fn finish(mut self) -> Summary {
        let status = match &self.source {
            Source::Summary(_) => return self.summary,
            Source::Events(tracker) => tracker.read(),
            Source::Screen(check) => check.run(),
        };
        (self.summary.state, self.summary.notice) = status;
        self.summary
    }

    /// Whether an agent waits for a person, if that needs no log and no rules.
    pub fn known(&self) -> Option<bool> {
        let known = matches!(self.source, Source::Summary(_)).then(|| asks(self.summary.state));
        known.filter(|waits| *waits || self.screen.is_none())
    }

    /// Whether an agent waits for a person now, and the log that says so. This
    /// can take a moment.
    pub fn waits(self) -> io::Result<(bool, Option<Revision>)> {
        let (state, log) = match &self.source {
            Source::Summary(_) => (self.summary.state, None),
            Source::Events(tracker) => tracker.fresh()?,
            Source::Screen(check) => (check.run().0, None),
        };
        let screen = || self.screen.is_some_and(|check| asks(check.run().0));
        Ok((asks(state) || screen(), log))
    }

    /// Say why the session has its state, with the screen text only on request.
    pub fn explain(self, screen: bool) -> Value {
        let mut reply = match &self.source {
            Source::Screen(check) => check.explain(screen),
            _ => serde_json::json!({}),
        };
        reply["source"] = self.source().into();
        let summary = self.finish();
        if reply["source"] == "none"
            && let Some(agent) = summary.agent.as_deref()
            && crate::agents::without_rules(agent)
        {
            reply["note"] = format!("There are no screen rules for {agent}.").into();
        }
        reply["id"] = summary.id.into();
        reply["program"] = summary.program.into();
        reply["agent"] = summary.agent.into();
        reply["state"] = serde_json::json!(summary.state);
        reply["notice"] = serde_json::json!(summary.notice);
        reply["directory"] = summary.directory.into();
        reply
    }
}

pub fn collect(jobs: Vec<Job>) -> Vec<Summary> {
    let mut sessions: Vec<_> = jobs.into_iter().map(Job::finish).collect();
    sessions.sort_by_key(|s| s.id);
    sessions
}

#[cfg(test)]
#[path = "../shared/replay_state.rs"]
mod replay_state;

#[cfg(test)]
mod tests {
    use super::*;
    use State::*;
    use std::io::Write;

    fn log() -> (Activity, File) {
        // Like a real writer, do not share the position with the reader.
        let file = tempfile::NamedTempFile::new().unwrap();
        (Activity::new(file.reopen().unwrap()), file.into_file())
    }

    /// The window can ask while a record is half written, or much later. Try
    /// every place for the cut and damage every bit.
    #[test]
    fn a_journal_read_in_parts_or_later_gives_the_same_status() {
        let whole = r#"{"event":"working"}
{"event":"permission","data":"编辑"}
{"event":"resolved","data":"编辑"}
{"event":"permission","data":2}
{"event":"finished","data":"end_turn"}
{"event":"submitted"}
{"event":"interrupt"}
"#;
        for at in 0..whole.len() {
            for damage in [0, 1, 2, 4, 8, 16, 32, 64, 128] {
                let mut data = whole.as_bytes().to_vec();
                data[at] ^= damage;
                let (live, mut file) = log();
                for part in [&data[..at], &data[at..]] {
                    file.write_all(part).unwrap();
                    live.read();
                }
                let (live, later) = (live.read(), Activity::new(file).read());
                assert_eq!(live.0, later.0, "byte {at}, bits {damage}");
                // Only the place of the damage depends on the size of a read.
                if live.0 != Unavailable {
                    assert_eq!(live.1, later.1, "byte {at}, bits {damage}");
                }
            }
        }
    }

    #[test]
    fn a_late_codex_observer_does_not_change_how_a_turn_ended() {
        for status in ["idle", "active", "systemError"] {
            let (tracker, mut file) = log();
            writeln!(file, r#"{{"event":"observer/listening"}}"#).unwrap();
            writeln!(file, r#"{{"event":"turn/completed","status":"failed"}}"#).unwrap();
            let ended = tracker.read();
            assert_eq!(ended.0, Failed);
            writeln!(file, r#"{{"event":"observer/ready","status":"{status}"}}"#).unwrap();
            assert_eq!(tracker.read(), ended, "{status}");
            writeln!(file, r#"{{"event":"turn/started"}}"#).unwrap();
            assert_eq!(tracker.read().0, Working);
        }
    }

    #[test]
    fn another_codex_conversation_starts_afresh() {
        let (tracker, mut file) = log();
        let ask = r#"{"event":"item/permissions/requestApproval","requestId":1}"#;
        writeln!(file, r#"{{"event":"turn/started"}}"#).unwrap();
        writeln!(file, "{ask}").unwrap();
        assert_eq!(tracker.read().0, Approval);
        writeln!(file, r#"{{"event":"observer/changed","threadId":"two"}}"#).unwrap();
        assert_eq!(tracker.read(), (Ready, None));
        // The launcher joined after the first turn began.
        writeln!(file, r#"{{"event":"observer/ready","status":"active"}}"#).unwrap();
        assert_eq!(tracker.read(), (Working, None));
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
    fn late_hooks_of_the_conversation_before_change_nothing() {
        let (tracker, mut file) = log();
        let mut write = |row: &str, session: &str| {
            writeln!(file, r#"{{{row},"session_id":"{session}"}}"#).unwrap();
            tracker.read()
        };
        let ask = r#""event":"tool","phase":"PermissionRequest""#;
        write(r#""event":"ready""#, "one");
        write(r#""event":"submitted""#, "one");
        write(r#""event":"ready","source":"fork""#, "two");
        assert_eq!(write(r#""event":"submitted""#, "two").0, Working);
        for late in [r#""event":"hook","name":"Stop""#, r#""event":"interrupt""#] {
            assert_eq!(write(late, "one"), (Working, None));
        }
        assert_eq!(write(ask, "two").0, Approval);
        assert_eq!(write(r#""event":"interrupt""#, "one").0, Approval);
        assert_eq!(write(r#""event":"interrupt""#, "two").0, Interrupted);
        // A copy in the background says nothing about this one.
        assert_eq!(write(r#""event":"submitted""#, "two").0, Working);
        assert_eq!(write(r#""event":"ready","copy":true"#, "copy").0, Working);
        // The user can go back. A subagent of the other one can still ask.
        write(r#""event":"ready","source":"resume""#, "one");
        assert_eq!(write(r#""event":"submitted""#, "one").0, Working);
        assert_eq!(write(&format!(r#"{ask},"agent":"a""#), "two").0, Approval);
    }

    #[test]
    fn a_checkpoint_names_the_conversations_before_it() {
        let (tracker, mut file) = log();
        writeln!(
            file,
            r#"{{"base":"{:020}","event":"checkpoint","prompts":1,"left":["one"]}}"#,
            0
        )
        .unwrap();
        writeln!(file, r#"{{"event":"submitted","session_id":"two"}}"#).unwrap();
        writeln!(file, r#"{{"event":"interrupt","session_id":"one"}}"#).unwrap();
        assert_eq!(tracker.read(), (Working, None));
    }

    #[test]
    fn compacted_history_resumes_at_the_next_turn_or_from_a_checkpoint() {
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
        gladterm_control::file::write_all_at(&file, compacted.as_bytes(), 0).unwrap();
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
    fn a_review_whose_start_was_missed_still_works() {
        let (tracker, mut file) = log();
        for (event, state) in [
            (r#"{"event":"turn/completed","status":"completed"}"#, Ready),
            (
                r#"{"event":"item/completed","item":"enteredReviewMode"}"#,
                Working,
            ),
        ] {
            writeln!(file, "{event}").unwrap();
            assert_eq!(tracker.read().0, state);
        }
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
    fn another_view_of_opencode_starts_without_the_old_state() {
        let (tracker, mut file) = log();
        for (row, expected) in [
            (
                r#"{"event":"view","data":{"view":1,"session":"a"}}"#,
                Unknown,
            ),
            (r#"{"event":"working"}"#, Working),
            (r#"{"event":"permission","data":1}"#, Approval),
            (
                r#"{"event":"view","data":{"view":2,"session":"b"}}"#,
                Unknown,
            ),
            (r#"{"event":"ready"}"#, Ready),
            (r#"{"event":"submitted","data":{"view":2}}"#, Working),
            (r#"{"event":"finished","data":"failed"}"#, Failed),
            (r#"{"event":"issue","data":"gone"}"#, Unknown),
        ] {
            writeln!(file, "{row}").unwrap();
            assert_eq!(tracker.read().0, expected, "{row}");
        }
    }

    #[test]
    fn a_subagent_of_opencode_waits_beyond_the_turn() {
        let (tracker, mut file) = log();
        for (row, expected) in [
            (
                r#"{"event":"view","data":{"view":1,"session":"a"}}"#,
                Unknown,
            ),
            (r#"{"event":"working"}"#, Working),
            (r#"{"event":"permission","data":1}"#, Approval),
            (r#"{"event":"finished","data":"end_turn"}"#, Approval),
            (r#"{"event":"submitted","data":{"view":1}}"#, Approval),
            (r#"{"event":"finished","data":"end_turn"}"#, Approval),
            (r#"{"event":"resolved","data":1}"#, Ready),
        ] {
            writeln!(file, "{row}").unwrap();
            let (state, notice) = tracker.read();
            assert_eq!(state, expected, "{row}");
            let waits = state == Approval;
            assert_eq!(notice.is_some_and(|(_, kind)| kind == Approval), waits);
        }
    }

    #[test]
    fn replayed_programs_never_look_free_while_they_are_not() {
        for (cases, journals) in [
            (
                include_str!("../native-ui/tests/chat_replay/claude.json"),
                include_str!("../native-ui/tests/chat_replay/claude-journal.json"),
            ),
            (
                include_str!("../native-ui/tests/chat_replay/codex.json"),
                include_str!("../native-ui/tests/chat_replay/codex-journal.json"),
            ),
            (
                include_str!("../native-ui/tests/chat_replay/opencode.json"),
                include_str!("../native-ui/tests/chat_replay/opencode-journal.json"),
            ),
        ] {
            let cases: Value = serde_json::from_str(cases).unwrap();
            let journals: Value = serde_json::from_str(journals).unwrap();
            for case in cases["cases"].as_array().unwrap() {
                let name = case["name"].as_str().unwrap();
                let (tracker, mut file) = log();
                let mut previous = tracker.read();
                let steps = case["steps"].as_array().unwrap().iter();
                for (n, (step, want)) in steps.zip(replay_state::states(case)).enumerate() {
                    for row in journals[name][n].as_array().unwrap() {
                        write!(file, "{row}").unwrap();
                        assert_eq!(tracker.read(), previous, "{name}, incomplete step {n}");
                        writeln!(file).unwrap();
                        previous = tracker.read();
                    }
                    let (state, notice) = previous;
                    let badge = match want {
                        // An OpenCode view has no status until the first update.
                        _ if step["log"]["event"] == "view" => Unknown,
                        Completed => Ready,
                        Unavailable => Failed,
                        other => other,
                    };
                    assert_eq!(state, badge, "{name}, step {n}");
                    // A late tool result can leave the prompt idle without
                    // completing a second turn.
                    if want == Completed
                        && step["idle"] == true
                        && step["in"]["method"] != "item/completed"
                    {
                        assert_eq!(
                            notice,
                            Some((file.metadata().unwrap().len(), Completed)),
                            "{name}, step {n}"
                        );
                    }
                }
            }
        }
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

    #[test]
    fn events_that_raise_an_alert() {
        let ask =
            |name| format!(r#"{{"event":"tool","phase":"PermissionRequest","name":"{name}"}}"#);
        let event = |text: &str| text.to_owned();
        for (row, alert) in [
            (ask("Bash"), Some(Approval)),
            (ask("AskUserQuestion"), Some(Approval)),
            (ask("ExitPlanMode"), Some(Approval)),
            (event(r#"{"event":"hook","name":"Stop"}"#), Some(Completed)),
            (
                event(r#"{"event":"hook","name":"StopFailure"}"#),
                Some(Failed),
            ),
            (event(r#"{"event":"interrupt"}"#), Some(Interrupted)),
            (event(r#"{"event":"observer/error"}"#), Some(Unavailable)),
            // Codex
            (
                event(r#"{"event":"item/permissions/requestApproval","requestId":1}"#),
                Some(Approval),
            ),
            (
                event(r#"{"event":"turn/completed","status":"completed"}"#),
                Some(Completed),
            ),
            (
                event(r#"{"event":"turn/completed","status":"failed"}"#),
                Some(Failed),
            ),
            (
                event(r#"{"event":"turn/completed","status":"interrupted"}"#),
                Some(Interrupted),
            ),
            (event(r#"{"event":"observer/changed"}"#), Some(Unavailable)),
            // ACP
            (event(r#"{"event":"permission","data":1}"#), Some(Approval)),
            (
                event(r#"{"event":"finished","data":"end_turn"}"#),
                Some(Completed),
            ),
            (
                event(r#"{"event":"finished","data":"cancelled"}"#),
                Some(Interrupted),
            ),
            (
                event(r#"{"event":"failed","data":"agent ended"}"#),
                Some(Failed),
            ),
            (
                event(r#"{"event":"finished","data":"failed","error":"No credit"}"#),
                Some(Failed),
            ),
            (event(r#"{"event":"finished","data":"other"}"#), None),
        ] {
            let (tracker, mut file) = log();
            file.write_all(b"{\"event\":\"submitted\"}\n").unwrap();
            writeln!(file, "{row}").unwrap();
            assert_eq!(tracker.read().1.map(|(_, state)| state), alert, "{row}");
        }
    }
}
