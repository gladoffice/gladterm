//! Find a live process that already shows a conversation. Two programs must
//! never write to the same one.
use super::transcript::Claude;
use gladterm_control::{Conversation, Note};
use std::{
    ffi::OsString,
    fs, io,
    os::unix::{ffi::OsStringExt, fs::MetadataExt},
    path::{Path, PathBuf},
};

/// Whether another program on this computer already has a conversation open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Running {
    Elsewhere,
    No,
    /// Never continue on this answer without asking.
    Unknown,
}

/// Read arguments, never output.
pub fn running(conversation: &Conversation) -> Running {
    if conversation.agent == "claude" && Claude::running(&conversation.id) {
        return Running::Elsewhere;
    }
    scan(Path::new("/proc"), conversation)
}

fn scan(proc: &Path, conversation: &Conversation) -> Running {
    let Ok(entries) = fs::read_dir(proc) else {
        return Running::Unknown;
    };
    let own = rustix::process::geteuid().as_raw();
    let mut result = Running::No;
    let mut visible = false;
    for entry in entries {
        let Ok(entry) = entry else {
            result = Running::Unknown;
            continue;
        };
        let name = entry.file_name();
        if !name.as_encoded_bytes().iter().all(u8::is_ascii_digit) {
            continue;
        }
        let process = entry.path();
        // Another user has other conversations. Read what is public anyway.
        let mine = fs::metadata(&process).is_ok_and(|meta| meta.uid() == own);
        visible |= mine;
        match shows(&process, conversation) {
            Ok(true) => return Running::Elsewhere,
            Ok(false) => {}
            // It ended during the search.
            Err(_) if !mine || !process.exists() => {}
            Err(_) => result = Running::Unknown,
        }
    }
    // This program is a process too. Without one the list is not real.
    if visible { result } else { Running::Unknown }
}

/// The thread a plain `codex resume ID` was started with.
pub fn codex_argument(pid: u32) -> Option<String> {
    let command = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let mut arguments = command.split(|&c| c == 0);
    arguments.find(|&argument| argument == b"resume")?;
    String::from_utf8(arguments.next()?.to_vec()).ok()
}

/// An error means that this process could have the conversation open.
fn shows(process: &Path, conversation: &Conversation) -> io::Result<bool> {
    let command = fs::read(process.join("cmdline"))?;
    if command.is_empty() {
        // It has ended and waits for its parent, or belongs to the kernel.
        return Ok(false);
    }
    if !conversation.argv.is_empty() {
        return Ok(repeats(&command, &conversation.argv));
    }
    // Our launchers note what their agent shows.
    let helper = match conversation.agent.as_str() {
        "claude" => None,
        "codex" => Some("gladterm-codex"),
        _ => Some("gladterm-acp"),
    };
    if let Some(helper) = helper
        && fs::read_to_string(process.join("comm"))?.trim_end() == helper
    {
        let variables = fs::read(process.join("environ"))?;
        let note = variables
            .split(|&c| c == 0)
            .find_map(|entry| entry.strip_prefix(b"GLADTERM_EVENT_DIR="))
            .and_then(|path| Note::read(&PathBuf::from(OsString::from_vec(path.to_vec()))))
            .ok_or(io::ErrorKind::NotFound)?;
        if note.id.as_ref() == Some(&conversation.id) {
            return Ok(true);
        }
    }
    // Agents choose short names for ACP sessions. Another program can use the same.
    Ok(conversation.acp().is_none() && continues(&command, &conversation.id))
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

#[cfg(test)]
#[test]
fn an_incomplete_search_never_says_that_a_conversation_is_free() {
    let id = "0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f01";
    let conversation = |agent: &str| Conversation {
        agent: agent.into(),
        id: id.into(),
        argv: vec![],
        directory: "/tmp".into(),
        launcher: true,
    };
    let (claude, codex) = (conversation("claude"), conversation("codex"));
    let proc = tempfile::tempdir().unwrap();
    let events = tempfile::tempdir().unwrap();
    // Other systems have no such folder, or an empty one.
    let missing = proc.path().join("missing");
    assert_eq!(scan(&missing, &claude), Running::Unknown);
    assert_eq!(scan(proc.path(), &claude), Running::Unknown);

    let process = |pid: &str, name: &str, command: &str| {
        let dir = proc.path().join(pid);
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("comm"), format!("{name}\n")).unwrap();
        fs::write(dir.join("cmdline"), command).unwrap();
        let path = events.path().display();
        fs::write(
            dir.join("environ"),
            format!("A=b\0GLADTERM_EVENT_DIR={path}\0"),
        )
        .unwrap();
        dir
    };
    process("10", "bash", "bash\0");
    assert_eq!(scan(proc.path(), &claude), Running::No);
    assert_eq!(scan(proc.path(), &codex), Running::No);

    process("15", "gladterm-codex", "");
    assert_eq!(scan(proc.path(), &codex), Running::No);

    // A launcher without a note can show any conversation.
    process("20", "gladterm-codex", "gladterm-codex\0/tmp\0");
    assert_eq!(scan(proc.path(), &codex), Running::Unknown);
    let mut note = Note {
        id: None,
        directory: "/tmp".into(),
    };
    note.write(events.path()).unwrap();
    assert_eq!(scan(proc.path(), &codex), Running::No);
    note.id = Some(id.into());
    note.write(events.path()).unwrap();
    assert_eq!(scan(proc.path(), &codex), Running::Elsewhere);

    // A folder in place of the file cannot be read, even by root.
    let hidden = process("30", "node", "");
    fs::remove_file(hidden.join("cmdline")).unwrap();
    fs::create_dir(hidden.join("cmdline")).unwrap();
    assert_eq!(scan(proc.path(), &claude), Running::Unknown);
    process("40", "claude", &format!("claude\0--resume\0{id}\0"));
    assert_eq!(scan(proc.path(), &claude), Running::Elsewhere);
}
