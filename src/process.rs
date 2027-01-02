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

/// The program of a session by its first process. See `session_program`.
#[cfg(unix)]
pub fn of_session(first: u32) -> u32 {
    let name = |pid| program(&executable(pid)?);
    let started = |pid| {
        let mut started = started_by(pid).unwrap_or_default();
        // macOS has an order of its own.
        started.sort_by_key(|pid| any_identity(*pid).map(|process| process.start));
        started
    };
    gladterm_control::session_program(first, name, started)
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

/// Whether this process of a session is its only one, perhaps below its shell,
/// and has started nothing.
pub fn runs_only(first: u32, pid: u32) -> bool {
    let program = of_session(first);
    (pid == program || started_by(program).is_some_and(|all| all == [pid]))
        && started_by(pid).is_some_and(|all| all.is_empty())
}

/// A process that cannot be mistaken for a later one with the same number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    pub pid: u32,
    pub parent: u32,
    pub start: u64,
}
