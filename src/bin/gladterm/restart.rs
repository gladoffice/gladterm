//! End every session and start the installed service. It speaks only the
//! requests that every earlier service knows.
use super::{Result, call, lock_runtime, skill::started_by_agent, start_local, stop_idle};
use gladterm_control::{
    commands::{Call, Code, Failure, restart::Restart},
    program_name,
};
use serde_json::{Value, json};
use std::path::Path;

fn sessions(socket: &Path) -> Result<(String, Vec<Value>)> {
    let list = call(socket, json!({"op":"list", "agents": false}))?;
    let instance = list["instance"]
        .as_str()
        .ok_or("Missing service identity")?;
    let sessions = list["sessions"].as_array().ok_or("Missing session list")?;
    Ok((instance.to_owned(), sessions.clone()))
}

fn ids(sessions: &[Value]) -> Vec<u64> {
    sessions.iter().filter_map(|s| s["id"].as_u64()).collect()
}

/// End the sessions that the user has seen. A session that started since then
/// stops the restart before anything ends.
pub fn service(bin: &Path, socket: &Path, instance: &str, confirmed: &[u64]) -> Result<()> {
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
    let lock = lock_runtime(folder)?;
    let (current, sessions) = sessions(socket)?;
    if current != instance {
        return Err("The service was replaced meanwhile. Nothing was ended.".into());
    }
    let sessions = ids(&sessions);
    if let Some(new) = sessions.iter().find(|id| !confirmed.contains(id)) {
        return Err(
            format!("Session {new} started meanwhile. Nothing was ended. Try again.").into(),
        );
    }
    for id in sessions {
        // It can end by itself. `stop_idle` refuses if one is left.
        let _ = call(socket, json!({"op":"close", "id": id}));
    }
    stop_idle(socket)?;
    drop(lock);
    start_local(bin, socket).map(drop)
}

fn describe(socket: &Path, session: &Value) -> String {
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
    let state = if session["exit"].is_string() {
        "finished".to_owned()
    } else {
        match call(
            socket,
            json!({"op":"foreground", "id": id, "check_idle": true}),
        ) {
            Ok(reply) if reply["idle_shell"] == true => "idle shell".into(),
            Ok(reply) => reply["target"]["program"]
                .as_str()
                .map_or_else(|| "status unknown".into(), |name| format!("{name} runs")),
            Err(_) => "status unknown".into(),
        }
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

/// `gladterm restart service` while no window is open to ask in.
pub fn without_window(socket: &Path, request: &Call) -> std::result::Result<Value, Failure> {
    let failed = |e: Box<dyn std::error::Error>| Failure::new(Code::Failed, e.to_string());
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
    let (instance, sessions) = sessions(socket).map_err(failed)?;
    if started_by_agent(socket, request).map_err(failed)? {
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
    if request.args.get("yes") != Some(&Value::Bool(true)) && !sessions.is_empty() {
        let lines: Vec<_> = sessions.iter().map(|s| describe(socket, s)).collect();
        return Err(Failure::usage(format!(
            "This ends {} terminals:\n{}\nAdd --yes to end them and restart the service.",
            lines.len(),
            lines.join("\n")
        )));
    }
    let executable = gladterm_control::executable()?;
    service(
        executable.parent().unwrap(),
        socket,
        &instance,
        &ids(&sessions),
    )
    .map_err(failed)?;
    serde_json::to_value(Restart::restarted())
        .map_err(|e| Failure::new(Code::Failed, e.to_string()))
}
