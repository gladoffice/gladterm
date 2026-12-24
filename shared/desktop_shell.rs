//! Only a default local desktop shell gets interactive Chat shortcuts.
//! Keep explicit commands and user-defined PTY startup programs unchanged.
use std::{env, path::Path};

pub fn argv(bin: &Path) -> Vec<String> {
    if env::var_os("GLADTERM_CHAT_SHORTCUTS").is_some_and(|s| s == "0")
        || env::var_os("GLADTERM_NO_STARTUP").is_some_and(|s| s == "1")
        || env::var_os("GLADTERM_STARTUP_EXEC").is_some()
        // An administrator service on Windows ignores this file.
        || !(cfg!(windows) && gladterm_control::privileged())
            && crate::plugin_paths::config_dir().is_ok_and(|dir| dir.join("startup.lua").exists())
    {
        return Vec::new();
    }
    vec![
        bin.join(gladterm_control::program_name("gladterm"))
            .to_string_lossy()
            .into_owned(),
        "--internal-shell".into(),
    ]
}
