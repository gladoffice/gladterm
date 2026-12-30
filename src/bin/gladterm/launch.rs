//! Open or attach a session. Parse the arguments, check the combination, then
//! spawn on the session host and hand this process over to the desktop client.
use super::{
    HELP, Result, acp_arguments, acp_program, call, client, desktop_shell, local_window,
    lua_adapter, overview, resume_id, session_id, start_local, wrong_arguments,
};
use gladterm_control::{exec, hand_over, program_name};
use serde_json::{Value, json};
use std::{
    env,
    path::{Path, PathBuf, absolute},
    process::Command,
};

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Native,
    Acp,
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
    no_plugins: bool,
    // Child arguments, verbatim.
    args: &'a [String],
}

pub fn run(bin: &Path, socket: &Path, local: bool, action: &str, args: &[String]) -> Result<()> {
    let Some(launch) = Launch::parse(action, args, local).map_err(wrong_arguments)? else {
        crate::commands::say(&format!("{HELP}\n"))?;
        return Ok(());
    };
    launch.check(local).map_err(wrong_arguments)?;
    crate::commands::permit_older(socket, local, action, args)?;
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
        let request = launch.request(bin, local)?;
        let (id, instance) = launch.spawn(bin, socket, local, request)?;
        (id, Some(instance))
    } else {
        (launch.id.unwrap(), None)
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
            if !crate::plugin_paths::valid_name(program) {
                return Err(
                    "Use gladterm run NAME with an adapter or executable name, without a path."
                        .into(),
                );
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
            no_plugins: false,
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
                "--acp" | "--native" if action == "run" => {
                    let mode = if flag == "--acp" {
                        Mode::Acp
                    } else {
                        Mode::Native
                    };
                    if launch.mode.replace(mode).is_some() {
                        return Err("Choose one launch mode: --native or --acp.".into());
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
                "--" if open && args.is_empty() => {
                    return Err("Expected a program after --. Omit -- to start a shell.".into());
                }
                "--" if open => break,
                "--watch" if !open => launch.watch = true,
                "--no-plugins" => launch.no_plugins = true,
                "--ui" => {
                    let (value, rest) = args.split_first().ok_or("--ui needs a value")?;
                    launch.ui = value;
                    args = rest;
                }
                _ if flag.starts_with('-') => {
                    return Err(
                        format!("Unknown option {flag}. Run gladterm {action} --help.").into(),
                    );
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
    fn check(&self, local: bool) -> Result<()> {
        match self.ui {
            "gtk" if !cfg!(target_os = "linux") => {
                return Err("The GTK client needs Linux. Use --ui gpui.".into());
            }
            "gtk" if self.watch => return Err("--watch requires GPUI".into()),
            "gtk" | "gpui" => {}
            _ => return Err("Choose --ui gpui or --ui gtk".into()),
        }
        if !self.opens() && self.id.is_none() {
            return Err("gladterm attach needs a session number. See gladterm list.".into());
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
        Ok(())
    }

    fn list_acp_sessions(&self, bin: &Path, query: &str) -> Result<()> {
        let mut list = Command::new(bin.join(program_name("gladterm-acp")));
        if let Some(dir) = &self.project {
            list.current_dir(dir);
        }
        list.arg("--list-sessions")
            .arg(query)
            .args(acp_arguments(self.name)?)
            .args(self.args);
        let err = exec(&mut list);
        Err(format!(
            "Cannot list ACP sessions. Check the directory and GladTerm installation. {err}"
        )
        .into())
    }

    fn request(&self, bin: &Path, local: bool) -> Result<Value> {
        let mut request = json!({"op":"spawn", "cols":100, "rows":40});
        let config = crate::plugin_paths::config_dir().ok();
        if let Some(name) = config.and_then(|dir| gladterm_control::terminal_engine(&dir)) {
            request["engine"] = json!(name);
        }
        let mut argv = Vec::new();
        if let Some(name) = self.workspace {
            request["workspace"] = json!(name);
        }
        if self.managed() {
            let (helper, reader, extra) = self.helper()?;
            let launcher = bin.join(program_name(&format!("gladterm-{helper}")));
            if !launcher.is_file() {
                return Err(format!(
                    "Build gladterm-{helper} with cargo build --release --locked."
                )
                .into());
            }
            let cwd = self.project.clone().map_or_else(env::current_dir, Ok)?;
            request["cwd"] = serde_json::to_value(&cwd)?;
            argv.push(serde_json::to_value(launcher)?);
            if reader == "opencode" {
                argv.push(json!("--opencode"));
            }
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
    fn helper(&self) -> Result<(&'a str, String, Vec<Value>)> {
        let name = self.name;
        if self.mode == Some(Mode::Acp) {
            let extra = acp_arguments(name)?
                .into_iter()
                .map(serde_json::to_value)
                .collect::<std::result::Result<_, _>>()?;
            return Ok(("acp", format!("acp:{name}"), extra));
        }
        if self.mode == Some(Mode::Native) && name == "opencode" {
            // `request` adds the arguments of the program.
            let program = serde_json::to_value(acp_program(name)?)?;
            return Ok(("acp", name.to_owned(), vec![program]));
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
        crate::commands::say(&format!("{id}\n"))?;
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
        if self.no_plugins && gpui {
            window.arg("--no-plugins");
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
        let err = hand_over(&mut window);
        Err(format!(
            "Cannot start {ui} ({err}). Check the client build and run ./gladterm attach {id}."
        )
        .into())
    }
}
