//! Open or attach a session. Parse the arguments, check the combination, then
//! spawn on the session host and hand this process over to the desktop client.
use super::{
    HELP, Result, acp_arguments, call, client, desktop_shell, local_window, lua_adapter, overview,
    resume_id, session_id, start_local,
};
use gladterm_control::Structured;
use serde_json::{Value, json};
use std::{
    env,
    io::{self, Write},
    os::unix::process::CommandExt,
    path::{Path, PathBuf, absolute},
    process::Command,
};

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Native,
    Acp,
    Headless,
    Sdk,
}

struct Launch<'a> {
    action: &'a str,
    // The program for run, otherwise the action itself.
    name: &'a str,
    mode: Option<Mode>,
    resume: Option<&'a str>,
    list_sessions: Option<&'a str>,
    project: Option<PathBuf>,
    workspace: Option<&'a str>,
    id: Option<u64>,
    ui: &'a str,
    detach: bool,
    watch: bool,
    // Child arguments, verbatim.
    args: &'a [String],
}

pub fn run(bin: &Path, socket: &Path, local: bool, action: &str, args: &[String]) -> Result<()> {
    let Some(launch) = Launch::parse(action, args, local)? else {
        println!("{HELP}");
        return Ok(());
    };
    let structured = launch.check(local)?;
    if let Some(query) = launch.list_sessions {
        return launch.list_acp_sessions(bin, query);
    }
    // Find the client first so a missing build never leaves a session behind.
    let window = if launch.detach {
        None
    } else {
        Some(client(bin, launch.ui)?)
    };
    let (id, instance) = if launch.opens() {
        let request = launch.request(bin, local, structured)?;
        let (id, instance) = launch.spawn(bin, socket, local, request)?;
        (id, Some(instance))
    } else {
        let id = launch
            .id
            .ok_or("Specify a session ID. Use ./gladterm list.")?;
        (id, None)
    };
    match window {
        Some(window) => launch.show(window, bin, socket, local, id, instance),
        None => Ok(()),
    }
}

impl<'a> Launch<'a> {
    // None means the user asked for help.
    fn parse(action: &'a str, mut args: &'a [String], local: bool) -> Result<Option<Self>> {
        let mut name = action;
        if action == "run" {
            let (program, rest) = args
                .split_first()
                .ok_or("Specify an adapter or ACP agent name. See gladterm run --help.")?;
            if matches!(program.as_str(), "-h" | "--help") {
                return Ok(None);
            }
            name = program;
            args = rest;
        }
        let mut launch = Self {
            action,
            name,
            mode: None,
            resume: None,
            list_sessions: None,
            project: None,
            workspace: None,
            id: None,
            ui: "gpui",
            detach: false,
            watch: false,
            args: &[],
        };
        let open = launch.opens();
        while let Some((flag, rest)) = args.split_first() {
            // Preserve all child arguments verbatim from the program name onward.
            if action == "open" && !flag.starts_with('-') {
                break;
            }
            args = rest;
            match flag.as_str() {
                "--detach" if open => launch.detach = true,
                "--workspace" if open => {
                    let (name, rest) = args.split_first().ok_or("--workspace needs a name")?;
                    launch.workspace = Some(name.trim());
                    args = rest;
                }
                "--cd" if open => {
                    let (dir, rest) = args.split_first().ok_or("--cd needs a directory")?;
                    if !local && !Path::new(dir).is_absolute() {
                        return Err(
                            "With --socket, pass an absolute host directory to --cd.".into()
                        );
                    }
                    launch.project = Some(absolute(dir)?);
                    args = rest;
                }
                "-h" | "--help" => return Ok(None),
                "--acp" | "--native" | "--headless" | "--sdk" if action == "run" => {
                    let mode = match flag.as_str() {
                        "--acp" => Mode::Acp,
                        "--native" => Mode::Native,
                        "--headless" => Mode::Headless,
                        _ => Mode::Sdk,
                    };
                    if launch.mode.replace(mode).is_some() {
                        return Err(
                            "Choose one launch mode: --native, --acp, --headless or --sdk.".into(),
                        );
                    }
                }
                "--list-sessions" if action == "run" && launch.list_sessions.is_none() => {
                    let mut query = "";
                    if let Some((text, rest)) = args.split_first()
                        && !text.starts_with('-')
                    {
                        query = text.trim();
                        args = rest;
                    }
                    launch.list_sessions = Some(query);
                }
                "--resume" if action == "run" && launch.resume.is_none() => {
                    let (id, rest) = resume_id(args)?;
                    launch.resume = Some(id);
                    args = rest;
                }
                "--" if action == "run" => break,
                _ if action == "run" => {
                    return Err(
                        "Use gladterm run NAME [--native|--acp] [--cd DIR] [--detach] [-- ARG ...]. See gladterm run --help for ACP history."
                            .into(),
                    );
                }
                _ if launch.managed() => {
                    return Err(format!("Use gladterm {action} [--cd DIR] [--detach]").into());
                }
                "--" if open => break,
                "--watch" if !open => launch.watch = true,
                "--ui" => {
                    let (value, rest) = args.split_first().ok_or("--ui needs a value")?;
                    launch.ui = value;
                    args = rest;
                }
                _ if flag.starts_with('-') => {
                    return Err(format!("Unknown option {flag}\n{HELP}").into());
                }
                _ if launch.id.is_none() => launch.id = Some(session_id(flag)?),
                _ => return Err("Attach accepts one session ID.".into()),
            }
        }
        launch.args = args;
        Ok(Some(launch))
    }

