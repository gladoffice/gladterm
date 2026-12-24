//! A trusted per-user launcher runs in the new PTY, never in the service reactor.
use mlua::Lua;
#[path = "lua_command.rs"]
mod lua_command;
use std::{
    env,
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};
use tokio::process::Command;

/// The user's files for this profile.
pub fn config_dir() -> Option<PathBuf> {
    // The launcher resolves the same directory in shared/plugin_paths.rs.
    let absolute = |path: &PathBuf| path.is_absolute();
    let base = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(absolute)
        .or_else(|| gladterm_control::config_home().filter(absolute))?;
    Some(base.join(gladterm_control::app_id().ok()?))
}

fn script() -> io::Result<Option<PathBuf>> {
    let Some(path) = config_dir().map(|dir| dir.join("startup.lua")) else {
        return Ok(None);
    };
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

/// The user's shell and its arguments.
#[cfg(windows)]
pub fn default_shell() -> Vec<String> {
    let shell = gladterm_control::shells().into_iter().next();
    shell.map_or_else(|| vec!["cmd.exe".into()], |shell| shell.argv)
}

/// Add marks to the prompt of PowerShell, or only the current folder if the user
/// turned the marks off. Without a separate launcher no other process waits for
/// the shell.
#[cfg(windows)]
fn with_marks(mut argv: Vec<String>) -> Vec<String> {
    let name = Path::new(&argv[0])
        .file_stem()
        .and_then(|name| name.to_str());
    if matches!(
        name.map(str::to_lowercase).as_deref(),
        Some("pwsh" | "powershell")
    ) {
        let marks = config_dir().is_none_or(|dir| gladterm_control::shell_marks(&dir));
        // A script file would need permission from the execution policy. The
        // script is one block, which takes the setting as its argument.
        let script = include_str!("../shell/gladterm.ps1").trim_end();
        argv.extend([
            "-NoExit".into(),
            "-Command".into(),
            format!("{script} {}", if marks { "$true" } else { "$false" }),
        ]);
    }
    argv
}

/// The user's shell and its arguments.
#[cfg(unix)]
pub fn default_shell() -> Vec<String> {
    let shell = env::var("SHELL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/bin/sh".into());
    // macOS sets PATH only in login shells.
    let login = cfg!(target_os = "macos")
        && matches!(
            Path::new(&shell).file_name().and_then(|s| s.to_str()),
            Some("bash" | "zsh" | "fish" | "sh")
        );
    let mut argv = vec![shell];
    if login {
        argv.push("-l".into());
    }
    argv
}

/// The shell that the desktop asks for with its additions: the default one or,
/// on Windows, one with a name from `gladterm_control::shells`.
fn requested(argv: &[String]) -> Option<Vec<String>> {
    let [bin, flag, name @ ..] = argv else {
        return None;
    };
    if flag != "--internal-shell"
        || !Path::new(bin).ends_with(gladterm_control::program_name("gladterm"))
    {
        return None;
    }
    match name {
        [] => Some(default_shell()),
        #[cfg(windows)]
        [name] => gladterm_control::shells()
            .into_iter()
            .find(|shell| shell.name == *name)
            .map(|shell| shell.argv),
        _ => None,
    }
}

pub fn command(argv: &[String]) -> io::Result<Command> {
    let disabled = env::var_os("GLADTERM_NO_STARTUP").is_some_and(|v| v == "1");
    let mut cmd = if !disabled && let Some(path) = env::var_os("GLADTERM_STARTUP_EXEC") {
        if !Path::new(&path).is_absolute() {
            return Err(io::Error::other(
                "Set GLADTERM_STARTUP_EXEC to an absolute path or unset it",
            ));
        }
        Command::new(path)
    } else if !disabled && let Some(path) = script()? {
        // On Linux reopen this exact build, even if the executable was replaced.
        let mut cmd = if cfg!(target_os = "linux") {
            Command::new("/proc/self/exe")
        } else {
            Command::new(gladterm_control::executable()?)
        };
        cmd.arg("--startup").arg(path);
        cmd
    } else {
        #[cfg(windows)]
        let shell = requested(argv).map(with_marks);
        #[cfg(windows)]
        let argv = shell.as_deref().unwrap_or(argv);
        let mut cmd = Command::new(&argv[0]);
        cmd.args(&argv[1..]);
        return Ok(cmd);
    };

    // A desktop may not see the service's custom startup configuration.
    // Give that startup program the requested shell, never the desktop helper.
    match requested(argv) {
        Some(shell) => cmd.args(shell),
        None => cmd.args(argv),
    };
    Ok(cmd)
}

// exec preserves the session leader's PID and controlling terminal. Arguments
// never go through a shell, including strings supplied by a remote controller.
pub fn run(path: &Path, argv: &[OsString]) -> ! {
    let error = match configure(path, argv) {
        Ok(mut cmd) => Box::new(gladterm_control::exec(&mut cmd)),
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
    let mut cmd = lua_command::build(globals.get("argv")?, globals.get("env")?)?;
    if let Some(cwd) = globals.get::<Option<PathBuf>>("cwd")? {
        cmd.current_dir(cwd);
    }
    Ok(cmd)
}
