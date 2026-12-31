//! `gladterm GROUP COMMAND`: read the command line, send the command to a
//! window or the service and print the result.
use crate::Result;
use gladterm_control::{
    Client, PaneInfo, UnixStream,
    commands::{self, Call, Failure, LauncherRequest, Object, Place, pane::PaneList},
    exchange,
    file::no_wait,
    permission::{Decision, Level, Query, Verdict},
};
use serde_json::{Value, json};
use std::{
    cell::{OnceCell, RefCell},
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
        && args
            .get(1)
            .is_some_and(|name| matches!(name.as_str(), "install" | "list" | "remove" | "replay"));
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
    /// The service that the session numbers of a script come from.
    service: RefCell<Option<String>>,
}

impl From<Client> for Selected {
    fn from(client: Client) -> Self {
        Self {
            id: None,
            client: client.into(),
            service: RefCell::default(),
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

    /// Remember the local service of the session numbers in a list of panes.
    pub fn listed(&self, reply: &Value) {
        let panes = reply["panes"].as_array().into_iter().flatten();
        let mut local = panes.filter(|pane| pane["host"].is_null());
        if let Some(instance) = local.find_map(|pane| pane["instance"].as_str()) {
            self.service.replace(Some(instance.to_owned()));
        }
    }
}

/// Run one command. Lua uses the same path.
pub fn send(
    socket: &Path,
    window: &Selected,
    mut call: Call,
    item: impl FnMut(Value) -> io::Result<()>,
) -> std::result::Result<Value, Failure> {
    let spec = call.spec()?;
    // A script can choose several.
    call.target.check(spec)?;
    // An older service or window starts the command before it reads this.
    commands::time_limit(call.args.get("timeout").and_then(Value::as_f64))?;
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
        Place::Window => {
            let reply = window.get()?.command(&call, item)?;
            if spec.name() == "pane list" {
                window.listed(&reply);
            }
            Ok(reply)
        }
        Place::Service => {
            let ask = |question| ask(window, question);
            let known = window.service.borrow().clone();
            let mut instance = None;
            // `terminal new` and `terminal list` give new numbers.
            let gives = spec.object != Object::Terminal;
            if gives && spec.group != "terminal" {
                return deliver(socket, &call, None, ask, item);
            }
            if !gives {
                instance = resolve(&mut call, window)?.or_else(|| known.clone());
            }
            let reply = deliver(socket, &call, Some(&mut instance), ask, item);
            if known.is_none() || gives && reply.is_ok() {
                window.service.replace(instance);
            }
            reply
        }
    }
}

/// Send a command to the service, and again once the user allowed it. A target
/// `Some(None)` belongs to the service that answers first, and learns its name.
fn deliver(
    socket: &Path,
    call: &Call,
    mut target: Option<&mut Option<String>>,
    mut ask: impl FnMut(u64) -> std::result::Result<(), Failure>,
    mut item: impl FnMut(Value) -> io::Result<()>,
) -> std::result::Result<Value, Failure> {
    loop {
        let stream = crate::connect(socket).map_err(|e| {
            Failure::new(
                commands::Code::Failed,
                format!("Cannot reach the GladTerm service ({e}). Start GladTerm first."),
            )
        })?;
        if let Some(instance) = target.as_deref_mut() {
            same_service(&stream, instance)?;
        }
        match exchange(stream, call, &mut item) {
            // The service refused before any change. Once the user allows it, the
            // same command may run.
            Err(failure) if let Some(question) = failure.question => ask(question)?,
            result => return result,
        }
    }
}

/// Send a request of the launcher to the service whose permission it has.
pub fn send_to(socket: &Path, mut instance: Option<String>, request: &Value) -> Result<Value> {
    let stream = crate::connect(socket).map_err(|e| crate::no_connection(socket, &e))?;
    if instance.is_some() {
        same_service(&stream, &mut instance)?;
    }
    let response = crate::converse(stream, request)?;
    match Failure::reply(&response) {
        Some(e) => Err(Failure::from(e).into()),
        None => Ok(response),
    }
}

/// The commands of the launcher from before the catalog. A person needs no
/// permission. An agent needs the same as for the commands of the catalog. Returns
/// the service that has the session of the command.
pub fn permit_older(
    socket: &Path,
    local: bool,
    action: &str,
    args: &[String],
) -> Result<Option<String>> {
    let (level, session) = match (action, args) {
        ("close", [id]) => (Level::Manage, Some(crate::session_id(id)?)),
        ("explain", [id, flag]) if flag == "--screen" => {
            (Level::Read, Some(crate::session_id(id)?))
        }
        ("open" | "run" | "codex" | "claude", _) => (Level::Input, None),
        // `permit_plugin` checks the plugin commands.
        ("stop" | "mobile", []) | ("share", _) => (Level::Manage, None),
        ("mobile", [flag]) if flag == "--control" => (Level::Manage, None),
        _ => return Ok(None),
    };
    // Naming the same socket is no way around the question.
    if !local
        && socket.canonicalize().ok()
            != gladterm_control::runtime_dir()?
                .join("control")
                .canonicalize()
                .ok()
    {
        return Ok(None);
    }
    // The service finds the caller by its processes, not by the environment.
    // The command itself would fail in the same way without the service.
    let instance = match session {
        Some(_) => crate::overview(socket)?["instance"]
            .as_str()
            .map(str::to_owned),
        None => None,
    };
    let object = instance
        .as_ref()
        .zip(session)
        .map(|(instance, id)| format!("{instance}:{id}"));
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
            plugin: None,
            instance: None,
        },
        level,
        object,
        approved: false,
    };
    permit(socket, &query)?;
    Ok(instance)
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
            plugin: None,
            instance: None,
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
    if let Some(tab) = target.tab {
        // The older list below leaves out the terminals of other hosts.
        let list = Call {
            caller: call.caller.clone(),
            ..Call::new(commands::find("pane list").unwrap())
        };
        let list = client.command(&list, |_| Ok(()))?;
        let list = serde_json::from_value(list).map_err(io::Error::from)?;
        let (session, instance) = terminal_in(list, tab)?;
        call.target = commands::Target {
            session: Some(session),
            ..Default::default()
        };
        return Ok(Some(instance));
    }
    let info = client.list()?;
    // As for the commands of a window, the caller's own pane comes first.
    let is_caller = |pane: &PaneInfo| {
        let token = format!("{}:{}", pane.instance, pane.session);
        !pane.watching && call.caller.as_deref() == Some(&token)
    };
    if own && info.panes.iter().any(is_caller) {
        return Ok(None);
    }
    let pane = info
        .panes
        .iter()
        .find(|pane| target.pane.map_or(pane.active, |id| pane.pane == id))
        .ok_or_else(|| Failure::missing("No terminal there. See pane list."))?;
    call.target = commands::Target {
        session: Some(pane.session),
        ..Default::default()
    };
    Ok(Some(pane.instance.clone()))
}