    fn opens(&self) -> bool {
        self.action != "attach"
    }

    fn managed(&self) -> bool {
        matches!(self.action, "run" | "codex" | "claude")
    }

    // Reject unusable combinations before touching the service.
    fn check(&self, local: bool) -> Result<Option<Structured>> {
        match self.ui {
            "gtk" if cfg!(target_os = "macos") => {
                return Err("The GTK client needs Linux. Use --ui gpui.".into());
            }
            "gtk" if self.watch => return Err("--watch requires GPUI".into()),
            "gtk" | "gpui" => {}
            _ => return Err("Choose --ui gpui or --ui gtk".into()),
        }
        let structured = match (self.name, self.mode) {
            ("claude", Some(Mode::Headless)) => Some(Structured::Claude),
            ("claude", Some(Mode::Sdk)) => Some(Structured::ClaudeSdk),
            ("codex", Some(Mode::Headless)) => Some(Structured::Codex),
            (_, Some(Mode::Headless | Mode::Sdk)) => {
                return Err("Use run claude --sdk or run claude|codex --headless.".into());
            }
            _ => None,
        };
        if structured.is_some() && (!local || !self.args.is_empty()) {
            return Err(
                "Use a local structured session without --socket or extra program arguments."
                    .into(),
            );
        }
        let acp = self.mode == Some(Mode::Acp);
        if acp && !local {
            return Err("ACP requires a local session. Remove --socket.".into());
        }
        if (self.list_sessions.is_some() || self.resume.is_some()) && !acp {
            return Err("Add --acp to list or resume an ACP session.".into());
        }
        if self.list_sessions.is_some()
            && (self.resume.is_some() || self.detach || self.workspace.is_some())
        {
            return Err("Use --list-sessions without --resume, --detach or --workspace.".into());
        }
        Ok(structured)
    }

    fn list_acp_sessions(&self, bin: &Path, query: &str) -> Result<()> {
        let mut list = Command::new(bin.join("gladterm-acp"));
        if let Some(dir) = &self.project {
            list.current_dir(dir);
        }
        let err = list
            .arg("--list-sessions")
            .arg(query)
            .args(acp_arguments(self.name)?)
            .args(self.args)
            .exec();
        Err(format!(
            "Cannot list ACP sessions. Check the directory and GladTerm installation. {err}"
        )
        .into())
    }

