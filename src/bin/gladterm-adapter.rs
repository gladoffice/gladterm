//! One explicit launch in a new PTY. Chat reloads cannot call this entry point.
#[path = "../lua_command.rs"]
mod lua_command;
#[path = "../../shared/lua_script.rs"]
mod script;

use std::{env, path::PathBuf, process::ExitCode};

fn launch() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let cwd = args.next().ok_or("Choose a project directory.")?;
    let path = args.next().ok_or("Choose an installed adapter.")?;
    let directory =
        PathBuf::from(env::var_os("GLADTERM_EVENT_DIR").ok_or("Use a matching GladTerm daemon.")?);
    env::set_current_dir(&cwd).map_err(|e| format!("Check the project passed to --cd. {e}"))?;
    let (script, _) = script::Script::load(&path, "launch", Default::default())?;
    let lua = &script.lua;
    let context = lua.create_table()?;
    context.set("cwd", cwd)?;
    context.set("plugin_dir", std::path::Path::new(&path).parent().unwrap())?;
    context.set("events", directory.join("events.jsonl"))?;
    context.set("args", lua.create_sequence_from(args)?)?;
    let launch = script.call(context)?;
    let vars = launch
        .get::<Option<mlua::Table>>("env")?
        .unwrap_or(lua.create_table()?);
    let mut child = lua_command::build(launch.get("argv")?, vars, None)?;
    child
        .env_remove("GLADTERM_EVENT_DIR")
        .env_remove("GLADTERM_EVENT_READER");
    let err = gladterm_control::exec(&mut child);
    Err(format!(
        "Cannot start {:?}. Check the daemon's PATH. {err}",
        child.get_program()
    )
    .into())
}

fn main() -> ExitCode {
    match launch() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let path = PathBuf::from(env::args().nth(2).unwrap_or_default());
            let name = path.file_name().unwrap_or_default().display();
            eprintln!(
                "GladTerm: {name}: {}\r\nCheck the adapter's launch function or use gladterm open -- PROGRAM.",
                script::diagnostic(e)
            );
            ExitCode::FAILURE
        }
    }
}
