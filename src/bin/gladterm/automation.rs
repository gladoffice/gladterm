//! Local desktop clients. Both front ends dispatch the same typed requests.
use super::{
    Result,
    commands::{Selected, say, send},
};
use gladterm_control::{
    Action, Client, Direction, Request, WindowInfo,
    commands::{self, Call, Code, Failure, Target},
};
use mlua::{Lua, LuaSerdeExt, Table, chunk::ChunkMode, serde::SerializeOptions};
use serde::Deserialize;
use std::path::{Path, absolute};

const HELP: &str = "Usage: gladterm cli [--window ID] COMMAND
  list-windows [--json|--format table|json]  Discover all local desktop windows
  list [--json|--format table|json]          Show this window's tabs, panes and sessions
  chat claude|codex|opencode          Open Chat in a new tab in the current directory
  spawn [--cwd DIR] [--json] [-- COMMAND ...]
  split-pane [--right|--bottom|--left|--top] [--cwd DIR] [--json] [-- COMMAND ...]
  activate-pane --pane-id N
  activate-tab --tab-index N          Tabs start at 1
  set-tab-title TITLE                 Use an empty title to restore the default
  set-window-title TITLE              Use an empty title to follow the active session
  get-text [--pane-id N]              Read visible grid text
  send-text --pane-id N TEXT          Paste a single line in the active pane, without Enter
  get-pane-direction DIRECTION        Print adjacent pane number, if present
  activate-pane-direction DIRECTION   left, right, up or down
  zoom-pane                           Toggle zoom
  move-pane-to-new-tab
  adjust-pane-size wider|narrower|taller|shorter
  perform ACTION                      See gladterm actions

Spawn, chat and split print a pane number. Split defaults to below. --horizontal splits to the right.
Use --window ID before the command to target a specific window.";
const LUA_HELP: &str = "Usage: gladterm lua [--window ID] FILE [ARG ...]
Run a trusted Lua 5.4 script against a local window. See examples/window.lua.
The gladterm table exposes list_windows, list, spawn, split_pane, activate_pane,
activate_tab, set_tab_title, set_window_title, get_text, send_text,
get_pane_direction, actions and perform. gladterm.command(NAME, ARGS, OPTIONS)
runs any command of gladterm GROUP --help, such as command(\"pane list\").
OPTIONS: pane, session, tab, current, focus.";
const ACTIONS_HELP: &str = "Usage: gladterm actions [--json|--markdown]";

pub fn run(socket: &Path, args: &[String]) -> Result<()> {
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["actions", rest @ ..] => actions(rest),
        [cmd @ ("cli" | "lua"), rest @ ..] => {
            let (window, rest) = match rest {
                ["--window", id, rest @ ..] => (
                    Some(
                        id.parse()
                            .map_err(|_| "Use --window ID from gladterm cli list-windows.")?,
                    ),
                    rest,
                ),
                ["--window"] => {
                    return Err("Missing window ID. Run gladterm cli list-windows.".into());
                }
                _ => (None, rest),
            };
            match (*cmd, rest) {
                ("lua", [] | ["-h" | "--help"]) => say(&format!("{LUA_HELP}\n"))?,
                ("lua", [file, args @ ..]) => run_lua(socket, window, file, args)?,
                (_, [] | ["-h" | "--help"] | [_, "--help"]) => say(&format!("{HELP}\n"))?,
                _ => cli(window, rest)?,
            }
            Ok(())
        }
        _ => Err("Expected cli, lua or actions.".into()),
    }
}

fn actions(args: &[&str]) -> Result<()> {
    match args {
        [] => {
            for spec in Action::ALL {
                say(&format!(
                    "{:<26} {:<28} {}\n",
                    spec.action.id(),
                    spec.title,
                    spec.keys.join(", ")
                ))?;
            }
        }
        ["--json"] => say(&format!("{}\n", serde_json::to_string(Action::ALL)?))?,
        ["--markdown"] => say(&gladterm_control::markdown())?,
        ["--help" | "-h"] => say(&format!("{ACTIONS_HELP}\n"))?,
        _ => return Err(ACTIONS_HELP.into()),
    }
    Ok(())
}

