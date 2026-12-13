//! The native launcher connects only for session management. Views claim their own connection.
#[path = "../../shared/plugin_paths.rs"]
mod plugin_paths;

use rustix_openpty::rustix::process::getuid;
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, BufRead, BufReader, Write},
    os::unix::{fs::DirBuilderExt, net::UnixStream, process::CommandExt},
    path::{Path, PathBuf, absolute},
    process::{Command, ExitCode},
    time::Duration,
};

const HELP: &str = "Usage: gladterm [--socket PATH] [COMMAND]
  Without a command, open the GPUI session picker.
  serve [--engine alacritty|ghostty]
  list
  close ID
  open [OPTIONS] [--detach] [-- COMMAND ...]
  codex [--cd DIR] [--detach]   Start Codex with private local events (Linux)
  claude [--cd DIR] [--detach]  Start Claude Code with private local events (Linux)
  run NAME [--cd DIR] [--detach] [-- ARG ...]   Run a trusted NAME.adapter.lua
  attach ID [--watch] [OPTIONS]
  plugin install [--native] FILE | plugin list | plugin remove NAME

Options: --ui gpui|gtk (default gpui), --rich, --plugin FILE
GPUI only: --watch (read-only tab), --rules FILE (repeatable), --observe (read-only Reader)
           --events FILE (follow local JSONL with an optional local draft)";

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn call(socket: &Path, request: Value) -> Result<Value> {
    let mut stream = UnixStream::connect(socket).map_err(|e| {
        format!(
            "Cannot connect to {} ({e}). Check ./gladterm serve and the socket path.",
            socket.display()
        )
    })?;
    let timeout = Some(Duration::from_secs(4));
    stream.set_read_timeout(timeout)?;
    stream.set_write_timeout(timeout)?;
    let mut bytes = serde_json::to_vec(&request)?;
    bytes.push(b'\n');
    stream.write_all(&bytes)?;
    bytes.clear();
    BufReader::new(stream).read_until(b'\n', &mut bytes)?;
    if !bytes.ends_with(b"\n") {
        return Err("Daemon disconnected. Check ./gladterm list before retrying.".into());
    }
    let response: Value = serde_json::from_slice(&bytes)?;
    if let Some(reason) = response["error"].as_str() {
        return Err(reason.into());
    }
    Ok(response)
}

fn session_id(s: &str) -> Result<u64> {
    Ok(s.parse()
        .map_err(|_| "Expected a numeric session ID. Use ./gladterm list.")?)
}

fn window(root: &Path, socket: &Path, action: &str, mut args: &[String]) -> Result<()> {
    let open = action != "attach";
    let adapter = if action == "run" {
        let (name, rest) = args
            .split_first()
            .ok_or("Specify an adapter name. See gladterm plugin list.")?;
        if matches!(name.as_str(), "-h" | "--help") {
            println!("{HELP}");
            return Ok(());
        }
        let path = plugin_paths::adapter(name)?;
        if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
            return Err(format!(
                "Install a regular {name}.adapter.lua with gladterm plugin install FILE."
            )
            .into());
        }
        args = rest;
        Some((name, path))
    } else {
        None
    };
    let managed = adapter.is_some() || matches!(action, "codex" | "claude");
    let mut project = None;
    let mut id = None;
    let mut ui = "gpui";
    let mut plugin = None;
    let mut rich = false;
    let mut detach = false;
    let mut native = Vec::new();
    let mut events = None;
    while let Some((flag, rest)) = args.split_first() {
        // Preserve all child arguments verbatim from the program name onward.
        if action == "open" && !flag.starts_with('-') {
            break;
        }
        args = rest;
        match flag.as_str() {
            "--detach" if open => detach = true,
            "--cd" if managed => {
                let (dir, rest) = args.split_first().ok_or("--cd needs a directory")?;
                project = Some(absolute(dir)?);
                args = rest;
            }
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(());
            }
            "--" if adapter.is_some() => break,
            _ if adapter.is_some() => {
                return Err("Use gladterm run NAME [--cd DIR] [--detach] [-- ARG ...]".into());
            }
            _ if managed => {
                return Err(format!("Use gladterm {action} [--cd DIR] [--detach]").into());
            }
            "--" if open => break,
            "--rich" => rich = true,
            "--observe" => native.push(flag.as_str()),
            "--watch" if !open => native.push(flag.as_str()),
            "--ui" | "--plugin" | "--rules" | "--events" => {
                let Some((value, rest)) = args.split_first() else {
                    return Err(format!("{flag} needs a value").into());
                };
                args = rest;
                match flag.as_str() {
                    "--ui" => ui = value,
                    "--plugin" => plugin = Some(value),
                    "--events" => events = Some(value),
                    _ => native.extend([flag.as_str(), value.as_str()]),
                }
            }
            _ if flag.starts_with('-') => {
                return Err(format!("Unknown option {flag}\n{HELP}").into());
            }
            _ if id.is_none() => id = Some(session_id(flag)?),
            _ => return Err("Attach accepts one session ID.".into()),
        }
    }
    if let Some(file) = events {
        if detach {
            return Err("Use --events FILE on attach to bind a local event log.".into());
        }
        native.extend(["--events", file.as_str()]);
    }
    match ui {
        "gtk" if !native.is_empty() => {
            return Err("--watch, --observe, --events and --rules require GPUI".into());
        }
        "gtk" | "gpui" => {}
        _ => return Err("Choose --ui gpui or --ui gtk".into()),
    }
    let mut instance = None;
    let id = if open {
        let mut request = json!({"op":"spawn", "argv":args, "cols":100, "rows":40});
        if managed {
            let helper = if adapter.is_some() { "adapter" } else { action };
            let launcher = env::current_exe()?.with_file_name(format!("gladterm-{helper}"));
            if !launcher.is_file() {
                return Err(format!(
                    "Build gladterm-{helper} with cargo build --release --locked."
                )
                .into());
            }
            let cwd = project.map_or_else(env::current_dir, Ok)?;
            let mut argv = vec![serde_json::to_value(launcher)?, serde_json::to_value(cwd)?];
            request["events"] = if let Some((name, script)) = adapter {
                argv.push(serde_json::to_value(script)?);
                argv.extend(args.iter().cloned().map(Value::String));
                json!(format!("{name}.adapter.lua"))
            } else {
                json!("builtin")
            };
            request["argv"] = Value::Array(argv);
        }
        let response = call(socket, request)?;
        let id = response["id"].as_u64().ok_or("Missing session ID")?;
        println!("{id}");
        if detach {
            return Ok(());
        }
        io::stdout().flush()?;
        instance = Some(
            response["instance"]
                .as_str()
                .ok_or("Missing service instance")?
                .to_owned(),
        );
        id
    } else {
        id.ok_or("Specify a session ID. Use ./gladterm list.")?
    };
    let mut cmd = if ui == "gtk" {
        // Only the trusted source tree may provide ui.app, even from a project
        // containing its own ui module. Ignore Python environment and user site.
        let mut cmd = Command::new("/usr/bin/python3");
        cmd.current_dir(root).args(["-EsB", "-m", "ui.app"]);
        cmd
    } else {
        Command::new(root.join("native-ui/target/release/gladterm-ui"))
    };
    cmd.arg(socket).arg(id.to_string()).args(native);
    if ui == "gpui"
        && let Some(instance) = instance
    {
        cmd.arg("--instance").arg(instance);
    }
    if rich {
        cmd.arg("--rich");
    }
    if let Some(plugin) = plugin {
        cmd.arg("--plugin").arg(absolute(plugin)?);
    }
    let err = cmd.exec();
    Err(format!(
        "Cannot start {ui} ({err}). Check the client build and run ./gladterm attach {id}."
    )
    .into())
}

