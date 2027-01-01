//! The launcher manages host sessions and controls local desktop windows.
#[path = "gladterm/alarm.rs"]
mod alarm;
#[path = "gladterm/automation.rs"]
mod automation;
#[path = "gladterm/commands.rs"]
mod commands;
#[path = "../../shared/desktop_shell.rs"]
mod desktop_shell;
#[path = "gladterm/edit.rs"]
mod edit;
#[path = "gladterm/guide.rs"]
mod guide;
#[cfg(unix)]
#[path = "gladterm/host_files.rs"]
mod host_files;
#[cfg(unix)]
#[path = "gladterm/host_git.rs"]
mod host_git;
/// A paired phone sends single keys only.
#[allow(dead_code)]
#[path = "../../shared/input.rs"]
mod input;
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../job.rs"]
mod job;
#[path = "gladterm/launch.rs"]
mod launch;
#[path = "gladterm/mcp.rs"]
mod mcp;
#[path = "gladterm/mobile.rs"]
mod mobile;
#[path = "../../shared/opencode_config.rs"]
mod opencode_config;
#[path = "../../shared/plugin_paths.rs"]
mod plugin_paths;
#[allow(dead_code)]
#[path = "../process.rs"]
mod process;
#[path = "gladterm/restart.rs"]
mod restart;
#[path = "gladterm/share.rs"]
mod share;
#[path = "gladterm/skill.rs"]
mod skill;
#[path = "gladterm/status.rs"]
mod status;

use gladterm_control::{
    SocketFile, UnixStream,
    commands::{Code, Failure},
    exec, hand_over, lost_reply, private_dir, program_name, spawn_service,
};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, BufRead, BufReader, IsTerminal, Write},
    path::{Path, PathBuf, absolute},
    process::{Command, ExitCode, Stdio},
    thread,
    time::{Duration, Instant},
};

const HELP: &str = "Usage: gladterm [--socket PATH] [COMMAND]
  Without a command, restore the last window or start a single shell.
  Local launches start the service when needed. --socket disables auto-start.
  --no-plugins          The same without plugins from folders
  /FILE ...             Open files or a folder by their absolute paths, like gladterm edit
  --version, -V         Print the GladTerm version
  serve [--engine libghostty|alacritty]
  mobile [--control]    SSH forced command for the phone app. Read only by default.
  stop                  Stop the local service only when no sessions remain
  list [--details|--json]
  close ID
  explain ID [--screen]  Say where the status of an agent comes from. --screen adds the text it was read from.
  wait ID --until STATE[,STATE...] [--timeout SECONDS]
      Return at approval, ready, working, failed or exited. Exit codes: 2 timeout, 3 closed or unknown session, 4 no status.
  open [--cd DIR] [OPTIONS] [--detach] [--no-plugins] [-- COMMAND ...]
      Opens a fresh window without replacing the saved layout. With --socket, use an absolute host directory or the service default.
  codex [--cd DIR] [--detach]   Start Codex with private local events
  claude [--cd DIR] [--detach]  Start Claude Code with private local events
  run NAME [--native|--acp] [--cd DIR] [--detach] [-- ARG ...]
      Default: a trusted NAME.chat.lua
      --native: built-in claude/codex/opencode or an installed Lua adapter
      --acp: local opencode acp, claude-agent-acp, codex-acp or a stdio agent on PATH
  run NAME --acp --list-sessions [TEXT] [--cd DIR] [-- ARG ...]  List or filter saved chat titles and IDs
  run NAME --acp --resume ID [--cd DIR] [--detach] [-- ARG ...]  Continue a saved chat
  inline claude|codex|opencode   Open Chat in this GladTerm shell
  inline codex|opencode -- OPTION ...  Pass interactive options to the TUI
  inline NAME --acp [--resume ID] [-- ARG ...] Use an installed ACP agent in this shell
  attach ID [--watch] [OPTIONS]
  plugin install FILE_OR_FOLDER | plugin list | plugin remove NAME
  plugin replay NAME EVENTS.jsonl       Preview an installed Chat adapter offline

  commands [--markdown]             List all commands in the catalog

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
    commands::send_to(socket, None, &request)
}

