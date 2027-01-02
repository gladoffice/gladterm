//! Only a fresh, private app-server is eligible. No history search, and no
//! guessing the current session from project paths, dates or rendered text.
#[path = "../../../shared/activity.rs"]
mod activity;
#[path = "../../../shared/journal.rs"]
mod journal;
#[path = "../../../shared/powershell.rs"]
mod powershell;
#[cfg(test)]
#[path = "../../../shared/replay.rs"]
mod replay;

use super::{
    local_socket::{self, UnixStream},
    requests::Requests,
};
use activity::{LINE, short};
use futures_util::{SinkExt, StreamExt};
use gladterm_control::Note;
use journal::{Journal, Kind};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    env, io,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::time::sleep;
use tokio_tungstenite::{WebSocketStream, client_async, tungstenite::Message};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Socket = WebSocketStream<UnixStream>;

pub struct Log(Journal);

impl Log {
    pub fn open(path: &Path) -> Result<Self> {
        Ok(Self(Journal::open(path)?))
    }

    pub fn listening(&mut self) -> Result<()> {
        self.send(&json!({"event":"observer/listening"}))
    }

    fn send(&mut self, record: &Value) -> Result<()> {
        let kind = if record["event"] == "turn/started" {
            Kind::Submit
        } else {
            Kind::Record
        };
        self.0.append(record, kind)?;
        Ok(())
    }
}

/// The thread a restored window continues.
pub struct Notes {
    events: PathBuf,
    note: Note,
}

impl Notes {
    pub fn new(events: &Path, id: Option<String>) -> Result<Self> {
        let notes = Self {
            events: events.to_owned(),
            note: Note {
                id,
                directory: env::current_dir()?,
            },
        };
        notes.note.write(events)?;
        Ok(notes)
    }

    fn show(&mut self, id: &str) {
        if self.note.id.as_deref() != Some(id) {
            self.note.id = Some(id.to_owned());
            // Losing the note only means that this pane cannot be continued.
            let _ = self.note.write(&self.events);
        }
    }
}

async fn send(ws: &mut Socket, packet: Value) -> Result<()> {
    ws.send(Message::Text(packet.to_string().into())).await?;
    Ok(())
}

async fn read(ws: &mut Socket) -> Result<Value> {
    while let Some(frame) = ws.next().await {
        match frame? {
            Message::Text(s) => return Ok(serde_json::from_str(&s)?),
            Message::Ping(_) => ws.flush().await?,
            Message::Pong(_) => {}
            _ => break,
        }
    }
    Err("Lost the Codex observer connection".into())
}

pub async fn connect(path: &Path) -> Result<Socket> {
    let stream = loop {
        match local_socket::connect(path).await {
            Ok(stream) => break stream,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
                ) =>
            {
                sleep(Duration::from_millis(25)).await
            }
            Err(e) => return Err(e.into()),
        }
    };
    let (mut ws, _) = client_async("ws://localhost/", stream).await?;
    send(&mut ws, json!({"method":"initialize","id":1,"params":{
        "clientInfo":{"name":"gladterm-observer","title":"GladTerm observer","version":env!("CARGO_PKG_VERSION")}
    }})).await?;
    loop {
        let reply = read(&mut ws).await?;
        if reply["id"] == 1 && reply.get("method").is_none() {
            if !reply["result"].is_object() {
                return Err("Codex refused initialization. Check the installed version.".into());
            }
            break;
        }
    }
    send(&mut ws, json!({"method":"initialized"})).await?;
    Ok(ws)
}

// Codex recognizes commands that only read, list or search files.
fn exploration(item: &Value) -> Option<(&'static str, String, usize)> {
    let actions = item["commandActions"].as_array()?;
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let mut reads = 0;
    let mut parts = Vec::new();
    for action in actions {
        parts.push(match action["type"].as_str()? {
            "read" => {
                reads += 1;
                text(&action["name"])
            }
            "listFiles" => action["path"].as_str().map_or(".", short).to_owned(),
            "search" => [text(&action["query"]), text(&action["path"])]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" · "),
            _ => return None,
        });
    }
    let kind = if reads == parts.len() {
        "read"
    } else {
        "search"
    };
    let files = if kind == "read" { reads } else { 1 };
    (!parts.is_empty()).then(|| (kind, parts.join(", "), files))
}

/// Codex hides the shell it runs a command with.
fn without_shell(command: &str, windows: bool) -> String {
    let words = shlex::split(command).unwrap_or_default();
    match (&words[..], powershell::script(&words)) {
        ([_, flag, script], _) if matches!(flag.as_str(), "-c" | "-lc") => script.clone(),
        (_, Some([script])) if windows => script.clone(),
        _ => command.to_owned(),
    }
}

