//! `gladterm GROUP COMMAND`: read the command line, send the command to a
//! window or the service and print the result.
use crate::Result;
use gladterm_control::{
    Client, Request, WindowInfo,
    commands::{self, Call, Failure, LauncherRequest, Object, Place},
    exchange,
};
use serde_json::Value;
use std::{
    cell::OnceCell,
    io::{self, Write},
    path::Path,
};

/// The name or path with which the user started this program.
pub fn program() -> String {
    std::env::args().next().unwrap_or_else(|| "gladterm".into())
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
            LauncherRequest::Skill(request) => match request {},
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
    let info: WindowInfo =
        serde_json::from_value(window.get()?.call(Request::List)?).map_err(io::Error::from)?;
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
