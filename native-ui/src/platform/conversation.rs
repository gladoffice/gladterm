//! Find a live process that already shows a conversation. Two programs must
//! never write to the same one.
use super::transcript::Claude;
use gladterm_control::{Conversation, Note};
use std::{
    ffi::OsString,
    fs,
    os::unix::ffi::OsStringExt,
    path::{Path, PathBuf},
};

/// Read arguments, never output. Without `/proc` only Claude's own list counts.
pub fn running(conversation: &Conversation) -> bool {
    if conversation.agent == "claude" && Claude::running(&conversation.id) {
        return true;
    }
    let Ok(processes) = fs::read_dir("/proc") else {
        return false;
    };
    processes
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.bytes().all(|c| c.is_ascii_digit()))
        })
        .any(|process| shows(&process, conversation))
}

/// The thread a plain `codex resume ID` was started with.
pub fn codex_argument(pid: u32) -> Option<String> {
    let command = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let mut arguments = command.split(|&c| c == 0);
    arguments.find(|&argument| argument == b"resume")?;
    String::from_utf8(arguments.next()?.to_vec()).ok()
}

fn shows(process: &Path, conversation: &Conversation) -> bool {
    // Our launchers note what their agent shows.
    let helper = match conversation.agent.as_str() {
        "claude" => None,
        "program" => None,
        "codex" => Some("gladterm-codex"),
        _ => Some("gladterm-acp"),
    };
    if let Some(helper) = helper
        && fs::read_to_string(process.join("comm")).is_ok_and(|name| name.trim_end() == helper)
        && let Ok(variables) = fs::read(process.join("environ"))
        && let Some(directory) = variables
            .split(|&c| c == 0)
            .find_map(|entry| entry.strip_prefix(b"GLADTERM_EVENT_DIR="))
        && Note::read(&PathBuf::from(OsString::from_vec(directory.to_vec())))
            .is_some_and(|note| note.id.as_ref() == Some(&conversation.id))
    {
        return true;
    }
    if !conversation.argv.is_empty() {
        return fs::read(process.join("cmdline"))
            .is_ok_and(|command| repeats(&command, &conversation.argv));
    }
    // Agents choose short names for ACP sessions. Another program can use the same.
    conversation.acp().is_none()
        && fs::read(process.join("cmdline"))
            .is_ok_and(|command| continues(&command, &conversation.id))
}

/// Whether this command line, possibly behind an interpreter, is the program
/// with the same arguments. One without arguments names no conversation.
fn repeats(command: &[u8], argv: &[String]) -> bool {
    let Some((program, rest)) = argv.split_first().filter(|(_, rest)| !rest.is_empty()) else {
        return false;
    };
    let command = command.strip_suffix(&[0]).unwrap_or(command);
    let words: Vec<_> = command.split(|&c| c == 0).collect();
    let name = |path: &[u8]| path.rsplit(|&c| c == b'/').next().map(<[u8]>::to_vec);
    let Some(at) = words.len().checked_sub(rest.len()).filter(|&at| at > 0) else {
        return false;
    };
    name(words[at - 1]) == name(program.as_bytes())
        && words[at..]
            .iter()
            .zip(rest)
            .all(|(a, b)| *a == b.as_bytes())
}

fn continues(command: &[u8], id: &str) -> bool {
    let mut previous: &[u8] = b"";
    command.split(|&c| c == 0).any(|argument| {
        let found = argument.strip_prefix(b"--resume=") == Some(id.as_bytes())
            || argument == id.as_bytes()
                && matches!(previous, b"resume" | b"--resume" | b"-r" | b"--session-id");
        previous = argument;
        found
    })
}

#[cfg(test)]
#[test]
fn only_a_program_that_continues_the_conversation_counts() {
    let id = "0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f01";
    for command in [
        format!("claude\0--resume\0{id}\0"),
        format!("node\0/opt/claude\0--resume={id}\0"),
        format!("codex\0resume\0{id}\0"),
    ] {
        assert!(continues(command.as_bytes(), id), "{command:?}");
    }
    for command in [
        format!("grep\0{id}\0"),
        format!("claude\0--resume\0{id}0\0"),
        "claude\0--resume\0".to_owned(),
    ] {
        assert!(!continues(command.as_bytes(), id), "{command:?}");
    }
    let argv = ["pi", "--session", "a b"].map(str::to_owned);
    assert!(repeats(b"pi\0--session\0a b\0", &argv));
    assert!(repeats(b"node\0/opt/pi\0--session\0a b\0", &argv));
    assert!(!repeats(b"pi\0--session\0b\0", &argv));
    assert!(!repeats(b"cat\0--session\0a b\0", &argv));
    assert!(!repeats(b"pi\0", &argv[..1]));
}
