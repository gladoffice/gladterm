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

/// Whether this process is the desktop.
pub fn is_window(pid: u32) -> bool {
    executable(pid)
        .as_deref()
        .and_then(|path| path.file_name()?.to_str())
        .is_some_and(|name| name.starts_with("gladterm-ui"))
}

/// The shell of a terminal is its first program. Claude Code can move to another
/// folder, such as a worktree, but its launcher stays where it was.
#[cfg(unix)]
pub fn shell(leader: u32) -> u32 {
    let launcher = |pid: &u32| {
        executable(*pid).is_some_and(|path| path.file_name() == Some("gladterm-claude".as_ref()))
    };
    if !launcher(&leader) {
        return leader;
    }
    // On macOS another copy of the launcher watches both.
    let started = started_by(leader).unwrap_or_default();
    started
        .into_iter()
        .find(|pid| !launcher(pid))
        .unwrap_or(leader)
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

/// Whether this program may hand its input to another one that nobody here can
/// see. After the other one is gone, a prompt can be waiting there.
pub fn passes_input_on(program: &str) -> bool {
    const SHELLS: &[&str] = &[
        "sh",
        "bash",
        "dash",
        "ash",
        "busybox",
        "zsh",
        "fish",
        "ksh",
        "ksh93",
        "mksh",
        "yash",
        "csh",
        "tcsh",
        "nu",
        "elvish",
        "xonsh",
        "cmd",
        "powershell",
        "pwsh",
    ];
    const RELAYS: &[&str] = &[
        "ssh",
        "autossh",
        "sshpass",
        "mosh-client",
        "et",
        "telnet",
        "docker",
        "podman",
        "podman-remote",
        "nerdctl",
        "kubectl",
        "oc",
        "incus",
        "lxc",
        "lxc-attach",
        "machinectl",
        "wsl",
        "adb",
        "sudo",
        "su",
        "doas",
        "run0",
        "script",
        "expect",
    ];
    SHELLS.contains(&program) || RELAYS.contains(&program)
}

/// A shell can own the foreground while a background job or script is running.
/// Only skip the warning for a sleeping interactive leader with no children.
#[cfg(unix)]
pub fn is_idle_shell(leader: u32, group: u32, program: &str) -> bool {
    group == leader && is_interactive_shell(leader, program) && waits_alone(leader)
}

/// Whether this process of the shell is its only one and has started nothing.
pub fn runs_only(leader: u32, pid: u32) -> bool {
    let shell = shell(leader);
    (pid == shell || started_by(shell).is_some_and(|all| all == [pid]))
        && started_by(pid).is_some_and(|all| all.is_empty())
}

/// A process that cannot be mistaken for a later one with the same number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    pub pid: u32,
    pub parent: u32,
    pub start: u64,
}
