//! A trusted per-user launcher runs in the new PTY, never in the service reactor.
use mlua::{Lua, Table};
use std::{
    env,
    ffi::OsString,
    io,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
};
use tokio::process::Command;

fn script() -> io::Result<Option<PathBuf>> {
    let absolute = |name| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let Some(base) =
        absolute("XDG_CONFIG_HOME").or_else(|| absolute("HOME").map(|h| h.join(".config")))
    else {
        return Ok(None);
    };
    let path = base.join("gladterm/startup.lua");
    match path.metadata() {
        Ok(meta) if meta.is_file() => Ok(Some(path)),
        Ok(_) => Err(io::Error::other(format!(
            "Expected a regular file at {}",
            path.display()
        ))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io::Error::other(format!("Check {}: {e}", path.display()))),
    }
}

pub fn command(argv: &[String]) -> io::Result<Command> {
    let disabled = env::var_os("GLADTERM_NO_STARTUP").is_some_and(|v| v == "1");
    if !disabled && let Some(path) = env::var_os("GLADTERM_STARTUP_EXEC") {
        if !Path::new(&path).is_absolute() {
            return Err(io::Error::other(
                "Set GLADTERM_STARTUP_EXEC to an absolute path or unset it",
            ));
        }
        let mut cmd = Command::new(path);
        cmd.args(argv);
        Ok(cmd)
    } else if !disabled && let Some(path) = script()? {
        // On Linux reopen this exact build, even if the executable was replaced.
        #[cfg(target_os = "linux")]
        let mut cmd = Command::new("/proc/self/exe");
        #[cfg(not(target_os = "linux"))]
        let mut cmd = Command::new(env::current_exe()?);
        cmd.arg("--startup").arg(path).args(argv);
        Ok(cmd)
    } else {
        let mut cmd = Command::new(&argv[0]);
        cmd.args(&argv[1..]);
        Ok(cmd)
    }
}

// exec preserves the session leader's PID and controlling terminal. Arguments
// never go through a shell, including strings supplied by a remote controller.
pub fn run(path: &Path, argv: &[OsString]) -> ! {
    let error = match configure(path, argv) {
        Ok(mut cmd) => Box::new(cmd.exec()),
        Err(error) => error,
    };
    eprintln!("Launch failed: {error}");
    eprintln!(
        "Check startup.lua and the command, or restart gladtermd with GLADTERM_NO_STARTUP=1."
    );
    std::process::exit(1)
}

fn configure(
    path: &Path,
    argv: &[OsString],
) -> Result<std::process::Command, Box<dyn std::error::Error>> {
    let lua = Lua::new();
    let globals = lua.globals();
    globals.set(
        "argv",
        lua.create_sequence_from(argv.iter().map(|a| a.as_os_str()))?,
    )?;
    globals.set("env", lua.create_table()?)?;
    lua.load(path)
        .set_mode(mlua::chunk::ChunkMode::Text)
        .exec()?;
    let args: Table = globals.get("argv")?;
    let argv: Vec<OsString> = args.sequence_values().collect::<mlua::Result<_>>()?;
    if argv.is_empty() || argv.len() != args.pairs::<mlua::Value, mlua::Value>().count() {
        return Err("argv must be a non-empty array indexed from 1".into());
    }
    let mut cmd = std::process::Command::new(&argv[0]);
    cmd.args(&argv[1..]);
    if let Some(cwd) = globals.get::<Option<PathBuf>>("cwd")? {
        cmd.current_dir(cwd);
    }
    for pair in globals.get::<Table>("env")?.pairs::<String, OsString>() {
        let (key, value) = pair?;
        if key.is_empty() || key.contains('=') {
            return Err("env keys must be non-empty variable names without '='".into());
        }
        cmd.env(key, value);
    }
    Ok(cmd)
}
