//! What the service asks the system about a session's processes.
#[cfg_attr(target_os = "macos", path = "process/macos.rs")]
#[cfg_attr(windows, path = "process/windows.rs")]
#[cfg_attr(not(any(target_os = "macos", windows)), path = "process/linux.rs")]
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
#[cfg(unix)]
pub fn program(executable: &std::path::Path) -> Option<String> {
    let name = executable.file_name()?.to_str()?;
    // Claude's standalone installer symlinks to claude/versions/<version>.
    let versioned = executable.parent()?.ends_with("claude/versions")
        && name.starts_with(|c: char| c.is_ascii_digit());
    Some(if versioned { "claude" } else { name }.to_owned())
}

/// The shell of a terminal is its first program.
#[cfg(unix)]
pub fn shell(leader: u32) -> u32 {
    leader
}

/// Whether this is a shell without a script or a command to run.
#[cfg(unix)]
pub fn is_interactive_shell(pid: u32, program: &str) -> bool {
    if !matches!(program, "bash" | "zsh" | "fish" | "dash" | "sh") {
        return false;
    }
    let Some(args) = arguments(pid) else {
        return false;
    };
    let mut args = args.iter().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_slice() {
            b"-i" | b"-l" | b"--norc" | b"--noprofile" | b"--login" => {}
            b"--rcfile" if args.next().is_some() => {}
            _ => return false,
        }
    }
    true
}

/// A shell can own the foreground while a background job or script is running.
/// Only skip the warning for a sleeping interactive leader with no children.
#[cfg(unix)]
pub fn is_idle_shell(leader: u32, group: u32, program: &str) -> bool {
    group == leader && is_interactive_shell(leader, program) && waits_alone(leader)
}

/// A process that cannot be mistaken for a later one with the same number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    pub pid: u32,
    pub parent: u32,
    pub start: u64,
}
