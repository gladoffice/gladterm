//! One local ACP v1 agent per managed session. The PTY is a diagnostics
//! console only. Neither terminal bytes nor the event log are RPC input.
#[path = "../../../shared/acp.rs"]
mod acp;
#[allow(dead_code)]
#[path = "../../../shared/activity.rs"]
mod activity;
#[path = "../../bound_child.rs"]
mod bound_child;
mod console;
#[path = "../../ending.rs"]
mod ending;
mod history;
#[path = "../../../shared/journal.rs"]
mod journal;
#[path = "../../../shared/local_socket.rs"]
mod local_socket;
mod opencode;
mod permission;
mod status;

use acp::{Command, Event, Reply, Review, Status};
use console::Quiet;
use gladterm_control::{
    Note,
    json::{LOST, repair},
};
use journal::{Journal, Kind};
use local_socket::{UnixListener, UnixStream};
use permission::Pending;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    env, io,
    path::{Path, PathBuf},
    process::{ExitCode, Stdio},
    time::Duration,
};
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{ChildStdin, ChildStdout},
    time::{Instant, sleep_until, timeout},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const DISCONNECTED: &str =
    "ACP disconnected. Check login and the agent version, then start a new session.";

// Large Node agents can take over 45 seconds to initialize on a busy desktop.
const STARTUP_TIMEOUT: Duration = Duration::from_secs(90);

struct Log(Journal);

impl Log {
    fn append(&mut self, event: Event) -> Result<()> {
        let kind = match event {
            Event::Submitted => Kind::Submit,
            Event::Failed(_) => Kind::Failure,
            _ => Kind::Record,
        };
        self.0.append(&event, kind)?;
        Ok(())
    }

    fn finish(&mut self, reason: String, error: Option<String>) -> Result<()> {
        let mut row = serde_json::to_value(Event::Finished(reason))?;
        if let Some(error) = error {
            row["error"] = error.into();
        }
        self.0.append(&row, Kind::Record)?;
        Ok(())
    }
}