/// Like `call`, for requests that change nothing.
fn read(socket: &Path, request: Value) -> Result<Value> {
    call(socket, request).map_err(|e| unanswered(e).into())
}

/// Keep the code of an error, if it has one.
fn or_code(e: Box<dyn std::error::Error>, code: Code) -> Failure {
    match e.downcast::<Failure>() {
        Ok(failure) => *failure,
        Err(e) => Failure::new(code, e.to_string()),
    }
}

fn failure(e: Box<dyn std::error::Error>) -> Failure {
    or_code(e, Code::Failed)
}

fn wrong_arguments(e: Box<dyn std::error::Error>) -> Failure {
    or_code(e, Code::Usage)
}

/// Without an answer to a question about the service, nothing has changed.
fn unanswered(e: Box<dyn std::error::Error>) -> Failure {
    let failure = failure(e);
    if failure.code != Code::Unknown {
        return failure;
    }
    Failure::new(
        Code::Failed,
        "The GladTerm service does not answer, so nothing was done. Try again.",
    )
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
    let lost = |e| Failure::from(lost_reply(e));
    stream.write_all(&bytes).map_err(lost)?;
    bytes.clear();
    BufReader::new(stream)
        .read_until(b'\n', &mut bytes)
        .map_err(lost)?;
    if !bytes.ends_with(b"\n") {
        return Err(lost(io::ErrorKind::UnexpectedEof.into()).into());
    }
    Ok(serde_json::from_slice(&bytes).map_err(|e| lost(e.into()))?)
}

fn overview(socket: &Path) -> Result<Value> {
    read(socket, json!({"op":"overview"})).map_err(|e| {
        format!("Session overview unavailable. Check the service version on this host. {e}").into()
    })
}

fn session_id(s: &str) -> Result<u64> {
    Ok(s.parse().map_err(|_| {
        Failure::usage(format!(
            "Expected a session number, not {s:?}. See gladterm list."
        ))
    })?)
}

/// Name the word that no command accepts. The full help would hide it.
fn unknown(args: &[String]) -> Failure {
    const HELP: &str = "Run gladterm --help.";
    let (action, rest) = args.split_first().unwrap();
    // The options of the commands that leave their other words to this.
    let known: &[&str] = match action.as_str() {
        "stop" | "join" | "-h" | "--help" => &[],
        "list" => &["--details", "--json"],
        "mobile" => &["--control"],
        "serve" => &["--engine", "libghostty", "alacritty"],
        "share" => &["--pipe"],
        "close" if rest.is_empty() => {
            return Failure::usage("gladterm close needs a session number. See gladterm list.");
        }
        "close" => {
            return Failure::usage(format!("Unexpected {:?} after gladterm close ID.", rest[1]));
        }
        "--socket" => return Failure::usage(format!("--socket needs a path. {HELP}")),
        option if option.starts_with('-') => {
            return Failure::usage(format!("Unknown option {option:?}. {HELP}"));
        }
        path if path.ends_with(".lua") => {
            return Failure::usage(format!(
                "Unknown command {path:?}. Run a script with gladterm lua FILE or open it with gladterm edit FILE."
            ));
        }
        path if path.contains(std::path::is_separator) || Path::new(path).exists() => {
            return Failure::usage(format!(
                "Unknown command {path:?}. Open a file or folder with gladterm edit PATH."
            ));
        }
        _ => return Failure::usage(format!("Unknown command {action:?}. {HELP}")),
    };
    let wrong = rest.iter().find(|word| !known.contains(&word.as_str()));
    // Otherwise a known word appears twice.
    Failure::usage(match wrong.or(rest.last()) {
        Some(word) => format!("Unexpected {word:?} after gladterm {action}. {HELP}"),
        None => format!("gladterm {action} does not work like this. {HELP}"),
    })
}

