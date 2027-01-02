//! Optional PTY launcher. The stock Codex TUI owns the foreground process
//! group. The observer never proxies the TUI connection or sends input.
#[path = "../../bound_child.rs"]
mod bound_child;
#[path = "../../ending.rs"]
mod ending;
mod events;
#[path = "../../../shared/local_socket.rs"]
mod local_socket;
mod requests;

use std::{
    env,
    path::PathBuf,
    process::{ExitCode, Stdio},
    time::Duration,
};
use tokio::{process::Command, time::timeout};

fn codex(program: &std::path::Path, foreground: bool) -> Command {
    let mut cmd = Command::from(gladterm_control::agent_command(program));
    cmd.kill_on_drop(true)
        .env_remove("GLADTERM_EVENT_DIR")
        .env_remove("GLADTERM_EVENT_READER");
    bound_child::in_group(&mut cmd, foreground);
    cmd
}

async fn run() -> events::Result<ExitCode> {
    let dir = PathBuf::from(
        env::var_os("GLADTERM_EVENT_DIR")
            .ok_or("Use gladterm codex with an up-to-date GladTerm daemon.")?,
    );
    env::set_current_dir(env::args_os().nth(1).ok_or("Run gladterm codex.")?)
        .map_err(|e| format!("Check the project passed to --cd. {e}"))?;
    let socket = dir.join("app.sock");
    let address = format!(
        "unix://{}",
        socket.to_str().ok_or("Use a UTF-8 socket path.")?
    );
    let mut out = events::Log::open(&dir.join("events.jsonl"))?;
    let mut args: Vec<_> = env::args_os().skip(3).collect();
    // Codex reports a continued thread only when its next turn starts. The
    // desktop looks here before it continues a thread a second time.
    let resumed = match args.as_slice() {
        [command, id, ..] if command == "resume" => id
            .to_str()
            .filter(|id| !id.starts_with('-'))
            .map(str::to_owned),
        _ => None,
    };
    let mut notes = events::Notes::new(&dir, resumed)?;
    let mut requests = requests::Requests::new(&dir);
    let mut hup = ending::hangup()?;
    let program = env::args_os()
        .nth(2)
        .map(PathBuf::from)
        .unwrap_or_else(|| "codex".into());
    let mut server = codex(&program, false);
    server
        .args(["app-server", "--listen", &address])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut server = bound_child::spawn(&mut server)
        .map_err(|e| format!("Cannot start codex. Check the daemon's PATH. {e}"))?;
    let connection = tokio::select! {
        _ = hup.recv() => return Ok(ExitCode::FAILURE),
        status = server.wait() => return Err(format!("Codex app-server exited ({}). Check codex app-server --help and your config.",status?).into()),
        result = timeout(Duration::from_secs(12), events::connect(&socket)) => match result {
            Ok(Ok(ws)) => Some(ws),
            _ if socket.exists() => None, // Keep the original TUI available.
            _ => return Err("Cannot connect to Codex app-server. Check Unix socket support and the socket path length.".into()),
        },
    };
    // The first user turn creates the persistent thread. Report a live
    // observer before starting the TUI rather than inferring it from an empty log.
    if connection.is_some() {
        out.listening()?;
    }
    let mut tui = codex(&program, true);
    // The options belong to this subcommand.
    if args.first().is_some_and(|command| command == "resume") {
        tui.arg(args.remove(0));
    }
    tui.args(["--remote", &address]).args(args);
    let mut tui = bound_child::spawn(&mut tui)?;
    let status = {
        let observer = events::observe(connection, &mut out, &mut notes, &mut requests);
        tokio::pin!(observer);
        let mut watching = true;
        loop {
            tokio::select! {
                status = bound_child::wait(&mut tui) => break status?,
                _ = hup.recv() => return Ok(ExitCode::FAILURE),
                status = server.wait() => return Err(format!("Codex app-server disconnected ({}). Open a new session.",status?).into()),
                _ = &mut observer, if watching => {
                    watching = false;
                }
            }
        }
    };
    // Codex names the address of our server, which ends now.
    if let Some(id) = notes.shown().filter(|_| status.success()) {
        println!("To continue this conversation later, run: codex resume {id}");
    }
    // Release the endpoint when the original TUI exits, even if its final
    // screen and the event log are retained for reattachment.
    // Let the server flush its own state before forcing shutdown.
    if let Some(pid) = server.id() {
        bound_child::ask_to_end(pid);
        match timeout(Duration::from_secs(3), server.wait()).await {
            Ok(result) => {
                result?;
            }
            Err(_) => server.kill().await?,
        }
    }
    Ok(ExitCode::from(status.code().unwrap_or(1) as u8))
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> std::process::ExitCode {
    if bound_child::guarded() {
        return std::process::ExitCode::SUCCESS;
    }
    let result = run().await;
    bound_child::end_rest();
    match result {
        Ok(code) => code,
        Err(error) => {
            eprintln!("GladTerm: {error}\r\nUse gladterm open -- codex for the ordinary terminal.");
            std::process::ExitCode::FAILURE
        }
    }
}