fn diagnostic(message: &str) -> String {
    message
        .chars()
        .take(360)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// Agents use -32000 for a missing login and for other errors of their own.
fn rpc_error(error: &Value) -> String {
    const SIGN_IN: &str = "Sign in with the agent's supported login command in Terminal, then open a new ACP session.";
    let message = error["message"].as_str().unwrap_or_default().trim();
    let text = message.to_lowercase();
    let about_login = [
        "auth",
        "log in",
        "login",
        "logged",
        "sign in",
        "signed",
        "credential",
        "api key",
    ];
    if error["code"] == -32000 {
        if message.is_empty() {
            return SIGN_IN.into();
        }
        if about_login.iter().any(|word| text.contains(word)) {
            let message = diagnostic(message);
            return format!("{}. {SIGN_IN}", message.trim_end_matches('.'));
        }
    }
    if message.is_empty() {
        return "ACP request failed. Check your agent configuration.".into();
    }
    diagnostic(message)
}

/// A frame, and whether half a character was replaced in it. Such a frame is
/// good enough to display, but no request in it can be approved.
async fn read_line(
    input: &mut (impl AsyncBufRead + Unpin),
    buf: &mut Vec<u8>,
    limit: usize,
) -> Result<(Value, bool)> {
    // read_until retains partial bytes if select! services a command first.
    let remaining = limit - buf.len();
    (&mut *input)
        .take(remaining as u64)
        .read_until(b'\n', buf)
        .await?;
    if buf.last() != Some(&b'\n') {
        return Err(if buf.len() == limit {
            "ACP line too large. Check the agent output."
        } else {
            DISCONNECTED
        }
        .into());
    }
    let (value, damaged) = repair::<Value>(buf)?;
    // An answer would carry another ID than the request.
    if damaged && value["id"].as_str().is_some_and(|id| id.contains(LOST)) {
        return Err("Invalid request ID. Check the agent.".into());
    }
    buf.clear();
    Ok((value, damaged))
}

/// The command of one tab.
async fn receive(stream: &mut UnixStream) -> Option<Command> {
    let read = async {
        let mut input = BufReader::new(stream);
        let (value, damaged) = read_line(&mut input, &mut Vec::new(), 512 * 1024).await?;
        if damaged {
            return Err("Invalid text in a command.".into());
        }
        Ok::<_, Box<dyn std::error::Error>>(serde_json::from_value(value)?)
    };
    timeout(Duration::from_secs(1), read).await.ok()?.ok()
}

async fn answer(stream: &mut UnixStream, reply: &Reply) -> Result<()> {
    let mut bytes = serde_json::to_vec(reply)?;
    bytes.push(b'\n');
    // A tab may detach before reading. Never retry a command.
    let _ = timeout(Duration::from_secs(1), stream.write_all(&bytes)).await;
    Ok(())
}

struct Agent {
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    buf: Vec<u8>,
    session: String,
    status: Status,
    activity: status::Activity,
    child_updates: bool,
    turn: usize,
    phase: Phase,
    next_key: u64,
    pending: VecDeque<Pending>,
    log: Log,
    /// Where to note the session once it has something to continue.
    note: Option<PathBuf>,
}

#[derive(PartialEq)]
enum Phase {
    Idle,
    Running,
    Cancelling(Instant),
    Exiting,
}

impl Agent {
    async fn write(&mut self, message: Value) -> Result<()> {
        let mut bytes = serde_json::to_vec(&message)?;
        bytes.push(b'\n');
        timeout(Duration::from_secs(3), self.input.write_all(&bytes))
            .await
            .map_err(|_| "ACP stopped reading. Check the agent and open a new session.")?
            .map_err(|e| match e.kind() {
                io::ErrorKind::BrokenPipe => DISCONNECTED.into(),
                _ => e.into(),
            })
    }

    async fn setup(&mut self, id: u64, method: &str, params: Value) -> Result<Value> {
        let mut replay = history::Replay::default();
        self.write(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))
            .await?;
        loop {
            let (mut frame, _) = read_line(&mut self.output, &mut self.buf, MAX_FRAME).await?;
            if frame["jsonrpc"] != "2.0" {
                return Err("Expected ACP JSON-RPC 2.0 on stdout.".into());
            }
            if frame.get("method").is_some() {
                if frame.get("id").is_some() {
                    self.unsupported(&frame).await?;
                } else if method == "session/load"
                    && frame["method"] == "session/update"
                    && frame["params"]["sessionId"] == params["sessionId"]
                {
                    replay.update(&frame["params"]["update"]);
                }
                continue;
            }
            if frame["id"] != id {
                return Err("Unexpected ACP response during startup.".into());
            }
            if let Some(error) = frame.get("error") {
                return Err(format!("{method} failed. {}", rpc_error(error)).into());
            }
            let result = &frame["result"];
            if !result.is_object() {
                return Err(
                    format!("{method} returned invalid data. Check the agent version.").into(),
                );
            }
            if let Some(expected) = params.get("sessionId")
                && result.get("sessionId").is_some_and(|id| id != expected)
            {
                return Err(
                    "The agent returned a different session. Check the ID with --list-sessions."
                        .into(),
                );
            }
            replay.publish(&mut self.log)?;
            return Ok(frame["result"].take());
        }
    }

    async fn initialize(&mut self) -> Result<Value> {
        let init = self
            .setup(
                1,
                "initialize",
                json!({
                    "protocolVersion":1,
                    "clientCapabilities":{"_meta":{(status::CHILD_UPDATES):true}},
                    "clientInfo":{"name":"gladterm","version":env!("CARGO_PKG_VERSION")}
                }),
            )
            .await?;
        if init["protocolVersion"] != 1 {
            return Err("Choose an agent supporting ACP v1.".into());
        }
        self.child_updates = init["agentCapabilities"]["_meta"][status::CHILD_UPDATES] == true;
        Ok(init["agentCapabilities"].clone())
    }

    async fn start(&mut self, resume: Option<String>) -> Result<()> {
        let caps = self.initialize().await?;
        let mut params = json!({"cwd":env::current_dir()?, "mcpServers":[]});
        if caps["loadSession"] != true && !caps["sessionCapabilities"]["resume"].is_object() {
            self.note = None;
        }
        let method = if let Some(id) = &resume {
            params["sessionId"] = json!(id);
            if caps["loadSession"] == true {
                "session/load"
            } else if caps["sessionCapabilities"]["resume"].is_object() {
                "session/resume"
            } else {
                return Err(
                    "This agent cannot continue a saved ACP session. Use its original CLI.".into(),
                );
            }
        } else {
            "session/new"
        };
        let session = self.setup(2, method, params).await?;
        self.session = match resume {
            Some(id) => {
                if method == "session/resume" {
                    println!("Session resumed. This agent does not replay earlier messages.");
                } else {
                    println!("Session loaded. Chat shows recent assistant replies from the agent.");
                }
                id
            }
            None => session["sessionId"]
                .as_str()
                .filter(|s| !s.is_empty() && !s.contains(LOST))
                .ok_or("Invalid ACP session ID. Check the agent version.")?
                .to_owned(),
        };
        self.log.append(Event::Ready)?;
        self.report(Status::session(&session))?;
        println!("Connected with ACP v1. Press F6 to chat. Use Stop in Chat to cancel a turn.");
        Ok(())
    }

    // A restored window continues this session.
    fn remember(&mut self) {
        if let Some(dir) = self.note.take()
            && let Ok(directory) = env::current_dir()
        {
            let id = Some(self.session.clone());
            // Losing the note only means that this pane cannot be continued.
            let _ = Note {
                id,
                directory,
                home: None,
            }
            .write(&dir);
        }
    }

    async fn unsupported(&mut self, frame: &Value) -> Result<()> {
        self.write(json!({"jsonrpc":"2.0","id":frame["id"],
            "error":{"code":-32601,"message":"Unsupported client method"}}))
            .await
    }

    async fn clear_permissions(&mut self) -> Result<()> {
        while let Some(p) = self.pending.pop_front() {
            self.write(permission::outcome(&p.rpc, None)).await?;
            self.log.append(Event::Resolved(p.review.key))?;
        }
        Ok(())
    }

    async fn command(&mut self, command: Command) -> Result<Reply> {
        match command {
            Command::Prompt { after, text }
                if self.phase == Phase::Idle
                    && after == self.turn
                    && !text.trim().is_empty()
                    && text.len() <= 65536 =>
            {
                self.turn += 1;
                self.write(
                    json!({"jsonrpc":"2.0","id":self.turn+2,"method":"session/prompt",
                    "params":{"sessionId":self.session,"prompt":[{"type":"text","text":text}]}}),
                )
                .await?;
                self.phase = Phase::Running;
                self.remember();
                self.log.append(Event::Submitted)?;
                if let Some(status) = self.activity.begin(&self.status) {
                    self.report(status)?;
                }
            }
            Command::Cancel { turn } if turn == self.turn && self.phase == Phase::Running => {
                self.write(json!({"jsonrpc":"2.0","method":"session/cancel","params":{"sessionId":self.session}})).await?;
                self.phase = Phase::Cancelling(Instant::now() + Duration::from_secs(12));
                self.clear_permissions().await?;
                self.log.append(Event::Cancelling)?;
            }
            Command::Exit { turn }
                if turn == self.turn
                    && self.phase == Phase::Idle
                    && env::var_os("GLADTERM_INLINE").is_some() =>
            {
                self.phase = Phase::Exiting;
            }
            Command::Inspect { key }
                if self.pending.front().is_some_and(|p| p.review.key == key) =>
            {
                return Ok(Reply::Review(self.pending[0].review.clone()));
            }
            Command::Decide { key, allow }
                if self
                    .pending
                    .front()
                    .is_some_and(|p| p.review.key == key && (!allow || p.review.can_allow)) =>
            {
                let response = self.pending[0].response(allow);
                self.pending.pop_front();
                self.write(response).await?;
                self.log.append(Event::Resolved(key))?;
            }
            _ => {
                return Ok(Reply::Rejected(
                    "Request changed. Check Chat before trying again.".into(),
                ));
            }
        }
        Ok(Reply::Accepted)
    }

    async fn request(&mut self, frame: &Value, damaged: bool) -> Result<()> {
        if frame["method"] != "session/request_permission" {
            return self.unsupported(frame).await;
        }
        let rpc = &frame["id"];
        if !(rpc.is_string() || rpc.is_i64() || rpc.is_u64())
            || self.pending.iter().any(|p| p.rpc == *rpc)
        {
            return Err("Invalid or duplicate permission request ID. Check the agent.".into());
        }
        let params = &frame["params"];
        if self.phase != Phase::Running
            || params["sessionId"] != self.session
            || self.pending.len() >= 16
        {
            if params["sessionId"] == self.session && status::from_child(&params["toolCall"]) {
                println!(
                    "Child permission request canceled. Run the task in the foreground to review it."
                );
            } else if params["sessionId"] == self.session && self.phase == Phase::Idle {
                println!(
                    "Permission request after the turn canceled. Send a message to continue the task."
                );
            }
            return self.write(permission::outcome(rpc, None)).await;
        }
        self.next_key += 1;
        let Some(p) = Pending::parse(self.next_key, rpc.clone(), params, damaged) else {
            return self.write(permission::outcome(rpc, None)).await;
        };
        let child = status::projected_child(&params["toolCall"], &self.session);
        self.observe(child, None)?;
        self.pending.push_back(p);
        self.log.append(Event::Permission(self.next_key))
    }

    fn report(&mut self, status: Status) -> Result<()> {
        if status != self.status {
            if status.children.is_some()
                && self.status.children.is_none()
                && status.running_children.is_none()
            {
                println!(
                    "Child sessions seen this turn. OpenCode does not report how many are still running."
                );
            }
            self.status = status;
            self.log.append(Event::Status(self.status.clone()))?;
        }
        Ok(())
    }

    fn observe(&mut self, child: Option<&str>, tool: Option<(&str, &str)>) -> Result<()> {
        if let Some(status) = self.activity.updated(&self.status, child, tool) {
            self.report(status)?;
        }
        Ok(())
    }

    fn update(&mut self, u: &Value) -> Result<()> {
        if let Some(status) = self.status.updated(u) {
            return self.report(status);
        }
        // An agent can go on by itself after a turn, for example to report a
        // background command. The turn is over all the same, so the calls in
        // this part are not counted as running. Child activity stays out.
        let idle = self.phase == Phase::Idle;
        if idle && status::from_child(u) {
            return Ok(());
        }
        let child = status::projected_child(u, &self.session);
        if status::from_child(u) && child.is_none() {
            return Ok(());
        }
        match u["sessionUpdate"].as_str() {
            Some(kind @ ("tool_call" | "tool_call_update")) => {
                let id =
                    status::tool_id(u).ok_or("Invalid ACP tool ID. Check the agent version.")?;
                if let Some(child) = child
                    && !id
                        .strip_prefix(child)
                        .is_some_and(|suffix| suffix.starts_with(':') && suffix.len() > 1)
                {
                    return Ok(());
                }
                // A tool call defaults to pending. A patch with no status
                // leaves the current phase untouched.
                let phase = u["status"].as_str().or_else(|| {
                    (kind == "tool_call" && u["status"].is_null()).then_some("pending")
                });
                if !idle {
                    self.observe(child, phase.map(|value| (id, value)))?;
                }
                let line = self.activity.describe(id, u);
                self.log.append(Event::Tool {
                    id: id.into(),
                    title: status::kind(u).map(str::to_owned),
                    status: phase.map(str::to_owned),
                    line,
                    started: kind == "tool_call",
                })
            }
            Some("agent_message_chunk" | "plan" | "usage_update") if child.is_some() => {
                self.observe(child, None)
            }
            Some("agent_message_chunk") if u["content"]["type"] == "text" => {
                self.log.append(Event::Text {
                    id: u["messageId"].as_str().unwrap_or_default().into(),
                    text: u["content"]["text"]
                        .as_str()
                        .ok_or("Invalid ACP text chunk.")?
                        .into(),
                })
            }
            _ => Ok(()),
        }
    }

    async fn frame(&mut self, (frame, damaged): (Value, bool)) -> Result<()> {
        if frame["jsonrpc"] != "2.0" {
            return Err("Invalid ACP response. Check the agent version.".into());
        }
        if frame.get("method").is_some() {
            if frame.get("id").is_some() {
                return self.request(&frame, damaged).await;
            }
            if frame["method"] == "$/cancel_request"
                && let Some(i) = self
                    .pending
                    .iter()
                    .position(|p| p.rpc == frame["params"]["requestId"])
            {
                let p = self.pending.remove(i).unwrap();
                self.write(permission::outcome(&p.rpc, None)).await?;
                self.log.append(Event::Resolved(p.review.key))?;
            }
            let params = &frame["params"];
            if frame["method"] == "session/update" && params["sessionId"] == self.session {
                self.update(&params["update"])?;
            } else if self.child_updates
                && frame["method"] == "opencode/session/child_update"
                && params["rootSessionId"] == self.session
            {
                let update = &params["update"];
                match params["type"].as_str() {
                    Some("status") => {
                        if let Some(status) =
                            self.activity.lifecycle(&self.status, params, &self.session)
                        {
                            self.report(status)?;
                        }
                    }
                    // The extension projects the same marked tool events as
                    // session/update. Never fold child replies into parent text.
                    Some("update")
                        if matches!(
                            update["sessionUpdate"].as_str(),
                            Some("tool_call" | "tool_call_update")
                        ) && status::from_child(update)
                            && update["_meta"]["opencode/child-session"]["id"]
                                == params["childSessionId"] =>
                    {
                        self.update(update)?;
                    }
                    _ => {}
                }
            }
            return Ok(());
        }
        if self.phase == Phase::Idle || frame["id"] != self.turn + 2 {
            return Err("Unexpected ACP response. Check the agent version.".into());
        }
        self.clear_permissions().await?;
        let (end, error) = if let Some(error) = frame.get("error") {
            let reason = rpc_error(error);
            println!("Prompt failed. {reason}");
            ("failed".to_owned(), Some(reason))
        } else {
            let reason = frame["result"]["stopReason"]
                .as_str()
                .ok_or("Missing ACP stop reason.")?;
            println!("Turn {} ended ({})", self.turn, diagnostic(reason));
            (diagnostic(reason), None)
        };
        // Missing usage must clear the previous turn's counters.
        let result = &frame["result"];
        let usage = if result.get("sessionId").is_none_or(|id| id == &self.session) {
            &result["usage"]
        } else {
            &Value::Null
        };
        self.activity.finish();
        self.report(self.status.turn(usage))?;
        self.phase = Phase::Idle;
        self.log.finish(end, error)
    }

    async fn control(&mut self, mut stream: UnixStream) -> Result<()> {
        let reply = match receive(&mut stream).await {
            Some(command) => self.command(command).await?,
            None => Reply::Rejected("Invalid ACP command. Reopen this tab.".into()),
        };
        answer(&mut stream, &reply).await
    }

    async fn run(&mut self, listener: UnixListener, resume: Option<String>) -> Result<()> {
        timeout(STARTUP_TIMEOUT, self.start(resume))
            .await
            .map_err(|_| "ACP startup timed out. Check login and the agent configuration.")??;
        while self.phase != Phase::Exiting {
            let cancelled = async {
                if let Phase::Cancelling(deadline) = self.phase {
                    sleep_until(deadline).await;
                } else {
                    std::future::pending().await
                }
            };
            tokio::select! {
                frame = read_line(&mut self.output, &mut self.buf, MAX_FRAME) => self.frame(frame?).await?,
                client = listener.accept() => self.control(client?.0).await?,
                _ = cancelled => return Err("Agent did not confirm cancellation. Check its state before starting another session.".into()),
            }
        }
        Ok(())
    }
}