fn lock_runtime(path: &Path) -> io::Result<fs::File> {
    let dir = private_dir(path)?;
    dir.lock()?;
    Ok(dir)
}

/// Stop a service without sessions. The caller holds the lock of the folder.
fn stop_idle(socket: &Path) -> Result<()> {
    let node = SocketFile::open(socket)
        .map_err(|e| format!("Check gladterm list before stopping the service ({e})."))?;
    call(socket, json!({"op":"stop_idle"}))?;
    wait_for_end(socket, &node)
}

fn wait_for_end(socket: &Path, node: &SocketFile) -> Result<()> {
    // Wait for this socket to disappear, not for a replacement
    // service that may already be accepting connections.
    let deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < deadline {
        if !node.is_at(socket) {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(10));
    }
    Err("Still waiting for the local service to stop. Check gladterm list.".into())
}

/// macOS runs an application in a disk image, or a download that was never
/// moved, from a read-only volume. A service there would block ejecting the
/// image or lose its programs.
#[cfg(unix)]
fn check_volume(bin: &Path) -> Result<()> {
    use rustix_openpty::rustix::fs::{StatVfsMountFlags, statvfs};
    if cfg!(target_os = "macos") && statvfs(bin)?.f_flag.contains(StatVfsMountFlags::RDONLY) {
        return Err("Move GladTerm to Applications first, then open it there.".into());
    }
    Ok(())
}

#[cfg(windows)]
fn check_volume(_: &Path) -> Result<()> {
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
    start_locked(bin, socket)?;
    Ok(dir)
}

