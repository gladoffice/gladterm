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
use journal::{Journal, Kind as Entry};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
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
            Entry::Submit
        } else {
            Entry::Record
        };
        self.0.append(record, kind)?;
        Ok(())
    }
}

/// The thread a restored window continues.
pub struct Notes {
    events: PathBuf,
    note: Note,
    /// Nobody can tell which conversation is on screen, or nothing can continue it.
    unsure: bool,
}

impl Notes {
    pub fn new(events: &Path, id: Option<String>) -> Result<Self> {
        let notes = Self {
            events: events.to_owned(),
            note: Note {
                id,
                directory: env::current_dir()?,
                home: None,
            },
            unsure: false,
        };
        notes.note.write(events)?;
        Ok(notes)
    }

    /// The conversation on screen, if it can be continued.
    pub fn shown(&self) -> Option<&str> {
        self.note.id.as_deref().filter(|_| !self.unsure)
    }

    fn show(&mut self, id: &str) {
        self.unsure = false;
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
        // Most models start an agent this way. It has no path, and its task can
        // repeat what the user wrote.
        "collabAgentToolCall" if item["tool"] == "spawnAgent" => {
            fields["item"] = "subAgentActivity".into();
            String::new()
        }
        _ => return,
    };
    fields["line"] = activity::clip(&line, LINE).into();
    if failed {
        fields["failed"] = true.into();
        if text("status") == "declined" {
            fields["declined"] = true.into();
        }
        // The message of an MCP server can repeat the arguments. Chat on this
        // computer reads it from the transcript.
        if let Some(code) = item["exitCode"].as_i64() {
            fields["error"] = format!("exit {code}").into();
        }
    }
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
        | "mcpServer/elicitation/request"
        | "serverRequest/resolved" => {
            json!({"requestId":p.get("requestId").unwrap_or(&message["id"])})
        }
        // A question is no item of Codex. Its ID leads to the answers in the
        // transcript.
        "item/tool/requestUserInput" => {
            json!({"requestId":message["id"],"item":"question","itemId":p["itemId"]})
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

/// What a thread is for.
#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Conversation,
    /// A subagent of this thread.
    Agent {
        parent: String,
        name: String,
    },
    /// Work of Codex itself, such as finding a title.
    Hidden,
}

fn kind(id: &str, info: &Value) -> Result<Kind> {
    if info["id"] != id || !info["ephemeral"].is_boolean() {
        return Err("Cannot verify Codex thread metadata".into());
    }
    Ok(match info["parentThreadId"].as_str() {
        Some(parent) => Kind::Agent {
            parent: parent.to_owned(),
            name: agent_name(info),
        },
        None if info["ephemeral"] == true => Kind::Hidden,
        None => Kind::Conversation,
    })
}

/// How the TUI names a subagent, or nothing if it has no name.
fn agent_name(info: &Value) -> String {
    let text = |key: &str| info[key].as_str().filter(|text| !text.is_empty());
    match (text("agentNickname"), text("agentRole")) {
        (Some(name), Some(role)) => format!("{name} [{role}]"),
        (name, _) => name.unwrap_or_default().to_owned(),
    }
}

/// With its turns, Codex also tells what already waits in them.
async fn join(ws: &mut Socket, id: &str, turns: bool) -> Result<()> {
    send(ws, json!({"id":format!("join-{id}"),"method":"thread/resume","params":{"threadId":id,"excludeTurns":!turns}})).await
}

/// What Codex told about one thread. It stays while another one is on screen.
#[derive(Default)]
struct Thread {
    /// Unknown until Codex answers.
    kind: Option<Kind>,
    asked: bool,
    /// It went on screen, if it is a conversation.
    shows: bool,
    working: bool,
    /// It waits for the user.
    waiting: bool,
    /// The last goal, or null. None before Codex named any.
    goal: Option<Value>,
    /// How often this observer joined without seeing the goal that follows.
    joins: usize,
}

/// Which conversation the TUI shows. Codex never says it, but these do:
///
/// - `thread/started` of a conversation: `/new`, `/clear` and `/fork` show it.
/// - The goal of a thread, without a turn. Codex sends it to everyone whenever a
///   client opens the thread, also while that thread works. Besides this observer
///   only the TUI does so, for `/resume` and in its Command Center.
/// - A turn that begins, only for the first conversation and for a Codex that
///   reports no goals. Later a thread can also begin one unseen, for its goal.
///
/// A new goal without a turn in a thread that had another one fits both the TUI
/// opening it and its work unseen. Then no conversation is shown until one of the
/// events above names it.
#[derive(Default)]
struct Shown {
    threads: HashMap<String, Thread>,
    thread: Option<String>,
    joined: bool,
    unsure: bool,
    /// This Codex reports goals.
    goals: bool,
    /// The subagents whose requests Chat knows.
    told: HashSet<String>,
    /// Those that this observer joined, for what they ask.
    followed: HashSet<String>,
}

impl Shown {
    fn is(&self, id: &str) -> bool {
        self.thread.as_deref() == Some(id)
    }

