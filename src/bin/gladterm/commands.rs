//! `gladterm GROUP COMMAND`: read the command line, send the command to a
//! window or the service and print the result.
use crate::Result;
use gladterm_control::{
    Client, PaneInfo, UnixStream,
    commands::{self, Call, Failure, LauncherRequest, Object, Place},
    exchange,
    file::no_wait,
    permission::{Decision, Level, Query, Verdict},
};
use serde_json::{Value, json};
use std::{
    cell::OnceCell,
    fs::File,
    io::{self, BufRead, IsTerminal, Read, Seek, Write},
    path::{Path, PathBuf, absolute},
    thread,
    time::{Duration, Instant},
};

/// The name or path with which the user started this program.
pub fn program() -> String {
    std::env::args().next().unwrap_or_else(|| "gladterm".into())
}

/// Print a text. A pager or head can close the pipe early.
pub fn say(text: &str) -> io::Result<()> {
    match io::stdout().write_all(text.as_bytes()) {
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => result,
    }
}

/// All commands, for people and for docs/commands.md.
pub fn list(args: &[String]) -> Result<()> {
    match args {
        [] => {
            let specs = commands::GROUPS.iter().flat_map(|group| group.commands());
            let line = |spec: &commands::Spec| format!("{:<28} {}\n", spec.name(), spec.summary());
            say(&specs.map(line).collect::<String>())?;
        }
        [flag] if flag == "--markdown" => say(&commands::reference())?,
        _ => return Err(Failure::usage("Usage: gladterm commands [--markdown]").into()),
    }
    Ok(())
}

/// Candidates for the shell completions in `shell/`, one per line.
pub fn complete(words: &[String]) -> Result<()> {
    for name in commands::complete(words) {
        say(&format!("{name}\n"))?;
    }
    Ok(())
}

/// Whether these arguments belong to the catalog. `plugin` also has commands
/// that are older than the catalog.
pub fn known(args: &[String]) -> bool {
    let Some(group) = args.first().and_then(|name| commands::group(name)) else {
        return false;
    };
    let older = group.name == "plugin"
        && args.get(1).is_some_and(|name| {
            !name.starts_with('-') && group.commands().all(|spec| spec.command != name)
        });
    !older && group.commands().next().is_some()
}

pub fn run(socket: &Path, args: &[String]) -> Result<()> {
    // Before parsing succeeds, even an unknown subcommand can request JSON.
    let mut json = args
        .iter()
        .take_while(|word| *word != "--")
        .any(|word| word == "--json");
    execute(socket, args, &mut json).map_err(|failure| {
        if json {
            let line = serde_json::to_string(&failure).unwrap_or(failure.message);
            Failure::new(failure.code, line).into()
        } else {
            failure.into()
        }
    })
}

fn execute(socket: &Path, args: &[String], json: &mut bool) -> std::result::Result<(), Failure> {
    let group = commands::group(&args[0]).unwrap();
    let single = commands::find(group.name);
    let (spec, rest) = match (single, &args[1..]) {
        (Some(spec), rest) => (spec, rest),
        (None, [] | [_])
            if matches!(
                args.get(1).map(String::as_str),
                None | Some("-h" | "--help")
            ) =>
        {
            say(&commands::group_help(group, &program()))?;
            if group.name == "plugin" {
                say(
                    "\nOlder commands: install FILE, list, remove NAME, replay NAME EVENTS.jsonl\n",
                )?;
            }
            return Ok(());
        }
        (None, [name, rest @ ..]) => {
            let spec = commands::find(&format!("{} {name}", group.name)).ok_or_else(|| {
                Failure::usage(format!(
                    "Unknown command {name:?}. Run {} {} --help.",
                    program(),
                    group.name
                ))
            })?;
            (spec, rest)
        }
        (None, []) => unreachable!(),
    };
    let mut parsed = commands::parse(spec, rest).map_err(|failure| Failure {
        message: format!(
            "{}\nRun {} {} --help.",
            failure.message,
            program(),
            spec.name()
        ),
        ..failure
    })?;
    // A name or program argument can itself be "--json".
    *json = parsed.json;
    if parsed.help {
        return Ok(say(&spec.usage(&program()))?);
    }
    for secret in parsed.call.secrets() {
        *secret = read_secret()?.into();
    }
    // Parts of a stream are JSON lines for programs and people alike.
    let (mut streamed, mut unread) = (false, false);
    let item = |value: Value| {
        streamed = true;
        let result = writeln!(io::stdout(), "{value}");
        unread = result
            .as_ref()
            .is_err_and(|e| e.kind() == io::ErrorKind::BrokenPipe);
        result
    };
    let window = Selected {
        id: parsed.window,
        ..Default::default()
    };
    let value = match send(socket, &window, parsed.call, item) {
        // A pager or head has seen enough.
        Err(_) if unread => return Ok(()),
        Ok(Value::Null) if streamed => return Ok(()),
        result => result?,
    };
    let problem = (spec.problem)(&value);
    let text = if parsed.json {
        value.to_string()
    } else {
        (spec.show)(value).map_err(|e| {
            Failure::new(
                commands::Code::Failed,
                format!("Unexpected result ({e}). Restart GladTerm after an update."),
            )
        })?
    };
    if !text.is_empty() {
        say(&format!("{text}\n"))?;
    }
    problem.map_or(Ok(()), |problem| {
        Err(Failure::new(commands::Code::Failed, problem))
    })
}