fn run(args: &[String]) -> Result<()> {
    let executable = env::current_exe()?;
    let bin = executable.parent().unwrap();
    let runtime = env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join(format!("gladterm-{}", getuid().as_raw()));
    let default = runtime.join("control");
    let (socket, args) = match args {
        [flag, path, rest @ ..] if flag == "--socket" => (absolute(path)?, rest),
        _ => (default.clone(), args),
    };
    let root = bin
        .ancestors()
        .nth(2)
        .ok_or("Run ./gladterm from the project tree.");
    let Some((action, rest)) = args.split_first() else {
        let err = Command::new(root?.join("native-ui/target/release/gladterm-ui"))
            .arg(socket)
            .exec();
        return Err(format!("Cannot open sessions ({err}). Run ./native-ui/build.sh.").into());
    };
    match (action.as_str(), rest) {
        ("plugin", _) => {
            let err = Command::new(root?.join("native-ui/target/release/gladterm-ui"))
                .arg("--plugins")
                .args(rest)
                .exec();
            Err(format!("Cannot manage local plugins ({err}). Run ./native-ui/build.sh.").into())
        }
        ("serve", []) | ("serve", [_, _]) => {
            let engine = match rest {
                [] => "alacritty",
                [opt, name]
                    if opt == "--engine" && matches!(name.as_str(), "alacritty" | "ghostty") =>
                {
                    name
                }
                _ => return Err("Use serve --engine alacritty or serve --engine ghostty".into()),
            };
            if socket == default {
                fs::DirBuilder::new()
                    .mode(0o700)
                    .recursive(true)
                    .create(runtime)?;
            }
            Err(Command::new(bin.join("gladtermd"))
                .args(["--engine", engine])
                .arg(socket)
                .exec()
                .into())
        }
        ("list", []) => {
            let response = call(&socket, json!({"op":"list"}))?;
            for session in response["sessions"]
                .as_array()
                .ok_or("Missing session list")?
            {
                let state = if session["controlled"] == true {
                    "controlled"
                } else {
                    "detached"
                };
                println!(
                    "{} pid {} {} {state}",
                    session["id"],
                    session["pid"],
                    session["exit"].as_str().unwrap_or("running")
                );
            }
            Ok(())
        }
        ("close", [id]) => {
            call(&socket, json!({"op":"close","id":session_id(id)?}))?;
            Ok(())
        }
        ("open" | "attach" | "codex" | "claude" | "run", _) => window(root?, &socket, action, rest),
        ("-h" | "--help", []) => {
            println!("{HELP}");
            Ok(())
        }
        _ => Err(HELP.into()),
    }
}

fn main() -> ExitCode {
    let args: std::result::Result<Vec<_>, _> =
        env::args_os().skip(1).map(|s| s.into_string()).collect();
    let result = args
        .map_err(|_| "GladTerm expects UTF-8 arguments.".into())
        .and_then(|args| run(&args));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
