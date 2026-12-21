//! The launcher manages host sessions and controls local desktop windows.
#[path = "gladterm/automation.rs"]
mod automation;
#[path = "../../shared/desktop_shell.rs"]
mod desktop_shell;
#[path = "gladterm/mcp.rs"]
mod mcp;
#[path = "gladterm/mobile.rs"]
mod mobile;
#[path = "../../shared/plugin_paths.rs"]
mod plugin_paths;
#[path = "gladterm/share.rs"]
mod share;

use gladterm_control::private_dir;
use rustix_openpty::rustix::process::setsid;
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, BufRead, BufReader, Write},
    os::unix::{
        fs::{FileTypeExt, MetadataExt},
        net::UnixStream,
        process::CommandExt,
    },
    path::{Path, PathBuf, absolute},
    process::{Command, ExitCode, Stdio},
    thread,
    time::{Duration, Instant},
};

const HELP: &str = "Usage: gladterm [--socket PATH] [COMMAND]
  Without a command, restore the last window or start a single shell.
  Local launches start the service when needed. --socket disables auto-start.
  --version, -V         Print the GladTerm version
  serve [--engine alacritty|ghostty]
  mobile [--control]    SSH forced command for the phone app. Read only by default.
  stop                  Stop the local service only when no sessions remain
  list [--details|--json]
  close ID
  open [--cd DIR] [OPTIONS] [--detach] [-- COMMAND ...]
      Opens a fresh window without replacing the saved layout. With --socket, use an absolute host directory or the service default.
  codex [--cd DIR] [--detach]   Start Codex with private local events (Linux)
  claude [--cd DIR] [--detach]  Start Claude Code with private local events (Linux)
  run claude --headless|--sdk [--cd DIR] [--detach]  Stream JSON or Python Agent SDK
  run codex --headless [--cd DIR] [--detach]  Direct app-server Chat
  run NAME [--native|--acp] [--cd DIR] [--detach] [-- ARG ...]
      Default: a trusted NAME.chat.lua
      --native: built-in claude/codex or an installed Lua adapter
      --acp: local opencode acp, claude-agent-acp, codex-acp or a stdio agent on PATH
  run NAME --acp --list-sessions [TEXT] [--cd DIR] [-- ARG ...]  List or filter saved chat titles and IDs
  run NAME --acp --resume ID [--cd DIR] [--detach] [-- ARG ...]  Continue a saved chat
  inline claude|codex|opencode   Open Chat in this GladTerm shell (Linux)
  inline codex -- OPTION ...     Pass interactive options to the Codex TUI
  inline NAME --acp [--resume ID] [-- ARG ...] Use an installed ACP agent in this shell
  attach ID [--watch] [OPTIONS]
  plugin install FILE | plugin list | plugin remove NAME
  plugin replay NAME EVENTS.jsonl       Preview an installed Chat adapter offline

Local desktop commands (omit --socket):
  cli [--window ID] COMMAND            See gladterm cli --help
  actions [--json|--markdown]           List actions and default shortcuts
  lua [--window ID] FILE [ARG ...]     Run a trusted Lua script
  mcp [--window ID] [--layout]         Start a stdio MCP server, read-only by default

Options for new sessions: --workspace NAME  Group sessions across launch directories
Options: --ui gpui|gtk (default gpui), --watch (read-only GPUI tab)";

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn connect(path: &Path) -> io::Result<UnixStream> {
    gladterm_control::stream(path).map_err(|e| {
        if e.kind() == io::ErrorKind::WouldBlock {
            io::Error::other("Session service busy. Close unused windows and retry.")
        } else {
            e
        }
    })
}

