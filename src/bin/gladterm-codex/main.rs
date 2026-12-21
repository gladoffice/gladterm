//! Optional PTY launcher. The stock Codex TUI owns the foreground process
//! group. The observer never proxies the TUI connection or sends input.
#[cfg(target_os = "linux")]
mod events;

#[cfg(target_os = "linux")]
mod linux {
    use super::events;
    use std::{
        env, io,
        path::PathBuf,
        process::{ExitCode, Stdio},
        time::Duration,
    };
    use tokio::{
        process::Command,
        signal::unix::{SignalKind, signal},
        time::timeout,
    };

    fn codex(program: &std::path::Path, foreground: bool) -> Command {
        let mut cmd = Command::from(gladterm_control::agent_command(program));
        cmd.kill_on_drop(true)
            .process_group(0)
            .env_remove("GLADTERM_EVENT_DIR");
        let parent = std::process::id() as libc::pid_t;
        // SAFETY: no allocation or locks between fork and exec. Set up job
        // control before the TUI can read its tty. A background process group
        // needs SIGTTOU blocked while taking the foreground.
        unsafe {
            cmd.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) < 0 {
                    return Err(io::Error::last_os_error());
                }
                if libc::getppid() != parent {
                    return Err(io::Error::from_raw_os_error(libc::ECHILD));
                }
                if foreground {
                    let mut mask = std::mem::zeroed();
                    let mut previous = std::mem::zeroed();
                    libc::sigemptyset(&mut mask);
                    libc::sigaddset(&mut mask, libc::SIGTTOU);
                    if libc::sigprocmask(libc::SIG_BLOCK, &mask, &mut previous) < 0
                        || libc::tcsetpgrp(0, libc::getpgrp()) < 0
                        || libc::sigprocmask(libc::SIG_SETMASK, &previous, std::ptr::null_mut()) < 0
                    {
                        return Err(io::Error::last_os_error());
                    }
                }
                Ok(())
            });
        }
        cmd
    }

    pub async fn run() -> events::Result<ExitCode> {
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
        let mut hup = signal(SignalKind::hangup())?;
        let program = env::args_os()
            .nth(2)
            .map(PathBuf::from)
            .unwrap_or_else(|| "codex".into());
        let mut server = codex(&program, false)
            .args(["app-server", "--listen", &address])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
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
        let mut tui = codex(&program, true)
            .args(["--remote", &address])
            .args(env::args_os().skip(3))
            .spawn()?;
        let status = {
            let observer = events::observe(connection, &mut out);
            tokio::pin!(observer);
            let mut watching = true;
            loop {
                tokio::select! {
                    status = tui.wait() => break status?,
                    _ = hup.recv() => return Ok(ExitCode::FAILURE),
                    status = server.wait() => return Err(format!("Codex app-server disconnected ({}). Open a new session.",status?).into()),
                    _ = &mut observer, if watching => {
                        watching = false;
                    }
                }
            }
        };
        // Release the endpoint when the original TUI exits, even if its final
        // screen and the event log are retained for reattachment.
        // Let the server flush its own state before forcing shutdown.
        if let Some(pid) = server.id() {
            // SAFETY: this child has not been reaped. Its PID cannot be reused.
            unsafe {
                libc::kill(pid as libc::pid_t, libc::SIGTERM);
            }
            match timeout(Duration::from_secs(3), server.wait()).await {
                Ok(result) => {
                    result?;
                }
                Err(_) => server.kill().await?,
            }
        }
        Ok(ExitCode::from(status.code().unwrap_or(1) as u8))
    }
}

#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() -> std::process::ExitCode {
    match linux::run().await {
        Ok(code) => code,
        Err(error) => {
            eprintln!("GladTerm: {error}\r\nUse gladterm open -- codex for the ordinary terminal.");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("Managed Codex requires Linux. Use gladterm open -- codex.");
    std::process::exit(1)
}