// Record the line that Codex shows for a call. Never record the output of a
// command, the arguments of an MCP tool or the text of a change.
fn describe(item: &Value, fields: &mut Value) {
    let text = |key: &str| item[key].as_str().unwrap_or_default();
    let failed = matches!(text("status"), "failed" | "declined");
    let line = match text("type") {
        "commandExecution" => {
            if let Some((kind, line, files)) = exploration(item) {
                fields["kind"] = kind.into();
                fields["files"] = files.into();
                line
            } else {
                without_shell(text("command"), cfg!(windows))
            }
        }
        "fileChange" => {
            let changes = item["changes"].as_array().map_or(&[][..], Vec::as_slice);
            let (mut added, mut removed) = (0, 0);
            for change in changes {
                let diff = change["diff"].as_str().unwrap_or_default();
                match change["kind"]["type"].as_str() {
                    // A new or deleted file is recorded as plain content.
                    Some("add") => added += diff.lines().count(),
                    Some("delete") => removed += diff.lines().count(),
                    _ => {
                        let (plus, minus) = activity::changes(diff.lines());
                        added += plus;
                        removed += minus;
                    }
                }
            }
            fields["files"] = changes.len().into();
            if !failed {
                fields["added"] = added.into();
                fields["removed"] = removed.into();
            }
            changes
                .iter()
                .filter_map(|change| change["path"].as_str().map(short))
                .collect::<Vec<_>>()
                .join(", ")
        }
        "mcpToolCall" => format!("{}.{}", text("server"), text("tool")),
        "webSearch" => text("query").to_owned(),
        "imageView" => short(text("path")).to_owned(),
        "imageGeneration" => short(text("savedPath")).to_owned(),
        "dynamicToolCall" => text("tool").to_owned(),
        "subAgentActivity" if item["kind"] == "started" => text("agentPath").to_owned(),
        // Most models start an agent this way. It has a task and no path.
        "collabAgentToolCall" if item["tool"] == "spawnAgent" => {
            fields["item"] = "subAgentActivity".into();
            text("prompt").to_owned()
        }
        _ => return,
    };
    fields["line"] = activity::clip(&line, LINE).into();
    if failed {
        fields["failed"] = true.into();
        if let Some(reason) = reason(item) {
            fields["error"] = activity::clip(&reason, LINE).into();
        }
    }
}