fn call(socket: &Path, request: Value) -> Result<Value> {
    let mut stream = connect(socket).map_err(|e| {
        format!(
            "Cannot connect to {} ({e}). Check the service and socket path.",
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
    BufReader::new(stream)
        .read_until(b'\n', &mut bytes)
        .map_err(|e| format!("No service reply ({e}). Check gladterm list before retrying."))?;
    if !bytes.ends_with(b"\n") {
        return Err("Daemon disconnected. Check ./gladterm list before retrying.".into());
    }
    let response: Value = serde_json::from_slice(&bytes)?;
    if let Some(reason) = response["error"].as_str() {
        return Err(reason.into());
    }
    Ok(response)
}

fn overview(socket: &Path) -> Result<Value> {
    call(socket, json!({"op":"overview"})).map_err(|e| {
        format!("Session overview unavailable. Check the service version on this host. {e}").into()
    })
}

fn session_id(s: &str) -> Result<u64> {
    Ok(s.parse()
        .map_err(|_| "Expected a numeric session ID. Use ./gladterm list.")?)
}

fn lock_runtime(path: &Path) -> io::Result<fs::File> {
    let dir = private_dir(path)?;
    dir.lock()?;
    Ok(dir)
}

fn start_local(bin: &Path, socket: &Path) -> Result<fs::File> {
    let dir = lock_runtime(socket.parent().unwrap())?;
    match connect(socket) {
        Ok(_) => return Ok(dir),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e)
            if e.kind() == io::ErrorKind::ConnectionRefused
                && socket.symlink_metadata()?.file_type().is_socket() =>
        {
            fs::remove_file(socket)?
        }
        Err(e) => return Err(format!("Check the local socket {}: {e}", socket.display()).into()),
    }
    let mut command = Command::new(bin.join("gladtermd"));
    command
        .arg(socket)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // SAFETY: setsid is async-signal-safe. Keep the service independent of
    // the invoking shell's controlling terminal and foreground process group.
    unsafe {
        command.pre_exec(|| setsid().map(|_| ()).map_err(Into::into));
    }
    let mut daemon = command.spawn()?;
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        if connect(socket).is_ok() {
            return Ok(dir);
        }
        if daemon.try_wait()?.is_some() || Instant::now() >= deadline {
            return Err(
                "Cannot start the local service. Run gladterm serve to see the startup error."
                    .into(),
            );
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn checkout(bin: &Path) -> Option<&Path> {
    (bin.ends_with("target/release") || bin.ends_with("target/debug"))
        .then(|| bin.ancestors().nth(2).unwrap())
}

// Run inside the new PTY, using the service's shell, environment and directory.
// exec preserves the session leader and leaves no helper process running.
fn interactive_shell(executable: &Path, bin: &Path) -> Result<()> {
    let shell = env::var_os("SHELL")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/bin/sh".into());
    let mut cmd = Command::new(&shell);
    let scripts = checkout(bin).map_or_else(|| bin.to_owned(), |root| root.join("shell"));
    let bashrc = scripts.join("gladterm-bashrc");
    let zsh = scripts.join("gladterm-zsh");
    match Path::new(&shell).file_name().and_then(|s| s.to_str()) {
        Some("bash") if bashrc.is_file() => {
            cmd.env("GLADTERM_CHAT_CLI", executable)
                .env("GLADTERM_FOLDER_WIDGET", "1")
                .arg("--rcfile")
                .arg(bashrc)
                .arg("-i");
        }
        Some("zsh") if zsh.join(".zshenv").is_file() => {
            cmd.env_remove("GLADTERM_ORIGINAL_ZDOTDIR");
            if let Some(dir) = env::var_os("ZDOTDIR") {
                cmd.env("GLADTERM_ORIGINAL_ZDOTDIR", dir);
            }
            cmd.env("GLADTERM_CHAT_CLI", executable)
                .env("GLADTERM_FOLDER_WIDGET", "1")
                .env("ZDOTDIR", zsh)
                .arg("-i");
        }
        _ => {}
    }
    Err(cmd.exec().into())
}

fn client(bin: &Path, ui: &str) -> Result<Command> {
    let root = checkout(bin).unwrap_or(bin);
    let mut cmd = if ui == "gtk" {
        // Only the trusted install directory may provide ui.app.
        let mut cmd = Command::new("/usr/bin/python3");
        cmd.current_dir(root).args(["-EsB", "-m", "ui.app"]);
        cmd
    } else {
        let path = if root != bin {
            root.join("native-ui/target/release/gladterm-ui")
        } else {
            bin.join("gladterm-ui")
        };
        if !path.is_file() {
            return Err(format!(
                "Missing {}. Build the GPUI client or reinstall GladTerm.",
                path.display()
            )
            .into());
        }
        let mut cmd = Command::new(path);
        cmd.env_remove("GLADTERM_LAUNCHERS");
        cmd
    };
    cmd.env_remove("GLADTERM_WINDOW_STARTUP");
    Ok(cmd)
}

fn local_window(cmd: &mut Command, bin: &Path, startup: bool) {
    cmd.env("GLADTERM_LAUNCHERS", bin);
    if startup && env::var_os("GLADTERM_NO_STARTUP").is_none_or(|v| v != "1") {
        cmd.env("GLADTERM_WINDOW_STARTUP", "1");
    }
}

fn acp_program(name: &str) -> Result<PathBuf> {
    if !plugin_paths::valid_name(name) || name.ends_with(".lua") {
        return Err("Use an ACP executable name without a path or .lua suffix.".into());
    }
    let program = match name {
        "claude" => "claude-agent-acp",
        "codex" => "codex-acp",
        other => other,
    };
    if let Some(executable) = gladterm_control::AgentPath::detect().find(program) {
        return Ok(executable);
    }
    if matches!(name, "claude" | "codex") {
        return Err(format!(
            "Missing {program}. Install @agentclientprotocol/{program} on PATH or use gladterm run {name} --native."
        )
        .into());
    }
    Err(format!("Cannot find {program}. Add its absolute directory to PATH.").into())
}

fn acp_arguments(name: &str) -> Result<Vec<PathBuf>> {
    let mut args = vec![acp_program(name)?];
    match name {
        "opencode" => args.push("acp".into()),
        "dsh" => args.extend(["--profile".into(), "acp".into()]),
        "agy" => args.extend(["acp".into(), "--process-per-session".into()]),
        _ => {}
    }
    Ok(args)
}

fn resume_id(args: &[String]) -> Result<(&str, &[String])> {
    let (id, rest) = args
        .split_first()
        .filter(|(id, _)| {
            !id.trim().is_empty() && !id.starts_with("--") && !id.chars().any(char::is_control)
        })
        .ok_or("Pass an ACP session ID after --resume. Use --list-sessions to find one.")?;
    Ok((id, rest))
}

fn inline(bin: &Path, args: &[String]) -> Result<()> {
    let (name, flags) = args
        .split_first()
        .ok_or("Choose claude, codex, opencode or NAME --acp.")?;
    let cwd = env::current_dir()?;
    let codex_flags = name == "codex" && flags.first().is_some_and(|s| s == "--");
    let native = codex_flags || flags.is_empty() && matches!(name.as_str(), "claude" | "codex");
    let (mut helper, reader) = if native {
        let mut cmd = Command::new(bin.join(format!("gladterm-{name}")));
        cmd.arg(&cwd);
        if codex_flags {
            cmd.arg("codex").args(&flags[1..]);
        }
        (cmd, name.clone())
    } else {
        let usage = "Use gladterm inline claude|codex|opencode or gladterm inline NAME --acp [--resume ID] [-- ARG ...].";
        let mut cmd = Command::new(bin.join("gladterm-acp"));
        let flags = match flags {
            [] if name == "opencode" => &[][..],
            [mode, next, rest @ ..] if mode == "--acp" && next == "--resume" => {
                let (id, rest) = resume_id(rest)?;
                cmd.args(["--resume", id]);
                rest
            }
            [mode, rest @ ..] if mode == "--acp" => rest,
            _ => return Err(usage.into()),
        };
        let extra = match flags {
            [] => &[][..],
            [sep, rest @ ..] if sep == "--" => rest,
            _ => return Err(usage.into()),
        };
        cmd.env("GLADTERM_INLINE", "1")
            .arg(&cwd)
            .args(acp_arguments(name)?)
            .args(extra);
        (cmd, format!("acp:{name}"))
    };
    let required = "Run this command inside a new GladTerm shell.";
    let token = env::var("GLADTERM_SESSION").map_err(|_| required)?;
    let socket = env::var_os("GLADTERM_SOCKET").ok_or(required)?;
    let reply = call(
        Path::new(&socket),
        json!({
            "op":"inline", "token":token, "reader":reader, "cwd":cwd
        }),
    )?;
    let dir = reply["dir"]
        .as_str()
        .ok_or("Restart the updated GladTerm service to use inline Chat.")?;
    helper.env("GLADTERM_EVENT_DIR", dir);
    if native {
        use rustix_openpty::rustix::{process, stdio};
        use std::os::unix::process::ExitStatusExt;
        // The parent stays in the original shell's foreground group. The TUI
        // gets a controlling terminal that no shell will ever read.
        let tty = reply["tty"].as_str().ok_or(
            "Inline Chat needs the updated service. Use a new Chat tab or run the CLI directly with command.",
        )?;
        let file = fs::OpenOptions::new().read(true).write(true).open(tty)?;
        helper
            .stdin(file.try_clone()?)
            .stdout(file.try_clone()?)
            .stderr(file);
        // SAFETY: only async-signal-safe syscalls between fork and exec.
        unsafe {
            helper.pre_exec(|| {
                process::setsid()?;
                process::ioctl_tiocsctty(stdio::stdin())?;
                Ok(())
            });
        }
        let status = helper.status()?;
        std::process::exit(
            status
                .code()
                .unwrap_or_else(|| 128 + status.signal().unwrap()),
        );
    }
    let error = helper.exec();
    Err(format!(
        "Cannot start the Chat helper for {name}. Check the GladTerm installation. {error}"
    )
    .into())
}

fn lua_adapter(name: &str) -> Result<PathBuf> {
    let chat = plugin_paths::adapter(name)?;
    if chat.symlink_metadata().is_ok_and(|m| m.is_file()) {
        Ok(chat)
    } else {
        Err(format!("Install a regular {name}.chat.lua with gladterm plugin install FILE.").into())
    }
}

fn window(bin: &Path, socket: &Path, local: bool, action: &str, mut args: &[String]) -> Result<()> {
    let open = action != "attach";
    let name = if action == "run" {
        let (name, rest) = args
            .split_first()
            .ok_or("Specify an adapter or ACP agent name. See gladterm run --help.")?;
        if matches!(name.as_str(), "-h" | "--help") {
            println!("{HELP}");
            return Ok(());
        }
        args = rest;
        name.as_str()
    } else {
        action
    };
    let managed = matches!(action, "run" | "codex" | "claude");
    let mut mode = None;
    let mut resume = None;
    let mut list_sessions = None;
    let mut project = None;
    let mut workspace = None;
    let mut id = None;
    let mut ui = "gpui";
    let mut detach = false;
    let mut native = Vec::new();
    while let Some((flag, rest)) = args.split_first() {
        // Preserve all child arguments verbatim from the program name onward.
        if action == "open" && !flag.starts_with('-') {
            break;
        }
        args = rest;
        match flag.as_str() {
            "--detach" if open => detach = true,
            "--workspace" if open => {
                let (name, rest) = args.split_first().ok_or("--workspace needs a name")?;
                workspace = Some(name.trim());
                args = rest;
            }
            "--cd" if open => {
                let (dir, rest) = args.split_first().ok_or("--cd needs a directory")?;
                if !local && !Path::new(dir).is_absolute() {
                    return Err("With --socket, pass an absolute host directory to --cd.".into());
                }
                project = Some(absolute(dir)?);
                args = rest;
            }
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(());
            }
            "--acp" | "--native" | "--headless" | "--sdk" if action == "run" => {
                if mode.replace(flag.as_str()).is_some() {
                    return Err(
                        "Choose one launch mode: --native, --acp, --headless or --sdk.".into(),
                    );
                }
            }
            "--list-sessions" if action == "run" && list_sessions.is_none() => {
                let mut query = "";
                if let Some((text, rest)) = args.split_first()
                    && !text.starts_with('-')
                {
                    query = text.trim();
                    args = rest;
                }
                list_sessions = Some(query);
            }
            "--resume" if action == "run" && resume.is_none() => {
                let (id, rest) = resume_id(args)?;
                resume = Some(id);
                args = rest;
            }
            "--" if action == "run" => break,
            _ if action == "run" => {
                return Err(
                    "Use gladterm run NAME [--native|--acp] [--cd DIR] [--detach] [-- ARG ...]. See gladterm run --help for ACP history."
                        .into(),
                );
            }
            _ if managed => {
                return Err(format!("Use gladterm {action} [--cd DIR] [--detach]").into());
            }
            "--" if open => break,
            "--watch" if !open => native.push(flag.as_str()),
            "--ui" => {
                let Some((value, rest)) = args.split_first() else {
                    return Err(format!("{flag} needs a value").into());
                };
                args = rest;
                ui = value;
            }
            _ if flag.starts_with('-') => {
                return Err(format!("Unknown option {flag}\n{HELP}").into());
            }
            _ if id.is_none() => id = Some(session_id(flag)?),
            _ => return Err("Attach accepts one session ID.".into()),
        }
    }
    match ui {
        "gtk" if !native.is_empty() => {
            return Err("--watch requires GPUI".into());
        }
        "gtk" | "gpui" => {}
        _ => return Err("Choose --ui gpui or --ui gtk".into()),
    }
    let structured = match (name, mode) {
        ("claude", Some("--headless")) => Some(gladterm_control::Structured::Claude),
        ("claude", Some("--sdk")) => Some(gladterm_control::Structured::ClaudeSdk),
        ("codex", Some("--headless")) => Some(gladterm_control::Structured::Codex),
        (_, Some("--headless" | "--sdk")) => {
            return Err("Use run claude --sdk or run claude|codex --headless.".into());
        }
        _ => None,
    };
    if structured.is_some() && (!local || !args.is_empty()) {
        return Err(
            "Use a local structured session without --socket or extra program arguments.".into(),
        );
    }
    if mode == Some("--acp") && !local {
        return Err("ACP requires a local session. Remove --socket.".into());
    }
    if (list_sessions.is_some() || resume.is_some()) && mode != Some("--acp") {
        return Err("Add --acp to list or resume an ACP session.".into());
    }
    if let Some(query) = list_sessions {
        if resume.is_some() || detach || workspace.is_some() {
            return Err("Use --list-sessions without --resume, --detach or --workspace.".into());
        }
        let mut list = Command::new(bin.join("gladterm-acp"));
        if let Some(dir) = project {
            list.current_dir(dir);
        }
        let err = list
            .arg("--list-sessions")
            .arg(query)
            .args(acp_arguments(name)?)
            .args(args)
            .exec();
        return Err(format!(
            "Cannot list ACP sessions. Check the directory and GladTerm installation. {err}"
        )
        .into());
    }
    let cmd = if detach { None } else { Some(client(bin, ui)?) };
    let mut instance = None;
    let id = if open {
        let mut request = json!({"op":"spawn", "cols":100, "rows":40});
        let mut argv = Vec::new();
        if let Some(name) = workspace {
            request["workspace"] = json!(name);
        }
        if managed {
            let mut extra = Vec::new();
            let (helper, reader) = if let Some(backend) = structured {
                let program = backend.program(&gladterm_control::AgentPath::detect()).ok_or_else(|| {
                    if backend == gladterm_control::Structured::ClaudeSdk {
                        "Install claude-agent-sdk in ~/.local/share/gladterm/claude-sdk. See docs/agents.md.".to_owned()
                    } else {
                        format!("Install {name} and add it to PATH.")
                    }
                })?;
                extra.extend([json!("--structured"), json!(backend.id()), json!(program)]);
                ("acp", format!("acp:{}", backend.id()))
            } else if mode == Some("--acp") {
                for arg in acp_arguments(name)? {
                    extra.push(serde_json::to_value(arg)?);
                }
                ("acp", format!("acp:{name}"))
            } else if action != "run"
                || mode == Some("--native") && matches!(name, "claude" | "codex")
            {
                if !args.is_empty() {
                    return Err(format!(
                        "Use gladterm {name} [--cd DIR] [--detach] without extra arguments."
                    )
                    .into());
                }
                (name, name.to_owned())
            } else {
                let script = lua_adapter(name)?;
                extra.push(serde_json::to_value(&script)?);
                (
                    "adapter",
                    script.file_name().unwrap().to_str().unwrap().to_owned(),
                )
            };
            let launcher = bin.join(format!("gladterm-{helper}"));
            if !launcher.is_file() {
                return Err(format!(
                    "Build gladterm-{helper} with cargo build --release --locked."
                )
                .into());
            }
            let cwd = project.clone().map_or_else(env::current_dir, Ok)?;
            request["cwd"] = serde_json::to_value(&cwd)?;
            argv.push(serde_json::to_value(launcher)?);
            if let Some(id) = resume {
                argv.extend([json!("--resume"), json!(id)]);
            }
            argv.push(serde_json::to_value(cwd)?);
            argv.extend(extra);
            request["events"] = Value::String(reader);
        } else if let Some(dir) = &project {
            request["cwd"] = serde_json::to_value(dir)?;
        } else if local {
            request["cwd"] = serde_json::to_value(env::current_dir()?)?;
        }
        if local && ui == "gpui" && !detach && action == "open" && args.is_empty() {
            argv.extend(desktop_shell::argv(bin).into_iter().map(Value::String));
        }
        argv.extend(args.iter().cloned().map(Value::String));
        request["argv"] = Value::Array(argv);
        // Keep stop from removing the listener between discovery and spawn.
        // Never repeat a spawn when a reply goes missing.
        let response = {
            let _launch = local.then(|| start_local(bin, socket)).transpose()?;
            if workspace.is_some() {
                // Older hosts silently discard unknown spawn fields. Check
                // support and pin this launch to the host that replied.
                request["instance"] = overview(socket)?["instance"].take();
            }
            call(socket, request)?
        };
        let id = response["id"].as_u64().ok_or("Missing session ID")?;
        println!("{id}");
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
    let Some(mut cmd) = cmd else {
        return Ok(());
    };
    if local && ui == "gpui" {
        local_window(&mut cmd, bin, action == "open");
    }
    cmd.arg(socket).arg(id.to_string()).args(native);
    if action == "open" && ui == "gpui" {
        cmd.arg("--temporary");
    }
    // A remote server must never choose a path on the control machine.
    if local
        && ui == "gpui"
        && let Some(root) = project
    {
        cmd.arg("--project").arg(root);
    }
    if let Some(instance) = instance {
        cmd.arg("--instance").arg(instance);
    }
    let err = cmd.exec();
    Err(format!(
        "Cannot start {ui} ({err}). Check the client build and run ./gladterm attach {id}."
    )
    .into())
}

// A running desktop can keep invoking the default icon with a bare "open".
// Match only the direct GIO launch of our own desktop entry. Terminals
// inherit the launcher environment but have a different process ID.
fn desktop_icon() -> bool {
    if env::var("GIO_LAUNCHED_DESKTOP_FILE_PID")
        .ok()
        .and_then(|pid| pid.parse::<u32>().ok())
        != Some(std::process::id())
    {
        return false;
    }
    let Some(file) = env::var_os("GIO_LAUNCHED_DESKTOP_FILE") else {
        return false;
    };
    Path::new(&file)
        .extension()
        .is_some_and(|ext| ext == "desktop")
        && Path::new(&file).file_stem() == gladterm_control::app_id().ok().map(std::ffi::OsStr::new)
}

fn run(args: &[String]) -> Result<()> {
    if matches!(args, [flag] if flag == "--version" || flag == "-V") {
        println!("GladTerm {}", env!("GLADTERM_VERSION"));
        return Ok(());
    }
    let executable = env::current_exe()?;
    let bin = executable.parent().unwrap();
    if args == ["--internal-shell"] {
        return interactive_shell(&executable, bin);
    }
    if let [action, rest @ ..] = args
        && action == "inline"
    {
        return inline(bin, rest);
    }
    let runtime = gladterm_control::runtime_dir()?;
    let default = runtime.join("control");
    let (socket, args, local) = match args {
        [flag, path, rest @ ..] if flag == "--socket" => (absolute(path)?, rest, false),
        _ => (default, args, true),
    };
    let args = if local && args == ["open"] && desktop_icon() {
        &[]
    } else {
        args
    };
    let Some((action, rest)) = args.split_first() else {
        let mut window = client(bin, "gpui")?;
        if local {
            local_window(&mut window, bin, true);
            start_local(bin, &socket)?;
        }
        let err = window.arg(socket).exec();
        return Err(format!("Cannot open GladTerm ({err}). Run ./native-ui/build.sh.").into());
    };
    match (action.as_str(), rest) {
        ("cli" | "actions" | "lua", _) if local => automation::run(args),
        ("mcp", _) if local => mcp::run(rest),
        ("cli" | "actions" | "lua" | "mcp", _) => {
            Err("Desktop commands run locally. Omit --socket.".into())
        }
        ("share", [pipe, options @ ..]) if pipe == "--pipe" => share::host(&socket, options),
        ("join", []) => share::join(),
        ("mobile", []) => mobile::serve(&socket, false),
        ("mobile", [flag]) if flag == "--control" => mobile::serve(&socket, true),
        ("plugin", _) => {
            let err = client(bin, "gpui")?.arg("--plugins").args(rest).exec();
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
            if local {
                private_dir(&runtime)?;
            }
            Err(Command::new(bin.join("gladtermd"))
                .args(["--engine", engine])
                .arg(socket)
                .exec()
                .into())
        }
        ("stop", []) if local => {
            let _shutdown = lock_runtime(&runtime)?;
            let node = socket
                .symlink_metadata()
                .map_err(|e| format!("Check gladterm list before stopping the service ({e})."))?;
            call(&socket, json!({"op":"stop_idle"}))?;
            // Wait for this socket to disappear, not for a replacement
            // service that may already be accepting connections.
            let deadline = Instant::now() + Duration::from_secs(4);
            while Instant::now() < deadline {
                match socket.symlink_metadata() {
                    Ok(new) if new.ino() == node.ino() && new.dev() == node.dev() => {
                        thread::sleep(Duration::from_millis(10))
                    }
                    Ok(_) => return Ok(()),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
                    Err(e) => return Err(e.into()),
                }
            }
            Err("Still waiting for the local service to stop. Check gladterm list.".into())
        }
        ("list", [flag]) if matches!(flag.as_str(), "--details" | "--json") => {
            let response = overview(&socket)?;
            let sessions = response["sessions"]
                .as_array()
                .ok_or("Missing session overview")?;
            if flag == "--json" {
                println!("{response}");
            } else {
                for session in sessions {
                    let field = |key: &str| {
                        session[key]
                            .as_str()
                            .map(|s| s.chars().filter(|c| !c.is_control()).collect::<String>())
                    };
                    let project = field("workspace")
                        .or_else(|| field("directory"))
                        .unwrap_or_else(|| "Default".into());
                    let program = field("agent")
                        .or_else(|| field("program"))
                        .unwrap_or_else(|| "—".into());
                    let access = if session["controlled"] == true {
                        "controlled"
                    } else {
                        "detached"
                    };
                    println!(
                        "{:>4}  {program:<18} {:<13} {access:<11} {project}",
                        session["id"],
                        field("state").unwrap_or_default()
                    );
                }
            }
            Ok(())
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
        ("open" | "attach" | "codex" | "claude" | "run", _) => {
            window(bin, &socket, local, action, rest)
        }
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
