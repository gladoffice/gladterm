//! Start GladTerm from the Start menu or a folder. `gladterm.exe` is a console
//! program, so Windows would open a console window with it.
#![windows_subsystem = "windows"]
use std::{
    env, fs,
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::Path,
    process::{Command, Stdio},
    ptr,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MB_ICONERROR: u32 = 0x10;
/// `gladterm.exe` ends with it if it refuses to run as administrator.
const ELEVATED: i32 = 77;

#[link(name = "user32")]
unsafe extern "system" {
    fn MessageBoxW(owner: *mut u8, text: *const u16, title: *const u16, kind: u32) -> i32;
}

fn run() -> Result<(), String> {
    let program = env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name("gladterm.exe");
    // The window and the service can inherit this file and write to it later.
    // They would fail on a pipe that nobody reads any more.
    let log = env::temp_dir().join(format!("gladterm-start-{}.log", std::process::id()));
    let errors = fs::File::create(&log).map_err(|e| format!("{}: {e}", log.display()))?;
    let mut command = Command::new(&program);
    // Explorer starts a program in the folder of that program. This is no project,
    // and Windows does not let anybody delete the working folder of a program.
    // Arguments can name files in it.
    let real = |folder: &Path| fs::canonicalize(folder).ok();
    if env::args_os().len() == 1
        && let Some(own) = program.parent().and_then(real)
        && env::current_dir().is_ok_and(|folder| real(&folder) == Some(own))
        && let Some(home) = env::home_dir()
    {
        command.current_dir(home);
    }
    let status = command
        .args(env::args_os().skip(1))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(errors)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("{}: {e}", program.display()));
    let message = fs::read(&log).unwrap_or_default();
    let _ = fs::remove_file(&log);
    let status = status?;
    if status.success() {
        return Ok(());
    }
    // The desktop refuses too, and says so in the language of the user.
    if status.code() == Some(ELEVATED)
        && let Ok(shown) = Command::new(program.with_file_name("gladterm-ui.exe")).status()
    {
        std::process::exit(shown.code().unwrap_or(1));
    }
    let message = String::from_utf8_lossy(&message).trim().to_owned();
    Err(if message.is_empty() {
        "GladTerm cannot start. Run gladterm in a terminal to see why.".into()
    } else {
        message
    })
}

fn main() {
    if let Err(message) = run() {
        let wide = |text: &str| -> Vec<u16> {
            let text = std::ffi::OsStr::new(text);
            text.encode_wide().chain([0]).collect()
        };
        // SAFETY: both texts end with a zero and outlive the call.
        unsafe {
            MessageBoxW(
                ptr::null_mut(),
                wide(&message).as_ptr(),
                wide("GladTerm").as_ptr(),
                MB_ICONERROR,
            )
        };
        std::process::exit(1);
    }
}