    /// Chat leaves the conversation that it followed, for this one if it is known.
    fn switch(
        &mut self,
        id: Option<&str>,
        log: &mut Log,
        requests: &mut Requests,
        warnings: &mut Warnings,
    ) -> Result<()> {
        if self.thread.is_some() || self.unsure {
            requests.clear();
            let mut event = json!({"event":"observer/changed"});
            if let Some(id) = id {
                event["threadId"] = id.into();
            }
            log.send(&event)?;
        }
        self.thread = id.map(str::to_owned);
        self.unsure = id.is_none();
        self.joined = false;
        self.told.clear();
        self.followed.clear();
        // A warning needs a turn of the same conversation.
        warnings.turn = None;
        for thread in self.threads.values_mut() {
            thread.shows = false;
        }
        Ok(())
    }

    /// Whether this thread is a subagent of the conversation, at any depth.
    fn has_agent(&self, id: &str) -> bool {
        let mut id = id;
        for _ in 0..self.threads.len() {
            match self.threads.get(id).and_then(|thread| thread.kind.as_ref()) {
                Some(Kind::Agent { parent, .. }) if self.is(parent) => return true,
                Some(Kind::Agent { parent, .. }) => id = parent,
                _ => break,
            }
        }
        false
    }

    /// The name of a subagent that this observer joined.
    fn followed(&self, id: &Value) -> Option<&str> {
        let id = self.followed.get(id.as_str()?)?;
        match self.threads.get(id)?.kind.as_ref()? {
            Kind::Agent { name, .. } => Some(name),
            _ => None,
        }
    }

    /// Tell Chat which subagents began or ended to wait for the user.
    fn tell(&mut self, log: &mut Log, requests: &mut Requests) -> Result<()> {
        let Some(thread) = self.thread.as_deref().filter(|_| self.joined) else {
            return Ok(());
        };
        let waiting = self.threads.iter().filter(|(_, thread)| thread.waiting);
        let asks: HashSet<_> = waiting
            .map(|(id, _)| id.clone())
            .filter(|id| self.has_agent(id))
            .collect();
        for id in &self.told - &asks {
            requests.forget(&id);
        }
        for (ids, event) in [
            (&asks - &self.told, "item/permissions/requestApproval"),
            (&self.told - &asks, "serverRequest/resolved"),
        ] {
            for id in ids {
                log.send(&json!({"event":event,"threadId":thread,"requestId":id}))?;
            }
        }
        self.told = asks;
        Ok(())
    }

