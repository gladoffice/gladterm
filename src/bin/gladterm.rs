//! The launcher manages host sessions and controls local desktop windows.
#[path = "gladterm/automation.rs"]
mod automation;
#[path = "gladterm/commands.rs"]
mod commands;
#[path = "../../shared/desktop_shell.rs"]
mod desktop_shell;
#[path = "gladterm/launch.rs"]
mod launch;
#[path = "gladterm/mcp.rs"]
mod mcp;
#[path = "gladterm/mobile.rs"]
mod mobile;
#[path = "../../shared/plugin_paths.rs"]
mod plugin_paths;
#[path = "gladterm/restart.rs"]
mod restart;
#[path = "gladterm/share.rs"]
mod share;
#[path = "gladterm/skill.rs"]
mod skill;
#[path = "gladterm/status.rs"]
mod status;

use gladterm_control::{commands::Failure, private_dir};
use rustix_openpty::rustix::{
    fs::{StatVfsMountFlags, statvfs},
    process::setsid,
};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, BufRead, BufReader, IsTerminal, Write},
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
  explain ID [--screen]  Say where the status of an agent comes from. --screen adds the text it was read from.
  wait ID --until STATE[,STATE...] [--timeout SECONDS]
      Return at approval, ready, working, failed or exited. Exit codes: 2 timeout, 3 closed or unknown session, 4 no status.
  open [--cd DIR] [OPTIONS] [--detach] [-- COMMAND ...]
      Opens a fresh window without replacing the saved layout. With --socket, use an absolute host directory or the service default.
  codex [--cd DIR] [--detach]   Start Codex with private local events
  claude [--cd DIR] [--detach]  Start Claude Code with private local events
  run NAME [--native|--acp] [--cd DIR] [--detach] [-- ARG ...]
      Default: a trusted NAME.chat.lua
      --native: built-in claude/codex or an installed Lua adapter
      --acp: local opencode acp, claude-agent-acp, codex-acp or a stdio agent on PATH
  run NAME --acp --list-sessions [TEXT] [--cd DIR] [-- ARG ...]  List or filter saved chat titles and IDs
  run NAME --acp --resume ID [--cd DIR] [--detach] [-- ARG ...]  Continue a saved chat
  inline claude|codex|opencode   Open Chat in this GladTerm shell
  inline codex -- OPTION ...     Pass interactive options to the Codex TUI
  inline NAME --acp [--resume ID] [-- ARG ...] Use an installed ACP agent in this shell
  attach ID [--watch] [OPTIONS]
  plugin install FILE | plugin list | plugin remove NAME
  plugin replay NAME EVENTS.jsonl       Preview an installed Chat adapter offline

Local desktop commands (omit --socket):
  cli [--window ID] COMMAND            See gladterm cli --help
  actions [--json|--markdown]           List actions and default shortcuts
  commands [--markdown]                 List the commands of all groups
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
    let stream = connect(socket).map_err(|e| no_connection(socket, &e))?;
    let response = converse(stream, &request)?;
    if let Some(reason) = response["error"].as_str() {
        return Err(reason.into());
    }
    Ok(response)
}

fn no_connection(socket: &Path, e: &io::Error) -> String {
    format!(
        "Cannot connect to {} ({e}). Check the service and socket path.",
        socket.display()
    )
}