fn show_windows(windows: &[WindowInfo]) -> Result<()> {
    if windows.is_empty() {
        say("No desktop windows found. Start one with gladterm open.\n")?;
        return Ok(());
    }
    say("WINDOW\tTAB\tPANE\tSESSION\tSIZE\tMODE\tTITLE\tWINDOW_TITLE\n")?;
    for w in windows {
        let title = w.title.as_deref().unwrap_or("-").escape_debug();
        if w.panes.is_empty() {
            say(&format!("{}\t-\t-\t-\t-\t-\t-\t{title}\n", w.window))?;
        }
        for p in &w.panes {
            let tab = p.tab;
            let mode = if p.watching { "watch" } else { "control" };
            let marker = if p.active { "*" } else { "" };
            say(&format!(
                "{}\t{tab}\t{}{marker}\t{}\t{}x{}\t{mode}\t{}\t{}\n",
                w.window,
                p.pane,
                p.session,
                p.cols,
                p.rows,
                p.title.escape_debug(),
                title,
            ))?;
        }
    }
    Ok(())
}

fn cli(window: Option<u64>, args: &[&str]) -> Result<()> {
    if let ["list-windows", opts @ ..] = args {
        if window.is_some() {
            return Err(
                "list-windows shows every window. Use --window ID list to select one.".into(),
            );
        }
        let json = list_json(opts)?;
        let windows = Client::windows()?;
        if json {
            say(&format!("{}\n", serde_json::to_string(&windows)?))?;
        } else {
            show_windows(&windows)?;
        }
        return Ok(());
    }

    let (request, json) = match args {
        ["list", opts @ ..] => (Request::List, list_json(opts)?),
        ["spawn" | "split-pane", opts @ ..] => launch(args[0] == "split-pane", opts)?,
        _ => (command(args)?, false),
    };
    let value =
        Client::connect(window)?
            .call(request)
            .map_err(|e| -> Box<dyn std::error::Error> {
                // These commands know no other codes. This one keeps a script from
                // doing something twice.
                match Failure::within(&e) {
                    Some(lost) if lost.code == Code::Unknown => lost.into(),
                    _ => e.into(),
                }
            })?;
    if json {
        say(&format!("{value}\n"))?;
    } else if args[0] == "list" {
        show_windows(&[serde_json::from_value(value)?])?;
    } else if let Some(pane) = value.get("pane") {
        say(&format!("{pane}\n"))?;
    } else if let Some(text) = value.as_str() {
        say(&format!("{text}\n"))?;
    } else if !value.is_null() {
        say(&format!("{value}\n"))?;
    }
    Ok(())
}

fn list_json(args: &[&str]) -> Result<bool> {
    match args {
        [] | ["--format", "table"] => Ok(false),
        ["--json"] | ["--format", "json"] => Ok(true),
        _ => Err("Use --json or --format table|json for a window or pane list.".into()),
    }
}

fn launch(split: bool, mut args: &[&str]) -> Result<(Request, bool)> {
    let mut opts = LaunchOptions::default();
    let mut json = false;
    while let Some((&flag, rest)) = args.split_first() {
        args = rest;
        match flag {
            "--" if !args.is_empty() => break,
            "--" => return Err("Expected a program after --".into()),
            "--json" if !json => json = true,
            "--cwd" if opts.cwd.is_none() => {
                let Some((&dir, rest)) = args.split_first() else {
                    return Err("Expected --cwd DIR".into());
                };
                opts.cwd = Some(
                    absolute(dir)?
                        .into_os_string()
                        .into_string()
                        .map_err(|_| "Use a UTF-8 directory path.")?,
                );
                args = rest;
            }
            dir if split && opts.direction.is_none() => {
                opts.direction = Some(match dir {
                    "--right" | "--horizontal" => Direction::Right,
                    "--bottom" => Direction::Down,
                    "--left" => Direction::Left,
                    "--top" => Direction::Up,
                    _ => return Err(format!("Unexpected {dir:?}. Use -- before a program.").into()),
                });
            }
            _ => return Err(format!("Unexpected {flag:?}. Run gladterm cli --help.").into()),
        }
    }
    opts.argv = args.iter().map(|s| s.to_string()).collect();
    Ok((opts.request(split)?, json))
}