/// Why a call failed: the status that Codex shows beside a command, without its
/// output, or what an MCP server answered. A chain of causes ends with the first one.
fn reason(item: &Value) -> Option<String> {
    if let Some(code) = item["exitCode"].as_i64() {
        return Some(format!("exit {code}"));
    }
    let mut error = item["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .lines();
    let result = item["result"]["content"][0]["text"].as_str();
    error
        .rfind(|line| !line.trim().is_empty())
        .or_else(|| result?.lines().find(|line| !line.trim().is_empty()))
        .map(str::to_owned)
}

fn project(thread: &str, message: &Value) -> Option<Value> {
    let p = &message["params"];
    if p["threadId"] != thread {
        return None;
    }
    let method = message["method"].as_str()?;
    // A review reports its start under the turn that also holds its items.
    let turn = p["turn"].get("rootTurnId").filter(|id| id.is_string());
    let turn = turn.unwrap_or(&p["turn"]["id"]);
    // Deliberately omit user prompts, command output, approval contents and
    // all unrecognized fields. A call keeps only the line that Chat shows.
    let mut event = match method {
        "item/started" | "item/completed" => {
            let item = &p["item"];
            let mut fields = json!({"turnId":p["turnId"],"itemId":item["id"],"item":item["type"]});
            if method == "item/completed" && item["type"] == "agentMessage" {
                fields["text"] = item["text"].clone();
            } else if method == "item/completed" && item["type"] == "plan" {
                // Codex shows a proposed plan as a reply.
                fields["item"] = "agentMessage".into();
                fields["text"] = item["text"].clone();
            } else if item["type"] == "userMessage"
                && item.get("clientId").is_some_and(Value::is_null)
            {
                // The TUI names each message that somebody typed. Codex wrote
                // this one, for example to start a review.
                fields["automatic"] = true.into();
            }
            describe(item, &mut fields);
            fields
        }
        "turn/plan/updated" => {
            let steps: Vec<_> = p["plan"]
                .as_array()?
                .iter()
                .take(50)
                .map(|step| {
                    let text = step["step"].as_str().unwrap_or_default();
                    json!({"step":activity::clip(text, LINE),"status":step["status"]})
                })
                .collect();
            json!({"turnId":p["turnId"],"item":"todoList","plan":steps})
        }
        "item/agentMessage/delta" => {
            json!({"turnId":p["turnId"],"itemId":p["itemId"],"item":"agentMessage","text":p["delta"]})
        }
        "turn/started" | "turn/completed" => {
            json!({"turnId":turn,"status":p["turn"]["status"]})
        }
        "thread/status/changed" => json!({"status":p["status"]["type"]}),
        "item/permissions/requestApproval"
        | "item/fileChange/requestApproval"
        | "item/commandExecution/requestApproval"
        | "item/tool/requestUserInput"
        | "mcpServer/elicitation/request"
        | "serverRequest/resolved" => {
            json!({"requestId":p.get("requestId").unwrap_or(&message["id"])})
        }
        // Codex shows an error once it stops trying again. Until then the turn
        // goes on.
        "error" if p["willRetry"] == true => return None,
        "error" if p["willRetry"] == false => {
            let text = p["error"]["message"].as_str().unwrap_or_default();
            json!({"text":activity::clip(text, 2 * LINE)})
        }
        "error" => json!({}),
        "warning" | "guardianWarning" => {
            // Codex itself shows no line for a request that it approved.
            let text = p["message"].as_str().filter(|text| {
                method == "warning" || !text.starts_with("Automatic approval review approved (")
            })?;
            json!({"item":"warning","text":activity::clip(text, 2 * LINE)})
        }
        _ => return None,
    };
    // Older desktops skip an item they do not know, but no other event.
    event["event"] = match method {
        "turn/plan/updated" | "warning" | "guardianWarning" => "item/completed",
        // A question waits for the user just like a request for approval.
        "item/tool/requestUserInput" | "mcpServer/elicitation/request" => {
            "item/permissions/requestApproval"
        }
        _ => method,
    }
    .into();
    event["threadId"] = thread.into();
    Some(event)
}

/// What earlier events say about a warning.
#[derive(Default)]
struct Warnings {
    turn: Option<Value>,
    models: HashSet<String>,
}

impl Warnings {
    /// Codex names no turn for a warning, but every reader needs one for an
    /// item. Before the first turn there is no place to show it.
    fn complete(&mut self, mut event: Value) -> Option<Value> {
        if event["item"] == "warning" {
            // Codex repeats this one in each turn and shows it once.
            let text = event["text"].as_str().unwrap_or_default();
            let turn = self.turn.clone()?;
            if text.starts_with("Model metadata for `") && !self.models.insert(text.to_owned()) {
                return None;
            }
            event["turnId"] = turn;
        } else if event["turnId"].is_string()
            && (self.turn.is_none() || event["event"] == "turn/started")
        {
            self.turn = Some(event["turnId"].clone());
        }
        Some(event)
    }
}

fn conversation(id: &str, info: &Value) -> Result<bool> {
    if info["id"] != id || !info["ephemeral"].is_boolean() {
        return Err("Cannot verify Codex thread metadata".into());
    }
    Ok(info["ephemeral"] == false && info["parentThreadId"].is_null())
}

async fn join(ws: &mut Socket, id: &str) -> Result<()> {
    send(ws, json!({"id":format!("join-{id}"),"method":"thread/resume","params":{"threadId":id,"excludeTurns":true}})).await
}

/// The conversation that the TUI shows.
#[derive(Default)]
struct Shown {
    thread: Option<String>,
    joined: bool,
    /// Every thread that works now. Only the thread on screen can begin a turn, so
    /// a beginning tells more than a change of a thread that works unseen.
    working: HashSet<String>,
    /// These can also begin a turn unseen, to reach their goal.
    goals: HashSet<String>,
    /// Threads that began a turn and whose details are on their way.
    asked: HashSet<String>,
    /// The subagents of this conversation. The TUI shows their requests too.
    agents: HashSet<String>,
    /// Every thread that waits for the user.
    waiting: HashSet<String>,
    /// The subagents whose requests Chat knows.
    told: HashSet<String>,
}

impl Shown {
    /// Chat leaves the conversation that it followed.
    fn switch(&mut self, id: &str, log: &mut Log, requests: &mut Requests) -> Result<()> {
        if self.thread.as_deref().is_some_and(|old| old != id) {
            requests.clear();
            log.send(&json!({"event":"observer/changed","threadId":id}))?;
        }
        self.thread = Some(id.to_owned());
        self.joined = false;
        self.agents.clear();
        self.told.clear();
        Ok(())
    }

    /// Tell Chat which subagents began or ended to wait for the user. Their own
    /// messages do not come here, so the request itself stays in the terminal.
    fn tell(&mut self, log: &mut Log) -> Result<()> {
        let Some(thread) = self.thread.as_deref().filter(|_| self.joined) else {
            return Ok(());
        };
        for id in &self.agents {
            let event = match (self.waiting.contains(id), self.told.contains(id)) {
                (true, false) => "item/permissions/requestApproval",
                (false, true) => "serverRequest/resolved",
                _ => continue,
            };
            log.send(&json!({"event":event,"threadId":thread,"requestId":id}))?;
        }
        self.told = self.agents.intersection(&self.waiting).cloned().collect();
        Ok(())
    }
}

async fn follow(
    mut ws: Socket,
    log: &mut Log,
    mut notes: Notes,
    requests: &mut Requests,
) -> Result<()> {
    let mut shown = Shown::default();
    let mut warnings = Warnings::default();
    loop {
        let msg = read(&mut ws).await?;
        let p = &msg["params"];
        // `/new`, `/clear` and `/fork` show their thread at once. The first thread
        // may not have a persisted rollout yet, so wait for its first turn.
        if msg["method"] == "thread/started" && shown.thread.is_some() {
            let info = &p["thread"];
            let id = info["id"].as_str().unwrap_or_default();
            if info["threadSource"] == "user" && conversation(id, info)? {
                shown.asked.clear();
                shown.switch(id, log, requests)?;
                // A warning needs a turn of the same conversation.
                warnings.turn = None;
            }
            continue;
        }
        if msg["method"] == "thread/status/changed" {
            let id = p["threadId"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or("Missing thread ID")?;
            let flags = p["status"]["activeFlags"].as_array();
            if flags.is_some_and(|flags| !flags.is_empty()) {
                shown.waiting.insert(id.to_owned());
            } else {
                shown.waiting.remove(id);
            }
            shown.tell(log)?;
            if p["status"]["type"] != "active" {
                shown.working.remove(id);
            } else if shown.working.insert(id.to_owned())
                && !(shown.joined && shown.thread.as_deref() == Some(id))
            {
                // `/resume` reports nothing before the first turn.
                shown.asked.insert(id.to_owned());
                send(&mut ws, json!({"method":"thread/read","id":format!("inspect-{id}"),"params":{"threadId":id,"includeTurns":false}})).await?;
                continue;
            }
        }
        match (msg["method"].as_str(), p["threadId"].as_str()) {
            (Some("thread/goal/updated"), Some(id)) => shown.goals.insert(id.to_owned()),
            (Some("thread/goal/cleared"), Some(id)) => shown.goals.remove(id),
            _ => false,
        };
        let answer = |kind| msg["id"].as_str().and_then(|s| s.strip_prefix(kind));
        if msg.get("method").is_none()
            && let Some(id) = answer("inspect-")
        {
            // Codex can start ephemeral background work with the same
            // source label as the main TUI. A subagent is also not a reply.
            let info = &msg["result"]["thread"];
            let main = conversation(id, info)?;
            if !shown.asked.remove(id) {
                continue;
            }
            let parent = info["parentThreadId"].as_str();
            if parent
                .is_some_and(|id| shown.thread.as_deref() == Some(id) || shown.agents.contains(id))
            {
                shown.agents.insert(id.to_owned());
                shown.tell(log)?;
            }
            if main {
                notes.show(id);
                if shown.thread.as_deref().is_some_and(|old| old != id) && shown.goals.contains(id)
                {
                    // Nobody can tell which one is on screen. Chat ends.
                    return log.send(&json!({"event":"observer/changed"}));
                }
                shown.switch(id, log, requests)?;
                warnings.turn = None;
                join(&mut ws, id).await?;
            }
            continue;
        }
        let Some(id) = shown.thread.as_deref() else {
            continue;
        };
        if msg.get("method").is_none()
            && let Some(asked) = answer("join-")
        {
            let joined = &msg["result"]["thread"];
            if joined["id"] != asked {
                return Err("Cannot join this Codex thread".into());
            }
            if asked != id {
                continue;
            }
            shown.joined = true;
            log.send(
                &json!({"event":"observer/ready","threadId":id,"status":joined["status"]["type"]}),
            )?;
        } else if shown.joined
            && let Some(event) = project(id, &msg).and_then(|event| warnings.complete(event))
        {
            // The event tells Chat to look here.
            requests.note(&msg);
            log.send(&event)?;
            if event["event"] == "turn/completed" {
                // Every reader drops the requests of a turn with its end.
                shown.told.clear();
                shown.tell(log)?;
            }
        }
    }
}

pub async fn observe(ws: Option<Socket>, log: &mut Log, notes: Notes, requests: &mut Requests) {
    // An adapter fault must not tear down the original TUI. End the feed
    // explicitly so Chat cannot keep showing a stale ready state.
    if let Some(ws) = ws {
        let result = follow(ws, log, notes, requests).await;
        requests.clear();
        match result {
            Ok(()) => return,
            Err(e) => eprintln!("Codex observer stopped. {e} Use F6 for Terminal."),
        }
    }
    if let Err(e) = log
        .0
        .append(&json!({"event":"observer/error"}), Kind::Failure)
    {
        eprintln!("Cannot update event log ({e}). Use F6 for Terminal.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_message_records_the_replayed_journal() {
        let mut last = (PathBuf::new(), Warnings::default());
        replay::check("codex", |log, message| {
            if last.0 != log {
                last = (log.to_owned(), Warnings::default());
            }
            let event = project("t", message).and_then(|event| last.1.complete(event));
            if let Some(event) = event {
                Log::open(log).unwrap().send(&event).unwrap();
            }
        });
    }

    #[test]
    fn a_command_that_ends_after_its_turn_does_not_stop_rolling() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut log = Log::open(file.path()).unwrap();
        let mut send = |event: &str, turn: usize, text: usize| {
            log.send(
                &json!({"event":event,"threadId":"t","turnId":turn.to_string(),
                "item":"agentMessage","itemId":"a","text":"x".repeat(text)}),
            )
            .unwrap();
        };
        for turn in 1..12 {
            send("turn/started", turn, 0);
            send("item/completed", turn - 1, 0);
            send("item/completed", turn, 700 * 1024);
        }
        let data = std::fs::read_to_string(file.path()).unwrap();
        assert!(data.len() < 4 * 1024 * 1024);
        let header: Value = serde_json::from_str(data.lines().next().unwrap()).unwrap();
        let kept = data.matches("turn/started").count();
        assert_eq!(header["prompts"].as_u64().unwrap() as usize + kept, 11);
    }

    #[test]
    fn a_journal_with_another_conversation_still_rolls() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut log = Log::open(file.path()).unwrap();
        for turn in 1..12 {
            let thread = format!("t{}", turn / 4);
            if turn % 4 == 0 {
                log.send(&json!({"event":"observer/changed","threadId":thread}))
                    .unwrap();
            }
            for event in ["turn/started", "item/completed", "turn/completed"] {
                let text = if event == "item/completed" { 700 } else { 0 };
                log.send(
                    &json!({"event":event,"threadId":thread,"turnId":turn.to_string(),
                    "item":"agentMessage","itemId":"a","text":"x".repeat(text * 1024)}),
                )
                .unwrap();
            }
        }
        let data = std::fs::read_to_string(file.path()).unwrap();
        assert!(data.len() < 4 * 1024 * 1024);
        let header: Value = serde_json::from_str(data.lines().next().unwrap()).unwrap();
        let kept = data.matches("turn/started").count();
        assert_eq!(header["prompts"].as_u64().unwrap() as usize + kept, 11);
    }

    #[test]
    fn a_request_without_an_answer_ends_with_its_turn() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut log = Log::open(file.path()).unwrap();
        for turn in 1..12 {
            for event in [
                "turn/started",
                "item/permissions/requestApproval",
                "item/completed",
                "turn/completed",
            ] {
                let text = if event == "item/completed" { 700 } else { 0 };
                log.send(
                    &json!({"event":event,"threadId":"t","turnId":turn.to_string(),
                    "requestId":turn,"item":"agentMessage","itemId":format!("a{turn}"),
                    "text":"x".repeat(text * 1024)}),
                )
                .unwrap();
            }
        }
        let data = std::fs::read_to_string(file.path()).unwrap();
        assert!(data.len() < 4 * 1024 * 1024);
        let rows: Vec<Value> = (data.lines())
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let count = |event: &str| rows.iter().filter(|row| row["event"] == event).count();
        let turns = count("turn/started");
        assert_eq!(rows[0]["prompts"].as_u64().unwrap() as usize + turns, 11);
        // Whatever is left of a request, its turn ends after it.
        assert_eq!(count("item/permissions/requestApproval"), turns);
        assert_eq!(rows.last().unwrap()["event"], "turn/completed");
    }

    #[test]
    fn only_a_verified_persistent_root_is_a_conversation() {
        let mut info = json!({"id":"t","source":"vscode","ephemeral":false});
        assert!(conversation("t", &info).unwrap());
        assert!(conversation("other", &info).is_err());
        assert!(conversation("t", &json!({"id":"t"})).is_err());
        info["ephemeral"] = true.into();
        assert!(!conversation("t", &info).unwrap());
        info["ephemeral"] = false.into();
        info["parentThreadId"] = "parent".into();
        assert!(!conversation("t", &info).unwrap());
    }

    #[test]
    fn project_only_selected_output_and_approval_ids() {
        let mut msg = json!({"method":"item/completed","params":{"threadId":"t","turnId":"turn",
            "item":{"id":"a","type":"agentMessage","text":"answer","raw":"private"}}});
        assert!(project("other", &msg).is_none());
        let reply = project("t", &msg).unwrap();
        assert_eq!(reply["text"], "answer");
        assert!(!reply.to_string().contains("private"));
        for kind in ["userMessage", "commandExecution", "fileChange", "reasoning"] {
            msg["params"]["item"]["type"] = kind.into();
            let event = project("t", &msg).unwrap();
            assert!(event.get("text").is_none());
            assert!(!event.to_string().contains("private"));
        }
        let approval = json!({"id":2,"method":"item/permissions/requestApproval",
             "params":{"threadId":"t","permissions":{"file":"private"}}});
        assert_eq!(
            project("t", &approval),
            Some(json!({"threadId":"t","event":"item/permissions/requestApproval","requestId":2}))
        );
        for method in [
            "item/tool/requestUserInput",
            "mcpServer/elicitation/request",
        ] {
            let question = json!({"id":2,"method":method,"params":{"threadId":"t",
                "questions":[{"question":"private"}],"message":"private"}});
            assert_eq!(project("t", &question), project("t", &approval));
        }
    }

    #[test]
    fn a_command_is_shown_without_its_shell() {
        let shell = r"'C:\WINDOWS\System32\WindowsPowerShell\v1.0\powershell.exe'";
        for (words, shown) in [
            ("-Command 'cargo test'", "cargo test"),
            ("-NoLogo -NoProfile -Command 'ls \"a b\"'", "ls \"a b\""),
        ] {
            let command = format!("{shell} {words}");
            assert_eq!(without_shell(&command, true), shown);
            assert_eq!(without_shell(&command, false), command);
        }
        for windows in [false, true] {
            assert_eq!(
                without_shell("/bin/bash -lc 'make  test'", windows),
                "make  test"
            );
            // PowerShell also runs the second word, so nothing is left out.
            for whole in ["pwsh -Command ls more", "pwsh -File a.ps1", "cargo 'test"] {
                assert_eq!(without_shell(whole, windows), whole);
            }
        }
    }

    #[test]
    fn a_call_keeps_only_the_line_codex_shows() {
        let call = |mut item: Value| {
            item["id"] = "a".into();
            let message = json!({"method":"item/completed","params":
                {"threadId":"t","turnId":"x","item":item}});
            let event = project("t", &message).unwrap();
            assert!(!event.to_string().contains("private"), "{event}");
            event
        };
        let run = call(
            json!({"type":"commandExecution","command":"/bin/bash -lc 'make  test'",
            "status":"failed","exitCode":2,"aggregatedOutput":"private",
            "commandActions":[{"type":"unknown","command":"make test"}]}),
        );
        assert_eq!(
            (&run["line"], &run["failed"], &run["error"]),
            (&json!("make test"), &json!(true), &json!("exit 2"))
        );
        let read = call(json!({"type":"commandExecution","command":"cat a.rs b.rs",
            "status":"completed","commandActions":[
                {"type":"read","name":"a.rs","path":"/a.rs"},
                {"type":"read","name":"b.rs","path":"/b.rs"}]}));
        assert_eq!(
            (&read["line"], &read["kind"], &read["files"]),
            (&json!("a.rs, b.rs"), &json!("read"), &json!(2))
        );
        let edit = call(json!({"type":"fileChange","status":"completed","changes":[
            {"path":"/x/a.rs","kind":{"type":"update"},"diff":"@@ -1 +1,2 @@\n-private\n+private\n+b"},
            {"path":"/x/b.rs","kind":{"type":"add"},"diff":"private\n"}]}));
        assert_eq!(
            (&edit["line"], &edit["added"], &edit["removed"]),
            (&json!("/x/a.rs, /x/b.rs"), &json!(3), &json!(1))
        );
        let declined = call(json!({"type":"fileChange","status":"declined","changes":[
            {"path":"/x/b.rs","kind":{"type":"add"},"diff":"private\n"}]}));
        assert!(declined["failed"] == true && declined["added"].is_null());
        let tool = call(json!({"type":"mcpToolCall","server":"docs","tool":"search",
            "arguments":{"query":"private"},"status":"completed","result":"private"}));
        assert_eq!(tool["line"], "docs.search");
        assert!(tool["error"].is_null());
        for (answer, error) in [
            (
                json!({"result":{"content":[{"type":"text","text":"\nNo access\nprivate"}]}}),
                "No access",
            ),
            (
                json!({"error":{"message":"tool call failed\n\nCaused by:\n    Mcp error: -32000: No index"}}),
                "Mcp error: -32000: No index",
            ),
        ] {
            let mut item = json!({"type":"mcpToolCall","server":"docs","tool":"search",
                "status":"failed"});
            item.as_object_mut()
                .unwrap()
                .extend(answer.as_object().unwrap().clone());
            assert_eq!(call(item)["error"], error);
        }
        let plan = json!({"method":"turn/plan/updated","params":{"threadId":"t","turnId":"x",
            "explanation":"private","plan":[{"step":"Read","status":"completed"}]}});
        assert_eq!(
            project("t", &plan).unwrap(),
            json!({"event":"item/completed","threadId":"t","turnId":"x","item":"todoList",
                "plan":[{"step":"Read","status":"completed"}]})
        );
        let error = |retry: bool| {
            let error = json!({"method":"error","params":{"threadId":"t","turnId":"x",
                "willRetry":retry,"error":{"message":"Usage limit"}}});
            project("t", &error)
        };
        assert_eq!(error(false).unwrap()["text"], "Usage limit");
        assert!(error(true).is_none());
    }

    /// What the launcher logs while an app-server sends these messages.
    #[cfg(unix)]
    async fn followed(script: Vec<Value>) -> (Vec<Value>, Option<String>) {
        use tokio_tungstenite::tungstenite::protocol::Role;
        let file = tempfile::NamedTempFile::new().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let (client, server) = UnixStream::pair().unwrap();
        let client = WebSocketStream::from_raw_socket(client, Role::Client, None).await;
        let mut server = WebSocketStream::from_raw_socket(server, Role::Server, None).await;
        let mut log = Log::open(file.path()).unwrap();
        let notes = Notes::new(folder.path(), None).unwrap();
        let mut requests = Requests::new(folder.path());
        let play = async move {
            for message in script {
                let asks = message["method"] == "thread/status/changed"
                    && message["params"]["asks"] == true;
                if send(&mut server, message).await.is_err() {
                    return; // The launcher stopped looking.
                }
                // A thread that begins to work is looked up, and joined if it is shown.
                for _ in 0..if asks { 2 } else { 0 } {
                    let wait = Duration::from_millis(500);
                    let Ok(Ok(question)) = tokio::time::timeout(wait, read(&mut server)).await
                    else {
                        break;
                    };
                    let id = &question["params"]["threadId"];
                    let child = (id == "child").then_some("one");
                    let thread = json!({"id":id,"ephemeral":id == "title",
                        "parentThreadId":child,"status":{"type":"active"}});
                    let answer = json!({"id":question["id"],"result":{"thread":thread}});
                    send(&mut server, answer).await.unwrap();
                }
            }
        };
        let (_, end) = tokio::join!(play, follow(client, &mut log, notes, &mut requests));
        drop(end);
        let text = std::fs::read_to_string(file.path()).unwrap();
        let rows = text.lines().map(|line| serde_json::from_str(line).unwrap());
        (rows.collect(), Note::read(folder.path()).unwrap().id)
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn chat_follows_the_conversation_on_screen() {
        let begins = |id: &str| {
            json!({"method":"thread/status/changed","params":
            {"threadId":id,"asks":true,"status":{"type":"active"}}})
        };
        let state = |id: &str, kind: &str| {
            json!({"method":"thread/status/changed","params":
            {"threadId":id,"status":{"type":kind}}})
        };
        let started = |id: &str, source: &str, parent: Option<&str>| {
            json!({"method":"thread/started","params":{"thread":
            {"id":id,"ephemeral":source != "user","parentThreadId":parent,"threadSource":source}}})
        };
        let turn = |id: &str| {
            json!({"method":"turn/started","params":
            {"threadId":id,"turn":{"id":id,"status":"inProgress"}}})
        };
        let seen = |rows: &[Value]| -> Vec<String> {
            let text = |row: &Value, key: &str| row[key].as_str().unwrap_or("-").to_owned();
            rows.iter()
                .map(|row| text(row, "event") + " " + &text(row, "threadId"))
                .collect()
        };
        let first = [started("one", "user", None), begins("one"), turn("one")];
        // Its title, a subagent and its own progress are no other conversation.
        let same = [
            started("title", "thread_title", None),
            begins("title"),
            started("child", "user", Some("one")),
            begins("child"),
            state("one", "active"),
        ];
        // `/new` while the first one works. It goes on unseen.
        let new = [
            started("two", "user", None),
            state("one", "active"),
            turn("one"),
            state("one", "idle"),
            begins("two"),
            turn("two"),
        ];
        let warning = json!({"method":"warning","params":{"threadId":"one","message":"Old"}});
        let resumed = [begins("one"), warning, turn("one")];
        let script = [&first[..], &same, &new, &resumed].concat();
        let (rows, note) = followed(script).await;
        let wanted = [
            "observer/ready one",
            "turn/started one",
            "thread/status/changed one",
            "observer/changed two",
            "observer/ready two",
            "turn/started two",
            // `/resume` shows with its first turn.
            "observer/changed one",
            "observer/ready one",
            "turn/started one",
        ];
        assert_eq!(seen(&rows), wanted);
        assert_eq!(note.as_deref(), Some("one"));
        // A subagent waits for the user before and after its parent ends.
        let flag = |flags: Value| {
            json!({"method":"thread/status/changed","params":
            {"threadId":"child","status":{"type":"active","activeFlags":flags}}})
        };
        let end = json!({"method":"turn/completed","params":
            {"threadId":"one","turn":{"id":"one","status":"completed"}}});
        let waits = flag(json!(["waitingOnApproval"]));
        let script = [
            &first[..],
            &[begins("child"), waits.clone(), waits, end, flag(json!([]))],
        ];
        let (rows, _) = followed(script.concat()).await;
        let wanted = [
            "item/permissions/requestApproval one",
            "turn/completed one",
            "item/permissions/requestApproval one",
            "serverRequest/resolved one",
        ];
        assert_eq!(seen(&rows)[2..], wanted);
        // A thread with a goal can begin a turn while another one is on screen.
        let goal = json!({"method":"thread/goal/updated","params":{"threadId":"one"}});
        let script = [
            &first[..],
            &[goal, state("one", "idle"), started("two", "user", None)],
            &[begins("two"), begins("one"), turn("one")],
        ];
        let (rows, _) = followed(script.concat()).await;
        assert_eq!(seen(&rows).last().unwrap(), "observer/changed -");
    }

    #[tokio::test]
    async fn reserve_an_explicit_failure_record_at_the_log_limit() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut log = Log::open(file.path()).unwrap();
        let full = json!("a".repeat(journal::LINE - 3));
        for _ in 1..16 {
            log.send(&full).unwrap();
        }
        let exact = "a".repeat(journal::LINE - journal::RESERVE - 3);
        log.send(&json!(exact)).unwrap();
        assert!(log.send(&json!({})).is_err());
        let folder = tempfile::tempdir().unwrap();
        let notes = Notes::new(folder.path(), None).unwrap();
        let mut requests = Requests::new(folder.path());
        observe(None, &mut log, notes, &mut requests).await;
        let data = std::fs::read(file.path()).unwrap();
        assert_eq!(
            data.len(),
            journal::LIMIT - journal::RESERVE + journal::ERROR.len()
        );
        assert!(data.ends_with(journal::ERROR));
    }

    #[test]
    fn late_first_turn_counts_once_and_approval_must_survive_compaction() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut log = Log::open(file.path()).unwrap();
        log.listening().unwrap();
        log.send(&json!({"event":"observer/ready","threadId":"t"}))
            .unwrap();
        log.send(
            &json!({"event":"turn/completed","threadId":"t","turnId":"late","status":"completed"}),
        )
        .unwrap();
        log.send(&json!({"event":"item/permissions/requestApproval","threadId":"t","requestId":1}))
            .unwrap();
        let next = |turn: &str, thread: &str| json!({"event":"turn/started","threadId":thread,"turnId":turn});
        for i in 1..=3 {
            let turn = i.to_string();
            log.send(&next(&turn, "t")).unwrap();
            log.send(
                &json!({"event":"item/completed","threadId":"t","item":"agentMessage",
                "turnId":turn,"itemId":turn,"text":"x".repeat(800*1024)}),
            )
            .unwrap();
        }
        log.send(&next("4", "t")).unwrap();
        let old = std::fs::read(file.path()).unwrap();
        assert!(old.starts_with(br#"{"event":"observer/listening"}"#));
        assert!(log.send(&next("5", "other")).is_err());
        file.as_file().try_lock_shared().unwrap();
        assert_eq!(std::fs::read(file.path()).unwrap(), old);
        file.as_file().unlock().unwrap();
        log.send(&json!({"event":"serverRequest/resolved","threadId":"t","requestId":1}))
            .unwrap();
        log.send(&next("5", "t")).unwrap();
        let data = std::fs::read_to_string(file.path()).unwrap();
        let mut records = data
            .lines()
            .map(|s| serde_json::from_str::<Value>(s).unwrap());
        let header = records.next().unwrap();
        assert_eq!(header["event"], "checkpoint");
        assert_eq!(header["prompts"], 5);
        assert_eq!(records.next().unwrap(), next("5", "t"));
    }
}
