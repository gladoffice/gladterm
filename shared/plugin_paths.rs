//! Both launch and reattachment resolve installed adapters on the local machine.
use std::{env, io, path::PathBuf};

pub fn config_dir() -> io::Result<PathBuf> {
    let dir = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            env::home_dir()
                .filter(|p| p.is_absolute())
                .map(|p| p.join(".config"))
        })
        .ok_or_else(|| io::Error::other("Set XDG_CONFIG_HOME to an absolute path."))?;
    Ok(dir.join(gladterm_control::app_id()?))
}

pub fn directory() -> io::Result<PathBuf> {
    Ok(config_dir()?.join("plugins"))
}

pub fn valid_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

pub fn adapter(name: &str, chat: bool) -> io::Result<PathBuf> {
    if !valid_name(name) {
        return Err(io::Error::other(
            "Use an installed adapter name without a path. See gladterm plugin list.",
        ));
    }
    let suffix = if chat { "chat.lua" } else { "adapter.lua" };
    Ok(directory()?.join(format!("{name}.{suffix}")))
}
