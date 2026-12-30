//! End every session and start the installed service. It speaks only the
//! requests that every earlier service knows.
use super::{
    Result, client, connect, converse, failure, lock_runtime, no_connection, process,
    skill::started_by_agent, start_locked, unanswered, wait_for_end,
};
use gladterm_control::{
    SocketFile, UnixStream,
    commands::{
        Call, Code, Failure, find,
        restart::{Restart, seen},
        update::Build,
    },
    is_fixed_installation, program_name,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// One connection to one service. Another one can take the socket at any time,
/// and its sessions can have the same numbers.
struct Service<'a> {
    socket: &'a Path,
    node: SocketFile,
    stream: UnixStream,
}

impl<'a> Service<'a> {
    fn connect(socket: &'a Path) -> Result<Self> {
        let no_service = |e| no_connection(socket, &e);
        Ok(Self {
            node: SocketFile::open(socket).map_err(no_service)?,
            stream: connect(socket).map_err(no_service)?,
            socket,
        })
    }

    fn call(&self, request: &Value) -> Result<Value> {
        converse(self.stream.try_clone()?, request)
    }

    fn sessions(&self) -> Result<(String, Vec<Value>)> {
        let list = self
            .call(&json!({"op":"list", "agents": false}))
            .map_err(unanswered)?;
        if let Some(e) = Failure::reply(&list) {
            return Err(unanswered(Failure::from(e).into()).into());
        }
        let instance = list["instance"]
            .as_str()
            .ok_or("Missing service identity")?;
        let sessions = list["sessions"].as_array().ok_or("Missing session list")?;
        Ok((instance.to_owned(), sessions.clone()))
    }

    /// The program in a session, as `seen` takes it.
    fn program(&self, session: &Value) -> Result<Option<Option<String>>> {
        if session["exit"].is_string() {
            return Ok(None);
        }
        let reply = self
            .call(&json!({"op":"foreground", "id": session["id"], "check_idle": true}))
            .map_err(unanswered)?;
        let program = reply["target"]["program"].as_str().map(str::to_owned);
        Ok((reply["idle_shell"] != true).then_some(program))
    }

    fn end(self, sessions: Vec<u64>) -> Result<()> {
        for id in sessions {
            // An error in the reply is fine, because it can end by itself. The
            // service refuses to stop if one is left.
            self.call(&json!({"op":"close", "id": id}))?;
        }
        let reply = self.call(&json!({"op":"stop_idle"}))?;
        if let Some(e) = Failure::reply(&reply) {
            return Err(Failure::from(e).into());
        }
        drop(self.stream);
        wait_for_end(self.socket, &self.node)
    }
}

fn ids(sessions: &[Value]) -> Vec<u64> {
    sessions.iter().filter_map(|s| s["id"].as_u64()).collect()
}

/// The desktop confirms in its window. An agent that calls this by itself has
/// nobody's consent, unless its parent is the desktop of this installation.
pub fn from_desktop(bin: &Path, socket: &Path, instance: &str, confirmed: &[String]) -> Result<()> {
    let real = |path: PathBuf| path.canonicalize().ok();
    let parent = process::identity(std::process::id())
        .and_then(|own| process::executable(own.parent))
        .and_then(real);
    let desktop = real(client(bin, "gpui")?.get_program().into());
    if parent.is_none() || parent != desktop {
        let mut call = Call::new(find("restart service").unwrap());
        call.caller = None;
        if started_by_agent(socket, &call)? {
            return Err("Only the user restarts the service. Nothing was ended.".into());
        }
    }
    service(bin, socket, instance, confirmed)
}

/// End the sessions that the user has seen. A session or a program that started
/// since then stops the restart before anything ends.
fn service(bin: &Path, socket: &Path, instance: &str, confirmed: &[String]) -> Result<()> {
    let program = bin.join(program_name("gladtermd"));
    if !program.is_file() {
        return Err(format!(
            "Missing {}. Reinstall GladTerm. Nothing was ended.",
            program.display()
        )
        .into());
    }
    let folder = socket.parent().ok_or("Use an absolute socket path")?;
    // No other window starts or stops the service in the meantime.
    let _lock = lock_runtime(folder)?;
    let service = Service::connect(socket)?;
    let (current, sessions) = service.sessions()?;
    if current != instance {
        return Err("The service was replaced meanwhile. Nothing was ended.".into());
    }
    for session in &sessions {
        let id = session["id"].as_u64().ok_or("Missing session number")?;
        let of_id = |seen: &&String| seen.split('-').next() == Some(&id.to_string());
        let Some(before) = confirmed.iter().find(of_id) else {
            return Err(
                format!("Session {id} started meanwhile. Nothing was ended. Try again.").into(),
            );
        };
        // The desktop of 1.0.0-alpha.1 passes only the numbers.
        if !before.contains('-') {
            continue;
        }
        let program = service.program(session)?;
        if program.is_some() && *before != seen(id, program.as_ref().map(Option::as_deref)) {
            return Err(format!(
                "Another program runs in session {id} now. Nothing was ended. Try again."
            )
            .into());
        }
    }
    service.end(ids(&sessions))?;
    if !start_locked(bin, socket)? {
        return Err("Another service started in its place. Check gladterm update status.".into());
    }
    Ok(())
}