    /// Read what one message says about its thread. Returns whether that thread is
    /// on screen now, or None if nobody can tell which one is.
    fn read(&mut self, message: &Value) -> Result<Option<bool>> {
        let p = &message["params"];
        let method = message["method"].as_str().unwrap_or_default();
        let id = match method {
            "thread/started" => &p["thread"]["id"],
            "thread/status/changed" | "thread/goal/updated" | "thread/goal/cleared" => {
                &p["threadId"]
            }
            _ => return Ok(Some(false)),
        };
        let id = (id.as_str().filter(|id| !id.is_empty())).ok_or("Missing thread ID")?;
        let (first, other) = (self.thread.is_none(), !self.is(id));
        let thread = self.threads.entry(id.to_owned()).or_default();
        Ok(Some(match method {
            "thread/started" => {
                let kind = thread.kind.insert(kind(id, &p["thread"])?);
                // The first one has nothing to join before its first turn.
                *kind == Kind::Conversation
                    && p["thread"]["threadSource"] == "user"
                    && (!first || self.unsure)
            }
            "thread/status/changed" => {
                let flags = p["status"]["activeFlags"].as_array();
                thread.waiting = flags.is_some_and(|flags| !flags.is_empty());
                let works = p["status"]["type"] == "active";
                let begins = works && !std::mem::replace(&mut thread.working, works);
                thread.working = works;
                let aims = thread.goal.as_ref().is_some_and(Value::is_object);
                begins && (!other || !aims && (first || !self.goals))
            }
            _ => {
                let goal = p["goal"].clone();
                let old = thread.goal.replace(goal.clone());
                self.goals = true;
                if p["turnId"].is_string() {
                    return Ok(Some(false));
                }
                if thread.joins > 0 {
                    thread.joins -= 1;
                    return Ok(Some(false));
                }
                if other && goal.is_object() && old.is_some_and(|old| old != goal) {
                    return Ok(None);
                }
                other
            }
        }))
    }
}

async fn follow(
    mut ws: Socket,
    log: &mut Log,
    notes: &mut Notes,
    requests: &mut Requests,
) -> Result<()> {
    let mut shown = Shown::default();
    let mut warnings = Warnings::default();
    loop {
        // Codex sends a request only to those that joined its thread.
        for id in &shown.told - &shown.followed {
            join(&mut ws, &id, true).await?;
            shown.followed.insert(id);
        }
        let msg = read(&mut ws).await?;
        let p = &msg["params"];
        let answer = |kind| {
            let id = msg["id"].as_str().filter(|_| msg.get("method").is_none());
            id.and_then(|id| id.strip_prefix(kind))
        };
        let mut on_screen = None;
        if let Some(id) = answer("inspect-") {
            let thread = shown.threads.entry(id.to_owned()).or_default();
            thread.kind = Some(kind(id, &msg["result"]["thread"])?);
            thread.asked = false;
            if std::mem::take(&mut thread.shows) {
                on_screen = Some(id);
            }
            shown.tell(log, requests)?;
        } else if let Some(shows) = shown.read(&msg)? {
            let id = p["threadId"].as_str().or(p["thread"]["id"].as_str());
            on_screen = id.filter(|_| shows);
            shown.tell(log, requests)?;
        } else if !shown.unsure {
            notes.unsure = true;
            shown.switch(None, log, requests, &mut warnings)?;
        }
        // Ask once what an unknown thread is, before it can ask the user something.
        if let Some(id) = on_screen.or(p["threadId"].as_str())
            && let Some(thread) = shown.threads.get_mut(id)
            && thread.kind.is_none()
        {
            thread.shows |= on_screen.is_some();
            if (thread.working || thread.shows) && !std::mem::replace(&mut thread.asked, true) {
                send(&mut ws, json!({"method":"thread/read","id":format!("inspect-{id}"),"params":{"threadId":id,"includeTurns":false}})).await?;
            }
            on_screen = None;
        }
        if let Some(id) = on_screen
            && shown.threads[id].kind == Some(Kind::Conversation)
        {
            if !shown.is(id) {
                shown.switch(Some(id), log, requests, &mut warnings)?;
                notes.unsure = true;
            }
            // One that just started has no saved history yet, so nothing can
            // continue or join it before its first turn.
            if msg["method"] != "thread/started" && !shown.joined {
                notes.show(id);
                join(&mut ws, id, false).await?;
            }
        }
        if let Some(name) = shown.followed(&p["threadId"]) {
            requests.note(&msg, Some(name));
        }
        let Some(id) = shown.thread.as_deref() else {
            continue;
        };
        if let Some(asked) = answer("join-") {
            let joined = &msg["result"]["thread"];
            let thread = shown.threads.entry(asked.to_owned()).or_default();
            if joined["id"] != asked {
                // The next turn tries again. The requests of a subagent stay in
                // the terminal.
                if thread.working && asked == id {
                    return Err("Cannot join this Codex thread".into());
                }
                continue;
            }
            thread.joins += 1;
            // The edit that a subagent asks about began before this observer
            // joined. Its request follows and does not repeat the changes.
            if let Some(name) = shown.followed(&joined["id"]) {
                let turns = joined["turns"].as_array();
                let items = turns.and_then(|turns| turns.last()?["items"].as_array());
                for item in items.into_iter().flatten() {
                    if item["status"] == "inProgress" {
                        let params = json!({"threadId":asked,"item":item});
                        requests.note(
                            &json!({"method":"item/started","params":params}),
                            Some(name),
                        );
                    }
                }
            }
            if asked != id || shown.joined {
                continue;
            }
            shown.joined = true;
            log.send(
                &json!({"event":"observer/ready","threadId":id,"status":joined["status"]["type"]}),
            )?;
            shown.tell(log, requests)?;
        } else if shown.joined
            && let Some(event) = project(id, &msg).and_then(|event| warnings.complete(event))
        {
            // The event tells Chat to look here.
            requests.note(&msg, None);
            log.send(&event)?;
            if event["event"] == "turn/completed" {
                // Every reader drops the requests of a turn with its end.
                shown.told.clear();
                shown.tell(log, requests)?;
            }
        }
    }
}

pub async fn observe(
    ws: Option<Socket>,
    log: &mut Log,
    notes: &mut Notes,
    requests: &mut Requests,
) {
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
        .append(&json!({"event":"observer/error"}), Entry::Failure)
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
        assert_eq!(kind("t", &info).unwrap(), Kind::Conversation);
        assert!(kind("other", &info).is_err());
        assert!(kind("t", &json!({"id":"t"})).is_err());
        info["ephemeral"] = true.into();
        assert_eq!(kind("t", &info).unwrap(), Kind::Hidden);
        info["parentThreadId"] = "parent".into();
        assert_eq!(
            kind("t", &info).unwrap(),
            Kind::Agent {
                parent: "parent".into(),
                name: String::new(),
            }
        );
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
        let question = |method: &str| {
            let question = json!({"id":2,"method":method,"params":{"threadId":"t","itemId":"q",
                "questions":[{"question":"private"}],"message":"private"}});
            project("t", &question)
        };
        let mut asked = project("t", &approval).unwrap();
        assert_eq!(
            question("mcpServer/elicitation/request"),
            Some(asked.clone())
        );
        // Its answers are in the transcript, below this ID.
        (asked["item"], asked["itemId"]) = ("question".into(), "q".into());
        assert_eq!(question("item/tool/requestUserInput"), Some(asked));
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
        assert!(declined["declined"] == true && run["declined"].is_null());
        let tool = call(json!({"type":"mcpToolCall","server":"docs","tool":"search",
            "arguments":{"query":"private"},"status":"completed","result":"private"}));
        assert_eq!(tool["line"], "docs.search");
        assert!(tool["error"].is_null());
        // Both can repeat what the user wrote.
        for answer in [
            json!({"result":{"content":[{"type":"text","text":"No private"}]}}),
            json!({"error":{"message":"Failed\n\nCaused by:\n    private"}}),
        ] {
            let mut item = json!({"type":"mcpToolCall","server":"docs","tool":"search",
                "status":"failed"});
            let fields = answer.as_object().unwrap().clone();
            item.as_object_mut().unwrap().extend(fields);
            let tool = call(item);
            assert!(tool["failed"] == true && tool["error"].is_null());
        }
        let agent = call(json!({"type":"collabAgentToolCall","tool":"spawnAgent",
            "status":"completed","prompt":"private"}));
        assert_eq!(
            (&agent["item"], &agent["line"]),
            (&json!("subAgentActivity"), &json!(""))
        );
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

    /// The observer over a pair of sockets, which Windows does not have.
    #[cfg(unix)]
    mod following {
        use super::*;

        /// What the launcher logs while an app-server sends these messages.
        async fn followed(script: &[&[Value]]) -> (Vec<String>, Option<String>, Value) {
            use tokio_tungstenite::tungstenite::protocol::Role;
            let file = tempfile::NamedTempFile::new().unwrap();
            let folder = tempfile::tempdir().unwrap();
            let (client, server) = UnixStream::pair().unwrap();
            let client = WebSocketStream::from_raw_socket(client, Role::Client, None).await;
            let mut server = WebSocketStream::from_raw_socket(server, Role::Server, None).await;
            let mut log = Log::open(file.path()).unwrap();
            let mut notes = Notes::new(folder.path(), None).unwrap();
            let mut requests = Requests::new(folder.path());
            let play = async move {
                let mut goals = HashMap::new();
                for message in script.concat() {
                    let p = &message["params"];
                    if let Some(goal) = p.get("goal") {
                        goals.insert(p["threadId"].clone(), goal.clone());
                    }
                    send(&mut server, message).await.unwrap();
                    let wait = Duration::from_millis(50);
                    while let Ok(asked) = tokio::time::timeout(wait, read(&mut server)).await {
                        let Ok(asked) = asked else { return };
                        let id = &asked["params"]["threadId"];
                        let parent = (id == "child").then_some("one");
                        let thread = json!({"id":id,"ephemeral":id == "title",
                            "parentThreadId":parent,"agentNickname":"Popper","status":{"type":"active"}});
                        let mut answer = json!({"id":asked["id"],"result":{"thread":thread}});
                        if asked["params"]["excludeTurns"] == false {
                            let edit = json!({"type":"fileChange","id":"f",
                                "status":"inProgress","changes":["a"]});
                            answer["result"]["thread"]["turns"] = json!([{"items":[edit]}]);
                        }
                        send(&mut server, answer).await.unwrap();
                        // Everyone hears of a client that opens a thread.
                        if asked["method"] == "thread/resume" {
                            let goal = goals.get(id).cloned().unwrap_or_default();
                            let opened = opened(id.as_str().unwrap(), goal);
                            send(&mut server, opened).await.unwrap();
                            if id == "child" {
                                let ask = json!({"id":9,"method":"item/fileChange/requestApproval",
                                    "params":{"threadId":id,"itemId":"f"}});
                                send(&mut server, ask).await.unwrap();
                            }
                        }
                    }
                }
            };
            let (_, end) = tokio::join!(play, follow(client, &mut log, &mut notes, &mut requests));
            drop(end);
            let text = std::fs::read_to_string(file.path()).unwrap();
            let rows = text.lines().map(|line| {
                let row: Value = serde_json::from_str(line).unwrap();
                let text = |key: &str| row[key].as_str().unwrap_or("-");
                format!("{} {}", text("event"), text("threadId"))
            });
            let rows: Vec<_> = rows.collect();
            let note = Note::read(folder.path()).unwrap().id;
            // When Codex exits, only the conversation on screen is named. One
            // without a message cannot be continued.
            let last = rows.iter().rfind(|row| row.starts_with("observer/"));
            let ready = last.and_then(|row| row.strip_prefix("observer/ready "));
            assert_eq!(notes.shown(), ready);
            let open = std::fs::read(folder.path().join(gladterm_control::REQUESTS)).unwrap();
            (rows, note, serde_json::from_slice(&open).unwrap())
        }

        fn state(id: &str, kind: &str, flags: Value) -> Value {
            json!({"method":"thread/status/changed","params":
                {"threadId":id,"status":{"type":kind,"activeFlags":flags}}})
        }

        fn begins(id: &str) -> Value {
            state(id, "active", json!([]))
        }

        fn started(id: &str, source: &str, parent: Option<&str>) -> Value {
            json!({"method":"thread/started","params":{"thread":
                {"id":id,"ephemeral":source != "user","parentThreadId":parent,"threadSource":source}}})
        }

        fn turn(id: &str, event: &str) -> Value {
            json!({"method":format!("turn/{event}"),"params":
                {"threadId":id,"turn":{"id":id,"status":"completed"}}})
        }

        fn opened(id: &str, goal: Value) -> Value {
            let event = if goal.is_null() { "cleared" } else { "updated" };
            json!({"method":format!("thread/goal/{event}"),"params":{"threadId":id,"goal":goal}})
        }

        /// `/new` while the first conversation works. It goes on unseen.
        fn two() -> Vec<Value> {
            let first = [started("one", "user", None), begins("one")];
            let more = [turn("one", "started"), started("two", "user", None)];
            [first, more, [begins("two"), turn("two", "started")]].concat()
        }

        const TWO: [&str; 5] = [
            "observer/ready one",
            "turn/started one",
            "observer/changed two",
            "observer/ready two",
            "turn/started two",
        ];

        #[tokio::test]
        async fn chat_follows_the_conversation_on_screen() {
            // Its title, a subagent and its own progress are no other conversation.
            let same = [
                started("one", "user", None),
                begins("one"),
                started("title", "thread_title", None),
                begins("title"),
                started("child", "user", Some("one")),
                begins("child"),
                turn("one", "started"),
            ];
            let (rows, ..) = followed(&[&same]).await;
            assert_eq!(rows, TWO[..2]);
            // `/resume` of the first one, which still works.
            let warning = json!({"method":"warning","params":{"threadId":"one","message":"Old"}});
            let unseen = [begins("one"), turn("one", "started")];
            let back = [opened("one", Value::Null), warning, turn("one", "started")];
            let (rows, note, _) = followed(&[&two(), &unseen, &back]).await;
            assert_eq!(rows[..5], TWO);
            let wanted = [
                "observer/changed one",
                "observer/ready one",
                "turn/started one",
            ];
            assert_eq!(rows[5..], wanted);
            assert_eq!(note.as_deref(), Some("one"));
        }

        #[tokio::test]
        async fn a_new_conversation_without_a_message_is_not_named_at_the_end() {
            let first = [started("one", "user", None), begins("one")];
            let new = [started("two", "user", None)];
            let (rows, ..) = followed(&[&first, &new]).await;
            assert_eq!(rows, ["observer/ready one", "observer/changed two"]);
        }

        #[tokio::test]
        async fn a_subagent_can_ask_after_a_switch_away_and_back() {
            let asks = |flags: Value| state("child", "active", flags);
            let waits = json!(["waitingOnApproval"]);
            let first = [started("one", "user", None), begins("one"), begins("child")];
            let away = [
                turn("one", "started"),
                started("two", "user", None),
                opened("one", Value::Null),
            ];
            let end = [
                asks(waits.clone()),
                asks(waits),
                turn("one", "completed"),
                asks(json!([])),
            ];
            let (_, _, open) = followed(&[&first, &away, &end[..3]]).await;
            assert_eq!(open.as_array().unwrap().len(), 1);
            assert_eq!(
                (&open[0]["agent"], &open[0]["id"]),
                (&"Popper".into(), &9.into())
            );
            assert_eq!(open[0]["changes"], json!(["a"]));
            let (rows, _, open) = followed(&[&first, &away, &end]).await;
            assert_eq!(open, json!([]));
            let wanted = [
                "observer/changed one",
                "observer/ready one",
                "item/permissions/requestApproval one",
                "turn/completed one",
                "item/permissions/requestApproval one",
                "serverRequest/resolved one",
            ];
            assert_eq!(rows[3..], wanted);
        }

        #[tokio::test]
        async fn work_for_a_goal_unseen_changes_neither_chat_nor_the_note() {
            let goal = |used: usize| json!({"objective":"Paint","tokensUsed":used});
            let mut progress = opened("one", goal(1));
            progress["params"]["turnId"] = "one".into();
            let unseen = [
                progress,
                state("one", "idle", json!([])),
                begins("one"),
                turn("one", "started"),
            ];
            let (rows, note, _) = followed(&[&two(), &unseen]).await;
            assert_eq!(rows, TWO);
            assert_eq!(note.as_deref(), Some("two"));
            let (rows, note, _) = followed(&[&two(), &unseen, &[opened("one", goal(1))]]).await;
            assert_eq!(rows[5..], ["observer/changed one", "observer/ready one"]);
            assert_eq!(note.as_deref(), Some("one"));
            // The TUI opened it, or it went on by itself.
            let unsure = [opened("one", goal(2)), begins("one")];
            let (rows, note, _) = followed(&[&two(), &unseen, &unsure]).await;
            assert_eq!(rows[5..], ["observer/changed -"]);
            assert_eq!(note.as_deref(), Some("two"));
            let again = [state("two", "idle", json!([])), begins("two")];
            let (rows, ..) = followed(&[&two(), &unseen, &unsure, &again]).await;
            let wanted = [
                "observer/changed -",
                "observer/changed two",
                "observer/ready two",
            ];
            assert_eq!(rows[5..], wanted);
        }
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
        let mut notes = Notes::new(folder.path(), None).unwrap();
        let mut requests = Requests::new(folder.path());
        observe(None, &mut log, &mut notes, &mut requests).await;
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