/// The first line of the standard input. A terminal would show it.
fn read_secret() -> std::result::Result<String, Failure> {
    let input = io::stdin().lock();
    if input.is_terminal() {
        return Err(Failure::usage(
            "--password-stdin reads a file or a pipe, not the terminal.",
        ));
    }
    let mut line = String::new();
    input.take(4096).read_line(&mut line)?;
    let secret = line.trim_end_matches(['\r', '\n']);
    if secret.is_empty() {
        return Err(Failure::usage("The standard input has no password."));
    }
    Ok(secret.to_owned())
}

/// The window for one command line or script. Look for it only when needed.
#[derive(Default)]
pub struct Selected {
    id: Option<u64>,
    client: OnceCell<Client>,
}

impl From<Client> for Selected {
    fn from(client: Client) -> Self {
        Self {
            id: None,
            client: client.into(),
        }
    }
}

impl Selected {
    /// Whether the command names no window.
    fn is_unset(&self) -> bool {
        self.id.is_none() && self.client.get().is_none()
    }

    pub fn get(&self) -> io::Result<&Client> {
        if self.client.get().is_none() {
            let _ = self.client.set(Client::connect_for_command(self.id)?);
        }
        Ok(self.client.get().unwrap())
    }
}

/// Run one command. Lua uses the same path.
pub fn send(
    socket: &Path,
    window: &Selected,
    mut call: Call,
    mut item: impl FnMut(Value) -> io::Result<()>,
) -> std::result::Result<Value, Failure> {
    let spec = call.spec()?;
    match spec.place {
        Place::Launcher => match LauncherRequest::new(&call)? {
            LauncherRequest::Window(request) => commands::window::launch(request),
            LauncherRequest::Tab(request) => match request {},
            LauncherRequest::Pane(request) => match request {},
            LauncherRequest::Dock(request) => match request {},
            LauncherRequest::Layout(request) => match request {},
            LauncherRequest::Terminal(request) => match request {},
            LauncherRequest::Agent(request) => match request {},
            LauncherRequest::File(request) => match request {},
            LauncherRequest::Editor(request) => match request {},
            LauncherRequest::Edit(request) => match request {},
            LauncherRequest::Git(request) => match request {},
            LauncherRequest::Search(request) => match request {},
            LauncherRequest::Screenshot(request) => match request {},
            LauncherRequest::Notification(request) => match request {},
            LauncherRequest::Events(request) => match request {},
            LauncherRequest::Settings(request) => crate::guide::settings(request),
            LauncherRequest::Theme(request) => match request {},
            LauncherRequest::Icons(request) => match request {},
            LauncherRequest::Shortcut(request) => crate::guide::shortcuts(request),
            LauncherRequest::Plugin(request) => match request {},
            LauncherRequest::Host(request) => match request {},
            LauncherRequest::Update(request) => match request {},
            LauncherRequest::Restart(request) => match request {},
            LauncherRequest::Permission(request) => match request {},
            LauncherRequest::Guide(request) => crate::guide::run(request),
            LauncherRequest::Skill(request) => crate::skill::run(socket, &call, request),
            LauncherRequest::Status(request) => match request {},
        },
        // Nobody could confirm it in a window.
        Place::Window
            if spec.name() == "restart service"
                && window.is_unset()
                && Client::windows()?.is_empty() =>
        {
            crate::restart::without_window(socket, &call)
        }
        Place::Window
            if spec.name() == "edit"
                && window.is_unset()
                && std::env::var_os("GLADTERM_WINDOW").is_none() =>
        {
            crate::edit::run(socket, call)
        }
        Place::Window => window.get()?.command(&call, item),
        Place::Service => {
            let instance = if spec.object == Object::Terminal {
                resolve(&mut call, window)?
            } else {
                None
            };
            loop {
                let stream = crate::connect(socket).map_err(|e| {
                    Failure::new(
                        commands::Code::Failed,
                        format!("Cannot reach the GladTerm service ({e}). Start GladTerm first."),
                    )
                })?;
                if let Some(instance) = &instance {
                    same_service(&stream, instance)?;
                }
                match exchange(stream, &call, &mut item) {
                    // The service refused before any change. Once the user
                    // allows it, the same command may run.
                    Err(failure) if let Some(question) = failure.question => {
                        ask(window, question)?;
                    }
                    result => return result,
                }
            }
        }
    }
}

