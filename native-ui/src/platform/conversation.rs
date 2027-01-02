//! Find a live process that already shows a conversation. Two programs must
//! never write to the same one.
#[cfg(target_os = "linux")]
use super::transcript::locked_id;
use super::{
    files::{self, Inspect as _},
    process::{Processes, arguments},
    transcript::Claude,
};
use gladterm_control::{ANTIGRAVITY, Conversation, Note};
#[cfg(test)]
use std::fs;
use std::{
    collections::HashSet,
    ffi::OsStr,
    io::{self, BufRead as _, BufReader, Read as _},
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
    scan(&Processes::new(), conversation, reported, &registered)
}

fn scan(
    all: &Processes,
    conversation: &Conversation,
    reported: &[u32],
    registered: &dyn Fn(u32) -> Option<String>,
) -> Running {
    let Ok((processes, complete)) = all.list() else {
        return Running::Unknown;
    };
    let mut unsure = !complete;
    let mut visible = false;
    let mut codex = Codex::default();
    for pid in processes {
        // Another user has other conversations. Read what is public anyway.
        let mine = all.own(pid);
        visible |= mine;
        let found = all.name(pid).and_then(|name| {
            if gladterm_control::is_ours(&name) {
                return noted(all, pid, &name, conversation);
            }
            let found = shows(all, pid, conversation)?;
            let agent = conversation.agent.as_str();
            // Only these can prove that their arguments are out of date.
            if !mine || found != Running::No && !matches!(agent, "agy" | "claude") {
                return Ok(found);
            }
            match agent {
                "claude" => claude(all, pid, conversation, found, registered),
                "codex" => codex.look(all, pid, conversation),
                "agy" => agy(all, pid, conversation, found),
                "program" if !reported.contains(&pid) => program(all, pid, conversation),
                _ => match conversation.acp() {
                    Some(agent) => acp(all, pid, agent, conversation),
                    None => Ok(found),
                },
            }
        });
        match found {
            Ok(Running::Elsewhere) => return Running::Elsewhere,
            Ok(Running::No) => {}
            // It ended during the search.
            Err(_) if !mine || !all.exists(pid) => {}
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
/// One that is not in the list could show any conversation of its folder, or the
/// one in its arguments (`named`).
fn claude(
    all: &Processes,
    pid: u32,
    conversation: &Conversation,
    named: Running,
    registered: &dyn Fn(u32) -> Option<String>,
) -> io::Result<Running> {
    let known = all.is_claude(pid);
    if matches!(known, Ok(false)) {
        return Ok(named);
    }
    // This can read the variables of the process, so ask only for Claude Code.
    if let Some(id) = registered(pid) {
        // Claude::running only looks in the usual configuration folder.
        return Ok(if id == conversation.id {
            Running::Elsewhere
        } else {
            Running::No
        });
    }
    if named != Running::No {
        return Ok(named);
    }
    known?;
    // It gets into the list in its first moments. An older version never does.
    if starting(&all.command(pid)?) && all.age(pid)? < STARTUP {
        return Ok(Running::No);
    }
    same_folder(all, pid, conversation)
}

/// Antigravity locks the conversation it shows. One that is open in two
/// terminals is locked only by the first, and the other keeps its database open.
/// After a switch the arguments still name the old one (`named`), so they count
/// only without a lock.
#[cfg(target_os = "linux")]
fn agy(
    all: &Processes,
    pid: u32,
    conversation: &Conversation,
    named: Running,
) -> io::Result<Running> {
    if !ANTIGRAVITY.contains(&all.name(pid)?.as_str()) && !is_agy(&all.command(pid)?) {
        return Ok(named);
    }
    let locks = match all.locked(pid, |path| locked_id(path).is_some()) {
        Err(_) if named != Running::No => return Ok(named),
        locks => locks?,
    };
    if locks
        .iter()
        .any(|lock| locked_id(lock) == Some(&conversation.id))
    {
        return Ok(Running::Elsewhere);
    }
    if !locks.is_empty() {
        return Ok(Running::No);
    }
    if named != Running::No {
        return Ok(named);
    }
    let database = format!("conversations/{}.db", conversation.id);
    let open = all.files(pid)?.iter().any(|path| path.ends_with(&database));
    Ok(if open { Running::Unknown } else { Running::No })
}

/// Other systems do not tell who holds a lock.
#[cfg(not(target_os = "linux"))]
fn agy(
    all: &Processes,
    pid: u32,
    conversation: &Conversation,
    named: Running,
) -> io::Result<Running> {
    if named != Running::No || !is_agy(&all.command(pid)?) {
        return Ok(named);
    }
    same_folder(all, pid, conversation)
}

fn is_agy(command: &[u8]) -> bool {
    ANTIGRAVITY
        .iter()
        .any(|name| runs(command, name.as_bytes()))
}

/// A program can switch to another conversation than its arguments name.
fn program(all: &Processes, pid: u32, conversation: &Conversation) -> io::Result<Running> {
    let [program, _, ..] = conversation.argv.as_slice() else {
        // Without arguments it names no conversation.
        return Ok(Running::No);
    };
    if !runs(&all.command(pid)?, program.as_bytes()) {
        return Ok(Running::No);
    }
    same_folder(all, pid, conversation)
}

/// The original program of an ACP agent can show the same conversation. Only
/// our launcher notes what it shows.
fn acp(all: &Processes, pid: u32, agent: &str, conversation: &Conversation) -> io::Result<Running> {
    if !runs(&all.command(pid)?, agent.as_bytes()) || launched(all, pid, "gladterm-acp")? {
        return Ok(Running::No);
    }
    same_folder(all, pid, conversation)
}

/// Whether this is the program, possibly behind an interpreter with options.
fn runs(command: &[u8], program: &[u8]) -> bool {
    command
        .split(|&c| c == 0)
        .filter(|word| !word.is_empty() && !word.starts_with(b"-"))
        .take(2)
        .any(|word| same_program(word, program))
}

fn same_folder(all: &Processes, pid: u32, conversation: &Conversation) -> io::Result<Running> {
    let folder = all.folder(pid)?;
    let same = folder == conversation.directory
        || files::canonicalize(&conversation.directory).is_ok_and(|saved| saved == folder);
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
        all: &Processes,
        pid: u32,
        conversation: &Conversation,
    ) -> io::Result<Running> {
        if !all.name(pid)?.starts_with("codex") {
            return Ok(Running::No);
        }
        let command = all.command(pid)?;
        if command.is_empty() {
            return Ok(Running::No);
        }
        let mut held = HashSet::new();
        for path in all.files(pid)? {
            held.extend(codex_file(&path).map(str::to_owned));
        }
        let has = |word: &[u8]| command.split(|&c| c == 0).any(|other| other == word);
        if has(b"--managed-daemon") {
            self.shared.extend(held);
            return Ok(Running::No);
        }
        if held.contains(&conversation.id) {
            return Ok(Running::Elsewhere);
        }
        if has(b"app-server") || !held.is_empty() || launched(all, pid, "gladterm-codex")? {
            return Ok(Running::No);
        }
        if has(b"--remote") {
            return same_folder(all, pid, conversation);
        }
        self.terminal = true;
        self.unexplained |=
            !starting(&command) && same_folder(all, pid, conversation)? == Running::Unknown;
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
fn launched(all: &Processes, pid: u32, launcher: &str) -> io::Result<bool> {
    let first = all.parent(pid)?;
    let launcher = |pid| all.name(pid).is_ok_and(|name| name == launcher);
    Ok(launcher(first) || all.parent(first).is_ok_and(launcher))
}

#[cfg(unix)]
pub(super) fn path_from(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    OsStr::from_bytes(bytes).into()
}

/// The arguments and variables of a process are UTF-8 here.
#[cfg(windows)]
pub(super) fn path_from(bytes: &[u8]) -> PathBuf {
    String::from_utf8_lossy(bytes).into_owned().into()
}

/// The name of a program without its folder. Windows writes it in any case and
/// with or without `.exe`.
pub fn program_name(path: &str) -> String {
    // The cuts are at ASCII characters.
    let name = std::str::from_utf8(file_name(path.as_bytes())).unwrap_or(path);
    if cfg!(windows) {
        name.to_ascii_lowercase()
    } else {
        name.to_owned()
    }
}

fn same_program(a: &[u8], b: &[u8]) -> bool {
    let (a, b) = (file_name(a), file_name(b));
    a == b || cfg!(windows) && a.eq_ignore_ascii_case(b)
}

fn file_name(path: &[u8]) -> &[u8] {
    let separator = |c: &u8| *c == b'/' || cfg!(windows) && *c == b'\\';
    let name = path.rsplit(separator).next().unwrap_or(path);
    match name.len().checked_sub(4).map(|at| name.split_at(at)) {
        Some((name, end)) if cfg!(windows) && end.eq_ignore_ascii_case(b".exe") => name,
        _ => name,
    }
}

/// The conversation of a plain Codex, or None if that is uncertain. One that
/// runs without the shared server keeps the transcripts it opened, so after
/// `/new` the latest one counts. Otherwise only `codex resume ID` tells it.
pub fn codex_thread(pid: u32) -> Option<Option<String>> {
    let files = Processes::new().files(pid).unwrap_or_default();
    let latest = codex_latest(&files)?;
    Some(latest.or_else(|| codex_argument(pid)))
}

/// The conversation of the user that changed last among these files. None says
/// that they do not tell it for certain.
fn codex_latest(files: &[PathBuf]) -> Option<Option<String>> {
    let mut rollouts = Vec::new();
    for path in files {
        if path.extension() == Some(OsStr::new("jsonl"))
            && let Some(id) = codex_file(path)
        {
            // Another process can replace the file by a pipe.
            let file = files::open_no_follow(path).ok()?;
            let info = file.info().ok().filter(|info| info.is_file())?;
            rollouts.push((info.modified().ok()?, id, file));
        }
    }
    rollouts.sort_unstable_by_key(|(time, ..)| std::cmp::Reverse(*time));
    let mut latest = None;
    for (time, id, file) in rollouts {
        if latest.is_some_and(|(newest, _)| newest != time) {
            break;
        }
        let mut line = Vec::new();
        BufReader::new(file.take(HEADER))
            .read_until(b'\n', &mut line)
            .ok()?;
        let row: serde_json::Value = gladterm_control::json::parse(&line).ok()?;
        if row["type"] != "session_meta" || row["payload"]["id"] != id {
            return None;
        }
        // Subagents have transcripts too.
        if row["payload"]["source"]["subagent"].is_null() && latest.replace((time, id)).is_some() {
            return None;
        }
    }
    Some(latest.map(|(_, id)| id.to_owned()))
}

/// More than the first record of Codex, which has its instructions.
const HEADER: u64 = 4 * 1024 * 1024;

fn codex_argument(pid: u32) -> Option<String> {
    let mut arguments = arguments(pid)?.into_iter();
    arguments.find(|argument| argument == b"resume")?;
    String::from_utf8(arguments.next()?).ok()
}

/// What a launcher of ours wrote down about the agent behind it. Its arguments
/// never count, because the agent can have switched since. Claude Code tells
/// itself what it shows. An error means that this could be the conversation.
fn noted(
    all: &Processes,
    pid: u32,
    launcher: &str,
    conversation: &Conversation,
) -> io::Result<Running> {
    let command = all.command(pid)?;
    // It has ended and waits for its parent, or has an agent without a note.
    if command.is_empty()
        || !conversation.argv.is_empty()
        || !matches!(launcher, "gladterm-codex" | "gladterm-acp")
    {
        return Ok(Running::No);
    }
    let own = match conversation.agent.as_str() {
        "claude" => false,
        "codex" => launcher == "gladterm-codex",
        _ => launcher == "gladterm-acp",
    };
    let unique = conversation.unique();
    if !own && !unique {
        return Ok(Running::No);
    }
    let variables = match all.environment(pid) {
        Err(_) if !own => return Ok(Running::No),
        variables => variables?,
    };
    let variable = |name: &[u8]| {
        let mut all = variables.split(|&c| c == 0);
        all.find_map(|entry| entry.strip_prefix(name))
    };
    let note = variable(b"GLADTERM_EVENT_DIR=").and_then(|path| Note::read(&path_from(path)));
    let Some(note) = note else {
        return if own {
            Err(io::ErrorKind::NotFound.into())
        } else {
            Ok(Running::No)
        };
    };
    if note.id.as_ref() != Some(&conversation.id) {
        return Ok(Running::No);
    }
    // For example Codex behind its ACP adapter.
    if !own {
        return Ok(Running::Elsewhere);
    }
    // Two ACP agents can choose the same ID. The helper says which one it
    // reads. One that an older version started leaves only its command.
    let plain = |agent: &str| {
        gladterm_control::acp_program(agent.strip_prefix("acp:").unwrap_or(agent)).to_owned()
    };
    let reader = variable(b"GLADTERM_EVENT_READER=").and_then(|agent| str::from_utf8(agent).ok());
    if let Some(agent) = reader {
        return Ok(if plain(agent) == plain(&conversation.agent) {
            Running::Elsewhere
        } else {
            Running::No
        });
    }
    let same = conversation.acp().is_none_or(|agent| {
        launches(&command)
            .and_then(|program| str::from_utf8(file_name(program)).ok())
            .is_some_and(|program| same_program(plain(program).as_bytes(), plain(agent).as_bytes()))
    });
    Ok(if unique || same {
        Running::Elsewhere
    } else {
        Running::Unknown
    })
}

/// An error means that this process could have the conversation open.
fn shows(all: &Processes, pid: u32, conversation: &Conversation) -> io::Result<Running> {
    let command = all.command(pid)?;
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
    // Agents choose short names for ACP sessions. Another program can use the
    // same. A UUID is unique, for example that of Codex behind its adapter.
    Ok(found(
        conversation.unique() && continues(&command, &conversation.id),
    ))
}

/// The program in `gladterm-acp [--resume ID] DIR PROGRAM [ARG ...]`.
fn launches(command: &[u8]) -> Option<&[u8]> {
    let mut words = command.split(|&c| c == 0).skip(1);
    if words.next()? == b"--resume" {
        words.nth(1)?;
    }
    words.next()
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
    same_program(words[at - 1], program.as_bytes())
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
/// Only `--socket PATH` can stand before `agent`.
fn named(command: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut previous: [&[u8]; 5] = [b""; 5];
    command.split(|&c| c == 0).filter_map(move |argument| {
        let [first, option, program, group, name] = previous;
        previous = [option, program, group, name, argument];
        let program = file_name(if option == b"--socket" {
            first
        } else {
            program
        });
        let ours = group == b"agent"
            && name == b"resume"
            && program
                .get(..8)
                .is_some_and(|start| start.eq_ignore_ascii_case(b"gladterm"));
        let after = matches!(
            name,
            b"resume"
                | b"--resume"
                | b"-r"
                | b"--session-id"
                | b"--session"
                | b"-s"
                | b"--conversation"
        );
        argument
            .strip_prefix(b"--resume=")
            .or(argument.strip_prefix(b"--conversation="))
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
        format!("opencode\0--session\0{id}\0"),
        format!("agy\0--conversation\0{id}\0"),
        format!("agy\0--conversation={id}\0"),
    ] {
        assert!(continues(command.as_bytes(), id), "{command:?}");
    }
    for command in [
        format!("grep\0{id}\0"),
        format!("claude\0--resume\0{id}0\0"),
        "claude\0--resume\0".to_owned(),
        // The command that asks to continue it.
        format!("gladterm\0agent\0resume\0{id}\0--json\0"),
        format!("gladterm\0--socket\0/run/a\0agent\0resume\0{id}\0"),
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
    // Only Windows ignores the case, and never that of an argument.
    let shouted = b"C:\\Tools\\PI.EXE\0--session\0a b\0";
    assert_eq!(repeats(shouted, &argv), cfg!(windows));
    assert_eq!(runs(shouted, b"pi"), cfg!(windows));
    assert!(!repeats(b"pi\0--session\0A B\0", &argv));
}

/// A process of Antigravity with these arguments.
#[cfg(all(test, target_os = "linux"))]
struct Antigravity(tempfile::TempDir);

#[cfg(all(test, target_os = "linux"))]
impl Antigravity {
    const IDS: [&str; 2] = [
        "0c1d2e3f-0000-4000-8000-000000000001",
        "0c1d2e3f-0000-4000-8000-000000000002",
    ];

    fn new(program: &str, arguments: &str) -> Self {
        let proc = tempfile::tempdir().unwrap();
        let folder = proc.path().join("7");
        for dir in ["fd", "fdinfo"] {
            fs::create_dir_all(folder.join(dir)).unwrap();
        }
        fs::write(folder.join("comm"), format!("{program}\n")).unwrap();
        fs::write(folder.join("cmdline"), format!("{program}\0{arguments}")).unwrap();
        std::os::unix::fs::symlink("/work", folder.join("cwd")).unwrap();
        Self(proc)
    }

    fn open(&self, file: u32, path: String, info: &str) {
        let folder = self.0.path().join("7");
        let link = folder.join(format!("fd/{file}"));
        let _ = fs::remove_file(&link);
        std::os::unix::fs::symlink(path, link).unwrap();
        fs::write(folder.join(format!("fdinfo/{file}")), info).unwrap();
    }

    fn lock(&self, id: &str) {
        let info = "lock:\t1: FLOCK  ADVISORY  WRITE 7 00:2d:815 0 EOF\n";
        self.open(4, format!("/data/presence/{id}.lock"), info);
    }

    /// Whether the first conversation runs.
    fn running(&self) -> Running {
        let conversation = Conversation {
            agent: "agy".into(),
            entry: String::new(),
            unasked: false,
            id: Self::IDS[0].into(),
            argv: vec![],
            directory: "/work".into(),
            launcher: false,
        };
        let all = Processes::in_folder(self.0.path());
        scan(&all, &conversation, &[], &|_| None)
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn an_antigravity_tells_by_its_lock_what_it_shows() {
    let [first, second] = Antigravity::IDS;
    for program in ["agy", "antigravity", "antigravity-cli"] {
        let agy = Antigravity::new(program, "");
        // It shows only the welcome, also in the same folder.
        assert_eq!(agy.running(), Running::No);
        agy.open(3, format!("/data/conversations/{first}.db"), "");
        assert_eq!(agy.running(), Running::Unknown, "{program}");
        agy.lock(second);
        assert_eq!(agy.running(), Running::No);
        agy.lock(first);
        assert_eq!(agy.running(), Running::Elsewhere, "{program}");
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn the_lock_of_an_antigravity_counts_more_than_its_arguments() {
    let [first, second] = Antigravity::IDS;
    let agy = Antigravity::new("agy", &format!("--conversation\0{first}\0"));
    // It starts, or another terminal holds the lock.
    assert_eq!(agy.running(), Running::Elsewhere);
    agy.lock(second);
    assert_eq!(agy.running(), Running::No);
    agy.lock(first);
    assert_eq!(agy.running(), Running::Elsewhere);
    // Nobody can read its files.
    fs::remove_dir_all(agy.0.path().join("7/fd")).unwrap();
    assert_eq!(agy.running(), Running::Elsewhere);
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn an_incomplete_search_never_says_that_a_conversation_is_free() {
    let id = "0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f01";
    let conversation = |agent: &str| Conversation {
        agent: agent.into(),
        entry: String::new(),
        unasked: false,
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
    assert_eq!(
        scan(&Processes::in_folder(&missing), &claude, &[], &|_| None),
        Running::Unknown
    );
    assert_eq!(
        scan(&Processes::in_folder(proc.path()), &claude, &[], &|_| None),
        Running::Unknown
    );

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
    assert_eq!(
        scan(&Processes::in_folder(proc.path()), &claude, &[], &|_| None),
        Running::No
    );
    assert_eq!(
        scan(&Processes::in_folder(proc.path()), &codex, &[], &|_| None),
        Running::No
    );

    process("15", "gladterm-codex", "");
    assert_eq!(
        scan(&Processes::in_folder(proc.path()), &codex, &[], &|_| None),
        Running::No
    );

    // A launcher without a note can show any conversation.
    process("20", "gladterm-codex", "gladterm-codex\0/tmp\0");
    assert_eq!(
        scan(&Processes::in_folder(proc.path()), &codex, &[], &|_| None),
        Running::Unknown
    );
    let mut note = Note {
        id: None,
        directory: "/tmp".into(),
        home: None,
    };
    note.write(events.path()).unwrap();
    assert_eq!(
        scan(&Processes::in_folder(proc.path()), &codex, &[], &|_| None),
        Running::No
    );
    note.id = Some(id.into());
    note.write(events.path()).unwrap();
    assert_eq!(
        scan(&Processes::in_folder(proc.path()), &codex, &[], &|_| None),
        Running::Elsewhere
    );

    // No two agents have the same UUID.
    note.id = None;
    note.write(events.path()).unwrap();
    // A folder in place of the file cannot be read, even by root.
    let hidden = process("30", "node", "");
    fs::remove_file(hidden.join("cmdline")).unwrap();
    fs::create_dir(hidden.join("cmdline")).unwrap();
    assert_eq!(
        scan(&Processes::in_folder(proc.path()), &claude, &[], &|_| None),
        Running::Unknown
    );
    process("40", "claude", &format!("claude\0--resume\0{id}\0"));
    assert_eq!(
        scan(&Processes::in_folder(proc.path()), &claude, &[], &|_| None),
        Running::Elsewhere
    );
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn a_short_id_is_certain_only_for_the_same_agent() {
    let events = tempfile::tempdir().unwrap();
    let look_for = |agent: &str, id: &str, command: &str, reader: &str| {
        let note = Note {
            id: Some(id.into()),
            directory: "/tmp".into(),
            home: None,
        };
        note.write(events.path()).unwrap();
        let proc = tempfile::tempdir().unwrap();
        let dir = proc.path().join("10");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("comm"), "gladterm-acp\n").unwrap();
        fs::write(dir.join("cmdline"), command.replace(' ', "\0") + "\0").unwrap();
        let path = events.path().display();
        let environ = format!("GLADTERM_EVENT_DIR={path}\0{reader}");
        fs::write(dir.join("environ"), environ).unwrap();
        let conversation = Conversation {
            agent: agent.into(),
            entry: String::new(),
            unasked: false,
            id: id.into(),
            argv: vec![],
            directory: "/tmp".into(),
            launcher: true,
        };
        scan(
            &Processes::in_folder(proc.path()),
            &conversation,
            &[],
            &|_| None,
        )
    };
    let look = |id: &str, command: &str| look_for("acp:goose", id, command, "");
    // The command line and the launcher name the same program differently.
    let command = "gladterm-acp /tmp /opt/codex-acp";
    for (agent, reader) in [
        ("acp:codex", "acp:codex-acp"),
        ("acp:codex-acp", "acp:codex"),
        ("acp:codex", ""),
    ] {
        let reader = match reader {
            "" => String::new(),
            reader => format!("GLADTERM_EVENT_READER={reader}\0"),
        };
        let found = look_for(agent, "1", command, &reader);
        assert_eq!(found, Running::Elsewhere, "{agent} {reader}");
    }
    for start in ["gladterm-acp /tmp", "gladterm-acp --resume 1 /tmp"] {
        let goose = format!("{start} /opt/goose acp");
        assert_eq!(look("1", &goose), Running::Elsewhere);
        // Another agent counts its sessions, too. The user may know better.
        let other = format!("{start} /opt/other goose");
        assert_eq!(look("1", &other), Running::Unknown);
        let uuid = "0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f01";
        assert_eq!(look(uuid, &other), Running::Elsewhere);
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn an_agent_that_can_switch_counts_unless_its_conversation_is_known() {
    use std::os::unix::fs::symlink;
    let id = "0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f01";
    let other = "0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f02";
    let conversation = |agent: &str, argv: &[&str]| Conversation {
        agent: agent.into(),
        entry: String::new(),
        unasked: false,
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
            // Reading the variables of a process is slow on some systems.
            let registered = |pid: u32| {
                assert_eq!(processes[pid as usize - 1].0, "claude");
                (pid == 9).then(|| other.to_owned())
            };
            scan(
                &Processes::in_folder(proc.path()),
                conversation,
                reported,
                &registered,
            )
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
        home: None,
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
    let launched = || scan(&Processes::in_folder(proc.path()), &codex, &[], &|_| None);
    assert_eq!(launched(), Running::No);
    // It switched since the launcher started it.
    let command = format!("gladterm-codex\0/work\0codex\0resume\0{id}\0");
    fs::write(proc.path().join("1/cmdline"), command).unwrap();
    assert_eq!(launched(), Running::No);
    note.id = Some(id.into());
    note.write(events.path()).unwrap();
    assert_eq!(launched(), Running::Elsewhere);
    // An agent under our ACP launcher has a note, too.
    let acp = Conversation {
        agent: "acp:codex".into(),
        entry: String::new(),
        unasked: false,
        id: "short".into(),
        ..launcher.clone()
    };
    let started = || scan(&Processes::in_folder(proc.path()), &acp, &[], &|_| None);
    assert_eq!(started(), Running::Unknown);
    for pid in ["1", "3"] {
        fs::write(proc.path().join(pid).join("comm"), "gladterm-acp").unwrap();
        let command = "gladterm-acp\0/work\0codex\0";
        fs::write(proc.path().join(pid).join("cmdline"), command).unwrap();
    }
    assert_eq!(started(), Running::No);
    note.id = Some("short".into());
    note.write(events.path()).unwrap();
    assert_eq!(started(), Running::Elsewhere);
    // The command of an older helper names another agent.
    let other_agent = Conversation {
        agent: "acp:other".into(),
        ..acp.clone()
    };
    let other_agent = || {
        scan(
            &Processes::in_folder(proc.path()),
            &other_agent,
            &[],
            &|_| None,
        )
    };
    assert_eq!(other_agent(), Running::Unknown);
    // Another agent can have a session of the same name.
    for (reader, shown) in [
        ("acp:codex", Running::Elsewhere),
        ("acp:other", Running::No),
    ] {
        let path = events.path().display();
        let variables = format!("GLADTERM_EVENT_DIR={path}\0GLADTERM_EVENT_READER={reader}\0");
        for pid in ["1", "3"] {
            fs::write(proc.path().join(pid).join("environ"), &variables).unwrap();
        }
        assert_eq!(started(), shown, "{reader}");
    }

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
    // It switched. Its launcher and its own arguments still name the old one.
    let launcher = format!("gladterm-claude /work claude --resume {id}");
    let resumed = format!("claude --settings a --resume {id}");
    nine[7] = ("gladterm-claude", launcher.as_str(), "/work", 0, &[][..]);
    nine[8] = ("claude", resumed.as_str(), "/work", 8, &[][..]);
    assert_eq!(look(&nine, &claude, &[]), Running::No);
    // Nothing else tells what this one shows.
    nine[0] = nine[8];
    assert_eq!(look(&nine, &claude, &[]), Running::Elsewhere);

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
    // Another agent can use the same name, however long it is.
    let named = Conversation {
        id: "a-session-with-a-name-of-its-own-36c".into(),
        ..acp.clone()
    };
    assert_eq!(named.id.len(), 36);
    let resumed = format!("other --resume {}", named.id);
    let resumed = ("other", resumed.as_str(), "/else", 0, &[][..]);
    assert_eq!(look(&[resumed], &named, &[]), Running::No);
    let bare = conversation("program", &["pi"]);
    let plain = ("pi", "pi", "/work", 0, &[][..]);
    assert_eq!(look(&[plain], &bare, &[]), Running::No);
}

/// Runs under the name of an agent until its input ends.
#[cfg(test)]
#[test]
#[ignore]
fn pretend_to_be_an_agent() {
    let _file = std::env::var_os("GLADTERM_TEST_FILE").map(|path| fs::File::open(path).unwrap());
    println!("ready");
    let _ = io::stdin().read_line(&mut String::new());
}

#[cfg(all(test, unix))]
#[test]
fn real_processes_are_found_by_name_file_note_and_folder() {
    use std::{
        io::{BufRead, BufReader},
        process::{Command, Stdio},
    };
    // Links to this program work only on its own file system.
    let own = std::env::current_exe().unwrap();
    let folder = tempfile::tempdir_in(own.parent().unwrap()).unwrap();
    let root = folder.path().canonicalize().unwrap();
    let id = "0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f07";
    let conversation = |agent: &str| Conversation {
        agent: agent.into(),
        entry: String::new(),
        unasked: false,
        id: id.into(),
        argv: vec![],
        directory: root.clone(),
        launcher: false,
    };
    let look = |agent: &str| running(&conversation(agent), &[]);
    let rollout = root.join(format!("rollout-2026-12-23T10-00-00-{id}.jsonl"));
    fs::write(&rollout, "").unwrap();
    let note = Note {
        id: Some(id.into()),
        directory: root.clone(),
        home: None,
    };
    note.write(&root).unwrap();
    let start = |name: &str, folder: &Path, variable: &str, value: &Path| {
        let program = root.join(name);
        fs::hard_link(&own, &program).unwrap();
        let mut child = Command::new(program)
            // Its first name can also be that of a project.
            .args(["--ignored", "--nocapture", "/projects/claude"])
            .arg("pretend_to_be_an_agent")
            .current_dir(folder)
            .env(variable, value)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        assert!(lines.any(|line| line.unwrap().contains("ready")));
        // Keep the pipe open, so that the program can print its result.
        (child, lines)
    };
    let stop = |(mut child, lines): (std::process::Child, std::io::Lines<_>)| {
        drop(child.stdin.take());
        lines.for_each(drop);
        child.wait().unwrap();
    };
    assert_eq!(look("claude"), Running::No);
    let agent = start("claude", &root, "UNUSED", &root);
    assert_eq!(look("claude"), Running::Unknown);
    stop(agent);
    let agent = start("codex", Path::new("/"), "GLADTERM_TEST_FILE", &rollout);
    assert_eq!(look("codex"), Running::Elsewhere);
    stop(agent);
    let agent = start(
        "gladterm-codex",
        Path::new("/"),
        "GLADTERM_EVENT_DIR",
        &root,
    );
    assert_eq!(look("codex"), Running::Elsewhere);
    stop(agent);
    let agent = start("gladterm-claude", &root, "UNUSED", &root);
    assert_eq!(look("claude"), Running::No);
    stop(agent);
    assert_eq!(look("claude"), Running::No);
}

#[cfg(test)]
#[test]
fn a_plain_codex_shows_what_it_wrote_last() {
    use std::time::{Duration, SystemTime};
    let folder = tempfile::tempdir().unwrap();
    let write = |n: u64, id: &str, source: &str| {
        let path = folder
            .path()
            .join(format!("rollout-2026-12-23T10-00-0{n}-{id}.jsonl"));
        let row =
            format!(r#"{{"type":"session_meta","payload":{{"id":"{id}","source":{source}}}}}"#);
        fs::write(&path, row + "\n{}\n").unwrap();
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(1000 + n);
        let file = fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(time).unwrap();
        path
    };
    let id = |n: u64| format!("0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f0{n}");
    let resumed = write(1, &id(1), r#""cli""#);
    let new = write(2, &id(2), r#""cli""#);
    let helper = write(3, &id(3), r#"{"subagent":{"other":"review"}}"#);
    let lock = folder
        .path()
        .join(format!("thread-writer-locks/{}.lock", id(4)));
    let known = |n: u64| Some(Some(id(n)));
    assert_eq!(
        codex_latest(&[new.clone(), lock.clone(), resumed.clone(), helper.clone()]),
        known(2)
    );
    assert_eq!(codex_latest(std::slice::from_ref(&resumed)), known(1));
    // The shared server keeps the files, or nothing was written yet.
    assert_eq!(codex_latest(&[lock, helper]), Some(None));
    // Another file of the program says nothing.
    let other = folder.path().join("notes.jsonl");
    fs::write(&other, "x").unwrap();
    assert_eq!(codex_latest(&[other, resumed.clone()]), known(1));
    // Two that changed at the same time, or one that nobody can read.
    let both = [new.clone(), resumed.clone()];
    let time = resumed.metadata().unwrap().modified().unwrap();
    let file = fs::File::options().write(true).open(&new).unwrap();
    file.set_modified(time).unwrap();
    assert_eq!(codex_latest(&both), None);
    for text in [
        "",
        "{",
        r#"{"type":"session_meta","payload":{"id":"other"}}"#,
    ] {
        fs::write(&new, text).unwrap();
        assert_eq!(codex_latest(&both), None, "{text}");
    }
    #[cfg(unix)]
    {
        fs::remove_file(&new).unwrap();
        let made = std::process::Command::new("mkfifo").arg(&new).status();
        assert!(made.unwrap().success());
        assert_eq!(codex_latest(&both), None);
    }
}