/// The reply can be an error of the service. This fails only without a reply.
fn converse(mut stream: UnixStream, request: &Value) -> Result<Value> {
    let timeout = Some(Duration::from_secs(4));
    stream.set_read_timeout(timeout)?;
    stream.set_write_timeout(timeout)?;
    let mut bytes = serde_json::to_vec(request)?;
    bytes.push(b'\n');
    stream.write_all(&bytes)?;
    bytes.clear();
    BufReader::new(stream)
        .read_until(b'\n', &mut bytes)
        .map_err(|e| format!("No service reply ({e}). Check gladterm list before retrying."))?;
    if !bytes.ends_with(b"\n") {
        return Err("Daemon disconnected. Check ./gladterm list before retrying.".into());
    }
    Ok(serde_json::from_slice(&bytes)?)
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

/// Stop a service without sessions. The caller holds the lock of the folder.
fn stop_idle(socket: &Path) -> Result<()> {
    let node = socket
        .symlink_metadata()
        .map_err(|e| format!("Check gladterm list before stopping the service ({e})."))?;
    call(socket, json!({"op":"stop_idle"}))?;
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

/// macOS runs an application in a disk image, or a download that was never
/// moved, from a read-only volume. A service there would block ejecting the
/// image or lose its programs.
fn check_volume(bin: &Path) -> Result<()> {
    if cfg!(target_os = "macos") && statvfs(bin)?.f_flag.contains(StatVfsMountFlags::RDONLY) {
        return Err("Move GladTerm to Applications first, then open it there.".into());
    }
    Ok(())
}

/// Finder shows nothing that an application prints.
fn alert(message: &str) {
    let _ = Command::new("/usr/bin/osascript")
        .args(["-e", "on run argv"])
        .args(["-e", "display alert \"GladTerm\" message (item 1 of argv)"])
        .args(["-e", "end run", message])
        .status();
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
    check_volume(bin)?;
    let mut command = Command::new(bin.join("gladtermd"));
    command
        .arg(socket)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if cfg!(target_os = "macos") {
        // Finder gives the application only the system directories.
        command.env("PATH", gladterm_control::AgentPath::detect().joined()?);
        // It sets no locale either, and login shells add one only since macOS 26.
        let unset = |name| env::var_os(name).is_none_or(|value| value.is_empty());
        if ["LC_ALL", "LC_CTYPE", "LANG"].into_iter().all(unset) {
            command.env("LC_CTYPE", "UTF-8");
        }
    }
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

// Shell integration beside the binaries, or in Resources of a macOS application.
fn shell_scripts(bin: &Path) -> PathBuf {
    if let Some(root) = checkout(bin) {
        root.join("shell")
    } else if bin.ends_with("Contents/MacOS") {
        bin.with_file_name("Resources")
    } else {
        bin.to_owned()
    }
}

// Run inside the new PTY, using the service's shell, environment and directory.
// exec preserves the session leader and leaves no helper process running.
fn interactive_shell(executable: &Path, bin: &Path) -> Result<()> {
    let shell = env::var_os("SHELL")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/bin/sh".into());
    let mut cmd = Command::new(&shell);
    let scripts = shell_scripts(bin);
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
            // macOS sets PATH only in login shells. Bash ignores --rcfile in
            // one, so gladterm-bashrc reads those files.
            if cfg!(target_os = "macos") {
                cmd.arg("-l");
            }
        }
        Some("fish") if cfg!(target_os = "macos") => {
            cmd.arg("-l");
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
        use rustix_openpty::rustix::process;
        use std::os::{fd::BorrowedFd, unix::process::ExitStatusExt};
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
                process::ioctl_tiocsctty(BorrowedFd::borrow_raw(0))?;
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
    let executable = gladterm_control::executable()?;
    let bin = executable.parent().unwrap();
    if args == ["--internal-shell"] {
        return interactive_shell(&executable, bin);
    }
    // Run inside the new PTY. exec leaves only the original program there.
    if let [flag, program, rest @ ..] = args
        && flag == "--internal-agent"
    {
        let mut agent = gladterm_control::agent_command(Path::new(program));
        let error = agent.args(rest).exec();
        return Err(format!("Cannot start {program}. {error}").into());
    }
    // A window hands over to the installed desktop, see tabs/restart.rs there.
    if let [flag, socket, rest @ ..] = args
        && flag == "--internal-restart"
    {
        let mut window = client(bin, "gpui")?;
        local_window(&mut window, bin, false);
        return Err(window.arg(socket).args(rest).exec().into());
    }
    if let [flag, socket, instance, ids @ ..] = args
        && flag == "--internal-restart-service"
    {
        let ids = ids
            .iter()
            .map(|id| session_id(id))
            .collect::<Result<Vec<_>>>()?;
        return restart::service(bin, Path::new(socket), instance, &ids);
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
        // Finder starts applications in the root directory.
        let finder =
            cfg!(target_os = "macos") && env::current_dir().is_ok_and(|dir| dir == Path::new("/"));
        if finder && let Some(home) = env::home_dir() {
            let _ = env::set_current_dir(home);
        }
        let mut window = client(bin, "gpui")?;
        if local {
            local_window(&mut window, bin, true);
            start_local(bin, &socket).inspect_err(|e| {
                if finder && !io::stderr().is_terminal() {
                    alert(&e.to_string());
                }
            })?;
        }
        let err = window.arg(socket).exec();
        return Err(format!("Cannot open GladTerm ({err}). Run ./native-ui/build.sh.").into());
    };
    if commands::known(args) {
        return commands::run(&socket, args);
    }
    // Naming the same socket is no way around the question.
    if local || socket.canonicalize().ok() == runtime.join("control").canonicalize().ok() {
        commands::permit_older(&socket, action, rest)?;
    }
    match (action.as_str(), rest) {
        ("commands", _) => commands::list(rest),
        ("complete", _) => commands::complete(rest),
        ("cli" | "actions" | "lua", _) if local => automation::run(&socket, args),
        ("mcp", _) if local => mcp::run(rest),
        ("cli" | "actions" | "lua" | "mcp", _) => {
            Err("Desktop commands run locally. Omit --socket.".into())
        }
        ("share", [pipe, options @ ..]) if pipe == "--pipe" => share::host(&socket, options),
        ("join", []) => share::join(),
        ("mobile", []) => mobile::serve(&socket, false),
        ("mobile", [flag]) if flag == "--control" => mobile::serve(&socket, true),
        ("plugin", _) => {
            let mut desktop = client(bin, "gpui")?;
            match rest {
                [op, file] if op == "install" => {
                    // The file can change while the question is open.
                    let text = commands::snapshot(file)
                        .map_err(|e| format!("Cannot open {file} ({e})."))?;
                    commands::permit_plugin(&socket, op, file)?;
                    desktop.args(["--install-plugin", file]).stdin(text);
                }
                _ => {
                    if let [op, name] = rest
                        && op == "remove"
                    {
                        commands::permit_plugin(&socket, op, name)?;
                    }
                    desktop.arg("--plugins").args(rest);
                }
            }
            let err = desktop.exec();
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
            check_volume(bin)?;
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
            stop_idle(&socket)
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
        ("explain", _) => status::explain(&socket, rest),
        ("wait", _) => status::wait(&socket, rest),
        ("open" | "attach" | "codex" | "claude" | "run", _) => {
            launch::run(bin, &socket, local, action, rest)
        }
        ("-h" | "--help", []) => {
            println!("{HELP}\n\nCommands for people and agents, see gladterm GROUP --help:");
            print!("{}", gladterm_control::commands::overview());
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
            e.downcast_ref::<Failure>()
                .map_or(ExitCode::FAILURE, |e| ExitCode::from(e.code as u8))
        }
    }
}