/// The commands of the launcher from before the catalog. A person needs no
/// permission. An agent needs the same as for the commands of the catalog.
pub fn permit_older(socket: &Path, local: bool, action: &str, args: &[String]) -> Result<()> {
    let (level, session) = match (action, args) {
        ("close", [id]) => (Level::Manage, Some(crate::session_id(id)?)),
        ("explain", [id, flag]) if flag == "--screen" => {
            (Level::Read, Some(crate::session_id(id)?))
        }
        ("open" | "run" | "codex" | "claude", _) => (Level::Input, None),
        // `permit_plugin` checks the plugin commands.
        ("stop" | "mobile", []) | ("share", _) => (Level::Manage, None),
        ("mobile", [flag]) if flag == "--control" => (Level::Manage, None),
        _ => return Ok(()),
    };
    // Naming the same socket is no way around the question.
    if !local
        && socket.canonicalize().ok()
            != gladterm_control::runtime_dir()?
                .join("control")
                .canonicalize()
                .ok()
    {
        return Ok(());
    }
    // The service finds the caller by its processes, not by the environment.
    // The command itself would fail in the same way without the service.
    let object = match session {
        Some(id) => crate::overview(socket)?["instance"]
            .as_str()
            .map(|instance| format!("{instance}:{id}")),
        None => None,
    };
    let query = Query {
        pid: std::process::id(),
        call: Call {
            command: action.to_owned(),
            args: [("arguments".to_owned(), args.into())]
                .into_iter()
                .collect(),
            target: Default::default(),
            focus: false,
            caller: std::env::var("GLADTERM_SESSION").ok(),
        },
        level,
        object,
        approved: false,
    };
    permit(socket, &query)
}

/// Check a command that runs without a window.
pub fn permit(socket: &Path, query: &Query) -> Result<()> {
    // Without a service or with an older one these commands stay as they were.
    let Authorized::Verdict(verdict) = authorize(socket, query)? else {
        return Ok(());
    };
    if verdict.caller.agent.is_none() {
        return Ok(());
    }
    decide(socket, query, verdict)
}

/// Follow the decision. A question gets one answer.
fn decide(socket: &Path, query: &Query, mut verdict: Verdict) -> Result<()> {
    if verdict.decision == Decision::Ask
        && let Some(question) = verdict.question
    {
        ask(&Selected::default(), question)?;
        // This also takes back a permission for once, so that the next command
        // asks again.
        verdict = match authorize(socket, query)? {
            Authorized::Verdict(verdict) if verdict.decision != Decision::Ask => verdict,
            _ => {
                return Err(Failure::denied(
                    "No window of this GladTerm service is open to ask for the user's permission.",
                )
                .into());
            }
        }
    }
    match verdict.decision {
        Decision::Allow => Ok(()),
        Decision::Deny(reason) => Err(Failure::denied(reason).into()),
        Decision::Ask => Err(Failure::denied("This needs the user's permission.").into()),
    }
}

pub enum Authorized {
    /// Then there is no agent in a terminal of GladTerm either.
    NoService,
    /// It cannot decide.
    OlderService,
    Verdict(Verdict),
}

