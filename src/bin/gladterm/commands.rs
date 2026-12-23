//! `gladterm GROUP COMMAND`: read the command line, send the command to a
//! window or the service and print the result.
use crate::Result;
use gladterm_control::{
    Client, Request, WindowInfo,
    commands::{self, Call, Failure, LauncherRequest, Object, Place},
    exchange,
    permission::{Decision, Level, Query, Verdict},
};
use serde_json::{Value, json};
use std::{
    cell::OnceCell,
    io::{self, Write},
    path::{Path, PathBuf, absolute},
};

/// The name or path with which the user started this program.
pub fn program() -> String {
    std::env::args().next().unwrap_or_else(|| "gladterm".into())
}

/// All commands, for people and for docs/commands.md.
pub fn list(args: &[String]) -> Result<()> {
    match args {
        [] => {
            for spec in commands::GROUPS.iter().flat_map(|group| group.commands()) {
                writeln!(io::stdout(), "{:<28} {}", spec.name(), spec.summary())?;
            }
        }
        [flag] if flag == "--markdown" => print!("{}", commands::reference()),
        _ => return Err(Failure::usage("Usage: gladterm commands [--markdown]").into()),
    }
    Ok(())
}

/// Candidates for the shell completions in `shell/`, one per line.
pub fn complete(words: &[String]) -> Result<()> {
    for name in commands::complete(words) {
        writeln!(io::stdout(), "{name}")?;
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
            print!("{}", commands::group_help(group, &program()));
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
    let json = rest
        .iter()
        .take_while(|word| *word != "--")
        .any(|word| word == "--json");
    let result = commands::parse(spec, rest)
        .map_err(|failure| Failure {
            message: format!(
                "{}\nRun {} {} --help.",
                failure.message,
                program(),
                spec.name()
            ),
            ..failure
        })
        .and_then(|parsed| {
            if parsed.help {
                print!("{}", spec.usage(&program()));
                return Ok(());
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
            let text = if json {
                value.to_string()
            } else {
                (spec.show)(value).map_err(|e| {
                    Failure::new(
                        commands::Code::Failed,
                        format!("Unexpected result ({e}). Restart GladTerm after an update."),
                    )
                })?
            };
            if text.is_empty() {
                return Ok(());
            }
            // A pager or head can close the pipe early.
            match writeln!(io::stdout(), "{text}") {
                Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
                result => Ok(result?),
            }
        });
    result.map_err(|failure| {
        if json {
            // Same stream as the text of other errors, but with its code.
            let line = serde_json::to_string(&failure).unwrap_or(failure.message);
            Failure::new(failure.code, line).into()
        } else {
            failure.into()
        }
    })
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
    pub fn get(&self) -> io::Result<&Client> {
        if self.client.get().is_none() {
            let _ = self.client.set(Client::connect(self.id)?);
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
            LauncherRequest::Git(request) => match request {},
            LauncherRequest::Search(request) => match request {},
            LauncherRequest::Screenshot(request) => match request {},
            LauncherRequest::Notification(request) => match request {},
            LauncherRequest::Events(request) => match request {},
            LauncherRequest::Settings(request) => match request {},
            LauncherRequest::Theme(request) => match request {},
            LauncherRequest::Icons(request) => match request {},
            LauncherRequest::Shortcut(request) => match request {},
            LauncherRequest::Plugin(request) => match request {},
            LauncherRequest::Host(request) => match request {},
            LauncherRequest::Update(request) => match request {},
            LauncherRequest::Permission(request) => match request {},
            LauncherRequest::Skill(request) => crate::skill::run(socket, &call, request),
            LauncherRequest::Status(request) => match request {},
        },
        Place::Window => window.get()?.command(&call, item),
        Place::Service => {
            if spec.object == Object::Terminal {
                resolve(&mut call, window)?;
            }
            loop {
                let stream = crate::connect(socket).map_err(|e| {
                    Failure::new(
                        commands::Code::Failed,
                        format!("Cannot reach the GladTerm service ({e}). Start GladTerm first."),
                    )
                })?;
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
pub fn permit_older(socket: &Path, action: &str, args: &[String]) -> Result<()> {
    let first = args.first().map(String::as_str);
    if first.is_some_and(|word| matches!(word, "-h" | "--help")) {
        return Ok(());
    }
    let (level, session) = match (action, first) {
        ("close", Some(id)) => (Level::Manage, id.parse::<u64>().ok()),
        ("explain", Some(id)) if args.iter().any(|word| word == "--screen") => {
            (Level::Read, id.parse().ok())
        }
        ("open" | "run" | "codex" | "claude", _) => (Level::Input, None),
        ("stop" | "mobile" | "share", _) | ("plugin", Some("install" | "remove")) => {
            (Level::Manage, None)
        }
        _ => return Ok(()),
    };
    // The service finds the caller by its processes, not by the environment.
    let object = match session {
        Some(id) => match crate::overview(socket) {
            Ok(reply) => reply["instance"]
                .as_str()
                .map(|instance| format!("{instance}:{id}")),
            // The command itself reports this.
            Err(_) => return Ok(()),
        },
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
    loop {
        // Without a service or with an older one these commands stay as they were.
        let Some(verdict) = authorize(socket, &query) else {
            return Ok(());
        };
        if verdict.caller.agent.is_none() {
            return Ok(());
        }
        match (verdict.decision, verdict.question) {
            (Decision::Allow, _) => return Ok(()),
            (Decision::Deny(reason), _) => return Err(Failure::denied(reason).into()),
            (Decision::Ask, Some(question)) => ask(&Selected::default(), question)?,
            (Decision::Ask, None) => {
                return Err(Failure::denied("This needs the user's permission.").into());
            }
        }
    }
}

pub fn authorize(socket: &Path, query: &Query) -> Option<Verdict> {
    let mut request = serde_json::to_value(query).ok()?;
    request["op"] = "authorize".into();
    let reply = crate::call(socket, request).ok()?;
    serde_json::from_value(reply).ok()
}

/// Show a question in the window with the calling terminal, or in any window if
/// none has it.
fn ask(window: &Selected, question: u64) -> std::result::Result<(), Failure> {
    let ask = |client: &Client| client.ask(question);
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
    // The service of this terminal knows its agent, whatever --socket says.
    let own = std::env::var_os("GLADTERM_SOCKET").map(PathBuf::from);
    let socket = own.as_deref().unwrap_or(socket);
    if let Err(e) = crate::connect(socket)
        && matches!(
            e.kind(),
            io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
        )
    {
        // Without a service there is no agent in a terminal of GladTerm.
        return Ok(());
    }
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
    let mut request = serde_json::to_value(query)?;
    request["op"] = json!("authorize");
    let verdict: Verdict = match crate::call(socket, request) {
        Ok(reply) => serde_json::from_value(reply)?,
        // An older service cannot decide, but it knows the agents.
        Err(e) if e.to_string().starts_with("unknown variant `authorize`") => {
            return match older_agent(&crate::overview(socket)?, caller.as_deref()) {
                None => Ok(()),
                Some(agent) => Err(Failure::denied(format!(
                    "{agent} needs the user's permission. The running GladTerm service is older and cannot ask for it. End its sessions and restart it."
                ))
                .into()),
            };
        }
        Err(e) => return Err(e),
    };
    match (verdict.decision, verdict.question) {
        (Decision::Allow, _) => Ok(()),
        (Decision::Deny(reason), _) => Err(Failure::denied(reason).into()),
        (Decision::Ask, Some(question)) => {
            ask(&Selected::default(), question)?;
            // The answer closes the question. If it is still open, the window
            // belongs to another service and showed a different one.
            if crate::call(socket, json!({"op":"question","question":question})).is_ok() {
                return Err(Failure::denied(
                    "No window of this GladTerm service is open to ask for the user's permission.",
                )
                .into());
            }
            Ok(())
        }
        (Decision::Ask, None) => Err(Failure::denied("This needs the user's permission.").into()),
    }
}

/// The agent in the terminal INSTANCE:SESSION.
fn older_agent<'a>(overview: &'a Value, caller: Option<&str>) -> Option<&'a str> {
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
/// outside of GladTerm the one in the active pane.
fn resolve(call: &mut Call, window: &Selected) -> std::result::Result<(), Failure> {
    let target = call.target;
    if target.session.is_some() {
        return Ok(());
    }
    if target.current && call.caller.is_none() {
        return Err(Failure::usage(
            "--current needs a GladTerm terminal. Use --session N.",
        ));
    }
    let own = target.pane.is_none() && target.tab.is_none();
    if own && window.id.is_none() && call.caller.is_some() {
        return Ok(());
    }
    let client = window.get().map_err(|e| {
        Failure::missing(format!(
            "{e} Without a window use --session N, see terminal list."
        ))
    })?;
    let info: WindowInfo =
        serde_json::from_value(client.call(Request::List)?).map_err(io::Error::from)?;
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
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