/// Returns whether it started a service. Otherwise another one runs already.
/// The caller holds the lock of the folder.
fn start_locked(bin: &Path, socket: &Path) -> Result<bool> {
    match connect(socket) {
        Ok(_) => return Ok(false),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e)
            if e.kind() == io::ErrorKind::ConnectionRefused
                && SocketFile::open(socket)?.is_own_socket() =>
        {
            fs::remove_file(socket)?
        }
        Err(e) => return Err(format!("Check the local socket {}: {e}", socket.display()).into()),
    }
    check_volume(bin)?;
    let mut command = Command::new(bin.join(program_name("gladtermd")));
    command
        .arg(socket)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // Windows does not let anybody delete the working directory of a program.
    if cfg!(windows)
        && let Some(home) = env::home_dir()
    {
        command.current_dir(home);
    }
    if cfg!(target_os = "macos") {
        // Finder gives the application only the system directories.
        command.env("PATH", gladterm_control::AgentPath::detect().joined()?);
        // It sets no locale either, and login shells add one only since macOS 26.
        let unset = |name| env::var_os(name).is_none_or(|value| value.is_empty());
        if ["LC_ALL", "LC_CTYPE", "LANG"].into_iter().all(unset) {
            command.env("LC_CTYPE", "UTF-8");
        }
    }
    let mut daemon = spawn_service(&mut command)?;
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        if connect(socket).is_ok() {
            #[cfg(target_os = "macos")]
            if !gladterm_control::in_desktop_session() {
                eprintln!(
                    "This service starts outside the desktop of this Mac, for example over SSH. Programs in its terminals cannot use the login keychain, so Claude Code or gh may appear signed out. To avoid this, open GladTerm on the Mac itself first."
                );
            }
            return Ok(true);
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
#[cfg(unix)]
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
#[cfg(unix)]
fn interactive_shell(executable: &Path, bin: &Path) -> Result<()> {
    let shell = env::var_os("SHELL")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/bin/sh".into());
    let mut cmd = Command::new(&shell);
    let scripts = shell_scripts(bin);
    let bashrc = scripts.join("gladterm-bashrc");
    let zsh = scripts.join("gladterm-zsh");
    // Only the scripts below read it, and they do not export it.
    let marks = || {
        let config = plugin_paths::config_dir();
        let on = config
            .ok()
            .is_none_or(|dir| gladterm_control::shell_marks(&dir));
        if on { "1" } else { "0" }
    };
    match Path::new(&shell).file_name().and_then(|s| s.to_str()) {
        Some("bash") if bashrc.is_file() => {
            cmd.env("GLADTERM_CHAT_CLI", executable)
                .env("GLADTERM_FOLDER_WIDGET", "1")
                .env("GLADTERM_SHELL_MARKS", marks())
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
                .env("GLADTERM_SHELL_MARKS", marks())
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
    Err(exec(&mut cmd).into())
}

/// The service starts the shell itself, so that no launcher waits for it.
#[cfg(windows)]
fn interactive_shell(_: &Path, _: &Path) -> Result<()> {
    Err("Open a shell with gladterm open.".into())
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
            root.join("native-ui/target/release")
        } else {
            bin.to_owned()
        }
        .join(program_name("gladterm-ui"));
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

/// Let the desktop take the place of this process and keep its pipes.
#[cfg(unix)]
fn replace(command: &mut Command) -> io::Error {
    exec(command)
}

/// The desktop inherits the pipes, so nobody needs this process.
#[cfg(windows)]
fn replace(command: &mut Command) -> io::Error {
    match command.spawn() {
        Ok(_) => std::process::exit(0),
        Err(e) => e,
    }
}

/// Wait for a command of the desktop program.
#[cfg(unix)]
fn run_desktop(command: &mut Command) -> io::Error {
    exec(command)
}

/// A program with windows cannot write to our console, so pass its output on.
#[cfg(windows)]
fn run_desktop(command: &mut Command) -> io::Error {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    match command.spawn().and_then(|child| child.wait_with_output()) {
        Ok(output) => {
            let _ = io::stdout().write_all(&output.stdout);
            let _ = io::stderr().write_all(&output.stderr);
            std::process::exit(output.status.code().unwrap_or(1))
        }
        Err(e) => e,
    }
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
    let program = gladterm_control::acp_program(name);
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

/// Whether OpenCode can start with our plugin next to the user's own ones.
fn opencode_chat(args: &[String]) -> bool {
    cfg!(unix)
        && opencode_config::observable(args)
        && opencode_config::Folders::detect().is_some_and(|folders| folders.ready())
}

fn inline(bin: &Path, args: &[String]) -> Result<()> {
    let (name, flags) = args
        .split_first()
        .ok_or("Choose claude, codex, opencode or NAME --acp.")?;
    let cwd = env::current_dir()?;
    if name == "opencode"
        && let Some(args) = match flags {
            [] => Some(flags),
            [sep, rest @ ..] if sep == "--" => Some(rest),
            _ => None,
        }
    {
        let program = acp_program(name)?;
        let mut original = gladterm_control::agent_command(&program);
        original.args(args);
        // On macOS a terminal ends with the first program that failed to start
        // in it, so look for the helper before.
        let helper = bin.join(program_name("gladterm-acp"));
        if !opencode_chat(args) || !helper.is_file() {
            return Err(exec(&mut original).into());
        }
        let mut helper = Command::new(helper);
        helper.arg("--opencode").arg(&cwd).arg(program).args(args);
        // Without Chat, for example with a service from before an update, the
        // user still gets the program.
        let Ok((dir, Some(tty))) = claim_inline(name, &cwd) else {
            return Err(exec(&mut original).into());
        };
        helper
            .env("GLADTERM_EVENT_DIR", dir)
            .env("GLADTERM_EVENT_READER", name);
        // The tab already shows this terminal, so the program alone needs it too.
        let tty = Path::new(&tty);
        return run_on(helper, tty).or_else(|_| run_on(original, tty));
    }
    let codex_flags = name == "codex" && flags.first().is_some_and(|s| s == "--");
    let native = codex_flags || flags.is_empty() && matches!(name.as_str(), "claude" | "codex");
    let (mut helper, reader) = if native {
        let mut cmd = Command::new(bin.join(program_name(&format!("gladterm-{name}"))));
        cmd.arg(&cwd);
        if codex_flags {
            cmd.arg("codex").args(&flags[1..]);
        }
        (cmd, name.clone())
    } else {
        let usage = "Use gladterm inline claude|codex|opencode or gladterm inline NAME --acp [--resume ID] [-- ARG ...].";
        let mut cmd = Command::new(bin.join(program_name("gladterm-acp")));
        let flags = match flags {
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
    let (dir, tty) = claim_inline(&reader, &cwd)?;
    helper
        .env("GLADTERM_EVENT_DIR", dir)
        .env("GLADTERM_EVENT_READER", reader);
    if native {
        // The parent stays in the original shell's foreground group. The TUI
        // gets a controlling terminal that no shell will ever read.
        let tty = tty.ok_or(
            "Inline Chat needs the updated service. Use a new Chat tab or run the CLI directly with command.",
        )?;
        return run_on(helper, Path::new(&tty));
    }
    let error = exec(&mut helper);
    Err(format!(
        "Cannot start the Chat helper for {name}. Check the GladTerm installation. {error}"
    )
    .into())
}

/// Connect this shell to a new Chat. Returns its private folder and, for the
/// original programs, a terminal of their own.
fn claim_inline(reader: &str, cwd: &Path) -> Result<(String, Option<String>)> {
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
    Ok((dir.to_owned(), reply["tty"].as_str().map(str::to_owned)))
}

/// Run a program on another terminal and end with its exit code. This only
/// returns if the program cannot start.
#[cfg(unix)]
fn run_on(mut helper: Command, tty: &Path) -> Result<()> {
    use rustix_openpty::rustix::process;
    use std::os::{
        fd::BorrowedFd,
        unix::process::{CommandExt, ExitStatusExt},
    };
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

/// The service has already refused this.
#[cfg(windows)]
fn run_on(_: Command, _: &Path) -> Result<()> {
    Err("Windows cannot show Chat for this program in the same terminal.".into())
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

fn asks_version(args: &[String]) -> bool {
    matches!(args, [flag] if flag == "--version" || flag == "-V")
}

fn run(args: &[String]) -> Result<()> {
    if asks_version(args) {
        commands::say(concat!("GladTerm ", env!("GLADTERM_VERSION"), "\n"))?;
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
        let error = exec(agent.args(rest));
        return Err(format!("Cannot start {program}. {error}").into());
    }
    #[cfg(unix)]
    if let [flag, service] = args
        && flag == "--internal-files"
    {
        return host_files::run(service);
    }
    // A window hands over to the installed desktop, see tabs/restart.rs there.
    if let [flag, socket, rest @ ..] = args
        && flag == "--internal-restart"
    {
        let mut window = client(bin, "gpui")?;
        local_window(&mut window, bin, false);
        window.arg(socket).args(rest);
        if env::var_os(gladterm_control::NO_PLUGINS).is_some() {
            // The programs in the window must not have the variable.
            window
                .arg("--no-plugins")
                .env_remove(gladterm_control::NO_PLUGINS);
        }
        return Err(replace(&mut window).into());
    }
    if let [flag, socket, instance, seen @ ..] = args
        && flag == "--internal-restart-service"
    {
        return restart::from_desktop(bin, Path::new(socket), instance, seen);
    }
    if let [flag, folder] = args
        && flag == "--internal-end-sessions"
    {
        return restart::end(Path::new(folder));
    }
    let runtime = gladterm_control::runtime_dir()?;
    let default = runtime.join("control");
    let (socket, args, local) = match args {
        [flag, path, rest @ ..] if flag == "--socket" => {
            if path.is_empty() {
                return Err(Failure::usage("Use --socket PATH with a nonempty path.").into());
            }
            (absolute(path)?, rest, false)
        }
        _ => (default, args, true),
    };
    if let [name, flag] = args
        && matches!(flag.as_str(), "-h" | "--help")
        && matches!(
            name.as_str(),
            "serve"
                | "mobile"
                | "stop"
                | "list"
                | "close"
                | "explain"
                | "wait"
                | "inline"
                | "commands"
        )
    {
        commands::say(&format!("{HELP}\n"))?;
        return Ok(());
    }
    if local
        && let [action, rest @ ..] = args
        && action == "inline"
    {
        return inline(bin, rest);
    }
    // A file manager starts the program with nothing but files.
    let files;
    let args = if local && args == ["open"] && desktop_icon() {
        &[]
    } else if local
        && let [first, ..] = args
        && gladterm_control::commands::edit::names_file(first)
    {
        files = [&["edit".to_owned()], args].concat();
        &files
    } else {
        args
    };
    let no_plugins = args == ["--no-plugins"];
    let args = if no_plugins { &[] } else { args };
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
        window.arg(socket);
        if no_plugins {
            window.arg("--no-plugins");
        }
        let err = hand_over(&mut window);
        return Err(format!("Cannot open GladTerm ({err}). Run ./native-ui/build.sh.").into());
    };
    if commands::known(args) {
        return commands::run(&socket, args);
    }
    if matches!(
        action.as_str(),
        "open" | "attach" | "codex" | "claude" | "run"
    ) {
        return launch::run(bin, &socket, local, action, rest);
    }
    let instance = commands::permit_older(&socket, local, action, rest)?;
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
                [op, file] if op == "install" && Path::new(file).is_dir() => {
                    // Hold the checked folder in the desktop until permission is decided.
                    let mut child = desktop
                        .args(["--plugins", "install-folder", file])
                        .stdin(Stdio::piped())
                        .stdout(Stdio::piped())
                        .spawn()?;
                    let mut output = BufReader::new(child.stdout.take().unwrap());
                    let mut ready = String::new();
                    output.read_line(&mut ready)?;
                    if ready.trim_end() == "ready" {
                        let permission = commands::permit_plugin(&socket, op, file);
                        let mut input = child.stdin.take().unwrap();
                        if permission.is_ok() {
                            input.write_all(&[1])?;
                        }
                        drop(input);
                        io::copy(&mut output, &mut io::stdout())?;
                        let status = child.wait()?;
                        permission?;
                        std::process::exit(status.code().unwrap_or(1));
                    }
                    std::process::exit(child.wait()?.code().unwrap_or(1));
                }
                [op, file] if op == "install" => {
                    // The file can change while the question is open.
                    let text = commands::snapshot(file).map_err(|e| match e.kind() {
                        io::ErrorKind::NotFound => {
                            Failure::missing(format!("{file} does not exist."))
                        }
                        _ => Failure::new(Code::Failed, format!("Cannot open {file} ({e}).")),
                    })?;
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
            let err = run_desktop(&mut desktop);
            Err(format!("Cannot manage local plugins ({err}). Run ./native-ui/build.sh.").into())
        }
        ("serve", []) | ("serve", [_, _]) => {
            if let [opt, name] = rest
                && !(opt == "--engine" && matches!(name.as_str(), "libghostty" | "alacritty"))
            {
                return Err(Failure::usage(
                    "Use serve --engine libghostty or serve --engine alacritty",
                )
                .into());
            }
            check_volume(bin)?;
            if local {
                private_dir(&runtime)?;
            }
            let mut service = Command::new(bin.join(program_name("gladtermd")));
            service.args(rest).arg(socket);
            Err(exec(&mut service).into())
        }
        ("stop", []) if !local => {
            Err(Failure::usage("gladterm stop works on the local service. Omit --socket.").into())
        }
        ("stop", []) => {
            let _shutdown = lock_runtime(&runtime)?;
            stop_idle(&socket)
        }
        ("list", [flag]) if matches!(flag.as_str(), "--details" | "--json") => {
            let response = overview(&socket)?;
            let sessions = response["sessions"]
                .as_array()
                .ok_or("Missing session overview")?;
            if flag == "--json" {
                commands::say(&format!("{response}\n"))?;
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
                    commands::say(&format!(
                        "{:>4}  {program:<18} {:<13} {access:<11} {project}\n",
                        session["id"],
                        field("state").unwrap_or_default()
                    ))?;
                }
            }
            Ok(())
        }
        ("list", []) => {
            let response = read(&socket, json!({"op":"list"}))?;
            for session in response["sessions"]
                .as_array()
                .ok_or("Missing session list")?
            {
                let state = if session["controlled"] == true {
                    "controlled"
                } else {
                    "detached"
                };
                commands::say(&format!(
                    "{} pid {} {} {state}\n",
                    session["id"],
                    session["pid"],
                    session["exit"].as_str().unwrap_or("running")
                ))?;
            }
            Ok(())
        }
        ("close", [id]) => {
            let request = json!({"op":"close","id":session_id(id)?});
            commands::send_to(&socket, instance, &request)?;
            Ok(())
        }
        ("explain", _) => status::explain(&socket, instance, rest),
        ("wait", _) => status::wait(&socket, rest),
        ("-h" | "--help", []) => {
            commands::say(&format!(
                "{HELP}\n\nCommands for people and agents, see gladterm GROUP --help:\n{}",
                gladterm_control::commands::overview()
            ))?;
            Ok(())
        }
        _ => Err(unknown(args).into()),
    }
}

#[test]
fn an_unknown_word_is_named_without_the_whole_help() {
    for (line, word) in [
        ("nonsense", "nonsense"),
        ("--bogus", "--bogus"),
        ("./x.lua", "gladterm lua"),
        ("folder/file", "gladterm edit"),
        ("list --bogus", "--bogus"),
        ("list --json --bogus", "--bogus"),
        ("list --json --json", "--json"),
        ("stop now", "now"),
        ("mobile --contrl", "--contrl"),
        ("close", "number"),
        ("close 1 2", "\"2\""),
        ("share", "share"),
        ("serve --engine", "--engine"),
        ("--socket", "path"),
    ] {
        let words: Vec<_> = line.split(' ').map(str::to_owned).collect();
        let failure = unknown(&words);
        assert_eq!(failure.code, Code::Usage, "{line}");
        assert!(failure.message.contains(word), "{line}: {failure}");
        assert!(failure.message.lines().count() == 1, "{line}: {failure}");
    }
}

fn main() -> ExitCode {
    #[cfg(windows)]
    gladterm_control::keep_handles();
    let words: Vec<_> = env::args_os().skip(1).collect();
    let selection = edit::is_selection(&words);
    let args: std::result::Result<Vec<_>, _> =
        words.iter().map(|s| s.clone().into_string()).collect();
    #[cfg(windows)]
    if !args.as_ref().is_ok_and(|args| asks_version(args))
        && let Err(e) = gladterm_control::refuse_elevated()
    {
        let _ = writeln!(io::stderr(), "{e}");
        if env::var_os("SSH_CONNECTION").is_some() {
            let _ = writeln!(
                io::stderr(),
                "Over SSH, sign in with an account without administrator rights."
            );
        }
        return ExitCode::from(gladterm_control::ELEVATED_CODE);
    }
    let result = if selection {
        edit::selection(words)
    } else {
        args.map_err(|_| "GladTerm expects UTF-8 arguments.".into())
            .and_then(|args| run(&args))
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(io::stderr(), "{e}");
            let code = e.downcast_ref::<Failure>().map(|e| e.code);
            // Only an agent is refused, and that message is for the agent.
            #[cfg(target_os = "linux")]
            if selection
                && code != Some(gladterm_control::commands::Code::Denied)
                && !io::stderr().is_terminal()
            {
                edit::notify(&e.to_string());
            }
            code.map_or(ExitCode::FAILURE, |code| ExitCode::from(code as u8))
        }
    }
}