fn direction(name: &str) -> std::result::Result<Direction, &'static str> {
    match name.to_ascii_lowercase().as_str() {
        "left" => Ok(Direction::Left),
        "right" => Ok(Direction::Right),
        "up" => Ok(Direction::Up),
        "down" => Ok(Direction::Down),
        _ => Err("Use left, right, up or down."),
    }
}

fn action(id: &str) -> std::result::Result<Action, String> {
    Action::named(id).ok_or_else(|| format!("Unknown action {id:?}. Run gladterm actions."))
}

fn command(args: &[&str]) -> Result<Request> {
    let pane_id = |s: &str| {
        s.parse()
            .map_err(|_| "Use a pane number from gladterm cli list.")
    };
    let perform = |action| Request::Perform { action };
    Ok(match args {
        ["perform", id] => perform(action(id)?),
        ["chat", program] => Request::Chat {
            action: match *program {
                "claude" => Action::Claude,
                "codex" => Action::Codex,
                "opencode" => Action::OpenCode,
                _ => return Err("Use gladterm cli chat with claude, codex or opencode.".into()),
            },
            cwd: std::env::current_dir()?
                .into_os_string()
                .into_string()
                .map_err(|_| "Run Chat from a directory with a UTF-8 path.")?,
            source: std::env::var("GLADTERM_SESSION").ok(),
        },
        ["activate-pane", "--pane-id", id] => Request::ActivatePane { pane: pane_id(id)? },
        ["activate-tab", "--tab-index", n] => Request::ActivateTab {
            tab: n
                .parse()
                .ok()
                .filter(|n| *n > 0)
                .ok_or("Tab numbers start at 1.")?,
        },
        ["set-tab-title", title] => Request::SetTabTitle {
            title: title.to_string(),
        },
        ["set-window-title", title] => Request::SetWindowTitle {
            title: title.to_string(),
        },
        ["get-text"] => Request::GetText { pane: None },
        ["get-text", "--pane-id", id] => Request::GetText {
            pane: Some(pane_id(id)?),
        },
        ["send-text", "--pane-id", id, text] => Request::SendText {
            pane: pane_id(id)?,
            text: text.to_string(),
        },
        ["get-pane-direction", dir] => Request::GetPaneDirection {
            direction: direction(dir)?,
        },
        ["activate-pane-direction", dir] => perform(direction(dir)?.focus_action()),
        ["zoom-pane"] => perform(Action::Zoom),
        ["move-pane-to-new-tab"] => perform(Action::Promote),
        ["adjust-pane-size", size] => perform(match *size {
            "wider" => Action::Wider,
            "narrower" => Action::Narrower,
            "taller" => Action::Taller,
            "shorter" => Action::Shorter,
            _ => return Err("Use wider, narrower, taller or shorter.".into()),
        }),
        _ => return Err("Unknown or incomplete command. Run gladterm cli --help.".into()),
    })
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct LaunchOptions {
    cwd: Option<String>,
    argv: Vec<String>,
    direction: Option<Direction>,
}

impl LaunchOptions {
    fn request(self, split: bool) -> std::result::Result<Request, &'static str> {
        let Self {
            cwd,
            argv,
            direction,
        } = self;
        match (split, direction) {
            (true, dir) => Ok(Request::SplitPane {
                direction: dir.unwrap_or(Direction::Down),
                cwd,
                argv,
            }),
            (false, Some(_)) => Err("Only split_pane accepts direction."),
            (false, None) => Ok(Request::Spawn { cwd, argv }),
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct CommandOptions {
    current: bool,
    pane: Option<u64>,
    session: Option<u64>,
    tab: Option<usize>,
    focus: bool,
}

fn lua_command(
    lua: &Lua,
    name: &str,
    args: Option<Table>,
    options: Option<Table>,
) -> mlua::Result<Call> {
    let spec = commands::find(name).ok_or_else(|| {
        mlua::Error::runtime(format!("Unknown command {name:?}. Run gladterm --help."))
    })?;
    let mut call = Call::new(spec);
    if let Some(args) =
        args.filter(|table| table.pairs::<mlua::Value, mlua::Value>().next().is_some())
    {
        call.args = lua.from_value(mlua::Value::Table(args))?;
    }
    let options: CommandOptions = match options {
        Some(table) => lua.from_value(mlua::Value::Table(table))?,
        None => CommandOptions::default(),
    };
    if options.focus && !spec.focus {
        return Err(mlua::Error::runtime(format!("{name} has no focus option.")));
    }
    call.focus = options.focus;
    call.target = Target {
        current: options.current,
        pane: options.pane,
        session: options.session,
        tab: options.tab,
    };
    Ok(call)
}

fn lua_launch(lua: &Lua, opts: Option<Table>, split: bool) -> mlua::Result<Request> {
    let options = match opts {
        Some(table) => lua.from_value(mlua::Value::Table(table))?,
        None => LaunchOptions::default(),
    };
    options.request(split).map_err(mlua::Error::runtime)
}

fn run_lua(socket: &Path, window: Option<u64>, file: &str, args: &[&str]) -> Result<()> {
    let lua = Lua::new();
    let argv = lua.create_sequence_from(args.iter().copied())?;
    argv.set(0, file)?;
    lua.globals().set("arg", argv)?;

    let script = lua
        .load(Path::new(file))
        .set_mode(ChunkMode::Text)
        .into_function()?;
    let selected = Selected::from(Client::connect(window)?);
    let client = selected.get()?;
    let options = SerializeOptions::new()
        .serialize_unit_to_null(false)
        .serialize_none_to_null(false);
    let call = |request| {
        let reply = client.call(request).map_err(mlua::Error::external)?;
        lua.to_value_with(&reply, options)
    };
    let api = lua.create_table()?;
    lua.scope(|scope| {
        api.set(
            "actions",
            scope.create_function(|lua, ()| lua.to_value(Action::ALL))?,
        )?;
        api.set(
            "command",
            scope.create_function(
                |lua, (name, args, target): (String, Option<Table>, Option<Table>)| {
                    let call = lua_command(lua, &name, args, target)?;
                    // A script gets the parts of a stream as an array.
                    let mut items = Vec::new();
                    let reply = send(socket, &selected, call, |item| {
                        items.push(item);
                        Ok(())
                    })
                    .map_err(mlua::Error::external)?;
                    if items.is_empty() {
                        lua.to_value_with(&reply, options)
                    } else {
                        lua.to_value_with(&items, options)
                    }
                },
            )?,
        )?;
        api.set(
            "list_windows",
            scope.create_function(|lua, ()| {
                let windows = Client::windows().map_err(mlua::Error::external)?;
                lua.to_value_with(&windows, options)
            })?,
        )?;
        api.set(
            "list",
            scope.create_function(|lua, ()| {
                let reply = client.call(Request::List).map_err(mlua::Error::external)?;
                selected.listed(&reply);
                lua.to_value_with(&reply, options)
            })?,
        )?;
        api.set(
            "spawn",
            scope.create_function(|lua, opts| call(lua_launch(lua, opts, false)?))?,
        )?;
        api.set(
            "split_pane",
            scope.create_function(|lua, opts| call(lua_launch(lua, opts, true)?))?,
        )?;
        api.set(
            "perform",
            scope.create_function(|_, id: String| {
                call(Request::Perform {
                    action: action(&id).map_err(mlua::Error::runtime)?,
                })
            })?,
        )?;
        api.set(
            "activate_pane",
            scope.create_function(|_, pane| call(Request::ActivatePane { pane }))?,
        )?;
        api.set(
            "activate_tab",
            scope.create_function(|_, tab| call(Request::ActivateTab { tab }))?,
        )?;
        api.set(
            "set_tab_title",
            scope.create_function(|_, title| call(Request::SetTabTitle { title }))?,
        )?;
        api.set(
            "set_window_title",
            scope.create_function(|_, title| call(Request::SetWindowTitle { title }))?,
        )?;
        api.set(
            "get_text",
            scope.create_function(|_, pane| call(Request::GetText { pane }))?,
        )?;
        api.set(
            "send_text",
            scope.create_function(|_, (pane, text)| call(Request::SendText { pane, text }))?,
        )?;
        api.set(
            "get_pane_direction",
            scope.create_function(|_, name: String| {
                call(Request::GetPaneDirection {
                    direction: direction(&name).map_err(mlua::Error::runtime)?,
                })
            })?,
        )?;
        lua.globals().set("gladterm", api)?;
        script.call::<()>(())
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn program_arguments_stay_literal_after_separator() {
        let (request, json) = launch(
            true,
            &[
                "--json",
                "--left",
                "--cwd",
                ".",
                "--",
                "editor",
                "--cwd",
                "$HOME/a b",
            ],
        )
        .unwrap();
        let Request::SplitPane {
            direction: Direction::Left,
            cwd: Some(cwd),
            argv,
        } = request
        else {
            panic!("expected a left split");
        };
        assert!(json);
        assert!(Path::new(&cwd).is_absolute());
        assert_eq!(argv, ["editor", "--cwd", "$HOME/a b"]);
        assert!(launch(true, &["--left", "--right"]).is_err());
        assert!(launch(false, &["--"]).is_err());
    }

    #[test]
    fn chat_launch_uses_the_callers_directory_and_only_builtin_harnesses() {
        for (name, expected) in [
            ("claude", Action::Claude),
            ("codex", Action::Codex),
            ("opencode", Action::OpenCode),
        ] {
            let Request::Chat { action, cwd, .. } = command(&["chat", name]).unwrap() else {
                panic!("expected chat launch")
            };
            assert_eq!(action, expected);
            assert_eq!(Path::new(&cwd), std::env::current_dir().unwrap());
        }
        assert!(command(&["chat", "bash"]).is_err());
        assert!(command(&["chat", "claude", "--version"]).is_err());
    }

    #[test]
    fn action_names_and_explicit_targets() {
        for spec in Action::ALL {
            assert!(matches!(command(&["perform", spec.action.id()]),
                Ok(Request::Perform { action }) if action == spec.action));
        }
        assert!(command(&["send-text", "missing-target"]).is_err());
        assert!(command(&["activate-tab", "--tab-index", "0"]).is_err());
    }

    #[test]
    fn lua_commands_use_the_catalog() -> mlua::Result<()> {
        let lua = Lua::new();
        let table = |text: &str| lua.load(text).eval::<Table>().map(Some);
        let call = lua_command(&lua, "pane list", table("return {}")?, table("return {}")?)?;
        assert_eq!(call.command, "pane list");
        assert!(call.args.is_empty() && !call.focus);
        assert!(lua_command(&lua, "pane lists", None, None).is_err());
        assert!(lua_command(&lua, "pane list", None, table("return {focus=true}")?).is_err());
        assert!(lua_command(&lua, "pane list", None, table("return {panes=1}")?).is_err());
        Ok(())
    }

    #[test]
    fn lua_layout_preserves_argv_and_rejects_misspelled_options() -> mlua::Result<()> {
        let lua = Lua::new();
        let options = lua
            .load(r#"return {direction="up",argv={"cat","目录/a b"}}"#)
            .eval()?;
        assert!(matches!(lua_launch(&lua, Some(options), true)?,
            Request::SplitPane {direction: Direction::Up,argv,..} if argv == ["cat","目录/a b"]));
        let typo = lua.load("return {args={'cat'}}").eval()?;
        assert!(lua_launch(&lua, Some(typo), false).is_err());
        Ok(())
    }
}
