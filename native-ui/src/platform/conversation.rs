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
    // Agents choose short names for ACP sessions. Another program can use the same.
    conversation.acp().is_none()
        && fs::read(process.join("cmdline"))
            .is_ok_and(|command| continues(&command, &conversation.id))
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
}