const MAX_FRAME: usize = 8 * 1024 * 1024;

enum Launch {
    Check,
    List(String),
    Chat {
        inline: bool,
        resume: Option<String>,
    },
}

async fn run() -> Result<()> {
    let mut interrupt = ending::interrupt()?;
    let mut args = env::args_os().skip(1);
    let first = args.next().ok_or("Choose a project directory.")?;
    if first == "--check" || first == "--list-sessions" {
        let temp = tempfile::tempdir()?;
        std::fs::File::create_new(temp.path().join("events.jsonl"))?;
        let launch = if first == "--check" {
            env::set_current_dir(temp.path())?;
            Launch::Check
        } else {
            let query = args
                .next()
                .and_then(|s| s.into_string().ok())
                .ok_or("Use gladterm run NAME --acp --list-sessions [TEXT].")?;
            Launch::List(query.to_lowercase())
        };
        return serve(launch, temp.path(), args, &mut interrupt).await;
    }
    let dir = env::var_os("GLADTERM_EVENT_DIR")
        .map(PathBuf::from)
        .ok_or("Use gladterm run NAME --acp.")?;
    let resume = if first == "--resume" {
        let id = args
            .next()
            .and_then(|id| id.into_string().ok())
            .filter(|id| !id.is_empty())
            .ok_or("Pass an ACP session ID after --resume.")?;
        env::set_current_dir(args.next().ok_or("Choose a project directory.")?)?;
        Some(id)
    } else {
        env::set_current_dir(first)?;
        None
    };
    let inline = env::var_os("GLADTERM_INLINE").is_some();
    let console = Quiet::start(inline)?;
    let result = serve(Launch::Chat { inline, resume }, &dir, args, &mut interrupt).await;
    console.end()?;
    result
}

