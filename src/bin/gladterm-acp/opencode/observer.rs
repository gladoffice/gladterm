//! Follow the conversation that the TUI shows, and act in exactly that one.
use super::{
    Folders, Log, MAJOR, NO_SERVICE, Note, Result, Route, Service,
    acp::{Command, Question, Reply, Review, Status},
    connect,
    event::{Event, Tool},
    http::{Status as Refused, Strange},
    local_socket::{UnixListener, UnixStream},
    permission,
    route::{Picked, Row},
    text,
};
use gladterm_control::json;
use serde::Deserialize;
use serde_json::{Value, json, value::RawValue};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{
    io::AsyncReadExt,
    sync::{mpsc, oneshot},
    task::JoinHandle,
    time::{Instant, sleep, sleep_until, timeout, timeout_at},
};

/// Chat shows this many messages of a conversation that was there before.
const HISTORY: usize = 100;
/// The log keeps this much text of them.
const KEPT: usize = 512 * 1024;
const CHANGED: &str = "Conversation changed. Check the latest message before sending.";
const OTHER: &str =
    "Terminal has another agent or model selected. Send once in Terminal or switch back.";
const CHILD: &str = "Open the main conversation in Terminal to send a message.";
const CHILD_TURN: &str = "Stop this turn in Terminal.";
const BUSY: &str = "OpenCode is busy. Nothing was sent. Try again.";
const SETTLED: &str = "Request changed. Check Chat before trying again.";
const LOST: &str = "Waiting for the OpenCode service…";
pub const STRANGE: &str = "Chat does not know this version of OpenCode. Terminal keeps working.";

/// The desktop waits 4 seconds for the result of a command. Later it cannot
/// know what happened, and the user would do it again.
const ANSWER: Duration = Duration::from_millis(3500);
/// The service has to answer until then,
const SETTLE: Duration = Duration::from_secs(3);
/// and gets at least this long.
const LEAST: Duration = Duration::from_secs(1);
/// All questions about the family of one conversation.
const FAMILY: Duration = Duration::from_secs(2);

/// Attempts to reach the service, with growing pauses for about three minutes.
/// Then only the user or another conversation in the TUI starts new ones.
const ATTEMPTS: u32 = 10;
/// A connection that ends earlier counts as another failed attempt.
const STEADY: Duration = Duration::from_secs(30);

/// Everything that the observer reads. The service sends events of all its
/// conversations, but not the many that no window needs.
const EVENTS: &[&str] = &[
    "session.inbox.enqueued",
    "session.inbox.delivered",
    "session.inbox.cancelled",
    "session.execution.started",
    "session.execution.succeeded",
    "session.execution.interrupted",
    "session.execution.failed",
    "session.step.started",
    "session.step.ended",
    "session.text.delta",
    "session.text.ended",
    "session.tool.input.started",
    "session.tool.called",
    "session.tool.success",
    "session.tool.failed",
    "session.shell.started",
    "session.shell.ended",
    "session.usage.updated",
    "session.agent.selected",
    "session.model.selected",
    "session.retry.scheduled",
    "session.compaction.ended",
    "session.revert.staged",
    "session.revert.cleared",
    "session.revert.committed",
    "session.moved",
    "session.created",
    "permission.asked",
    "permission.replied",
    "form.created",
    "form.replied",
    "form.cancelled",
];

#[derive(Deserialize)]
struct Data<T> {
    data: T,
}

#[derive(Deserialize)]
struct Session {
    #[serde(rename = "parentID")]
    parent: Option<String>,
    agent: Option<String>,
    model: Option<Picked>,
    #[serde(default)]
    cost: f64,
    revert: Option<Revert>,
    location: Option<Location>,
}

#[derive(Deserialize)]
struct Location {
    directory: String,
}

#[derive(Deserialize)]
struct Revert {
    #[serde(rename = "messageID")]
    message: String,
}

#[derive(Deserialize)]
struct Page {
    data: Vec<Message>,
    cursor: Cursor,
}

impl Page {
    /// Whether the last answer had no end yet when this was read.
    fn unfinished(&self) -> bool {
        let last = self.data.iter().find(|m| m.kind == "assistant");
        last.is_some_and(|m| m.time.completed.is_none())
    }
}

#[derive(Deserialize)]
struct Cursor {
    next: Option<String>,
}

/// Unknown fields, such as the bytes of a picture, are skipped without a copy.
#[derive(Deserialize)]
struct Message {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    files: Vec<File>,
    #[serde(default)]
    description: String,
    #[serde(default)]
    metadata: Value,
    #[serde(default)]
    content: Vec<Part>,
    #[serde(default)]
    time: Times,
    agent: Option<String>,
    model: Option<Model>,
    tokens: Option<Tokens>,
    error: Option<Fault>,
    /// The agent or the model before a switch.
    #[serde(default)]
    previous: Value,
    location: Option<Location>,
    outcome: Option<String>,
    status: Option<String>,
    command: Option<String>,
    #[serde(rename = "shellID")]
    shell: Option<String>,
}

#[derive(Deserialize)]
pub struct File {
    #[serde(default)]
    pub name: String,
}

#[derive(Default, Deserialize)]
struct Times {
    completed: Option<f64>,
}

#[derive(Deserialize)]
struct Part {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    state: State,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct State {
    status: String,
    input: Value,
    metadata: Value,
    error: Option<Fault>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Fault {
    #[serde(rename = "type")]
    kind: String,
    message: String,
}

#[derive(Deserialize)]
struct Model {
    id: String,
    variant: Option<String>,
}

#[derive(Deserialize)]
struct Tokens {
    input: f64,
    output: f64,
    #[serde(default)]
    reasoning: f64,
    #[serde(default)]
    cache: Cache,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Cache {
    read: f64,
    write: f64,
}

/// A piece of a reply that can still grow.
struct Piece {
    message: String,
    /// The service counts the texts of a message, without the parts between.
    ordinal: u64,
    text: String,
    done: bool,
    /// The first events after joining can repeat the end of the text.
    joining: Option<String>,
}

#[derive(Default)]
struct View {
    number: usize,
    session: String,
    /// The TUI can show a conversation that starts with its first message.
    exists: bool,
    readonly: bool,
    directory: Option<String>,
    running: bool,
    status: Status,
    /// Messages that Chat has in full. Late events about them say nothing new.
    known: HashSet<String>,
    /// Those of them that came out of the inbox in this turn.
    delivered: Vec<String>,
    pieces: Vec<Piece>,
    /// Open calls and their input.
    tools: HashMap<String, (Tool, Value)>,
    /// What waits for its turn, and what Chat shows of it.
    inbox: Vec<(String, Item)>,
    queued: Vec<String>,
    /// The last error of this turn that Chat shows.
    fault: String,
}

enum Item {
    User(String),
    /// The line for the result of a background task.
    Task(String),
    Other,
}

impl Item {
    fn read(item: &Value) -> Self {
        let text = |key: &str| item["payload"][key].as_str().unwrap_or_default().to_owned();
        match item["type"].as_str() {
            Some("user") => {
                let files = Vec::deserialize(&item["payload"]["files"]);
                Self::User(text::files(text("text"), &files.unwrap_or_default()))
            }
            Some("synthetic") => Self::Task(text::task(
                &text("description"),
                &item["payload"]["metadata"],
            )),
            _ => Self::Other,
        }
    }
}

/// A request that waits for the user.
struct Pending {
    session: String,
    id: String,
    kind: Kind,
}

enum Kind {
    Permission(Review),
    Question(Question),
}

enum Update {
    /// And whether half a character was replaced in it.
    Event(Value, bool),
    /// One event was too large. Only the history has it.
    Gap,
    End,
}

/// Who decides about a command: the observer, which sends it, or the end of
/// the waiting time. Only the first one can.
#[derive(Clone, Default)]
struct Claim(Arc<AtomicBool>);

impl Claim {
    fn take(&self) -> bool {
        !self.0.swap(true, Ordering::Relaxed)
    }
}

/// What one tab wants, and who waits for the result.
struct Request {
    command: Command,
    since: Instant,
    claim: Claim,
    reply: oneshot::Sender<Reply>,
}

/// Accept commands at any time, so that nobody waits without an answer while
/// the observer reads.
async fn accept(listener: UnixListener, requests: mpsc::Sender<Request>) {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => drop(tokio::spawn(serve(stream, requests.clone()))),
            Err(_) => sleep(Duration::from_secs(1)).await,
        }
    }
}

async fn serve(mut stream: UnixStream, requests: mpsc::Sender<Request>) {
    let since = Instant::now();
    let reply = if let Some(command) = crate::receive(&mut stream).await {
        let (reply, answer) = oneshot::channel();
        let claim = Claim::default();
        let request = Request {
            command,
            since,
            claim: claim.clone(),
            reply,
        };
        let done = async {
            requests.send(request).await.ok()?;
            answer.await.ok()
        };
        let mut rest = [0];
        tokio::select! {
            // After a standstill all of them can be ready.
            biased;
            reply = done => match reply {
                Some(reply) => reply,
                None => return,
            },
            // The tab has gone, and the command with it.
            _ = stream.read(&mut rest) => return,
            () = sleep_until(since + ANSWER) => if claim.take() {
                Reply::Busy(BUSY.into())
            } else {
                Reply::Unknown
            },
        }
    } else {
        Reply::Rejected("Invalid command. Reopen this tab.".into())
    };
    let _ = crate::answer(&mut stream, &reply).await;
}

/// A task that ends with this.
struct Task(JoinHandle<()>);

impl Drop for Task {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// An open request as the service has it.
struct Asked {
    form: bool,
    request: Value,
    /// Half a character was replaced in it. Such a request can only be rejected.
    damaged: bool,
}

/// Read each request by itself, so that a damaged one leaves the others alone.
fn asked(form: bool, open: Data<Vec<Box<RawValue>>>) -> Result<Vec<Asked>> {
    let read = |request: Box<RawValue>| {
        let (request, damaged) = json::repair(request.get().as_bytes())?;
        Ok(Asked {
            form,
            request,
            damaged,
        })
    };
    open.data.into_iter().map(read).collect()
}

struct Loaded {
    view: View,
    records: Vec<Event>,
    requests: Vec<Asked>,
    updates: mpsc::Receiver<Update>,
    reader: Task,
}

pub struct Observer {
    dir: PathBuf,
    folders: Folders,
    route: Route,
    note: Note,
    commands: mpsc::Receiver<Request>,
    _accept: Task,
    /// The conversation on screen as the TUI last reported it.
    shown: Option<String>,
    views: usize,
    view: Option<View>,
    service: Option<Service>,
    updates: mpsc::Receiver<Update>,
    reader: Option<Task>,
    /// Requests by the number that Chat uses.
    pending: BTreeMap<u64, Pending>,
    /// The model that the TUI has selected.
    picked: Option<Picked>,
    /// Whether another conversation is a subagent of this one.
    family: HashMap<String, bool>,
    next_key: u64,
    /// How often in a row the service could not be read.
    failures: u32,
    /// Since when the events arrive.
    since: Option<Instant>,
    /// The problem that Chat shows now.
    told: &'static str,
}

/// An ID of the service becomes a part of an address.
fn plain(id: &str) -> Result<&str> {
    let safe = !id.is_empty()
        && id.len() <= 200
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c));
    if safe { Ok(id) } else { Err(Strange.into()) }
}