    fn request(&self, bin: &Path, local: bool, structured: Option<Structured>) -> Result<Value> {
        let mut request = json!({"op":"spawn", "cols":100, "rows":40});
        let mut argv = Vec::new();
        if let Some(name) = self.workspace {
            request["workspace"] = json!(name);
        }
        if self.managed() {
            let (helper, reader, extra) = self.helper(structured)?;
            let launcher = bin.join(format!("gladterm-{helper}"));
            if !launcher.is_file() {
                return Err(format!(
                    "Build gladterm-{helper} with cargo build --release --locked."
                )
                .into());
            }
            let cwd = self.project.clone().map_or_else(env::current_dir, Ok)?;
            request["cwd"] = serde_json::to_value(&cwd)?;
            argv.push(serde_json::to_value(launcher)?);
            if let Some(id) = self.resume {
                argv.extend([json!("--resume"), json!(id)]);
            }
            argv.push(serde_json::to_value(cwd)?);
            argv.extend(extra);
            request["events"] = Value::String(reader);
        } else if let Some(dir) = &self.project {
            request["cwd"] = serde_json::to_value(dir)?;
        } else if local {
            request["cwd"] = serde_json::to_value(env::current_dir()?)?;
        }
        if local
            && self.ui == "gpui"
            && !self.detach
            && self.action == "open"
            && self.args.is_empty()
        {
            argv.extend(desktop_shell::argv(bin).into_iter().map(Value::String));
        }
        argv.extend(self.args.iter().cloned().map(Value::String));
        request["argv"] = Value::Array(argv);
        Ok(request)
    }

    // The gladterm-* helper, its event reader and the arguments after the directory.
    fn helper(&self, structured: Option<Structured>) -> Result<(&'a str, String, Vec<Value>)> {
        let name = self.name;
        if let Some(backend) = structured {
            let program = backend
                .program(&gladterm_control::AgentPath::detect())
                .ok_or_else(|| {
                    if backend == Structured::ClaudeSdk {
                        "Install claude-agent-sdk in ~/.local/share/gladterm/claude-sdk. See docs/agents.md.".to_owned()
                    } else {
                        format!("Install {name} and add it to PATH.")
                    }
                })?;
            let extra = vec![json!("--structured"), json!(backend.id()), json!(program)];
            return Ok(("acp", format!("acp:{}", backend.id()), extra));
        }
        if self.mode == Some(Mode::Acp) {
            let extra = acp_arguments(name)?
                .into_iter()
                .map(serde_json::to_value)
                .collect::<std::result::Result<_, _>>()?;
            return Ok(("acp", format!("acp:{name}"), extra));
        }
        let built_in = self.action != "run"
            || self.mode == Some(Mode::Native) && matches!(name, "claude" | "codex");
        if built_in {
            if !self.args.is_empty() {
                return Err(format!(
                    "Use gladterm {name} [--cd DIR] [--detach] without extra arguments."
                )
                .into());
            }
            return Ok((name, name.to_owned(), vec![]));
        }
        let script = lua_adapter(name)?;
        let reader = script.file_name().unwrap().to_str().unwrap().to_owned();
        Ok(("adapter", reader, vec![serde_json::to_value(&script)?]))
    }

    // Prints the session ID. Returns it with the service instance that owns it.
    fn spawn(
        &self,
        bin: &Path,
        socket: &Path,
        local: bool,
        mut request: Value,
    ) -> Result<(u64, String)> {
        // Keep stop from removing the listener between discovery and spawn.
        // Never repeat a spawn when a reply goes missing.
        let response = {
            let _launch = local.then(|| start_local(bin, socket)).transpose()?;
            if self.workspace.is_some() {
                // Older hosts silently discard unknown spawn fields. Check
                // support and pin this launch to the host that replied.
                request["instance"] = overview(socket)?["instance"].take();
            }
            call(socket, request)?
        };
        let id = response["id"].as_u64().ok_or("Missing session ID")?;
        println!("{id}");
        io::stdout().flush()?;
        let instance = response["instance"]
            .as_str()
            .ok_or("Missing service instance")?;
        Ok((id, instance.to_owned()))
    }

    fn show(
        &self,
        mut window: Command,
        bin: &Path,
        socket: &Path,
        local: bool,
        id: u64,
        instance: Option<String>,
    ) -> Result<()> {
        let ui = self.ui;
        let gpui = ui == "gpui";
        if local && gpui {
            local_window(&mut window, bin, self.action == "open");
        }
        window.arg(socket).arg(id.to_string());
        if self.watch {
            window.arg("--watch");
        }
        if self.action == "open" && gpui {
            window.arg("--temporary");
        }
        // A remote server must never choose a path on the control machine.
        if local
            && gpui
            && let Some(root) = &self.project
        {
            window.arg("--project").arg(root);
        }
        if let Some(instance) = instance {
            window.arg("--instance").arg(instance);
        }
        let err = window.exec();
        Err(format!(
            "Cannot start {ui} ({err}). Check the client build and run ./gladterm attach {id}."
        )
        .into())
    }
}