async fn serve(
    launch: Launch,
    dir: &Path,
    mut args: impl Iterator<Item = std::ffi::OsString>,
    interrupt: &mut ending::Interrupt,
) -> Result<()> {
    let program = args.next().ok_or("Choose an ACP agent.")?;
    let log = Log(Journal::open(&dir.join("events.jsonl"))?);
    if let Launch::Chat { inline, resume } = &launch {
        // The desktop looks here before it continues a session a second time.
        Note {
            id: resume.clone(),
            directory: env::current_dir()?,
            home: None,
        }
        .write(dir)?;
        println!("GladTerm ACP · Connection log · F6 opens Chat");
        if *inline {
            println!("Press Ctrl+C in the connection log to exit ACP and return to your shell.");
        }
        println!("Starting {:?}…", program);
    }
    let mut cmd = tokio::process::Command::from(gladterm_control::agent_command(program.as_ref()));
    cmd.args(args)
        .env_remove("GLADTERM_EVENT_DIR")
        .env_remove("GLADTERM_EVENT_READER")
        .env_remove("GLADTERM_INLINE")
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = bound_child::spawn(&mut cmd)?;
    let mut agent = Agent {
        input: child.stdin.take().unwrap(),
        output: BufReader::new(child.stdout.take().unwrap()),
        buf: vec![],
        session: String::new(),
        status: Status::default(),
        activity: status::Activity::default(),
        child_updates: false,
        turn: 0,
        phase: Phase::Idle,
        next_key: 0,
        pending: VecDeque::new(),
        log,
        note: Some(dir.to_owned()),
    };
    let mut hangup = ending::hangup()?;
    let result = match launch {
        Launch::List(query) => tokio::select! {
            _ = interrupt.recv() => Ok(()),
            result = timeout(STARTUP_TIMEOUT, agent.list_sessions(&query)) =>
                result.map_err(|_| "Listing ACP sessions timed out. Check login and the agent configuration.")?,
        },
        Launch::Check => timeout(STARTUP_TIMEOUT, agent.initialize())
            .await
            .map_err(|_| "ACP initialization timed out. Check the command and arguments.")?
            .map(|_| ()),
        Launch::Chat { inline, resume } => {
            let listener = UnixListener::bind(dir.join("acp.sock"))?;
            tokio::select! {
                _ = interrupt.recv(), if inline => Ok(()),
                result = agent.run(listener, resume) => result,
                _ = hangup.recv() => Ok(()),
            }
        }
    };
    if let Err(e) = &result
        && let Err(log_error) = agent.log.append(Event::Failed(diagnostic(&e.to_string())))
    {
        eprintln!("Cannot record the ACP failure. {log_error}");
    }
    drop(agent);
    if timeout(Duration::from_millis(150), child.wait())
        .await
        .is_err()
    {
        child.kill().await?;
    }
    result
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    if bound_child::guarded() {
        return ExitCode::SUCCESS;
    }
    // What the TUI of OpenCode leaves behind can be its service, which other
    // windows use.
    if env::args_os().nth(1).is_some_and(|arg| arg == "--opencode") {
        return match opencode::run(env::args_os().skip(2)).await {
            Ok(code) => code,
            Err(e) => {
                eprintln!("GladTerm: {}", diagnostic(&e.to_string()));
                ExitCode::FAILURE
            }
        };
    }
    let result = run().await;
    bound_child::end_rest();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ACP: {}", diagnostic(&e.to_string()));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[tokio::test]
    async fn half_a_character_does_not_end_the_session() {
        let lines = "{\"method\":\"session/update\",\"params\":{\"rawOutput\":\"a\\ud83d\"}}\n{\n";
        let mut input = lines.as_bytes();
        let mut buf = Vec::new();
        let (frame, damaged) = read_line(&mut input, &mut buf, MAX_FRAME).await.unwrap();
        assert!(damaged);
        assert_eq!(frame["params"]["rawOutput"], "a\u{fffd}");
        assert!(read_line(&mut input, &mut buf, MAX_FRAME).await.is_err());
        // Nobody could answer this one.
        let mut input = &b"{\"id\":\"a\\ud83d\",\"method\":\"x\"}\n"[..];
        let result = read_line(&mut input, &mut Vec::new(), MAX_FRAME).await;
        assert!(result.unwrap_err().to_string().contains("request ID"));
    }

    #[test]
    fn sign_in_advice_never_replaces_another_error() {
        let shown = |message: &str| rpc_error(&json!({"code": -32000, "message": message}));
        assert_eq!(shown("Rate limit reached."), "Rate limit reached.");
        assert!(shown("Authentication required").starts_with("Authentication required. Sign in"));
        assert!(shown("").starts_with("Sign in"));
        let other = json!({"code": -32603, "message": "Login\nserver down"});
        assert_eq!(rpc_error(&other), "Login server down");
    }

    #[test]
    fn rolling_preserves_absolute_offsets_turn_numbers_and_last_prior_status() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut log = Log(Journal::open(file.path()).unwrap());
        let mut base = 0u64;
        let mut rolls = 0;
        log.append(Event::Ready).unwrap();
        for n in 1..=11 {
            let before = file.as_file().metadata().unwrap().len();
            log.append(Event::Submitted).unwrap();
            if before > 2 * journal::LINE as u64 {
                rolls += 1;
                let bytes = fs::read(file.path()).unwrap();
                assert!(bytes.starts_with(br#"{"base":""#));
                let mut lines = bytes.split(|&b| b == b'\n');
                let header: Value = serde_json::from_slice(lines.next().unwrap()).unwrap();
                assert_eq!(header["event"], "checkpoint");
                assert_eq!(header["prompts"], n - 2);
                assert_eq!(header["status"]["model"], "model-3");
                let value = header["base"].as_str().unwrap();
                assert_eq!(value.len(), 20);
                let next: u64 = value.parse().unwrap();
                let submit = br#"{"event":"submitted"}"#;
                assert_eq!(lines.next().unwrap(), submit);
                assert_eq!(
                    next + bytes.len() as u64,
                    base + before + submit.len() as u64 + 1
                );
                assert_eq!(
                    &bytes[(base + before - next) as usize..bytes.len() - 1],
                    submit
                );
                base = next;
            }
            log.append(Event::Text {
                id: n.to_string(),
                text: "y".repeat(540 * 1024),
            })
            .unwrap();
            if n <= 3 {
                log.append(Event::Status(Status {
                    model: Some(format!("model-{n}")),
                    ..Default::default()
                }))
                .unwrap();
            }
            log.finish("end_turn".into(), None).unwrap();
        }
        assert_eq!(rolls, 3);
        let number = |info: fs::Metadata| gladterm_control::file::identity(&info).1;
        assert_eq!(
            number(file.as_file().metadata().unwrap()),
            number(fs::metadata(file.path()).unwrap())
        );
    }

    /// Its windows stop at an event that they do not know.
    #[test]
    fn a_failed_prompt_stays_readable_for_alpha_1() {
        #[derive(serde::Deserialize, Debug, PartialEq)]
        #[serde(tag = "event", content = "data", rename_all = "snake_case")]
        enum Alpha {
            Finished(String),
        }
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut log = Log(Journal::open(file.path()).unwrap());
        log.finish("failed".into(), Some("No credit".into()))
            .unwrap();
        let text = fs::read_to_string(file.path()).unwrap();
        let old: Alpha = serde_json::from_str(&text).unwrap();
        assert_eq!(old, Alpha::Finished("failed".into()));
        let row: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(row["error"], "No credit");
    }
}
