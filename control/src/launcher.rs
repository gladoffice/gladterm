//! Our programs in a terminal. They start the program that a person uses there
//! and stay its parent, in the folder and with the arguments of the start.

/// Whether a program of this name, without `.exe`, is one of ours.
pub fn is_ours(name: &str) -> bool {
    name == "gladterm" || name.starts_with("gladterm-")
}

/// The program of a session, which can be behind launchers of ours. Ask this one
/// for its folder, arguments, name or state, and never the first process.
/// `started` lists the children of a process, the oldest first: Codex and
/// OpenCode start after their server.
pub fn session_program(
    first: u32,
    name: impl Fn(u32) -> Option<String>,
    started: impl Fn(u32) -> Vec<u32>,
) -> u32 {
    fn behind(
        pid: u32,
        name: &impl Fn(u32) -> Option<String>,
        started: &impl Fn(u32) -> Vec<u32>,
    ) -> Option<u32> {
        if !name(pid).is_some_and(|name| is_ours(&name)) {
            return Some(pid);
        }
        // On macOS a launcher also starts a copy of itself, which starts nothing.
        let mut started_here = started(pid).into_iter().rev();
        started_here.find_map(|pid| behind(pid, name, started))
    }
    behind(first, &name, &started).unwrap_or(first)
}

#[cfg(test)]
#[test]
fn a_launcher_is_never_the_program_of_a_session() {
    // The name and the parent. PIDs start at 1.
    let find = |processes: &[(&str, usize)]| {
        let name = |pid: u32| Some(processes.get(pid as usize - 1)?.0.to_owned());
        let started = |parent: u32| {
            let all = (1..).zip(processes);
            all.filter(|(_, process)| process.1 == parent as usize)
                .map(|(pid, _)| pid)
                .collect()
        };
        session_program(1, name, started)
    };
    assert_eq!(find(&[("bash", 0), ("claude", 1)]), 1);
    assert_eq!(find(&[("gladterm-claude", 0), ("2.1.0", 1), ("sh", 2)]), 2);
    for macos in [["gladterm-claude", "claude"], ["claude", "gladterm-claude"]] {
        let [a, b] = macos;
        let found = find(&[("gladterm-claude", 0), (a, 1), (b, 1)]);
        assert_eq!(macos[found as usize - 2], "claude");
    }
    let codex = [("gladterm-codex", 0), ("codex", 1), ("codex", 1)];
    assert_eq!(find(&codex), 3);
    assert_eq!(find(&[("gladterm-acp", 0), ("goose", 1)]), 2);
    // `gladterm claude` waits on Windows.
    let chain = [("gladterm", 0), ("gladterm-claude", 1), ("claude", 2)];
    assert_eq!(find(&chain), 3);
    // It has not started its program yet.
    assert_eq!(find(&[("gladterm-claude", 0)]), 1);
    assert!(!is_ours("gladtermite"));
}