fn missing(error: &(dyn std::error::Error + 'static)) -> bool {
    error.downcast_ref::<Refused>() == Some(&Refused(404))
}

impl Observer {
    pub fn new(dir: &Path, folders: Folders, route: Route, note: Note) -> Result<Self> {
        let listener = UnixListener::bind(dir.join("acp.sock"))?;
        let (requests, commands) = mpsc::channel(8);
        Ok(Self {
            dir: dir.to_owned(),
            folders,
            route,
            note,
            commands,
            _accept: Task(tokio::spawn(accept(listener, requests))),
            shown: None,
            views: 0,
            view: None,
            service: None,
            updates: mpsc::channel(1).1,
            reader: None,
            pending: BTreeMap::new(),
            picked: None,
            family: HashMap::new(),
            next_key: 0,
            failures: 0,
            since: None,
            told: "",
        })
    }

    /// Follow the TUI until the log cannot take more. A problem with the
    /// service is not an error, because it can go away.
    pub async fn run(&mut self, log: &mut Log) -> Result<()> {
        // The TUI can take long to start on a busy computer.
        let patience = sleep(Duration::from_secs(90));
        tokio::pin!(patience);
        let (mut reported, mut late) = (false, false);
        loop {
            // Nothing to follow on the home screen, so nothing is read.
            let waiting = self.lost() && self.failures < ATTEMPTS;
            let pause = Duration::from_millis(500 << self.failures.min(6));
            tokio::select! {
                row = self.route.next() => {
                    let row = row.ok_or(STRANGE)?;
                    let first = !std::mem::replace(&mut reported, true);
                    self.follow(row, first, log).await?;
                }
                update = self.updates.recv(), if self.reader.is_some() => match update {
                    Some(Update::Event(event, damaged)) => {
                        self.event(&event, damaged, log).await?;
                    }
                    Some(Update::Gap) => self.load(log).await?,
                    Some(Update::End) | None => self.failed(false, log)?,
                },
                () = sleep(pause), if waiting => self.load(log).await?,
                Some(request) = self.commands.recv() => self.serve(request, log).await?,
                // The TUI seems to run without our plugin. A report can still
                // come and then opens Chat.
                () = &mut patience, if !reported && !late => {
                    late = true;
                    log.append(Event::Issue(STRANGE.into()))?;
                }
            }
        }
    }

    /// The TUI shows a conversation that the service does not give us.
    fn lost(&self) -> bool {
        self.reader.is_none() && self.shown.is_some()
    }

    async fn follow(&mut self, row: Row, first: bool, log: &mut Log) -> Result<()> {
        if !row.version.starts_with(MAJOR) {
            return Err(STRANGE.into());
        }
        let session = match row.kind.as_str() {
            "home" => None,
            "session" => Some(row.session.ok_or(STRANGE)?),
            // A page of a plugin. The conversation behind it stays.
            _ if !first => return Ok(()),
            _ => None,
        };
        self.picked = row.model;
        if !first && session == self.shown {
            return Ok(());
        }
        self.shown = session;
        self.failures = 0;
        self.note.id.clone_from(&self.shown);
        // Losing the note only means that this pane cannot be continued.
        let _ = self.note.write(&self.dir);
        if self.shown.is_some() {
            return self.load(log).await;
        }
        self.leave(log)?;
        self.told = "";
        self.views += 1;
        log.append(Event::View {
            view: self.views,
            session: None,
            readonly: false,
            directory: None,
        })?;
        log.append(Event::Ready)
    }

    /// Forget the view. Its requests can still be answered in the TUI.
    fn leave(&mut self, log: &mut Log) -> Result<()> {
        self.reader = None;
        self.view = None;
        self.family.clear();
        for key in std::mem::take(&mut self.pending).into_keys() {
            log.append(Event::Resolved(key))?;
        }
        Ok(())
    }

    fn settle(&mut self, id: &str, log: &mut Log) -> Result<()> {
        let found = self.pending.iter().find(|(_, request)| request.id == id);
        if let Some(key) = found.map(|(key, _)| *key) {
            self.pending.remove(&key);
            log.append(Event::Resolved(key))?;
        }
        Ok(())
    }

    /// The service drops the open requests of a turn that ends, without a word.
    fn settle_all(&mut self, session: &str, log: &mut Log) -> Result<()> {
        let ended = |_: &u64, request: &mut Pending| request.session == session;
        for (key, _) in self.pending.extract_if(.., ended) {
            log.append(Event::Resolved(key))?;
        }
        Ok(())
    }

    /// Show the conversation as the service has it now, and follow it.
    async fn load(&mut self, log: &mut Log) -> Result<()> {
        let Some(session) = self.shown.clone() else {
            return Ok(());
        };
        match self.fetch(&session).await {
            Ok(loaded) => self.show(session, loaded, log),
            Err(error) => {
                let strange = error.is::<Strange>() || error.is::<serde_json::Error>();
                self.failed(strange, log)
            }
        }
    }

    /// Nothing arrives from the service. A restart takes some seconds.
    fn failed(&mut self, strange: bool, log: &mut Log) -> Result<()> {
        self.leave(log)?;
        if self.since.take().is_some_and(|t| t.elapsed() >= STEADY) {
            self.failures = 0;
        }
        self.failures += 1;
        let issue = match strange {
            true => STRANGE,
            false if self.failures >= ATTEMPTS => NO_SERVICE,
            false => LOST,
        };
        // One line for all attempts.
        if std::mem::replace(&mut self.told, issue) != issue {
            log.append(Event::Issue(issue.into()))?;
        }
        Ok(())
    }

    fn show(&mut self, session: String, loaded: Loaded, log: &mut Log) -> Result<()> {
        self.leave(log)?;
        self.views += 1;
        self.updates = loaded.updates;
        self.reader = Some(loaded.reader);
        self.since.get_or_insert_with(Instant::now);
        self.told = "";
        let mut view = loaded.view;
        view.number = self.views;
        log.append(Event::View {
            view: self.views,
            // Its first message has to be typed.
            session: view.exists.then_some(session),
            readonly: view.readonly,
            directory: view.directory.clone(),
        })?;
        for record in loaded.records {
            log.append(record)?;
        }
        log.append(Event::Status(view.status.clone()))?;
        log.append(if view.running {
            Event::Working
        } else {
            Event::Ready
        })?;
        self.view = Some(view);
        self.queue(log)?;
        for asked in loaded.requests {
            self.request(asked.form, &asked.request, asked.damaged, log)?;
        }
        Ok(())
    }

    async fn fetch(&mut self, session: &str) -> Result<Loaded> {
        let id = plain(session)?;
        let (service, _) = connect(&self.folders).await?;
        // Listen first, so that nothing can happen in between.
        let types: Vec<_> = EVENTS.iter().map(|name| format!("types={name}")).collect();
        let path = format!("/api/event?{}", types.join("&"));
        let mut events = service.events(&path).await?;
        let hello = tokio::time::timeout(Duration::from_secs(5), events.next()).await??;
        if hello.is_none_or(|(event, _)| event["type"] != "server.connected") {
            return Err(Strange.into());
        }
        let (send, updates) = mpsc::channel(64);
        let reader = Task(tokio::spawn(async move {
            loop {
                let update = match events.next().await {
                    Ok(Some((event, damaged))) => Update::Event(event, damaged),
                    Ok(None) => Update::Gap,
                    Err(_) => Update::End,
                };
                let end = matches!(update, Update::End);
                if send.send(update).await.is_err() || end {
                    break;
                }
            }
        }));
        self.service = Some(service.clone());
        let mut view = View {
            session: session.to_owned(),
            ..View::default()
        };
        let mut loaded = Loaded {
            view: View::default(),
            records: Vec::new(),
            requests: Vec::new(),
            updates,
            reader,
        };
        let path = format!("/api/session/{id}");
        let info = match service.get::<Data<Session>>(&path).await {
            Ok(info) => info.data,
            Err(error) if missing(&*error) => {
                loaded.view = view;
                return Ok(loaded);
            }
            Err(error) => return Err(error),
        };
        view.exists = true;
        view.readonly = info.parent.is_some();
        view.directory = info.location.map(|location| location.directory);
        view.status.cost = cost(info.cost);
        let messages = format!("{path}/message?order=desc&limit={HISTORY}");
        let mut page: Page = service.get(&messages).await?;
        // Every open request belongs to a conversation at work.
        let active: Data<HashMap<String, Value>> = service.get("/api/session/active").await?;
        view.running = active.data.contains_key(session);
        if !view.running && page.unfinished() {
            // The turn ended between the two answers, so the end is there now.
            page = service.get(&messages).await?;
        }
        loaded.records = history(&mut view, page, info.revert);
        let inbox: Data<Vec<Value>> = service.get(&format!("{path}/inbox")).await?;
        for item in &inbox.data {
            let id = item["id"].as_str().ok_or(Strange)?;
            view.inbox.push((id.to_owned(), Item::read(item)));
        }
        self.family.clear();
        for other in active.data.keys() {
            if other != session && !self.related(session, other).await {
                continue;
            }
            for (form, name) in [(false, "permission"), (true, "form")] {
                let path = format!("/api/session/{}/{name}", plain(other)?);
                loaded
                    .requests
                    .extend(asked(form, service.get(&path).await?)?);
            }
        }
        loaded.view = view;
        Ok(loaded)
    }

    /// Whether `other` works for `session`. Its requests then appear there too.
    async fn related(&mut self, session: &str, other: &str) -> bool {
        if let Some(known) = self.family.get(other) {
            return *known;
        }
        let Some(service) = self.service.clone() else {
            return false;
        };
        let mut current = other.to_owned();
        let search = async {
            // Subagents can start others, but not without an end.
            for _ in 0..8 {
                let path = format!("/api/session/{}", plain(&current)?);
                match service.get::<Data<Session>>(&path).await?.data.parent {
                    Some(parent) if parent == session => return Ok(true),
                    Some(parent) => current = parent,
                    None => break,
                }
            }
            Result::Ok(false)
        };
        let Ok(Ok(found)) = timeout(FAMILY, search).await else {
            // Ask again next time.
            return false;
        };
        self.family.insert(other.to_owned(), found);
        found
    }

    fn request(&mut self, form: bool, request: &Value, damaged: bool, log: &mut Log) -> Result<()> {
        let (Some(id), Some(session), Some(view)) = (
            request["id"].as_str(),
            request["sessionID"].as_str(),
            &self.view,
        ) else {
            return Ok(());
        };
        if self.pending.len() >= 64 || self.pending.values().any(|old| old.id == id) {
            return Ok(());
        }
        self.next_key += 1;
        let key = self.next_key;
        let kind = if form {
            Kind::Question(Question {
                key,
                // Without fields, Chat sends the user to Terminal.
                fields: if damaged {
                    Vec::new()
                } else {
                    text::questions(request)
                },
            })
        } else if damaged {
            Kind::Permission(permission::refused(key))
        } else {
            Kind::Permission(text::review(key, request, session != view.session))
        };
        let request = Pending {
            session: plain(session)?.to_owned(),
            id: plain(id)?.to_owned(),
            kind,
        };
        self.pending.insert(key, request);
        log.append(Event::Permission(key))
    }

    fn queue(&mut self, log: &mut Log) -> Result<()> {
        let Some(view) = &mut self.view else {
            return Ok(());
        };
        let items = view.inbox.iter().filter_map(|(_, item)| match item {
            Item::User(text) => Some(text.clone()),
            _ => None,
        });
        let queued: Vec<_> = items.collect();
        if queued != view.queued {
            view.queued.clone_from(&queued);
            log.append(Event::Queue(queued))?;
        }
        Ok(())
    }

    async fn event(&mut self, event: &Value, damaged: bool, log: &mut Log) -> Result<()> {
        let data = &event["data"];
        let kind = event["type"].as_str().unwrap_or_default();
        let form = &data["form"];
        let from = data["sessionID"].as_str().or(form["sessionID"].as_str());
        let (Some(from), Some(shown)) = (from, self.shown.clone()) else {
            return Ok(());
        };
        let ended = matches!(
            kind,
            "session.execution.succeeded"
                | "session.execution.interrupted"
                | "session.execution.failed"
        );
        if ended {
            self.settle_all(from, log)?;
        }
        match kind {
            "permission.asked" | "form.created" => {
                if from == shown || self.related(&shown, from).await {
                    let form = (kind == "form.created").then_some(form);
                    self.request(form.is_some(), form.unwrap_or(data), damaged, log)?;
                }
                return Ok(());
            }
            "permission.replied" => {
                return self.settle(data["requestID"].as_str().unwrap_or_default(), log);
            }
            "form.replied" | "form.cancelled" => {
                return self.settle(data["id"].as_str().unwrap_or_default(), log);
            }
            _ if ended && from != shown => {
                // Asked again if it ever starts another turn.
                self.family.remove(from);
                return Ok(());
            }
            _ if from != shown => return Ok(()),
            // Undo and redo change what the TUI shows of the past, and `/cd`
            // the folder of the conversation.
            "session.revert.staged"
            | "session.revert.cleared"
            | "session.revert.committed"
            | "session.moved" => {
                return self.load(log).await;
            }
            _ => {}
        }
        let Some(view) = &mut self.view else {
            return Ok(());
        };
        if !view.exists {
            // The first message created it.
            return self.load(log).await;
        }
        let word = |key: &str| data[key].as_str().unwrap_or_default();
        match kind {
            "session.inbox.enqueued" => {
                let item = Item::read(&data["item"]);
                let id = word("inboxID");
                if !view.known.contains(id) && !view.inbox.iter().any(|(old, _)| old == id) {
                    view.inbox.push((id.to_owned(), item));
                    // Without a turn it starts one and does not wait.
                    if view.running {
                        self.queue(log)?;
                    }
                }
            }
            "session.inbox.cancelled" => {
                view.inbox.retain(|(id, _)| id != word("inboxID"));
                self.queue(log)?;
            }
            "session.inbox.delivered" => {
                let id = word("inboxID");
                if view.known.contains(id) {
                    return Ok(());
                }
                let Some(at) = view.inbox.iter().position(|(old, _)| old == id) else {
                    return self.load(log).await;
                };
                view.known.insert(id.to_owned());
                view.delivered.push(id.to_owned());
                match view.inbox.remove(at).1 {
                    Item::User(text) => log.append(Event::Submitted {
                        view: view.number,
                        session: shown,
                        text,
                        directory: view.directory.clone(),
                    })?,
                    Item::Task(name) if !name.is_empty() => log.append(Event::Note(name))?,
                    _ => {}
                }
                self.queue(log)?;
            }
            "session.execution.started" => {
                if !std::mem::replace(&mut view.running, true) {
                    view.fault.clear();
                    log.append(Event::Working)?;
                }
            }
            _ if ended => {
                if !std::mem::take(&mut view.running) {
                    return Ok(());
                }
                view.pieces.clear();
                view.tools.clear();
                for id in std::mem::take(&mut view.delivered) {
                    view.known.remove(&id);
                }
                let reason = match kind {
                    "session.execution.succeeded" => "end_turn",
                    "session.execution.interrupted" => "cancelled",
                    _ => {
                        view.fault(&data["error"], log)?;
                        "failed"
                    }
                };
                log.append(Event::Finished(reason.into()))?;
                // Chat empties its list there, but after Stop OpenCode keeps
                // what still waits.
                view.queued.clear();
                self.queue(log)?;
            }
            "session.retry.scheduled" => view.fault(&data["error"], log)?,
            "session.compaction.ended" => log.append(Event::Compacted)?,
            "session.agent.selected" => {
                let agent = word("agent");
                log.append(Event::Note(text::agent(data["previous"].as_str(), agent)))?;
            }
            "session.model.selected" => {
                let model = data["model"]["id"].as_str().unwrap_or_default();
                log.append(Event::Note(text::model(model)))?;
            }
            "session.step.started" => {
                let mut status = view.status.clone();
                if let Ok(model) = Model::deserialize(&data["model"]) {
                    status.of(&model);
                }
                status.mode = data["agent"].as_str().map(str::to_owned);
                view.report(status, log)?;
            }
            "session.step.ended" => {
                let mut status = view.status.clone();
                if let Ok(tokens) = Tokens::deserialize(&data["tokens"]) {
                    status.used = tokens.sum();
                }
                view.report(status, log)?;
            }
            "session.usage.updated" => {
                let mut status = view.status.clone();
                status.cost = cost(data["cost"].as_f64().unwrap_or(0.));
                view.report(status, log)?;
            }
            "session.shell.started" | "session.shell.ended" => {
                let shell = &data["shell"];
                let word = |key: &str| shell[key].as_str().unwrap_or_default();
                log.append(command(word("id"), word("command"), word("status")))?;
            }
            _ if view.known.contains(word("assistantMessageID")) => {}
            "session.text.delta" | "session.text.ended" => {
                let whole = kind == "session.text.ended";
                let text = word(if whole { "text" } else { "delta" });
                let Some(ordinal) = data["ordinal"].as_u64() else {
                    return Err(STRANGE.into());
                };
                if let Some(event) = view.piece(word("assistantMessageID"), ordinal, text, whole) {
                    log.append(event)?;
                }
            }
            "session.tool.input.started"
            | "session.tool.called"
            | "session.tool.success"
            | "session.tool.failed" => {
                let id = word("id");
                let (tool, input) = view.tools.entry(id.to_owned()).or_default();
                id.clone_into(&mut tool.id);
                match kind {
                    "session.tool.input.started" => {
                        word("name").clone_into(&mut tool.name);
                        tool.status = "pending".into();
                    }
                    "session.tool.called" => {
                        input.clone_from(&data["input"]);
                        tool.line = text::call(&tool.name, input, view.directory.as_deref());
                        tool.status = "in_progress".into();
                    }
                    "session.tool.success" => {
                        text::result(tool, input, &data["metadata"]);
                        tool.status = "completed".into();
                    }
                    _ => {
                        let reason = data["error"]["message"].as_str().unwrap_or("");
                        tool.error = text::failure(reason, &data["metadata"]);
                        tool.status = "failed".into();
                    }
                }
                let event = Event::Tool(tool.clone());
                if ["completed", "failed"].contains(&tool.status.as_str()) {
                    view.tools.remove(id);
                }
                log.append(event)?;
            }
            _ => {}
        }
        Ok(())
    }

    async fn serve(&mut self, request: Request, log: &mut Log) -> Result<()> {
        // Nobody would see the result, and the user may do it again.
        if !request.reply.is_closed() {
            let until = request.since + SETTLE;
            let command = self.command(request.command, until, &request.claim, log);
            let reply = command.await?;
            let _ = request.reply.send(reply);
        }
        Ok(())
    }

    /// The service has the result at `until`, or never gets the command.
    async fn command(
        &mut self,
        command: Command,
        until: Instant,
        claim: &Claim,
        log: &mut Log,
    ) -> Result<Reply> {
        let rejected = |text: &str| Ok(Reply::Rejected(text.into()));
        // The user can have switched the TUI a moment ago.
        if matches!(command, Command::Send { .. } | Command::Stop { .. })
            && let Some(row) = self.route.latest().await
        {
            self.follow(row, false, log).await?;
        }
        let (service, method, path, body) = match command {
            Command::Send { view, text, agent } => {
                if text.trim().is_empty() || text.len() > 65536 {
                    return rejected("Enter a non-empty message up to 64 KiB.");
                }
                let Some((shown, service)) = self.current(view) else {
                    return rejected(CHANGED);
                };
                if shown.readonly {
                    return rejected(CHILD);
                }
                match self.differs(&shown.session, &service, agent, until).await {
                    Some(false) => {}
                    Some(true) => return rejected(OTHER),
                    None => return Ok(Reply::Busy(BUSY.into())),
                }
                // This also starts a turn if none runs, and never steers one.
                let body = json!({"text": text, "delivery": "queue"});
                let path = format!("/api/session/{}/prompt", shown.session);
                (service, "POST", path, Some(body))
            }
            Command::Stop { view } => {
                let Some((shown, service)) = self.current(view) else {
                    return rejected(SETTLED);
                };
                if shown.readonly {
                    return rejected(CHILD_TURN);
                }
                let path = format!("/api/session/{}/interrupt", shown.session);
                (service, "POST", path, None)
            }
            Command::Inspect { key } => {
                return Ok(match self.pending.get(&key).map(|request| &request.kind) {
                    Some(Kind::Permission(review)) => Reply::Review(review.clone()),
                    Some(Kind::Question(question)) => Reply::Question(question.clone()),
                    None => Reply::Rejected(SETTLED.into()),
                });
            }
            Command::Decide { key, allow } => match (self.pending.get(&key), &self.service) {
                (
                    Some(Pending {
                        session,
                        id,
                        kind: Kind::Permission(review),
                    }),
                    Some(service),
                ) if !allow || review.can_allow => {
                    let path = format!("/api/session/{session}/permission/{id}/reply");
                    let decision = if allow { "once" } else { "reject" };
                    let body = json!({"decision": decision});
                    (service.clone(), "POST", path, Some(body))
                }
                _ => return rejected(SETTLED),
            },
            Command::Answer { key, answers } => match (self.pending.get(&key), &self.service) {
                (
                    Some(Pending {
                        session,
                        id,
                        kind: Kind::Question(_),
                    }),
                    Some(service),
                ) => {
                    let path = format!("/api/session/{session}/form/{id}");
                    match answers {
                        Some(answers) => {
                            let body = json!({"answer": answers});
                            let path = format!("{path}/reply");
                            (service.clone(), "POST", path, Some(body))
                        }
                        None => (service.clone(), "DELETE", path, None),
                    }
                }
                _ => return rejected(SETTLED),
            },
            Command::Refresh => {
                if self.lost() {
                    self.failures = 0;
                    self.load(log).await?;
                }
                return Ok(Reply::Accepted);
            }
            _ => return rejected(SETTLED),
        };
        if Instant::now() + LEAST > until || !claim.take() {
            return Ok(Reply::Busy(BUSY.into()));
        }
        // Once only. The events say what happened with it.
        let change = service.change(method, &path, body.as_ref(), until);
        let error = match change.await {
            Ok(()) => return Ok(Reply::Accepted),
            Err(error) => error,
        };
        let refused = error.downcast_ref::<std::io::Error>();
        rejected(match error.downcast_ref::<Refused>() {
            Some(Refused(404 | 409)) => SETTLED,
            Some(Refused(..500)) => "OpenCode refused this. Check Terminal.",
            None if refused.is_some_and(|e| e.kind() == std::io::ErrorKind::ConnectionRefused) => {
                LOST
            }
            _ => return Ok(Reply::Unknown),
        })
    }

    /// Whether the TUI has an agent or a model selected that a message from here
    /// would not use. None if the service does not say what it would use. What
    /// the TUI does not tell holds nothing back.
    async fn differs(
        &self,
        session: &str,
        service: &Service,
        agent: Option<String>,
        until: Instant,
    ) -> Option<bool> {
        if agent.is_none() && self.picked.is_none() {
            return Some(false);
        }
        let path = format!("/api/session/{session}");
        // The message itself needs the rest of the time.
        let info = timeout_at(until - LEAST, service.get::<Data<Session>>(&path)).await;
        let Data { data: info } = info.ok()?.ok()?;
        // The TUI writes the name with capitals.
        let agents = agent.zip(info.agent);
        let models = self.picked.as_ref().zip(info.model.as_ref());
        Some(
            agents.is_some_and(|(shown, used)| shown.to_lowercase() != used.to_lowercase())
                || models.is_some_and(|(shown, used)| shown != used),
        )
    }

    /// The view that a command was meant for, if the TUI still shows it.
    fn current(&self, number: usize) -> Option<(&View, Service)> {
        let view = self.view.as_ref();
        let view = view.filter(|view| view.number == number && view.exists)?;
        Some((view, self.service.clone()?))
    }
}

fn cost(amount: f64) -> Option<String> {
    (amount.is_finite() && amount > 0.).then(|| format!("{amount:.4} USD"))
}

fn command(id: &str, line: &str, status: &str) -> Event {
    Event::Tool(Tool {
        id: id.into(),
        name: "shell".into(),
        status: match status {
            "running" => "in_progress",
            "exited" => "completed",
            _ => "failed",
        }
        .into(),
        line: text::call("shell", &json!({"command": line}), None),
        ..Tool::default()
    })
}

impl Tokens {
    /// What the last answer had in its context, as the TUI counts it.
    fn sum(&self) -> Option<u64> {
        let sum = self.input + self.output + self.reasoning + self.cache.read + self.cache.write;
        (sum > 0. && sum < 1e15).then_some(sum as u64)
    }
}

impl Status {
    fn of(&mut self, model: &Model) {
        self.model = Some(model.id.clone());
        self.effort.clone_from(&model.variant);
    }
}

impl View {
    fn report(&mut self, status: Status, log: &mut Log) -> Result<()> {
        if status != self.status {
            self.status = status;
            log.append(Event::Status(self.status.clone()))?;
        }
        Ok(())
    }

    /// Show an error of this turn. Each attempt can end with the same one.
    fn fault(&mut self, error: &Value, log: &mut Log) -> Result<()> {
        let text = text::shown(error["message"].as_str().unwrap_or_default());
        if text.is_empty() || text == self.fault {
            return Ok(());
        }
        self.fault.clone_from(&text);
        log.append(Event::Notice(text))
    }

    /// Add text to a part of a reply. `whole` replaces what Chat has.
    fn piece(&mut self, message: &str, ordinal: u64, text: &str, whole: bool) -> Option<Event> {
        let own = |piece: &Piece| piece.message == message && piece.ordinal == ordinal;
        let piece = match self.pieces.iter().position(own) {
            Some(at) => &mut self.pieces[at],
            None => {
                self.pieces.push(Piece {
                    message: message.into(),
                    ordinal,
                    text: String::new(),
                    done: false,
                    joining: None,
                });
                self.pieces.last_mut()?
            }
        };
        let id = piece_id(message, ordinal);
        if piece.done {
            return None;
        }
        if whole {
            piece.done = true;
            let known = std::mem::take(&mut piece.text) == text;
            return (!known || text.is_empty()).then(|| Event::Reply {
                id,
                text: text.into(),
            });
        }
        let mut text = text;
        let joined;
        if let Some(seen) = &mut piece.joining {
            seen.push_str(text);
            if piece.text.ends_with(seen.as_str()) {
                return None;
            }
            joined = seen.split_off(text::overlap(&piece.text, seen));
            piece.joining = None;
            text = &joined;
        }
        piece.text.push_str(text);
        Some(Event::Text {
            id,
            text: text.into(),
        })
    }
}

fn piece_id(message: &str, ordinal: u64) -> String {
    format!("{message}:{ordinal}")
}

/// What Chat shows of the messages so far.
fn history(view: &mut View, page: Page, revert: Option<Revert>) -> Vec<Event> {
    let mut size = 0;
    let mut kept = Vec::new();
    let mut earlier = page.data.len() >= HISTORY && page.cursor.next.is_some();
    // The newest message comes first.
    let mut hidden = revert.is_some();
    for message in page.data {
        if hidden {
            hidden = revert.as_ref().is_some_and(|r| r.message != message.id);
            continue;
        }
        size += message.text.len() + message.content.iter().map(|p| p.text.len()).sum::<usize>();
        if size > KEPT && !kept.is_empty() {
            earlier = true;
            break;
        }
        kept.push(message);
    }
    let mut records = Vec::new();
    if earlier {
        records.push(Event::Earlier);
    }
    for message in kept.into_iter().rev() {
        view.remember(message, &mut records);
    }
    records
}

impl View {
    fn remember(&mut self, message: Message, records: &mut Vec<Event>) {
        let mut open = false;
        let notice = |fault: Option<Fault>, records: &mut Vec<Event>| {
            // An interruption has a line of its own.
            let Some(fault) = fault.filter(|fault| fault.kind != "aborted") else {
                return;
            };
            let notice = Event::Notice(text::shown(&fault.message));
            // Each attempt can end with the same error.
            if records.last() != Some(&notice) {
                records.push(notice);
            }
        };
        match message.kind.as_str() {
            "user" => records.push(Event::Said(text::files(message.text, &message.files))),
            "synthetic" if !message.description.is_empty() => {
                let task = text::task(&message.description, &message.metadata);
                records.push(Event::Note(task));
            }
            "agent-switched" => {
                let agent = message.agent.unwrap_or_default();
                records.push(Event::Note(text::agent(message.previous.as_str(), &agent)));
            }
            "model-switched" => {
                let model = message.model.map(|model| model.id).unwrap_or_default();
                records.push(Event::Note(text::model(&model)));
            }
            "location-switched" => {
                let from = message.previous["location"]["directory"].as_str();
                records.push(Event::Moved {
                    from: from.map(str::to_owned),
                    to: message.location.map(|l| l.directory).unwrap_or_default(),
                });
            }
            "compaction" if message.status.as_deref() == Some("completed") => {
                records.push(Event::Compacted);
            }
            "shell" => records.push(command(
                message.shell.as_deref().unwrap_or(&message.id),
                message.command.as_deref().unwrap_or_default(),
                message.status.as_deref().unwrap_or_default(),
            )),
            "idle" => match message.outcome.as_deref() {
                Some("interrupted") => records.push(Event::Interrupted),
                Some("failed") => notice(message.error, records),
                _ => {}
            },
            "assistant" => {
                open = self.running && message.time.completed.is_none();
                if let Some(model) = &message.model {
                    self.status.of(model);
                }
                self.status.mode = message.agent;
                if let Some(used) = message.tokens.as_ref().and_then(Tokens::sum) {
                    self.status.used = Some(used);
                }
                let last = message.content.len();
                let mut texts = 0;
                for (i, part) in message.content.into_iter().enumerate() {
                    if part.kind == "text" {
                        let ordinal = texts;
                        texts += 1;
                        let id = piece_id(&message.id, ordinal);
                        // Only the last part can still grow.
                        let done = !open || i + 1 < last;
                        let text = part.text.clone();
                        records.push(if done {
                            Event::Reply { id, text }
                        } else {
                            Event::Text { id, text }
                        });
                        if open {
                            self.pieces.push(Piece {
                                message: message.id.clone(),
                                ordinal,
                                text: part.text,
                                done,
                                joining: Some(String::new()),
                            });
                        }
                    } else if part.kind == "tool" {
                        let tool = self.call(part);
                        records.push(Event::Tool(tool));
                    }
                }
                notice(message.error, records);
            }
            _ => {}
        }
        if !open {
            self.known.insert(message.id);
        }
    }

    fn call(&mut self, part: Part) -> Tool {
        let state = part.state;
        let mut tool = Tool {
            line: text::call(&part.name, &state.input, self.directory.as_deref()),
            id: part.id,
            name: part.name,
            ..Tool::default()
        };
        tool.status = match state.status.as_str() {
            "completed" => {
                text::result(&mut tool, &state.input, &state.metadata);
                "completed"
            }
            "error" => {
                let reason = state.error.unwrap_or_default().message;
                tool.error = text::failure(&reason, &state.metadata);
                "failed"
            }
            "running" => "in_progress",
            _ => "pending",
        }
        .into();
        if ["in_progress", "pending"].contains(&tool.status.as_str()) {
            let open = (tool.clone(), state.input);
            self.tools.insert(tool.id.clone(), open);
        }
        tool
    }
}

#[cfg(test)]
#[path = "../../../../shared/replay.rs"]
mod replay;

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    /// An observer whose TUI shows this conversation. It has no service.
    fn observer(dir: &Path, session: &str) -> Observer {
        std::fs::create_dir(dir.join("opencode")).unwrap();
        let folders = Folders {
            config: dir.join("config"),
            state: dir.join("state"),
        };
        // Windows names the pipe after the folder around this one.
        let route = Route::listen(&dir.join("opencode")).unwrap();
        let mut observer = Observer::new(dir, folders, route, Note::default()).unwrap();
        observer.shown = Some(session.into());
        observer
    }

    fn view(session: &str) -> View {
        View {
            number: 1,
            session: session.into(),
            exists: true,
            ..View::default()
        }
    }

    fn log(path: &Path) -> Log {
        Log(super::super::journal::Journal::open(path).unwrap())
    }

    fn names(path: &Path) -> Vec<Value> {
        let text = std::fs::read_to_string(path).unwrap();
        let rows = text.lines().map(serde_json::from_str::<Value>);
        rows.map(|row| row.unwrap()["event"].take()).collect()
    }

    #[test]
    fn the_observer_records_the_replayed_journal() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let _guard = runtime.enter();
        let mut open: Option<(OsString, tempfile::TempDir, Observer)> = None;
        replay::check("opencode", |path, event| {
            if open.as_ref().is_none_or(|(old, ..)| old != path) {
                let dir = tempfile::tempdir().unwrap();
                let mut observer = observer(dir.path(), "ses_a");
                observer.view = Some(view("ses_a"));
                open = Some((path.into(), dir, observer));
            }
            let observer = &mut open.as_mut().unwrap().2;
            let mut log = log(path);
            if event["history"].is_null() {
                return runtime
                    .block_on(observer.event(event, false, &mut log))
                    .unwrap();
            }
            let mut view = view("ses_a");
            view.running = true;
            let page = Page::deserialize(&event["history"]).unwrap();
            let loaded = Loaded {
                records: history(&mut view, page, None),
                view,
                requests: Vec::new(),
                updates: mpsc::channel(1).1,
                reader: Task(runtime.spawn(async {})),
            };
            observer.show("ses_a".into(), loaded, &mut log).unwrap();
        });
    }

    #[tokio::test]
    async fn events_of_other_conversations_change_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("events.jsonl");
        std::fs::File::create(&path).unwrap();
        let mut log = log(&path);
        let mut observer = observer(dir.path(), "ses_a");
        observer.view = Some(view("ses_a"));
        for kind in ["session.execution.started", "permission.asked"] {
            let data = json!({"id": "per_1", "sessionID": "ses_b"});
            let event = json!({"type": kind, "data": data});
            observer.event(&event, false, &mut log).await.unwrap();
        }
        assert_eq!(std::fs::read(&path).unwrap(), b"");
    }

    #[tokio::test]
    async fn a_damaged_request_can_only_be_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("events.jsonl");
        std::fs::File::create(&path).unwrap();
        let mut log = log(&path);
        let mut observer = observer(dir.path(), "ses_a");
        observer.view = Some(view("ses_a"));
        for (id, damaged) in [("1", false), ("2", true)] {
            let data = json!({"id": format!("per_{id}"), "sessionID": "ses_a",
                "action": "shell", "resources": ["ls"]});
            let event = json!({"type": "permission.asked", "data": data});
            observer.event(&event, damaged, &mut log).await.unwrap();
            let form = json!({"id": format!("form_{id}"), "sessionID": "ses_a",
                "fields": [{"key": "q0", "title": "Why?", "type": "string"}]});
            let event = json!({"type": "form.created", "data": {"form": form}});
            observer.event(&event, damaged, &mut log).await.unwrap();
        }
        let open = observer
            .pending
            .values()
            .map(|request| match &request.kind {
                Kind::Permission(review) => review.can_allow,
                Kind::Question(question) => !question.fields.is_empty(),
            });
        assert_eq!(open.collect::<Vec<_>>(), [true, true, false, false]);
    }

    /// Record these events of a conversation that is open and idle.
    async fn recorded(events: &[(&str, Value)]) -> Vec<Value> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("events.jsonl");
        std::fs::File::create(&path).unwrap();
        let mut log = log(&path);
        let mut observer = observer(dir.path(), "ses_a");
        observer.view = Some(view("ses_a"));
        for (kind, data) in events {
            let mut data = data.clone();
            data["sessionID"] = "ses_a".into();
            let event = json!({"type": kind, "data": data});
            observer.event(&event, false, &mut log).await.unwrap();
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let rows = text.lines().map(serde_json::from_str::<Value>);
        rows.map(|row| row.unwrap()).collect()
    }

    #[tokio::test]
    async fn a_message_that_waits_after_stop_stays_in_the_queue() {
        let message = |id: &str| {
            let item = json!({"type": "user", "payload": {"text": id}});
            json!({"inboxID": id, "item": item})
        };
        let rows = recorded(&[
            ("session.inbox.enqueued", message("one")),
            ("session.execution.started", json!({})),
            ("session.inbox.delivered", message("one")),
            ("session.inbox.enqueued", message("two")),
            ("session.execution.interrupted", json!({})),
            ("session.inbox.cancelled", message("two")),
        ])
        .await;
        let rows: Vec<_> = rows
            .iter()
            .filter(|row| ["queue", "finished"].contains(&row["event"].as_str().unwrap()))
            .map(|row| row["data"].clone())
            .collect();
        let (two, none) = (json!(["two"]), json!([]));
        assert_eq!(rows, [two.clone(), json!("cancelled"), two, none]);
    }

    #[tokio::test]
    async fn an_error_shows_at_the_first_attempt_and_only_once() {
        let retry = |attempt: u64, message: &str| {
            let error = json!({"type": "provider", "message": message});
            (
                "session.retry.scheduled",
                json!({"attempt": attempt, "error": error}),
            )
        };
        let end = json!({"error": {"type": "provider", "message": "No credit."}});
        let turn = [
            ("session.execution.started", json!({})),
            retry(2, "Busy."),
            retry(3, "Busy."),
            retry(4, "No credit."),
            ("session.execution.failed", end),
        ];
        let rows = recorded(&[turn.clone(), turn].concat()).await;
        let notices = rows.iter().filter(|row| row["event"] == "notice");
        let notices: Vec<_> = notices.map(|row| row["data"].as_str().unwrap()).collect();
        assert_eq!(notices, ["Busy.", "No credit.", "Busy.", "No credit."]);

        // Chat shows the same after the window was closed.
        let attempt = |id: &str, message: &str| {
            json!({"id": id, "type": "assistant", "time": {"completed": 1},
                "error": {"type": "provider", "message": message}})
        };
        let page = json!({"cursor": {}, "data": [
            attempt("3", "No credit."), attempt("2", "Busy."), attempt("1", "Busy.")]});
        let records = history(&mut view("ses_a"), Page::deserialize(&page).unwrap(), None);
        let notice = |text: &str| Event::Notice(text.into());
        assert_eq!(records, [notice("Busy."), notice("No credit.")]);
    }

    #[tokio::test]
    async fn a_message_names_its_files() {
        let files = json!([{"name": "p.png", "data": "iVBO"}, {"name": "a\nb.txt"}]);
        let message = json!({"text": "[Image 1] what is this", "files": files});
        let item = json!({"type": "user", "payload": message});
        let data = json!({"inboxID": "msg_1", "item": item});
        let rows = recorded(&[
            ("session.inbox.enqueued", data.clone()),
            ("session.inbox.delivered", data),
        ])
        .await;
        let text = "[Image 1] what is this\n\nfile p.png\nfile a b.txt";
        assert_eq!(rows[0]["data"]["text"], text);
        let mut message = message;
        message["id"] = "msg_1".into();
        message["type"] = "user".into();
        let page = json!({"cursor": {}, "data": [message]});
        let page = Page::deserialize(page).unwrap();
        let records = history(&mut view("ses_a"), page, None);
        assert_eq!(records, [Event::Said(text.into())]);
    }

    #[tokio::test]
    async fn an_interrupted_command_does_not_show_its_output_as_an_error() {
        let message = "begin\n\n[full output saved to /home/a/x.out]\n\nCommand interrupted";
        let end = |interrupted: bool| {
            let metadata = json!({"interrupted": interrupted});
            json!({"id": "c1", "error": {"message": message}, "metadata": metadata})
        };
        let rows = recorded(&[
            ("session.tool.failed", end(true)),
            ("session.tool.failed", end(false)),
        ])
        .await;
        assert_eq!(rows[0]["data"]["status"], "failed");
        assert!(rows[0]["data"]["error"].is_null());
        assert!(rows[1]["data"]["error"].is_string());
        let mut state = end(true);
        state["status"] = "error".into();
        let part = json!({"type": "tool", "id": "c1", "name": "shell", "state": state});
        let tool = view("ses_a").call(Part::deserialize(part).unwrap());
        assert_eq!((tool.status.as_str(), tool.error.as_str()), ("failed", ""));
    }

    #[tokio::test]
    async fn a_switch_to_another_agent_or_model_has_a_line() {
        let agent = json!({"agent": "plan", "previous": "build"});
        let model = json!({"model": {"id": "large", "providerID": "a"}, "previous": {"id": "b"}});
        let lines = [
            "Switched agent from build to plan",
            "Switched model to large",
        ];
        let rows = recorded(&[
            ("session.agent.selected", agent.clone()),
            ("session.model.selected", model.clone()),
        ])
        .await;
        let note = |line: &str| json!({"event": "note", "data": line});
        assert_eq!(rows, lines.map(note));
        let message = |mut data: Value, kind: &str| {
            data["id"] = kind.into();
            data["type"] = kind.into();
            data
        };
        let page = [
            message(model, "model-switched"),
            message(agent, "agent-switched"),
        ];
        let page = Page::deserialize(json!({"cursor": {}, "data": page})).unwrap();
        let records = history(&mut view("ses_a"), page, None);
        assert_eq!(records, lines.map(|line| Event::Note(line.into())));
    }

    #[test]
    fn a_conversation_that_moved_has_a_line() {
        let moved = json!({"id": "a", "type": "location-switched",
            "location": {"directory": "/work/src"},
            "previous": {"location": {"directory": "/work"}, "subpath": ""}});
        let page = Page::deserialize(json!({"cursor": {}, "data": [moved]})).unwrap();
        let records = history(&mut view("ses_a"), page, None);
        let (from, to) = (Some("/work".into()), "/work/src".into());
        assert_eq!(records, [Event::Moved { from, to }]);
    }

    #[tokio::test]
    async fn the_end_of_background_work_says_what_ended() {
        let agent = json!({"source": "subagent", "agent": "General", "state": "completed"});
        let shell = json!({"source": "shell", "state": "error"});
        let tasks = [("Review the parser", agent), ("sleep 6", shell)];
        let mut events = Vec::new();
        let mut page = Vec::new();
        for (name, metadata) in tasks {
            let payload = json!({"text": "<r>", "description": name, "metadata": metadata});
            let item = json!({"type": "synthetic", "payload": payload});
            let data = json!({"inboxID": name, "item": item});
            events.push(("session.inbox.enqueued", data.clone()));
            events.push(("session.inbox.delivered", data));
            let mut message = payload;
            message["id"] = name.into();
            message["type"] = "synthetic".into();
            page.insert(0, message);
        }
        let lines = [
            "General finished · Review the parser",
            "Shell error · sleep 6",
        ];
        let note = |line: &str| json!({"event": "note", "data": line});
        assert_eq!(recorded(&events).await, lines.map(note));
        let page = Page::deserialize(json!({"cursor": {}, "data": page})).unwrap();
        let records = history(&mut view("ses_a"), page, None);
        assert_eq!(records, lines.map(|line| Event::Note(line.into())));
        // Other notes of the service have no source.
        let other = text::task("Continuing after restart", &Value::Null);
        assert_eq!(other, "Continuing after restart");
    }

    #[tokio::test]
    async fn a_request_ends_with_the_turn_that_asked() {
        let ask = json!({"id": "per_1", "action": "shell", "resources": ["ls"]});
        let rows = recorded(&[
            ("session.execution.started", json!({})),
            ("permission.asked", ask),
            ("session.execution.interrupted", json!({})),
        ])
        .await;
        let rows: Vec<_> = rows.iter().map(|row| row["event"].clone()).collect();
        assert_eq!(rows, ["working", "permission", "resolved", "finished"]);
    }

    /// A subagent that is stopped asks for nothing any more, either.
    #[tokio::test]
    async fn a_request_ends_with_the_subagent_that_asked() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("events.jsonl");
        std::fs::File::create(&path).unwrap();
        let mut log = log(&path);
        let mut observer = observer(dir.path(), "ses_a");
        observer.view = Some(view("ses_a"));
        observer.family.insert("ses_b".into(), true);
        for (kind, session) in [
            ("permission.asked", "ses_a"),
            ("permission.asked", "ses_b"),
            ("session.execution.interrupted", "ses_b"),
        ] {
            let data = json!({"id": format!("per_{session}"), "sessionID": session,
                "action": "shell", "resources": ["ls"]});
            let event = json!({"type": kind, "data": data});
            observer.event(&event, false, &mut log).await.unwrap();
        }
        assert_eq!(names(&path), ["permission", "permission", "resolved"]);
        let left: Vec<_> = observer.pending.values().map(|r| &r.session).collect();
        assert_eq!(left, ["ses_a"]);
    }

    #[test]
    fn a_damaged_request_leaves_the_others_alone() {
        // The agent itself can write the character that replaces a half.
        let answer =
            r#"{"data":[{"resources":["\ufffd"]},{"resources":["\ud83d"]},{"a":{"\udc00":1}}]}"#;
        let requests = asked(false, json::parse(answer.as_bytes()).unwrap()).unwrap();
        let damaged: Vec<_> = requests.iter().map(|asked| asked.damaged).collect();
        assert_eq!(damaged, [false, true, true]);
        assert_eq!(requests[1].request["resources"][0], "\u{fffd}");
    }

    #[tokio::test]
    async fn nothing_of_a_finished_turn_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("events.jsonl");
        std::fs::File::create(&path).unwrap();
        let mut log = log(&path);
        let mut observer = observer(dir.path(), "ses_a");
        observer.view = Some(view("ses_a"));
        observer.family.insert("ses_b".into(), false);
        for n in 0..3 {
            let id = format!("msg_{n}");
            let item = json!({"type": "user", "payload": {"text": "hello"}});
            for (kind, session) in [
                ("session.inbox.enqueued", "ses_a"),
                ("session.execution.started", "ses_a"),
                ("session.inbox.delivered", "ses_a"),
                ("session.execution.succeeded", "ses_b"),
                ("session.execution.succeeded", "ses_a"),
            ] {
                let data = json!({"sessionID": session, "inboxID": id, "item": item});
                let event = json!({"type": kind, "data": data});
                observer.event(&event, false, &mut log).await.unwrap();
            }
        }
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches("\"submitted\"").count(), 3, "{text}");
        assert!(observer.view.as_ref().unwrap().known.is_empty());
        assert!(observer.family.is_empty());
    }

    /// The end of the turn falls between the history and the list of turns.
    #[tokio::test]
    async fn an_answer_that_ends_while_chat_joins_is_whole() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let dir = tempfile::tempdir().unwrap();
        let mut observer = observer(dir.path(), "ses_a");
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", server.local_addr().unwrap());
        std::fs::create_dir_all(&observer.folders.state).unwrap();
        let file = observer.folders.state.join("service.json");
        let info = json!({"version": "2.6.6", "url": url, "password": "x",
            "pid": std::process::id()});
        std::fs::write(&file, info.to_string()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::Permissions::from_mode(0o600);
            std::fs::set_permissions(&file, mode).unwrap();
        }
        let answer = |text: &str, completed: Value| {
            json!({"data": [{"id": "msg_1", "type": "assistant",
                "time": {"completed": completed},
                "content": [{"type": "text", "text": text}]}], "cursor": {"next": null}})
        };
        let serve = async {
            let mut open = Vec::new();
            let mut history = 0;
            loop {
                let (stream, _) = server.accept().await.unwrap();
                let mut stream = BufReader::new(stream);
                let mut request = String::new();
                stream.read_line(&mut request).await.unwrap();
                let mut line = String::new();
                while line != "\r\n" {
                    line.clear();
                    stream.read_line(&mut line).await.unwrap();
                }
                let target = request.split(' ').nth(1).unwrap();
                let body = match target.split('?').next().unwrap() {
                    "/api/info" => json!({"version": "2.6.6"}),
                    "/api/event" => {
                        let head = "HTTP/1.1 200 OK\r\n\r\n";
                        let hello = "data: {\"type\":\"server.connected\"}\n\n";
                        let reply = format!("{head}{hello}");
                        stream.write_all(reply.as_bytes()).await.unwrap();
                        open.push(stream);
                        continue;
                    }
                    "/api/session/ses_a" => json!({"data": {}}),
                    "/api/session/ses_a/message" => {
                        history += 1;
                        match history {
                            1 => answer("The first", Value::Null),
                            _ => answer("The first and the last", json!(1.0)),
                        }
                    }
                    "/api/session/active" => json!({"data": {}}),
                    "/api/session/ses_a/inbox" => json!({"data": []}),
                    other => panic!("{other}"),
                };
                let body = body.to_string();
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
                stream.write_all((head + &body).as_bytes()).await.unwrap();
            }
        };
        let loaded = tokio::select! {
            loaded = observer.fetch("ses_a") => loaded.unwrap(),
            () = serve => unreachable!(),
        };
        let records = serde_json::to_string(&loaded.records).unwrap();
        assert!(records.contains("The first and the last"), "{records}");
    }

    #[tokio::test]
    async fn a_message_is_only_for_the_view_that_the_user_saw() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("events.jsonl");
        std::fs::File::create(&path).unwrap();
        let mut log = log(&path);
        let mut observer = observer(dir.path(), "ses_a");
        // Nothing listens there, so a message that goes out is an error.
        observer.service = Service::new("http://127.0.0.1:1", "x");
        observer.view = Some(View {
            number: 2,
            ..view("ses_a")
        });
        let mut send = async |observer: &mut Observer, view| {
            let text = "hello".into();
            let command = Command::Send {
                view,
                text,
                agent: None,
            };
            let until = Instant::now() + SETTLE;
            match observer
                .command(command, until, &Claim::default(), &mut log)
                .await
                .unwrap()
            {
                Reply::Rejected(text) => text,
                _ => panic!(),
            }
        };
        assert_eq!(send(&mut observer, 1).await, CHANGED);
        assert_eq!(send(&mut observer, 2).await, LOST);
        observer.view.as_mut().unwrap().readonly = true;
        assert_eq!(send(&mut observer, 2).await, CHILD);
        let (until, claim) = (Instant::now() + SETTLE, Claim::default());
        let other = dir.path().join("other.jsonl");
        std::fs::File::create(&other).unwrap();
        let mut unused = self::log(&other);
        let stop = observer.command(Command::Stop { view: 2 }, until, &claim, &mut unused);
        assert!(matches!(stop.await, Ok(Reply::Rejected(text)) if text == CHILD_TURN));
        // The user pressed /new, and Chat does not show it yet.
        observer.view.as_mut().unwrap().readonly = false;
        let row = json!({"pid": 1, "version": "2.6.6", "type": "home"});
        let route = std::fs::File::options()
            .write(true)
            .open(&observer.route.address);
        std::io::Write::write_all(&mut route.unwrap(), format!("{row}\n").as_bytes()).unwrap();
        let (until, claim) = (Instant::now() + SETTLE, Claim::default());
        let stop = observer.command(Command::Stop { view: 2 }, until, &claim, &mut unused);
        assert!(matches!(stop.await, Ok(Reply::Rejected(text)) if text == SETTLED));
        assert_eq!(names(&other), ["view", "ready"]);
        assert_eq!(send(&mut observer, 2).await, CHANGED);
        assert!(names(&path).is_empty());
    }

    /// The TUI tells the service its choice only with its own next message.
    #[tokio::test]
    async fn a_message_never_runs_with_another_agent_or_model_than_the_tui_shows() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("events.jsonl");
        std::fs::File::create(&path).unwrap();
        let mut log = log(&path);
        let mut observer = observer(dir.path(), "ses_a");
        let (service, server) = silent().await;
        observer.service = Some(service);
        observer.view = Some(view("ses_a"));
        tokio::spawn(async move {
            loop {
                let mut stream = BufReader::new(server.accept().await.unwrap().0);
                let mut line = String::new();
                while !line.ends_with("\r\n\r\n") {
                    stream.read_line(&mut line).await.unwrap();
                }
                let model = json!({"id": "small", "providerID": "p", "variant": "default"});
                let body = json!({"data": {"agent": "my-build", "model": model}}).to_string();
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
                stream.write_all((head + &body).as_bytes()).await.unwrap();
            }
        });
        let model = |model: &str| json!({"providerID": "p", "modelID": model});
        for (agent, model, sent) in [
            (Some("My-Build"), model("small"), true),
            (None, Value::Null, true),
            (Some("Plan"), model("small"), false),
            (Some("My-Build"), model("large"), false),
            (None, model("large"), false),
        ] {
            observer.picked = Deserialize::deserialize(&model).unwrap();
            let command = Command::Send {
                view: 1,
                text: "hello".into(),
                agent: agent.map(str::to_owned),
            };
            let until = Instant::now() + SETTLE;
            let claim = Claim::default();
            let reply = observer.command(command, until, &claim, &mut log).await;
            match reply.unwrap() {
                Reply::Accepted => assert!(sent, "{agent:?} {model}"),
                Reply::Rejected(text) => assert!(!sent && text == OTHER, "{text}"),
                _ => panic!("{agent:?} {model}"),
            }
        }
    }

    #[tokio::test]
    async fn a_message_waits_if_the_service_does_not_say_which_agent_it_would_use() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("events.jsonl");
        std::fs::File::create(&path).unwrap();
        let mut log = log(&path);
        let mut observer = observer(dir.path(), "ses_a");
        let (service, server) = silent().await;
        observer.service = Some(service);
        observer.view = Some(view("ses_a"));
        let command = Command::Send {
            view: 1,
            text: "hello".into(),
            agent: Some("Plan".into()),
        };
        let until = Instant::now() + SETTLE;
        let claim = Claim::default();
        let reply = observer.command(command, until, &claim, &mut log);
        assert!(matches!(reply.await.unwrap(), Reply::Busy(text) if text == BUSY));
        // Only the question went out, and not the message.
        server.accept().await.unwrap();
        let more = timeout(Duration::from_millis(50), server.accept()).await;
        assert!(more.is_err());
    }

    /// A service that takes a request and never answers.
    async fn silent() -> (Service, tokio::net::TcpListener) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        (Service::new(&url, "x").unwrap(), listener)
    }

    fn send() -> Command {
        let text = "hello".into();
        Command::Send {
            view: 1,
            text,
            agent: None,
        }
    }

    #[tokio::test]
    async fn a_command_ends_before_the_desktop_gives_up() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("events.jsonl");
        std::fs::File::create(&path).unwrap();
        let mut log = log(&path);
        let mut observer = observer(dir.path(), "ses_a");
        let (service, calls) = silent().await;
        observer.service = Some(service);
        observer.view = Some(view("ses_a"));
        // Too late to learn the result, so it must not go out.
        let until = Instant::now() + LEAST / 2;
        let claim = Claim::default();
        let reply = observer.command(send(), until, &claim, &mut log).await;
        assert!(matches!(reply, Ok(Reply::Busy(_))));
        // The tab already heard that nothing was sent.
        let until = Instant::now() + SETTLE;
        assert!(claim.take());
        let reply = observer.command(send(), until, &claim, &mut log).await;
        assert!(matches!(reply, Ok(Reply::Busy(_))));
        let accept = timeout(Duration::from_millis(50), calls.accept());
        assert!(accept.await.is_err());

        let until = Instant::now() + LEAST + Duration::from_millis(200);
        let claim = Claim::default();
        let reply = observer.command(send(), until, &claim, &mut log).await;
        assert!(matches!(reply, Ok(Reply::Unknown)));
        assert!(!claim.take());
        assert!(Instant::now() < until + LEAST);
    }

    #[tokio::test]
    async fn a_missing_service_is_tried_again_but_not_forever() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("events.jsonl");
        std::fs::File::create(&path).unwrap();
        let mut log = log(&path);
        let mut observer = observer(dir.path(), "ses_a");
        for _ in 0..ATTEMPTS {
            observer.load(&mut log).await.unwrap();
        }
        assert_eq!(observer.failures, ATTEMPTS);
        let issues = |path: &Path| {
            let text = std::fs::read_to_string(path).unwrap();
            [LOST, NO_SERVICE].map(|issue| text.matches(issue).count())
        };
        assert_eq!(issues(&path), [1, 1]);
        // F5 starts over.
        let until = Instant::now() + SETTLE;
        let claim = Claim::default();
        let reply = observer.command(Command::Refresh, until, &claim, &mut log);
        assert!(matches!(reply.await, Ok(Reply::Accepted)));
        assert_eq!(observer.failures, 1);
        assert_eq!(issues(&path), [2, 1]);
        // Only a connection that lasted starts the count again.
        for (lived, failures) in [(Duration::ZERO, 2), (STEADY, 1)] {
            observer.since = Instant::now().checked_sub(lived);
            observer.failed(false, &mut log).unwrap();
            assert_eq!(observer.failures, failures);
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_command_of_a_closed_tab_is_skipped() {
        use tokio::io::AsyncWriteExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("events.jsonl");
        std::fs::File::create(&path).unwrap();
        let mut log = log(&path);
        let mut observer = observer(dir.path(), "ses_a");
        let (service, calls) = silent().await;
        observer.service = Some(service);
        observer.view = Some(view("ses_a"));
        let socket = dir.path().join("acp.sock");
        let mut tab = UnixStream::connect(socket).await.unwrap();
        let line = serde_json::to_string(&send()).unwrap() + "\n";
        tab.write_all(line.as_bytes()).await.unwrap();
        let mut request = observer.commands.recv().await.unwrap();
        assert!(!request.reply.is_closed());
        drop(tab);
        request.reply.closed().await;
        observer.serve(request, &mut log).await.unwrap();
        let accept = timeout(Duration::from_millis(50), calls.accept());
        assert!(accept.await.is_err());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_late_answer_says_whether_the_command_went_out() {
        use tokio::io::AsyncWriteExt;
        for sent in [false, true] {
            let (mut tab, stream) = UnixStream::pair().unwrap();
            let (requests, mut commands) = mpsc::channel(1);
            tokio::spawn(serve(stream, requests));
            let line = serde_json::to_string(&send()).unwrap() + "\n";
            tab.write_all(line.as_bytes()).await.unwrap();
            // The observer stands still from here on.
            let request = commands.recv().await.unwrap();
            assert!(!sent || request.claim.take());
            let mut reply = Vec::new();
            tab.read_to_end(&mut reply).await.unwrap();
            match serde_json::from_slice(&reply).unwrap() {
                Reply::Busy(_) => assert!(!sent),
                Reply::Unknown => assert!(sent),
                _ => panic!(),
            }
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_full_log_ends_chat_with_a_reason() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("events.jsonl");
        // An open request keeps the log from starting again.
        let mut text = String::from("{\"event\":\"permission\",\"data\":1}\n");
        let filler = format!("{{\"event\":\"note\",\"data\":\"{}\"}}\n", "x".repeat(4000));
        let most = super::super::journal::LIMIT - super::super::journal::RESERVE;
        while text.len() + filler.len() <= most {
            text += &filler;
        }
        text += &format!(
            "{{\"event\":\"note\",\"data\":\"{}\"}}\n",
            "x".repeat(most - text.len() - 30)
        );
        std::fs::write(&path, &text).unwrap();
        let observer = observer(dir.path(), "ses_a");
        let route = std::fs::File::options()
            .write(true)
            .open(&observer.route.address);
        let row = json!({"pid": 1, "version": "2.6.6", "type": "home"});
        std::io::Write::write_all(&mut route.unwrap(), format!("{row}\n").as_bytes()).unwrap();
        let mut log = Some(log(&path));
        super::super::follow(Some(observer), &mut log).await;
        assert_eq!(names(&path).last().unwrap(), "issue");
        tokio::task::yield_now().await;
        let socket = dir.path().join("acp.sock");
        assert!(UnixStream::connect(socket).await.is_err());
    }

    #[tokio::test]
    async fn a_long_log_starts_again_at_a_new_view() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("events.jsonl");
        std::fs::File::create(&path).unwrap();
        let mut log = log(&path);
        let text = |n: usize| Event::Reply {
            id: n.to_string(),
            text: "长".repeat(100 * 1024),
        };
        let view = |view| Event::View {
            view,
            session: Some("ses_a".into()),
            readonly: false,
            directory: None,
        };
        log.append(view(1)).unwrap();
        for n in 0..8 {
            log.append(text(n)).unwrap();
        }
        log.append(view(2)).unwrap();
        assert_eq!(names(&path), ["checkpoint", "view"]);
    }
}