/// Any other error must not count as a permission.
pub fn authorize(socket: &Path, query: &Query) -> Result<Authorized> {
    let mut request = serde_json::to_value(query)?;
    request["op"] = "authorize".into();
    // An idle service that stops drops its connections and its questions.
    // Ask again until it is gone or the next one answers.
    let deadline = Instant::now() + Duration::from_secs(4);
    let reply = loop {
        let stream = match crate::connect(socket) {
            Ok(stream) => stream,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
                ) =>
            {
                return Ok(Authorized::NoService);
            }
            Err(e) => return Err(crate::no_connection(socket, &e).into()),
        };
        match crate::converse(stream, &request) {
            Ok(reply) => break reply,
            Err(e) if Instant::now() >= deadline => return Err(crate::unanswered(e).into()),
            Err(_) => thread::sleep(Duration::from_millis(10)),
        }
    };
    match reply["error"].as_str() {
        None => Ok(Authorized::Verdict(serde_json::from_value(reply)?)),
        Some(e) if e.starts_with("unknown variant `authorize`") => Ok(Authorized::OlderService),
        Some(e) => Err(e.into()),
    }
}

/// The service of this terminal knows its agent, whatever --socket says.
pub fn own_service(socket: &Path) -> PathBuf {
    std::env::var_os("GLADTERM_SOCKET").map_or_else(|| socket.to_owned(), PathBuf::from)
}

/// Show a question in the window with the calling terminal, or in any window if
/// none has it.
fn ask(window: &Selected, question: u64) -> std::result::Result<(), Failure> {
    let ask = |client: &Client| {
        client.ask(question).map_err(|e| match e.code {
            // The command itself still waits for this answer.
            commands::Code::Unknown => Failure::denied(
                "The window closed or does not answer, so nobody allowed this. Nothing was done.",
            ),
            _ => e,
        })
    };
    if let Ok(client) = window.get() {
        return ask(client);
    }
    let other = Client::windows()?
        .first()
        .and_then(|info| Client::connect(Some(info.window)).ok())
        .ok_or_else(|| {
            Failure::denied(
                "This needs the user's permission, but no GladTerm window is open to ask for it.",
            )
        })?;
    ask(&other)
}

/// `plugin install` and `plugin remove` are older than the catalog and run
/// without the service. Ask it whether an agent calls, as for other commands.
pub fn permit_plugin(socket: &Path, op: &str, file: &str) -> Result<()> {
    let socket = &own_service(socket);
    let caller = std::env::var("GLADTERM_SESSION").ok();
    let file = if op == "install" {
        json!(absolute(file)?)
    } else {
        json!(file)
    };
    let query = Query {
        pid: std::process::id(),
        call: Call {
            command: format!("plugin {op}"),
            args: [("file".to_owned(), file)].into_iter().collect(),
            target: Default::default(),
            focus: false,
            caller: caller.clone(),
        },
        level: Level::Manage,
        object: None,
        approved: false,
    };
    match authorize(socket, &query)? {
        Authorized::NoService => Ok(()),
        Authorized::Verdict(verdict) => decide(socket, &query, verdict),
        // An older service cannot decide, but it knows the agents.
        Authorized::OlderService => {
            match older_agent(&crate::overview(socket)?, caller.as_deref()) {
                None => Ok(()),
                Some(agent) => Err(Failure::denied(format!(
                    "{agent} needs the user's permission. The running GladTerm service is older and cannot ask for it. Restart it with gladterm restart service."
                ))
                .into()),
            }
        }
    }
}

/// Copy a regular file, so that later changes to it do not matter.
pub fn snapshot(file: &str) -> io::Result<File> {
    // Without this a named pipe blocks.
    let mut source = no_wait(File::options().read(true)).open(file)?;
    if !source.metadata()?.is_file() {
        return Err(io::Error::other("choose a regular file"));
    }
    let mut copy = tempfile::tempfile()?;
    io::copy(&mut source, &mut copy)?;
    copy.rewind()?;
    Ok(copy)
}

/// The agent in the terminal INSTANCE:SESSION.
pub fn older_agent<'a>(overview: &'a Value, caller: Option<&str>) -> Option<&'a str> {
    let (instance, session) = caller?.split_once(':')?;
    let session: u64 = session.parse().ok()?;
    if overview["instance"] != instance {
        return None;
    }
    let sessions = overview["sessions"].as_array()?;
    let own = sessions.iter().find(|entry| entry["id"] == session)?;
    own["agent"].as_str()
}