/// End the service of the programs in this folder with all its sessions, for the
/// installer. Another copy, such as a portable one, can own the socket instead.
pub fn end(folder: &Path) -> Result<()> {
    let runtime = gladterm_control::runtime_dir_of(folder);
    let socket = runtime.join("control");
    // An agent can start this command, or an installer, by itself.
    if started_by_agent(&socket, &Call::new(find("restart service").unwrap()))? {
        return Err("Only the user ends all sessions. Nothing was ended.".into());
    }
    let _lock = lock_runtime(&runtime)?;
    let service = Service::connect(&socket)?;
    let pid = gladterm_control::peer_pid(&service.stream)?;
    let program = process::executable(pid).ok_or("Cannot find the program of the service.")?;
    let own = program.parent().ok_or("The service has no folder.")?;
    if own.canonicalize()? != folder.canonicalize()? {
        return Err(format!(
            "The service runs from {}. Nothing was ended.",
            own.display()
        )
        .into());
    }
    let (_, sessions) = service.sessions()?;
    service.end(ids(&sessions))
}

fn describe(session: &Value, program: Option<Option<&str>>) -> String {
    let text = |key: &str| {
        let value = session[key].as_str()?;
        Some(
            value
                .chars()
                .filter(|c| !c.is_control())
                .collect::<String>(),
        )
    };
    let id = &session["id"];
    let state = match program {
        None if session["exit"].is_string() => "finished".into(),
        None => "idle shell".into(),
        Some(None) => "status unknown".into(),
        Some(Some(name)) => format!("{name} runs"),
    };
    let mut line = format!("Session {id} · {state}");
    if let Some(folder) = text("directory") {
        line += &format!(" · {folder}");
    }
    if session["controlled"] == true {
        line += " · in use by another client";
    }
    line
}

/// Whether the service has the version of this program.
fn is_running(socket: &Path) -> bool {
    let mut call = Call::new(find("update service").unwrap());
    call.caller = None;
    gladterm_control::stream(socket)
        .ok()
        .and_then(|stream| gladterm_control::exchange(stream, &call, |_| Ok(())).ok())
        .and_then(|value| serde_json::from_value::<Build>(value).ok())
        .is_some_and(|build| !build.differs(&Build::parse(env!("GLADTERM_VERSION"))))
}

/// `gladterm restart service` while no window is open to ask in.
pub fn without_window(socket: &Path, request: &Call) -> std::result::Result<Value, Failure> {
    let own = gladterm_control::runtime_dir()?.join("control");
    // Windows cannot resolve the path of a socket itself.
    let folder = |path: &Path| path.parent()?.canonicalize().ok();
    if socket.file_name() != own.file_name()
        || folder(socket).is_none_or(|dir| Some(dir) != folder(&own))
    {
        return Err(Failure::denied(
            "This restarts only the local service. Run it on its own computer without --socket.",
        ));
    }
    let open = Service::connect(socket).map_err(failure)?;
    let (instance, sessions) = open.sessions().map_err(failure)?;
    if started_by_agent(socket, request).map_err(failure)? {
        return Err(Failure::denied(
            "Only the user restarts the service. Ask the user to run gladterm restart service.",
        ));
    }
    let inside = request
        .caller
        .as_deref()
        .and_then(|caller| caller.split_once(':'));
    if inside.is_some_and(|(service, _)| service == instance) {
        return Err(Failure::denied(
            "This terminal would end, too. Run the command outside of GladTerm.",
        ));
    }
    let executable = gladterm_control::executable()?;
    let bin = executable.parent().unwrap();
    let same = is_running(socket);
    if same && is_fixed_installation(bin) {
        return Err(Failure::new(
            Code::Failed,
            "This copy of GladTerm always starts the same version, which already runs. Run the command of the new version, such as the new AppImage. Nothing was ended.",
        ));
    }
    let confirmed = match request.args.get("yes").and_then(Value::as_str) {
        Some(yes) => {
            let seen = yes.strip_prefix(&format!("{instance}:")).ok_or_else(|| {
                Failure::usage("This value belongs to another service. Run the command without --yes to see the list.")
            })?;
            let seen: Vec<_> = seen.split_terminator('.').map(str::to_owned).collect();
            if seen.iter().any(|seen| !seen.contains('-')) {
                return Err(Failure::usage("Copy the whole value after --yes."));
            }
            seen
        }
        None if sessions.is_empty() => vec![],
        None => {
            let (mut lines, mut list) = (vec![], vec![]);
            for session in &sessions {
                let program = open.program(session).map_err(failure)?;
                let program = program.as_ref().map(Option::as_deref);
                lines.push(describe(session, program));
                list.extend(session["id"].as_u64().map(|id| seen(id, program)));
            }
            // PowerShell would split the value at a comma.
            let value = format!("{instance}:{}", list.join("."));
            let same = if same {
                "\nThe service already has the version of this command. A restart does not change it."
            } else {
                ""
            };
            return Err(Failure::usage(format!(
                "This ends {} terminals:\n{}{same}\nTo end them and restart the service, add --yes {value}",
                lines.len(),
                lines.join("\n")
            )));
        }
    };
    drop(open);
    service(bin, socket, &instance, &confirmed).map_err(failure)?;
    serde_json::to_value(Restart::restarted())
        .map_err(|e| Failure::new(Code::Failed, e.to_string()))
}
