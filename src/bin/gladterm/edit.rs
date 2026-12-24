//! `gladterm edit`, which file managers also run. The files go to the window that
//! was active last. Without one, start a desktop that shows nothing else.
use gladterm_control::{
    Client,
    commands::{Call, Code, Failure},
    permission::Query,
    private_dir, runtime_dir, spawn_service,
};
use serde_json::Value;
use std::{
    env,
    fs::File,
    path::Path,
    process::Stdio,
    thread,
    time::{Duration, Instant},
};

/// How long the first window of a desktop may take.
const START_LIMIT: Duration = Duration::from_secs(30);

pub fn run(socket: &Path, mut call: Call) -> Result<Value, Failure> {
    let first = call.args.get("paths").and_then(|paths| paths[0].as_str());
    let Some(first) = first.map(ToOwned::to_owned) else {
        return Err(Failure::usage("Name a file or folder."));
    };
    let runtime = runtime_dir()?;
    private_dir(&runtime)?;
    // Windows starts this program once for each selected file. All of them
    // belong in one window, so only one process at a time looks for it.
    let turn = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(runtime.join("edit.lock"))?;
    turn.lock()?;
    let window = match Client::last_active()? {
        Some(window) => {
            let token = env::var("XDG_ACTIVATION_TOKEN").ok();
            if let Some(token) = token.filter(|token| !token.is_empty()) {
                let given = call.args.entry("activation_token").or_insert(Value::Null);
                if given.is_null() {
                    *given = token.into();
                }
            }
            window
        }
        // GPUI uses the token of the environment for its first window.
        None => start(socket, &call, Path::new(&first))?,
    };
    drop(turn);
    window.command(&call, |_| Ok(()))
}

fn start(socket: &Path, call: &Call, first: &Path) -> Result<Client, Failure> {
    let failed = |e: Box<dyn std::error::Error>| match e.downcast::<Failure>() {
        Ok(failure) => *failure,
        Err(e) => Failure::new(Code::Failed, e.to_string()),
    };
    if socket != runtime_dir()?.join("control") {
        return Err(Failure::usage(
            "This opens files of this computer. Omit --socket.",
        ));
    }
    let query = Query {
        pid: std::process::id(),
        call: call.clone(),
        level: call.level(call.spec()?),
        object: None,
        approved: false,
    };
    crate::commands::permit(&crate::commands::own_service(socket), &query).map_err(failed)?;
    let executable = gladterm_control::executable()?;
    let bin = executable.parent().unwrap();
    let mut desktop = crate::client(bin, "gpui").map_err(failed)?;
    crate::local_window(&mut desktop, bin, false);
    crate::start_local(bin, socket).map_err(failed)?;
    let folder = if first.is_dir() {
        first
    } else {
        first.parent().unwrap_or(first)
    };
    desktop
        .arg(socket)
        .arg("--files")
        .arg("--project")
        .arg(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // Do not keep a removable drive in use.
    if let Some(home) = env::home_dir() {
        desktop.current_dir(home);
    }
    let mut child = spawn_service(&mut desktop)?;
    let deadline = Instant::now() + START_LIMIT;
    loop {
        // The first window of a process has its number.
        if let Ok(window) = Client::connect(Some(child.id().into())) {
            return Ok(window);
        }
        if child.try_wait()?.is_some() || Instant::now() >= deadline {
            return Err(Failure::new(
                Code::Failed,
                "GladTerm did not open a window. Run gladterm in a terminal to see why.",
            ));
        }
        thread::sleep(Duration::from_millis(20));
    }
}