/// The session and the service of the only terminal in this tab.
fn terminal_in(list: PaneList, tab: usize) -> std::result::Result<(u64, String), Failure> {
    let panes = list
        .panes
        .into_iter()
        .filter(|pane| pane.tab == tab && pane.session.is_some());
    let pane = commands::Target::only_terminal(panes)?;
    if pane.host.is_some() {
        return Err(Failure::denied(
            "This terminal runs on another host. Use gladterm there.",
        ));
    }
    let known = pane.session.zip(pane.instance);
    known.ok_or_else(|| Failure::missing("No terminal there. See pane list."))
}

/// Every service counts its sessions from 1, and the next one can listen at the
/// same path. A connection stays with one service, so ask on that of the command.
/// Even dev.8 answers `list` with the name of the service.
fn same_service(
    stream: &UnixStream,
    instance: &mut Option<String>,
) -> std::result::Result<(), Failure> {
    let request = json!({"op":"list"});
    let mut service = crate::converse(stream.try_clone()?, &request).map_err(crate::unanswered)?;
    let now: Option<String> =
        serde_json::from_value(service["instance"].take()).unwrap_or_default();
    if now.is_none() || instance.is_some() && *instance != now {
        return Err(Failure::missing(
            "This terminal belongs to another GladTerm service. Choose that one with --socket.",
        ));
    }
    *instance = now;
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

    /// Answer the requests of each connection to this socket. Returns them.
    fn serve(listener: &UnixListener, answers: &[&[&str]]) -> Vec<String> {
        let mut seen = Vec::new();
        for answers in answers {
            let (stream, _) = listener.accept().unwrap();
            let mut answers = answers.iter();
            for line in io::BufReader::new(&stream)
                .lines()
                .map_while(io::Result::ok)
            {
                seen.push(line);
                let Some(answer) = answers.next() else { break };
                (&stream).write_all(answer.as_bytes()).unwrap();
            }
        }
        seen
    }

    #[test]
    fn a_new_service_gets_no_command_for_a_terminal_of_the_old_one() {
        const OLD: &str = "{\"instance\":\"old\"}\n";
        const NEW: &str = "{\"instance\":\"new\"}\n";
        const ASK: &str = "{\"error\":\"ask\",\"code\":\"denied\",\"question\":5}\n";
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("control");
        let listener = UnixListener::bind(&socket).unwrap();
        let mut call = Call::new(commands::find("terminal close").unwrap());
        call.target.session = Some(3);
        let ask = |question| {
            assert_eq!(question, 5);
            Ok(())
        };
        thread::scope(|scope| {
            // The service changes while the user answers. Only the first one gets
            // the command, both for --session N and for a pane.
            for mut target in [None, Some("old".to_owned())] {
                let server = scope.spawn(|| serve(&listener, &[&[OLD, ASK], &[NEW]]));
                let refused = deliver(&socket, &call, Some(&mut target), ask, |_| Ok(()));
                assert_eq!(refused.unwrap_err().code, commands::Code::Missing);
                let seen = server.join().unwrap();
                assert_eq!(seen.len(), 3, "{seen:?}");
                assert!(seen[1].contains("terminal close") && seen[2].contains("list"));
            }
            // It had changed before the command.
            let server = scope.spawn(|| serve(&listener, &[&[NEW]]));
            let mut old = Some("old".to_owned());
            deliver(&socket, &call, Some(&mut old), ask, |_| Ok(())).unwrap_err();
            assert_eq!(server.join().unwrap().len(), 1);
            // `gladterm close ID` asks for the permission on another connection.
            let server = scope.spawn(|| serve(&listener, &[&[NEW]]));
            let close = json!({"op":"close", "id":3});
            send_to(&socket, Some("old".to_owned()), &close).unwrap_err();
            assert_eq!(server.join().unwrap().len(), 1);
            // dev.8 knows `list` but not `programs`.
            let server = scope.spawn(|| serve(&listener, &[&[OLD, "{\"ok\":true}\n"]]));
            send_to(&socket, Some("old".to_owned()), &close).unwrap();
            let seen = server.join().unwrap();
            assert_eq!(seen, [json!({"op":"list"}).to_string(), close.to_string()]);
        });
    }

    #[test]
    fn a_terminal_of_another_host_counts_in_its_tab() {
        let pane = |tab, session: Option<u64>, host: Option<&str>| {
            json!({"pane":1, "tab":tab, "kind":"terminal", "session":session, "instance":"i",
                "host":host, "title":"", "active":false, "visible":true, "zoomed":false,
                "stack":[], "watching":false, "rows":1, "cols":1})
        };
        let list = json!({"window":1, "panes":[
            pane(1, Some(3), None), pane(1, Some(3), Some("server")),
            pane(2, Some(4), Some("server")),
            pane(3, Some(5), None), pane(3, None, None),
        ]});
        let find = |tab| terminal_in(serde_json::from_value(list.clone()).unwrap(), tab);
        assert!(find(1).unwrap_err().message.contains("several terminals"));
        assert!(find(2).unwrap_err().message.contains("another host"));
        assert_eq!(find(3).unwrap(), (5, "i".to_owned()));
        assert_eq!(find(4).unwrap_err().code, commands::Code::Missing);
    }

    #[test]
    fn a_wrong_time_limit_is_refused_before_anything_is_sent() {
        let mut call = Call::new(commands::find("terminal run").unwrap());
        call.args.insert("timeout".to_owned(), json!(-1.0));
        let nobody = Path::new("/nonexistent/control");
        let refused = send(nobody, &Selected::default(), call, |_| Ok(()));
        assert_eq!(refused.unwrap_err().code, commands::Code::Usage);
    }

    #[test]
    fn a_list_of_panes_names_the_service_of_its_sessions() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("control");
        let listener = UnixListener::bind(&socket).unwrap();
        let script = Selected::default();
        script.listed(&json!({"panes":[
            {"session":1, "instance":"far", "host":"server"}, {"session":1, "instance":"old"},
        ]}));
        let mut call = Call::new(commands::find("terminal close").unwrap());
        call.target.session = Some(1);
        let refused = thread::scope(|scope| {
            let server = scope.spawn(|| serve(&listener, &[&["{\"instance\":\"new\"}\n"]]));
            let refused = send(&socket, &script, call.clone(), |_| Ok(()));
            assert_eq!(server.join().unwrap().len(), 1);
            refused.unwrap_err()
        });
        assert_eq!(refused.code, commands::Code::Missing);
        // A script can name a pane and a tab at once.
        (call.target.session, call.target.pane, call.target.tab) = (None, Some(1), Some(2));
        let refused = send(&socket, &script, call, |_| Ok(())).unwrap_err();
        assert!(refused.message.starts_with("Choose one of"));
    }

    #[test]
    fn a_script_keeps_the_service_of_its_session_numbers() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("control");
        let listener = UnixListener::bind(&socket).unwrap();
        let script = Selected::default();
        let run = |command: &str| {
            let mut call = Call::new(commands::find(command).unwrap());
            if command == "terminal close" {
                call.target.session = Some(1);
            }
            send(&socket, &script, call, |_| Ok(()))
        };
        thread::scope(|scope| {
            const OLD: &str = "{\"instance\":\"old\"}\n";
            const NEW: &str = "{\"instance\":\"new\"}\n";
            const DONE: &str = "{\"accepted\":null}\n{\"ok\":null}\n";
            const FAILED: &str = "{\"error\":\"busy\",\"code\":\"failed\"}\n";
            let connections: &[&[&str]] = &[
                &[OLD, DONE],
                &[NEW],
                &[NEW, FAILED],
                &[NEW],
                &[NEW, DONE],
                &[NEW, DONE],
            ];
            let server = scope.spawn(|| serve(&listener, connections));
            // Another service has a session 1 as well. If the list fails, the
            // script still has the old numbers.
            let close = "terminal close";
            let list = "terminal list";
            let done = [list, close, list, close, list, close].map(|name| run(name).is_ok());
            assert_eq!(server.join().unwrap().len(), 10);
            assert_eq!(done, [true, false, false, false, true, true]);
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
                plugin: None,
                instance: None,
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
