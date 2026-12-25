//! The TUI of OpenCode together with an observer. The TUI is the original
//! program with one small plugin more, which reports the conversation on
//! screen. Everything else goes through the service that OpenCode runs on this
//! computer anyway. If anything is unknown, only Chat stops.
#[path = "../../../../shared/opencode_config.rs"]
mod config;
#[path = "../../../../shared/opencode.rs"]
mod event;
mod http;
mod observer;
mod route;
mod text;

use super::{Result, acp, bound_child, ending, journal, local_socket, permission};
use config::Folders;
use gladterm_control::Note;
use http::Service;
use journal::{Journal, Kind};
use observer::Observer;
use route::Route;
use serde::Deserialize;
use serde_json::json;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{ExitCode, Stdio},
    time::Duration,
};
use tokio::{
    process::Command,
    time::{sleep, timeout},
};

const PLUGIN: &str = include_str!("plugin.js");
/// The TUI needs the service too, and a cold start took 13 seconds on a busy
/// computer. Without a service in this time OpenCode runs without Chat.
const START: Duration = Duration::from_secs(30);
/// After this the terminal says why it is empty.
const QUIET: Duration = Duration::from_secs(3);
const RETRY: Duration = Duration::from_millis(500);
/// The interface that we know. Only a new major version may change it.
const MAJOR: &str = "2.";

const NO_SERVICE: &str = "Chat cannot reach the OpenCode service. Terminal keeps working.";
const NO_FILES: &str = "Chat cannot write its files. Terminal keeps working.";
const NO_PLUGINS: &str =
    "Chat cannot read the plugin list of your OpenCode settings. Terminal keeps working.";

struct Log(Journal);

impl Log {
    fn append(&mut self, mut event: event::Event) -> Result<()> {
        text::fit(&mut event);
        let kind = match event {
            // A log can start again at a new view or message.
            event::Event::View { .. } | event::Event::Submitted { .. } => Kind::Submit,
            // A full log still has room for the reason.
            event::Event::Issue(_) => Kind::Failure,
            _ => Kind::Record,
        };
        Ok(self.0.append(&event, kind)?)
    }
}

/// The service writes this file for its own clients.
#[derive(Deserialize)]
struct Registration {
    version: String,
    url: String,
    password: String,
    #[cfg(target_os = "macos")]
    pid: libc::pid_t,
}

/// Find the running service. The file holds the password, so it must be ours
/// alone, as OpenCode creates it.
fn registered(folders: &Folders) -> Result<Service> {
    let file = gladterm_control::file::no_follow(fs::File::options().read(true))
        .open(folders.state.join("service.json"))?;
    let info = file.metadata()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: this only returns a number.
        if info.uid() != unsafe { libc::getuid() } || info.mode() & 0o077 != 0 {
            return Err(NO_SERVICE.into());
        }
    }
    if !info.is_file() || info.len() > 64 * 1024 {
        return Err(NO_SERVICE.into());
    }
    let found: Registration =
        serde_json::from_reader(io::Read::take(file, 64 * 1024)).map_err(|_| NO_SERVICE)?;
    if !found.version.starts_with(MAJOR) {
        return Err(http::Strange.into());
    }
    // Linux knows who listens. Here at least the process must be there and ours.
    #[cfg(target_os = "macos")]
    // SAFETY: signal 0 only checks the process.
    if found.pid <= 0 || unsafe { libc::kill(found.pid, 0) } != 0 {
        return Err(NO_SERVICE.into());
    }
    Service::new(&found.url, &found.password).ok_or_else(|| NO_SERVICE.into())
}

#[derive(Deserialize)]
struct Info {
    version: String,
}

/// The running service and its version, if it is one that we know.
async fn connect(folders: &Folders) -> Result<(Service, String)> {
    let service = registered(folders)?;
    let info: Info = service.get("/api/info").await?;
    if !info.version.starts_with(MAJOR) {
        return Err(http::Strange.into());
    }
    Ok((service, info.version))
}

fn opencode(program: &Path) -> Command {
    let mut cmd = Command::from(gladterm_control::agent_command(program));
    cmd.env_remove("GLADTERM_EVENT_DIR")
        .env_remove("GLADTERM_INLINE");
    cmd
}

