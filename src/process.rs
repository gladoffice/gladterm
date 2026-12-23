//! What the service asks the system about a session's processes.
#[cfg_attr(target_os = "macos", path = "process/macos.rs")]
#[cfg_attr(not(target_os = "macos"), path = "process/linux.rs")]
mod platform;
pub use platform::*;

fn find_variable<'a>(
    mut environment: impl Iterator<Item = &'a [u8]>,
    name: &str,
) -> Option<String> {
    environment.find_map(|entry| {
        std::str::from_utf8(entry)
            .ok()?
            .strip_prefix(name)?
            .strip_prefix('=')
            .map(str::to_owned)
    })
}

/// The name of a program by its file.
pub fn program(executable: &std::path::Path) -> Option<&str> {
    let name = executable.file_name()?.to_str()?;
    // Claude's standalone installer symlinks to claude/versions/<version>.
    let versioned = executable.parent()?.ends_with("claude/versions")
        && name.starts_with(|c: char| c.is_ascii_digit());
    Some(if versioned { "claude" } else { name })
}

/// A process that cannot be mistaken for a later one with the same number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    pub pid: u32,
    pub parent: u32,
    pub start: u64,
}
