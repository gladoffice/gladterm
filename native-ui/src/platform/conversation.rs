//! Find a live process that already shows a conversation. Two programs must
//! never write to the same one.
use super::transcript::Claude;
use gladterm_control::{Conversation, Note};
use std::{
    collections::HashSet,
    ffi::{OsStr, OsString},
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

/// Read arguments and the names of open files, never output. `reported` are
/// the processes that told the service which other conversation they show.
pub fn running(conversation: &Conversation, reported: &[u32]) -> Running {
    if conversation.agent == "claude" && Claude::running(&conversation.id) {
        return Running::Elsewhere;
    }
    let registered = |pid| Claude::locate(pid).map(|claude| claude.id().to_owned());
    scan(Path::new("/proc"), conversation, reported, &registered)
}

fn scan(
    proc: &Path,
    conversation: &Conversation,
    reported: &[u32],
    registered: &dyn Fn(u32) -> Option<String>,
) -> Running {
    let Ok(entries) = fs::read_dir(proc) else {
        return Running::Unknown;
    };
    let own = rustix::process::geteuid().as_raw();
    let mut unsure = false;
    let mut visible = false;
    let mut codex = Codex::default();
    for entry in entries {
        let Ok(entry) = entry else {
            unsure = true;
            continue;
        };
        let name = entry.file_name();
        let Some(pid) = name.to_str().and_then(|name| name.parse().ok()) else {
            continue;
        };
        let process = entry.path();
        // Another user has other conversations. Read what is public anyway.
        // The files of a protected process belong to the administrator.
        let mine = fs::metadata(&process).is_ok_and(|meta| {
            meta.uid() == own || meta.uid() == 0 && real_user(&process) == Some(own)
        });
        visible |= mine;
        let found = shows(&process, conversation).and_then(|found| {
            if found != Running::No || !mine {
                return Ok(found);
            }
            match conversation.agent.as_str() {
                "claude" => claude(proc, &process, conversation, registered(pid)),
                "codex" => codex.look(proc, &process, conversation),
                "program" if !reported.contains(&pid) => program(&process, conversation),
                _ => match conversation.acp() {
                    Some(agent) => acp(proc, &process, agent, conversation),
                    None => Ok(found),
                },
            }
        });
        match found {
            Ok(Running::Elsewhere) => return Running::Elsewhere,
            Ok(Running::No) => {}
            // It ended during the search.
            Err(_) if !mine || !process.exists() => {}
            Ok(Running::Unknown) | Err(_) => unsure = true,
        }
    }
    // This program is a process too. Without one the list is not real.
    if unsure || !visible || codex.unsure(conversation) {
        Running::Unknown
    } else {
        Running::No
    }
}

/// Claude Code lists the conversation of each process, also after a switch.
/// One that is not in the list could show any conversation of its folder.
fn claude(
    proc: &Path,
    process: &Path,
    conversation: &Conversation,
    registered: Option<String>,
) -> io::Result<Running> {
    if registered.is_some() || name(process)? != "claude" {
        return Ok(Running::No);
    }
    // It gets into the list in its first moments. An older version never does.
    if starting(&fs::read(process.join("cmdline"))?) && age(proc, process)? < STARTUP {
        return Ok(Running::No);
    }
    same_folder(process, conversation)
}

/// A program can switch to another conversation than its arguments name.
fn program(process: &Path, conversation: &Conversation) -> io::Result<Running> {
    let [program, _, ..] = conversation.argv.as_slice() else {
        // Without arguments it names no conversation.
        return Ok(Running::No);
    };
    let program = file_name(program.as_bytes());
    if !runs(&fs::read(process.join("cmdline"))?, program) {
        return Ok(Running::No);
    }
    same_folder(process, conversation)
}

/// The original program of an ACP agent can show the same conversation. Only
/// our launcher notes what it shows.
fn acp(
    proc: &Path,
    process: &Path,
    agent: &str,
    conversation: &Conversation,
) -> io::Result<Running> {
    if !runs(&fs::read(process.join("cmdline"))?, agent.as_bytes())
        || name(process)? == "gladterm-acp"
        || launched(proc, process, "gladterm-acp")?
    {
        return Ok(Running::No);
    }
    same_folder(process, conversation)
}

/// Whether this is the program, possibly behind an interpreter with options.
fn runs(command: &[u8], program: &[u8]) -> bool {
    command
        .split(|&c| c == 0)
        .filter(|word| !word.is_empty() && !word.starts_with(b"-"))
        .take(2)
        .any(|word| file_name(word) == program)
}

fn same_folder(process: &Path, conversation: &Conversation) -> io::Result<Running> {
    let folder = fs::read_link(process.join("cwd"))?;
    let same = folder == conversation.directory
        || fs::canonicalize(&conversation.directory).is_ok_and(|saved| saved == folder);
    Ok(if same { Running::Unknown } else { Running::No })
}

/// Longer than Claude Code needs to list its conversation.
const STARTUP: f64 = 30.;

/// Codex keeps the files of each conversation open, and their names contain
/// the ID. Since 0.179 plain Codex terminals share one background server that
/// holds these files. It keeps them after a terminal ended or switched.
#[derive(Default)]
struct Codex {
    shared: HashSet<String>,
    /// A plain terminal runs. The shared server doesn't tell what it shows.
    terminal: bool,
    /// A terminal in the same folder that holds no files itself.
    unexplained: bool,
}

impl Codex {
    fn look(
        &mut self,
        proc: &Path,
        process: &Path,
        conversation: &Conversation,
    ) -> io::Result<Running> {
        if !name(process)?.starts_with("codex") {
            return Ok(Running::No);
        }
        let command = fs::read(process.join("cmdline"))?;
        if command.is_empty() {
            return Ok(Running::No);
        }
        let mut held = HashSet::new();
        for file in fs::read_dir(process.join("fd"))? {
            // Files open and close during the search.
            if let Ok(path) = fs::read_link(file?.path())
                && let Some(id) = codex_file(&path)
            {
                held.insert(id.to_owned());
            }
        }
        let has = |word: &[u8]| command.split(|&c| c == 0).any(|other| other == word);
        if has(b"--managed-daemon") {
            self.shared.extend(held);
            return Ok(Running::No);
        }
        if held.contains(&conversation.id) {
            return Ok(Running::Elsewhere);
        }
        if has(b"app-server") || !held.is_empty() || launched(proc, process, "gladterm-codex")? {
            return Ok(Running::No);
        }
        if has(b"--remote") {
            return same_folder(process, conversation);
        }
        self.terminal = true;
        self.unexplained |=
            !starting(&command) && same_folder(process, conversation)? == Running::Unknown;
        Ok(Running::No)
    }

    fn unsure(&self, conversation: &Conversation) -> bool {
        if self.shared.contains(&conversation.id) {
            // A plain Codex joins the shared server. Our launcher starts another.
            self.terminal || conversation.launcher
        } else {
            self.unexplained && self.shared.is_empty()
        }
    }
}

/// `rollout-TIME-ID.jsonl`, or the lock `thread-writer-locks/ID.lock`.
fn codex_file(path: &Path) -> Option<&str> {
    let stem = path.file_stem()?.to_str()?;
    if path.extension() == Some(OsStr::new("jsonl")) && stem.starts_with("rollout-") {
        return stem.get(stem.len().checked_sub(36)?..);
    }
    (path.parent()?.file_name()? == "thread-writer-locks").then_some(stem)
}

/// Whether our launcher started this agent, possibly through a script. Its
/// note tells the conversation.
fn launched(proc: &Path, process: &Path, launcher: &str) -> io::Result<bool> {
    let parent = |process: &Path| -> io::Result<PathBuf> {
        let stat = fs::read_to_string(process.join("stat"))?;
        let parent = stat
            .rsplit_once(')')
            .and_then(|(_, rest)| rest.split_whitespace().nth(1))
            .ok_or(io::ErrorKind::InvalidData)?;
        Ok(proc.join(parent))
    };
    let first = parent(process)?;
    let launcher = |process: &Path| name(process).is_ok_and(|name| name == launcher);
    Ok(launcher(&first) || parent(&first).is_ok_and(|second| launcher(&second)))
}

fn real_user(process: &Path) -> Option<u32> {
    let status = fs::read_to_string(process.join("status")).ok()?;
    let ids = status.lines().find_map(|line| line.strip_prefix("Uid:"))?;
    ids.split_whitespace().next()?.parse().ok()
}

/// Seconds since the process started.
fn age(proc: &Path, process: &Path) -> io::Result<f64> {
    let stat = fs::read_to_string(process.join("stat"))?;
    let uptime = fs::read_to_string(proc.join("uptime"))?;
    let start: Option<f64> = stat
        .rsplit_once(')')
        .and_then(|(_, rest)| rest.split_whitespace().nth(19)?.parse().ok());
    let now: Option<f64> = uptime
        .split_whitespace()
        .next()
        .and_then(|now| now.parse().ok());
    // Linux counts the start in hundredths of a second.
    now.zip(start)
        .map(|(now, start)| now - start / 100.)
        .ok_or_else(|| io::ErrorKind::InvalidData.into())
}

fn name(process: &Path) -> io::Result<String> {
    Ok(fs::read_to_string(process.join("comm"))?
        .trim_end()
        .to_owned())
}

fn file_name(path: &[u8]) -> &[u8] {
    path.rsplit(|&c| c == b'/').next().unwrap_or(path)
}

/// The thread a plain `codex resume ID` was started with.
pub fn codex_argument(pid: u32) -> Option<String> {
    let command = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let mut arguments = command.split(|&c| c == 0);
    arguments.find(|&argument| argument == b"resume")?;
    String::from_utf8(arguments.next()?.to_vec()).ok()
}

/// An error means that this process could have the conversation open.
fn shows(process: &Path, conversation: &Conversation) -> io::Result<Running> {
    let command = fs::read(process.join("cmdline"))?;
    if command.is_empty() {
        // It has ended and waits for its parent, or belongs to the kernel.
        return Ok(Running::No);
    }
    let found = |found| {
        if found {
            Running::Elsewhere
        } else {
            Running::No
        }
    };
    if !conversation.argv.is_empty() {
        return Ok(found(repeats(&command, &conversation.argv)));
    }
    // Our launchers note what their agent shows.
    let helper = match conversation.agent.as_str() {
        "claude" => None,
        "codex" => Some("gladterm-codex"),
        _ => Some("gladterm-acp"),
    };
    if let Some(helper) = helper
        && name(process)? == helper
    {
        let variables = fs::read(process.join("environ"))?;
        let note = variables
            .split(|&c| c == 0)
            .find_map(|entry| entry.strip_prefix(b"GLADTERM_EVENT_DIR="))
            .and_then(|path| Note::read(&PathBuf::from(OsString::from_vec(path.to_vec()))))
            .ok_or(io::ErrorKind::NotFound)?;
        if note.id.as_ref() == Some(&conversation.id) {
            return Ok(Running::Elsewhere);
        }
    }
    // Agents choose short names for ACP sessions. Another program can use the
    // same. A UUID is unique, for example that of Codex behind its adapter.
    let unique = conversation.acp().is_none() || conversation.id.len() == 36;
    Ok(found(unique && continues(&command, &conversation.id)))
}

/// Whether this command line, possibly behind an interpreter, is the program
/// with the same arguments. One without arguments names no conversation.
fn repeats(command: &[u8], argv: &[String]) -> bool {
    let Some((program, rest)) = argv.split_first().filter(|(_, rest)| !rest.is_empty()) else {
        return false;
    };
    let command = command.strip_suffix(&[0]).unwrap_or(command);
    let words: Vec<_> = command.split(|&c| c == 0).collect();
    let Some(at) = words.len().checked_sub(rest.len()).filter(|&at| at > 0) else {
        return false;
    };
    file_name(words[at - 1]) == file_name(program.as_bytes())
        && words[at..]
            .iter()
            .zip(rest)
            .all(|(a, b)| *a == b.as_bytes())
}

fn continues(command: &[u8], id: &str) -> bool {
    named(command).any(|named| named == id.as_bytes())
}

/// What the arguments call a conversation to continue. `gladterm agent resume`
/// asks us for one, possibly through a program such as `timeout`, and shows none.
fn named(command: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut previous: [&[u8]; 3] = [b""; 3];
    command.split(|&c| c == 0).filter_map(move |argument| {
        let [program, group, name] = previous;
        previous = [group, name, argument];
        let program = file_name(program);
        let ours = group == b"agent"
            && name == b"resume"
            && program
                .get(..8)
                .is_some_and(|start| start.eq_ignore_ascii_case(b"gladterm"));
        let after = matches!(name, b"resume" | b"--resume" | b"-r" | b"--session-id");
        argument
            .strip_prefix(b"--resume=")
            .or((after && !ours).then_some(argument))
    })
}

/// Until an agent has opened a conversation, only its arguments can name it.
fn starting(command: &[u8]) -> bool {
    named(command).any(|id| id.len() == 36)
}

#[cfg(test)]
#[test]
fn only_a_program_that_continues_the_conversation_counts() {
    let id = "0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f01";
    for command in [
        format!("claude\0--resume\0{id}\0"),
        format!("node\0/opt/claude\0--resume={id}\0"),
        format!("codex\0resume\0{id}\0"),
        format!("/usr/bin/agent\0resume\0{id}\0"),
        format!("node\0/opt/agent\0resume\0{id}\0"),
    ] {
        assert!(continues(command.as_bytes(), id), "{command:?}");
    }
    for command in [
        format!("grep\0{id}\0"),
        format!("claude\0--resume\0{id}0\0"),
        "claude\0--resume\0".to_owned(),
        // The command that asks to continue it.
        format!("gladterm\0agent\0resume\0{id}\0--json\0"),
        format!("timeout\09\0/opt/GladTerm.AppImage\0agent\0resume\0{id}\0"),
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
    assert_eq!(scan(&missing, &claude, &[], &|_| None), Running::Unknown);
    assert_eq!(scan(proc.path(), &claude, &[], &|_| None), Running::Unknown);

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
    assert_eq!(scan(proc.path(), &claude, &[], &|_| None), Running::No);
    assert_eq!(scan(proc.path(), &codex, &[], &|_| None), Running::No);

    process("15", "gladterm-codex", "");
    assert_eq!(scan(proc.path(), &codex, &[], &|_| None), Running::No);

    // A launcher without a note can show any conversation.
    process("20", "gladterm-codex", "gladterm-codex\0/tmp\0");
    assert_eq!(scan(proc.path(), &codex, &[], &|_| None), Running::Unknown);
    let mut note = Note {
        id: None,
        directory: "/tmp".into(),
    };
    note.write(events.path()).unwrap();
    assert_eq!(scan(proc.path(), &codex, &[], &|_| None), Running::No);
    note.id = Some(id.into());
    note.write(events.path()).unwrap();
    assert_eq!(
        scan(proc.path(), &codex, &[], &|_| None),
        Running::Elsewhere
    );

    // A folder in place of the file cannot be read, even by root.
    let hidden = process("30", "node", "");
    fs::remove_file(hidden.join("cmdline")).unwrap();
    fs::create_dir(hidden.join("cmdline")).unwrap();
    assert_eq!(scan(proc.path(), &claude, &[], &|_| None), Running::Unknown);
    process("40", "claude", &format!("claude\0--resume\0{id}\0"));
    assert_eq!(
        scan(proc.path(), &claude, &[], &|_| None),
        Running::Elsewhere
    );
}

#[cfg(test)]
#[test]
fn an_agent_that_can_switch_counts_unless_its_conversation_is_known() {
    use std::os::unix::fs::symlink;
    let id = "0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f01";
    let other = "0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f02";
    let conversation = |agent: &str, argv: &[&str]| Conversation {
        agent: agent.into(),
        id: if argv.is_empty() {
            id.into()
        } else {
            "".into()
        },
        argv: argv.iter().map(|arg| arg.to_string()).collect(),
        directory: "/work".into(),
        launcher: false,
    };
    // Name, arguments, folder, parent and open files. PIDs start at 1.
    type Fake<'a> = (&'a str, &'a str, &'a str, u32, &'a [String]);
    let look_after =
        |seconds: u32, processes: &[Fake], conversation: &Conversation, reported: &[u32]| {
            let proc = tempfile::tempdir().unwrap();
            fs::write(proc.path().join("uptime"), format!("{seconds}.5 0")).unwrap();
            for (i, (name, command, folder, parent, files)) in processes.iter().enumerate() {
                let dir = proc.path().join((i + 1).to_string());
                fs::create_dir_all(dir.join("fd")).unwrap();
                fs::write(dir.join("comm"), format!("{name}\n")).unwrap();
                fs::write(dir.join("cmdline"), command.replace(' ', "\0") + "\0").unwrap();
                let stat = format!("1 ({name}) S {parent}{}", " 0".repeat(18));
                fs::write(dir.join("stat"), stat).unwrap();
                symlink(folder, dir.join("cwd")).unwrap();
                for (fd, file) in files.iter().enumerate() {
                    symlink(file, dir.join("fd").join(fd.to_string())).unwrap();
                }
            }
            let registered = |pid| (pid == 9).then(|| other.to_owned());
            scan(proc.path(), conversation, reported, &registered)
        };
    let look = |processes: &[Fake], conversation: &Conversation, reported: &[u32]| {
        look_after(1, processes, conversation, reported)
    };
    let rollout =
        |id| format!("/home/a/.codex/sessions/2026/12/23/rollout-2026-12-23T10-00-00-{id}.jsonl");
    let lock = |id| format!("/home/a/.codex/thread-writer-locks/{id}.lock");
    let (ours, theirs) = ([rollout(id)], [rollout(other), lock(other)]);
    let terminal = ("codex", "codex", "/work", 0, &[][..]);
    fn server(files: &[String]) -> Fake<'_> {
        let command = "/opt/codex app-server --listen unix:// --managed-daemon";
        ("codex", command, "/", 0, files)
    }

    let codex = conversation("codex", &[]);
    let check = |processes: &[Fake]| look(processes, &codex, &[]);
    // The file is proof in any folder.
    for files in [&ours, &[lock(id)]] {
        let holder = ("codex", "codex", "/else", 0, &files[..]);
        assert_eq!(check(&[holder]), Running::Elsewhere);
    }
    let holder = ("codex", "codex", "/work", 0, &theirs[..]);
    assert_eq!(check(&[holder]), Running::No);
    // Nothing tells what this one shows.
    assert_eq!(check(&[terminal]), Running::Unknown);
    assert_eq!(check(&[terminal, server(&[])]), Running::Unknown);
    assert_eq!(check(&[("codex", "codex", "/else", 0, &[])]), Running::No);
    let started = format!("codex resume {other}");
    let started = ("codex", started.as_str(), "/work", 0, &[][..]);
    assert_eq!(check(&[started]), Running::No);
    assert_eq!(check(&[started, server(&ours)]), Running::Unknown);
    // The shared server holds the conversations of all plain terminals.
    assert_eq!(check(&[terminal, server(&theirs)]), Running::No);
    assert_eq!(check(&[terminal, server(&ours)]), Running::Unknown);
    let remote = ("codex", "codex --remote unix:///a", "/work", 0, &[][..]);
    assert_eq!(check(&[remote, server(&theirs)]), Running::Unknown);
    // It keeps them without a terminal. Only a second server is a problem.
    assert_eq!(check(&[server(&ours)]), Running::No);
    let launcher = Conversation {
        launcher: true,
        ..codex.clone()
    };
    assert_eq!(look(&[server(&ours)], &launcher, &[]), Running::Unknown);
    // The note of our launcher covers its terminal. This one has none.
    let events = tempfile::tempdir().unwrap();
    let mut note = Note {
        id: Some(other.into()),
        directory: "/work".into(),
    };
    note.write(events.path()).unwrap();
    let proc = tempfile::tempdir().unwrap();
    for (pid, name, parent) in [
        ("1", "gladterm-codex", 0),
        ("2", "codex", 1),
        ("3", "node", 1),
        ("4", "codex", 3),
    ] {
        let dir = proc.path().join(pid);
        fs::create_dir_all(dir.join("fd")).unwrap();
        fs::write(dir.join("comm"), name).unwrap();
        fs::write(dir.join("cmdline"), format!("{name}\0--remote\0")).unwrap();
        fs::write(dir.join("stat"), format!("{pid} ({name}) S {parent}")).unwrap();
        let path = events.path().display();
        fs::write(dir.join("environ"), format!("GLADTERM_EVENT_DIR={path}\0")).unwrap();
        symlink("/work", dir.join("cwd")).unwrap();
    }
    let launched = || scan(proc.path(), &codex, &[], &|_| None);
    assert_eq!(launched(), Running::No);
    note.id = Some(id.into());
    note.write(events.path()).unwrap();
    assert_eq!(launched(), Running::Elsewhere);
    // An agent under our ACP launcher has a note, too.
    let acp = Conversation {
        agent: "acp:codex".into(),
        id: "short".into(),
        ..launcher.clone()
    };
    let started = || scan(proc.path(), &acp, &[], &|_| None);
    assert_eq!(started(), Running::Unknown);
    for pid in ["1", "3"] {
        fs::write(proc.path().join(pid).join("comm"), "gladterm-acp").unwrap();
    }
    assert_eq!(started(), Running::No);

    let claude = conversation("claude", &[]);
    let plain = |folder| ("claude", "claude", folder, 0, &[][..]);
    assert_eq!(look(&[plain("/work")], &claude, &[]), Running::Unknown);
    assert_eq!(look(&[plain("/else")], &claude, &[]), Running::No);
    // Later its arguments do not say what it shows.
    let resumed = format!("claude --resume {other}");
    let resumed = [("claude", resumed.as_str(), "/work", 0, &[][..])];
    assert_eq!(look(&resumed, &claude, &[]), Running::No);
    assert_eq!(look_after(60, &resumed, &claude, &[]), Running::Unknown);
    // The ninth is in the list of Claude Code with another conversation.
    let mut nine = [("bash", "bash", "/work", 0, &[][..]); 9];
    nine[8] = plain("/work");
    assert_eq!(look(&nine, &claude, &[]), Running::No);

    let pi = conversation("program", &["pi", "--session", "a"]);
    let same = ("node", "node /opt/pi --session a", "/work", 0, &[][..]);
    assert_eq!(look(&[same], &pi, &[]), Running::Elsewhere);
    for command in [
        "pi",
        "node /opt/pi --session b",
        "node --no-warnings /opt/pi --session b",
    ] {
        let switched = |folder| ("node", command, folder, 0, &[][..]);
        assert_eq!(look(&[switched("/work")], &pi, &[]), Running::Unknown);
        assert_eq!(look(&[switched("/work")], &pi, &[1]), Running::No);
        assert_eq!(look(&[switched("/else")], &pi, &[]), Running::No);
    }
    // The original program of an ACP agent tells nobody what it shows.
    let acp = Conversation {
        launcher: true,
        ..conversation("acp:opencode", &[])
    };
    let original = |folder| ("opencode", "opencode", folder, 0, &[][..]);
    assert_eq!(look(&[original("/work")], &acp, &[]), Running::Unknown);
    assert_eq!(look(&[original("/else")], &acp, &[]), Running::No);
    let resumed = format!("codex resume {id}");
    let resumed = ("codex", resumed.as_str(), "/else", 0, &[][..]);
    assert_eq!(look(&[resumed], &acp, &[]), Running::Elsewhere);
    let bare = conversation("program", &["pi"]);
    let plain = ("pi", "pi", "/work", 0, &[][..]);
    assert_eq!(look(&[plain], &bare, &[]), Running::No);
}