/// Make sure that a service runs which the TUI keeps. A service that the TUI
/// starts, also in place of one with another version, would inherit our variable
/// and pass it on to all windows.
async fn serve(folders: &Folders, program: &Path) -> std::result::Result<(), &'static str> {
    let quiet = |args: &[&str]| {
        let mut cmd = opencode(program);
        cmd.args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        cmd
    };
    let output = quiet(&["--version"]).output().await;
    let output = output.map_err(|_| NO_SERVICE)?.stdout;
    let version = String::from_utf8_lossy(&output);
    let version = version.trim().trim_start_matches("opencode").trim_start();
    let version = version.trim_start_matches('v');
    // To version 1 "service" would be the name of a folder.
    if !version.starts_with(MAJOR) {
        return Err(observer::STRANGE);
    }
    let running = async || {
        connect(folders)
            .await
            .map(|(_, running)| running == version)
    };
    if matches!(running().await, Ok(true)) {
        return Ok(());
    }
    // The service can keep these open, so nobody may wait for their end.
    let mut start = quiet(&["service", "start"]);
    let started = start.stdout(Stdio::null()).status().await;
    let started = started.is_ok_and(|status| status.success());
    // A busy computer can take longer to answer. The caller limits the time.
    loop {
        match running().await {
            Ok(same) => return same.then_some(()).ok_or(NO_SERVICE),
            Err(_) if started => sleep(RETRY).await,
            Err(_) => return Err(NO_SERVICE),
        }
    }
}

/// An observer, and the variable that loads the plugin in a folder of this
/// session.
async fn prepare(dir: &Path, program: &Path, args: &[String]) -> Result<(Observer, String)> {
    // The desktop looks here before it continues a conversation a second time.
    let resumed = match args {
        [option, id] if option == "--session" => Some(id.clone()),
        _ => None,
    };
    let note = Note {
        id: resumed,
        directory: env::current_dir()?,
    };
    note.write(dir).map_err(|_| NO_FILES)?;
    if !config::observable(args) {
        return Err("OpenCode runs without its service here. Chat needs it.".into());
    }
    let folders = Folders::detect().ok_or(NO_PLUGINS)?;
    let own = config::own().map_err(|()| NO_PLUGINS)?;
    if !folders.ready() {
        return Err(NO_PLUGINS.into());
    }
    let notice = async {
        sleep(QUIET).await;
        eprintln!("Waiting for the OpenCode service…");
        std::future::pending().await
    };
    tokio::select! {
        running = timeout(START, serve(&folders, program)) => running.map_err(|_| NO_SERVICE)??,
        () = notice => {}
    }
    let plugin = dir.join("opencode");
    let files = fs::create_dir(&plugin).and_then(|()| fs::write(plugin.join("tui.js"), PLUGIN));
    files.map_err(|_| NO_FILES)?;
    let route = Route::listen(&plugin).map_err(|_| NO_FILES)?;
    let options = json!({"report": route.address, "own": own});
    // The first start of the service can have written the configuration.
    let content = folders
        .merged(own.as_deref(), &plugin, options)
        .ok_or(NO_PLUGINS)?;
    let observer = Observer::new(dir, folders, route, note).map_err(|_| NO_FILES)?;
    Ok((observer, content))
}

/// Follow the TUI for as long as that works. Nothing here ends the program.
async fn follow(observer: Option<Observer>, log: &mut Option<Log>) {
    if let (Some(mut observer), Some(log)) = (observer, log)
        && let Err(error) = observer.run(log).await
    {
        // From here on nobody takes a command that Chat could not show.
        drop(observer);
        let _ = log.append(event::Event::Issue(text::shown(&error.to_string())));
    }
}

/// `gladterm-acp --opencode DIR PROGRAM [ARG ...]`
pub async fn run(mut args: impl Iterator<Item = std::ffi::OsString>) -> Result<ExitCode> {
    let dir = env::var_os("GLADTERM_EVENT_DIR")
        .map(PathBuf::from)
        .ok_or("Use gladterm opencode with an up-to-date GladTerm service.")?;
    env::set_current_dir(args.next().ok_or("Choose a project directory.")?)?;
    let program = args.next().map(PathBuf::from).ok_or("Choose OpenCode.")?;
    let args = args
        .map(|arg| arg.into_string().map_err(|_| "Use UTF-8 arguments."))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let mut hangup = ending::hangup()?;
    let mut log = Journal::open(&dir.join("events.jsonl")).map(Log).ok();
    let mut tui = opencode(&program);
    tui.args(&args).kill_on_drop(true);
    bound_child::in_group(&mut tui, true);
    let mut observer = None;
    if let Some(log) = &mut log {
        let prepared = tokio::select! {
            prepared = prepare(&dir, &program, &args) => prepared,
            _ = hangup.recv() => return Ok(ExitCode::FAILURE),
        };
        match prepared {
            Ok((ready, content)) => {
                tui.env(config::VARIABLE, content);
                observer = Some(ready);
            }
            Err(reason) => {
                let _ = log.append(event::Event::Issue(text::shown(&reason.to_string())));
            }
        }
    }
    let mut tui = bound_child::spawn(&mut tui)
        .map_err(|e| format!("Cannot start OpenCode. Check the service's PATH. {e}"))?;
    let watch = async {
        follow(observer, &mut log).await;
        std::future::pending::<()>().await
    };
    let status = tokio::select! {
        status = tui.wait() => status?,
        _ = hangup.recv() => return Ok(ExitCode::FAILURE),
        () = watch => unreachable!(),
    };
    Ok(ExitCode::from(status.code().unwrap_or(1) as u8))
}
