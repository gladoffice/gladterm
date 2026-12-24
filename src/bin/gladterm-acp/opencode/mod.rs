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
use tokio::{process::Command, time::timeout};

const PLUGIN: &str = include_str!("plugin.js");
/// A service that starts for the first time has to unpack itself.
const START: Duration = Duration::from_secs(20);
/// The interface that we know. Only a new major version may change it.
const MAJOR: &str = "2.";

const NO_SERVICE: &str = "Chat cannot reach the OpenCode service. Terminal keeps working.";
const NO_PLUGINS: &str =
    "Chat cannot read the plugin list of your OpenCode settings. Terminal keeps working.";

struct Log(Journal);

impl Log {
    fn append(&mut self, event: event::Event) -> Result<()> {
        // A log can start again at a new view or message.
        let kind = match event {
            event::Event::View { .. } | event::Event::Submitted { .. } => Kind::Submit,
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
    Service::new(&found.url, &found.password).ok_or_else(|| NO_SERVICE.into())
}

#[derive(Deserialize)]
struct Info {
    version: String,
}

/// The running service, if it is one that we know.
async fn connect(folders: &Folders) -> Result<Service> {
    let service = registered(folders)?;
    let info: Info = service.get("/api/info").await?;
    if !info.version.starts_with(MAJOR) {
        return Err(http::Strange.into());
    }
    Ok(service)
}

fn opencode(program: &Path) -> Command {
    let mut cmd = Command::from(gladterm_control::agent_command(program));
    cmd.env_remove("GLADTERM_EVENT_DIR")
        .env_remove("GLADTERM_INLINE");
    cmd
}

/// Start the service before the TUI does, so that it does not get our variable.
async fn start_service(program: &Path) -> Result<()> {
    let quiet = |args: &[&str]| {
        let mut cmd = opencode(program);
        cmd.args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        cmd
    };
    // To version 1 "service" would be the name of a folder.
    let version = timeout(START, quiet(&["--version"]).output()).await??;
    let version = String::from_utf8_lossy(&version.stdout);
    let number = version.trim().trim_start_matches("opencode").trim_start();
    if !number.trim_start_matches('v').starts_with(MAJOR) {
        return Err(http::Strange.into());
    }
    let mut start = quiet(&["service", "start"]);
    // The service can keep these open, so nobody may wait for their end.
    let status = timeout(START, start.stdout(Stdio::null()).status()).await??;
    if !status.success() {
        return Err(NO_SERVICE.into());
    }
    Ok(())
}

/// A cause that means something to the user.
fn readable(error: Box<dyn std::error::Error>) -> Box<dyn std::error::Error> {
    if error.is::<http::Strange>() || error.is::<serde_json::Error>() {
        observer::STRANGE.into()
    } else {
        NO_SERVICE.into()
    }
}

/// The plugin in a folder of this session, and the variable that loads it.
async fn prepare(dir: &Path, program: &Path, args: &[String]) -> Result<(Folders, Route, String)> {
    if !config::observable(args) {
        return Err("OpenCode runs without its service here. Chat needs it.".into());
    }
    let folders = Folders::detect().ok_or(NO_PLUGINS)?;
    let own = config::own().map_err(|()| NO_PLUGINS)?;
    if !folders.ready() {
        return Err(NO_PLUGINS.into());
    }
    if connect(&folders).await.is_err() {
        start_service(program).await.map_err(readable)?;
        connect(&folders).await.map_err(readable)?;
    }
    let plugin = dir.join("opencode");
    fs::create_dir(&plugin)?;
    fs::write(plugin.join("tui.js"), PLUGIN)?;
    let route = Route::listen(&plugin)?;
    let options = json!({"report": route.address, "own": own});
    // The first start of the service can have written the configuration.
    let content = folders
        .merged(own.as_deref(), &plugin, options)
        .ok_or(NO_PLUGINS)?;
    Ok((folders, route, content))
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
    let mut log = Log(Journal::open(&dir.join("events.jsonl"))?);
    // The desktop looks here before it continues a conversation a second time.
    let resumed = match args.as_slice() {
        [option, id] if option == "--session" => Some(id.clone()),
        _ => None,
    };
    let note = Note {
        id: resumed,
        directory: env::current_dir()?,
    };
    note.write(&dir)?;
    let mut tui = opencode(&program);
    tui.args(&args).kill_on_drop(true);
    bound_child::in_group(&mut tui, true);
    let mut observer = match prepare(&dir, &program, &args).await {
        Ok((folders, route, content)) => {
            tui.env(config::VARIABLE, content);
            Some(Observer::new(&dir, folders, route, note)?)
        }
        Err(reason) => {
            log.append(event::Event::Issue(text::shown(&reason.to_string())))?;
            None
        }
    };
    let mut tui = bound_child::spawn(&mut tui)
        .map_err(|e| format!("Cannot start OpenCode. Check the service's PATH. {e}"))?;
    let watch = async {
        if let Some(observer) = &mut observer
            && let Err(error) = observer.run(&mut log).await
        {
            // A full or closed log ends Chat, never the program.
            let _ = log.append(event::Event::Issue(text::shown(&error.to_string())));
        }
        std::future::pending::<()>().await
    };
    let status = tokio::select! {
        status = tui.wait() => status?,
        _ = hangup.recv() => return Ok(ExitCode::FAILURE),
        () = watch => unreachable!(),
    };
    Ok(ExitCode::from(status.code().unwrap_or(1) as u8))
}