/// The service knows sessions only. Find the one in a pane or a tab, and
/// outside of GladTerm the one in the active pane. Returns the service that the
/// window names for it.
fn resolve(call: &mut Call, window: &Selected) -> std::result::Result<Option<String>, Failure> {
    let target = call.target;
    if target.session.is_some() {
        return Ok(None);
    }
    if target.current && call.caller.is_none() {
        return Err(Failure::usage(
            "--current needs a GladTerm terminal. Use --session N.",
        ));
    }
    let own = target.pane.is_none() && target.tab.is_none();
    if own && (target.current || window.id.is_none()) && call.caller.is_some() {
        return Ok(None);
    }
    let client = window.get().map_err(|e| {
        let failure = Failure::from(e);
        Failure {
            message: format!("{failure} Without a window use --session N, see terminal list."),
            ..failure
        }
    })?;
    let info = client.list()?;
    // As for the commands of a window, the caller's own pane comes first.
    let is_caller = |pane: &PaneInfo| {
        let token = format!("{}:{}", pane.instance, pane.session);
        !pane.watching && call.caller.as_deref() == Some(&token)
    };
    if own && info.panes.iter().any(is_caller) {
        return Ok(None);
    }
    let mut panes = info
        .panes
        .iter()
        .filter(|pane| match (target.pane, target.tab) {
            (Some(id), _) => pane.pane == id,
            (_, Some(tab)) => pane.tab == tab,
            _ => pane.active,
        });
    let pane = panes
        .next()
        .ok_or_else(|| Failure::missing("No terminal there. See pane list."))?;
    if panes.next().is_some() {
        return Err(Failure::usage(
            "This tab has several terminals. Use --pane N, see pane list.",
        ));
    }
    call.target = commands::Target {
        session: Some(pane.session),
        ..Default::default()
    };
    Ok(Some(pane.instance.clone()))
}

/// Every service counts its sessions from 1, and the next one can listen at the
/// same path. A connection stays with one service, so ask on that of the command.
fn same_service(stream: &UnixStream, instance: &str) -> std::result::Result<(), Failure> {
    let request = json!({"op":"programs"});
    let service = crate::converse(stream.try_clone()?, &request).map_err(crate::unanswered)?;
    if service["instance"] != instance {
        return Err(Failure::missing(
            "This terminal belongs to another GladTerm service. Choose that one with --socket.",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gladterm_control::UnixListener;
    use std::io::BufRead;

    #[test]
    fn an_older_service_still_names_the_agent() {
        let overview = json!({"instance": "a", "sessions": [
            {"id": 1, "agent": null}, {"id": 2, "agent": "claude"},
        ]});
        assert_eq!(older_agent(&overview, Some("a:2")), Some("claude"));
        for person in [None, Some("a:1"), Some("b:2"), Some("a:3")] {
            assert_eq!(older_agent(&overview, person), None);
        }
    }

    #[test]
    fn a_new_service_gets_no_command_for_a_pane_of_the_old_one() {
        let (client, server) = UnixStream::pair().unwrap();
        thread::scope(|scope| {
            scope.spawn(move || {
                let mut line = String::new();
                io::BufReader::new(&server).read_line(&mut line).unwrap();
                assert!(line.contains("programs"), "{line}");
                (&server).write_all(b"{\"instance\":\"new\"}\n").unwrap();
            });
            let refused = same_service(&client, "old").unwrap_err();
            assert_eq!(refused.code, commands::Code::Missing);
        });
    }

    #[test]
    fn a_service_that_stops_does_not_fail_the_question() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("control");
        let query = Query {
            pid: 1,
            call: Call {
                command: "open".into(),
                args: Default::default(),
                target: Default::default(),
                focus: false,
                caller: None,
            },
            level: Level::Input,
            object: None,
            approved: false,
        };
        let listen = || UnixListener::bind(&socket).unwrap();
        thread::scope(|scope| {
            let old = listen();
            scope.spawn(|| {
                drop(old.accept().unwrap());
                std::fs::remove_file(&socket).unwrap();
                drop(old);
            });
            assert!(matches!(
                authorize(&socket, &query),
                Ok(Authorized::NoService)
            ));
        });
        // Only an answer of the next service counts.
        thread::scope(|scope| {
            let service = listen();
            scope.spawn(move || {
                drop(service.accept().unwrap());
                let (mut client, _) = service.accept().unwrap();
                io::BufReader::new(&client)
                    .read_line(&mut String::new())
                    .unwrap();
                client.write_all(b"{\"error\":\"no\"}\n").unwrap();
            });
            let answer = authorize(&socket, &query);
            assert!(answer.is_err_and(|e| e.to_string() == "no"));
        });
    }
}
