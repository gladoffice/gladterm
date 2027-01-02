//! Process details from the process table and the memory of a process.
use super::Identity;
use crate::job::{Entry, open, snapshot};
use std::{
    ffi::{OsString, c_void},
    io,
    os::windows::{
        ffi::OsStringExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    ptr::null_mut,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use windows_sys::{
    Wdk::System::Threading::{
        NtQueryInformationProcess, PROCESSINFOCLASS, ProcessBasicInformation,
        ProcessCommandLineInformation,
    },
    Win32::{
        Foundation::{FILETIME, HANDLE, LocalFree, UNICODE_STRING},
        Security::{EqualSid, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser},
        System::{
            Diagnostics::Debug::ReadProcessMemory,
            Threading::{
                GetCurrentProcess, GetProcessTimes, OpenProcessToken, PROCESS_BASIC_INFORMATION,
                PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
                PROCESS_TERMINATE, PROCESS_VM_READ, QueryFullProcessImageNameW, TerminateProcess,
            },
        },
        UI::Shell::CommandLineToArgvW,
    },
};

/// `collects_lines` is never true here, so nothing reaches this limit.
pub const CANONICAL_LINE: usize = 32 * 1024;

pub fn open_to_wait(pid: u32) -> io::Result<OwnedHandle> {
    open(pid, PROCESS_SYNCHRONIZE).ok_or_else(io::Error::last_os_error)
}

/// End a program and what it started, but not a program with its own windows.
/// Another one that got the number of `name` since then stays.
pub fn kill_tree(pid: u32, name: &str) -> io::Result<()> {
    // No other program can get the number of a process while its handle is open.
    let hold = |pid| open(pid, PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION);
    let process = hold(pid).ok_or_else(io::Error::last_os_error)?;
    if executable(pid).and_then(|path| program(&path)).as_deref() != Some(name) {
        return Err(io::Error::other("No program is in the foreground."));
    }
    let table = snapshot();
    let mut tree = vec![(pid, process)];
    let mut next = 0;
    while let Some((parent, _)) = tree.get(next) {
        let parent = *parent;
        next += 1;
        for child in children(&table, parent) {
            // The number can belong to another program since the list was made.
            if !tree.iter().any(|(pid, _)| *pid == child.pid)
                && let Some(process) = hold(child.pid)
                && basic(&process)
                    .is_some_and(|info| info.InheritedFromUniqueProcessId as u32 == parent)
            {
                tree.push((child.pid, process));
            }
        }
    }
    let mut result = Ok(());
    for (at, (_, process)) in tree.iter().enumerate() {
        // SAFETY: the handle is open.
        let ended = unsafe { TerminateProcess(process.as_raw_handle(), 1) };
        // The program itself comes first. What it started can end before this.
        if ended == 0 && at == 0 {
            result = Err(io::Error::last_os_error());
        }
    }
    result
}

/// When a process started, or None after its end.
fn started(process: &OwnedHandle) -> Option<u64> {
    let mut times = [FILETIME::default(); 4];
    let [start, exit, kernel, user] = &mut times;
    // SAFETY: the system fills in four records.
    let result = unsafe { GetProcessTimes(process.as_raw_handle(), start, exit, kernel, user) };
    let number =
        |time: &FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    (result != 0 && number(&times[1]) == 0).then(|| number(&times[0]))
}

fn start_time(pid: u32) -> Option<u64> {
    started(&open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?)
}

/// Fill in a buffer of 8-byte words.
fn query(process: &OwnedHandle, class: PROCESSINFOCLASS, data: &mut [u64]) -> bool {
    let mut size = 0;
    // SAFETY: the system writes at most the given size.
    unsafe {
        NtQueryInformationProcess(
            process.as_raw_handle(),
            class,
            data.as_mut_ptr().cast(),
            size_of_val(data) as u32,
            &mut size,
        ) >= 0
    }
}

fn basic(process: &OwnedHandle) -> Option<PROCESS_BASIC_INFORMATION> {
    const WORDS: usize = size_of::<PROCESS_BASIC_INFORMATION>() / size_of::<u64>();
    let mut data = [0u64; WORDS];
    // SAFETY: this class fills in exactly this record.
    query(process, ProcessBasicInformation, &mut data)
        .then(|| unsafe { data.as_ptr().cast::<PROCESS_BASIC_INFORMATION>().read() })
}

/// The memory where a process keeps its folder and variables.
struct Parameters {
    process: OwnedHandle,
    address: usize,
}

impl Parameters {
    // Offsets of 64-bit Windows. They have not changed since its first version
    // and are the same on both processors.
    const IN_PEB: usize = 0x20;
    const DIRECTORY: usize = 0x38;
    const ENVIRONMENT: usize = 0x80;
    const ENVIRONMENT_SIZE: usize = 0x3f0;
    /// In the record around them.
    const SUBSYSTEM: usize = 0x128;

    /// The record that leads to them.
    fn peb(pid: u32) -> Option<Self> {
        let process = open(pid, PROCESS_QUERY_INFORMATION | PROCESS_VM_READ)?;
        started(&process)?;
        let address = basic(&process)?.PebBaseAddress as usize;
        Some(Self { process, address })
    }

    fn open(pid: u32) -> Option<Self> {
        let mut parameters = Self::peb(pid)?;
        parameters.address = parameters.word(Self::IN_PEB)?;
        Some(parameters)
    }

    fn read<T: Copy + Default>(&self, address: usize, len: usize) -> Option<Vec<T>> {
        let mut data = vec![T::default(); len];
        let mut size = 0;
        // SAFETY: the system writes at most the given size. Callers only use
        // integers, for which every value is valid.
        let result = unsafe {
            ReadProcessMemory(
                self.process.as_raw_handle(),
                address as *const c_void,
                data.as_mut_ptr().cast(),
                size_of_val(&data[..]),
                &mut size,
            )
        };
        (result != 0 && address != 0 && size == size_of_val(&data[..])).then_some(data)
    }

    fn word(&self, offset: usize) -> Option<usize> {
        self.read(self.address + offset, 1).map(|word| word[0])
    }
}

/// The folder a program has changed to. PowerShell needs our prompt for this,
/// because it does not tell the system.
pub fn directory(pid: u32) -> Option<PathBuf> {
    let parameters = Parameters::open(pid)?;
    let len = parameters.word(Parameters::DIRECTORY)? & 0xffff;
    let text = parameters.word(Parameters::DIRECTORY + 8)?;
    let path = parameters.read::<u16>(text, len / 2)?;
    let mut path = &path[..];
    // Only the root of a drive needs its last separator.
    while path.len() > 3 && path.last() == Some(&u16::from(b'\\')) {
        path = &path[..path.len() - 1];
    }
    let path = PathBuf::from(OsString::from_wide(path));
    (!path.as_os_str().is_empty()).then_some(path)
}

pub fn executable(pid: u32) -> Option<PathBuf> {
    let process = open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    started(&process)?;
    let mut path = vec![0u16; 32768];
    let mut len = path.len() as u32;
    // SAFETY: the system writes at most len characters.
    let result = unsafe {
        QueryFullProcessImageNameW(process.as_raw_handle(), 0, path.as_mut_ptr(), &mut len)
    };
    (result != 0).then(|| OsString::from_wide(&path[..len as usize]).into())
}

/// Every argument including the program name.
pub fn arguments(pid: u32) -> Option<Vec<Vec<u8>>> {
    let process = open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    // A command line has at most 32767 characters.
    let mut data = vec![0u64; 8200];
    if !query(&process, ProcessCommandLineInformation, &mut data) {
        return None;
    }
    // SAFETY: the record points to its text in the same buffer. The system
    // splits the text into an array that we free.
    unsafe {
        let line = data.as_ptr().cast::<UNICODE_STRING>().read();
        let mut line =
            std::slice::from_raw_parts(line.Buffer, usize::from(line.Length) / 2).to_vec();
        if line.is_empty() {
            return None;
        }
        line.push(0);
        let mut count = 0;
        let list = CommandLineToArgvW(line.as_ptr(), &mut count);
        if list.is_null() {
            return None;
        }
        let args = (0..count as usize)
            .map(|i| {
                let arg = *list.add(i);
                let len = (0..).take_while(|&i| *arg.add(i) != 0).count();
                String::from_utf16_lossy(std::slice::from_raw_parts(arg, len)).into_bytes()
            })
            .collect();
        LocalFree(list.cast());
        Some(args)
    }
}

/// A variable that the process started with. It can hide or change it later.
pub fn variable(pid: u32, name: &str) -> Option<String> {
    let parameters = Parameters::open(pid)?;
    let size = parameters.word(Parameters::ENVIRONMENT_SIZE)?.min(1 << 20);
    let text = parameters.word(Parameters::ENVIRONMENT)?;
    let block = String::from_utf16_lossy(&parameters.read::<u16>(text, size / 2)?);
    super::find_variable(block.split('\0').map(str::as_bytes), name)
}

/// The account of a process in a buffer that also holds its SID.
fn account(process: HANDLE) -> Option<[u64; 16]> {
    let mut token = null_mut();
    let mut data = [0u64; 16];
    let mut size = 0;
    // SAFETY: the new handle is ours. The system writes at most the given size.
    unsafe {
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let token = OwnedHandle::from_raw_handle(token);
        (GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            data.as_mut_ptr().cast(),
            size_of_val(&data) as u32,
            &mut size,
        ) != 0)
            .then_some(data)
    }
}

fn is_own(process: &OwnedHandle) -> bool {
    // SAFETY: the pseudohandle is always valid. The system writes the SID
    // directly behind the record.
    unsafe {
        let (Some(own), Some(other)) = (
            account(GetCurrentProcess()),
            account(process.as_raw_handle()),
        ) else {
            return false;
        };
        let sid = |data: &[u64; 16]| {
            data.as_ptr()
                .cast::<u8>()
                .add(size_of::<TOKEN_USER>())
                .cast_mut()
                .cast::<c_void>()
        };
        EqualSid(sid(&own), sid(&other)) != 0
    }
}

/// Only for a running process of this user.
pub fn identity(pid: u32) -> Option<Identity> {
    let process = open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let start = started(&process)?;
    if !is_own(&process) {
        return None;
    }
    let parent = basic(&process)?.InheritedFromUniqueProcessId as u32;
    // The number of a parent that has ended can belong to a later process.
    let alive = start_time(parent).is_some_and(|time| time <= start);
    Some(Identity {
        pid,
        parent: if alive { parent } else { 0 },
        start,
    })
}

/// Every program in a console of ours belongs to this user.
pub fn any_identity(pid: u32) -> Option<Identity> {
    identity(pid)
}

/// The console programs that this one started and that still run.
pub fn started_by(pid: u32) -> Option<Vec<u32>> {
    let table = snapshot();
    Some(
        children(&table, pid)
            .iter()
            .map(|entry| entry.pid)
            .collect(),
    )
}

type Table = Arc<Vec<Entry>>;

static TABLE: Mutex<Option<(Instant, Table)>> = Mutex::new(None);

/// The next look at the foreground must not use what `table` kept.
pub fn look_again() {
    *TABLE.lock().unwrap() = None;
}

/// Keep the processes of this moment for a minute.
#[cfg(test)]
pub fn keep_list() {
    let later = Instant::now() + Duration::from_secs(60);
    *TABLE.lock().unwrap() = Some((later, Arc::new(snapshot())));
}

/// All processes. An overview asks for every terminal in a row, so keep the
/// answer for that long. A check before input must not get an old one.
fn table() -> Table {
    let mut saved = TABLE.lock().unwrap();
    if let Some((time, table)) = &*saved
        && time.elapsed() < Duration::from_millis(10)
    {
        return table.clone();
    }
    let table = Arc::new(snapshot());
    *saved = Some((Instant::now(), table.clone()));
    table
}

const SHELLS: &[&str] = &[
    "cmd",
    "powershell",
    "pwsh",
    "bash",
    "sh",
    "zsh",
    "fish",
    "dash",
    "nu",
];

fn stem(name: &str) -> &str {
    name.strip_suffix(".exe").unwrap_or(name)
}

/// The subsystem in the header of a program, which Windows keeps in its memory.
/// Its file can be on a network drive that does not answer.
fn subsystem(pid: u32) -> Option<u32> {
    let peb = Parameters::peb(pid)?;
    Some(peb.read(peb.address + Parameters::SUBSYSTEM, 1)?[0])
}

/// Whether a program has windows instead of a console. One with more rights,
/// which does not let us look, cannot share the console of our shell either.
fn has_windows(pid: u32) -> bool {
    const CONSOLE: u32 = 3;
    subsystem(pid) != Some(CONSOLE)
}

/// Console programs that a process started, the latest one last.
fn children(table: &[Entry], pid: u32) -> Vec<&Entry> {
    let Some(start) = start_time(pid) else {
        return Vec::new();
    };
    let mut children: Vec<_> = table
        .iter()
        .filter(|entry| entry.parent == pid && entry.pid != pid)
        .filter(|entry| !matches!(entry.name.as_str(), "conhost.exe" | "openconsole.exe"))
        // A later process can have the number of the parent.
        .filter_map(|entry| Some((start_time(entry.pid).filter(|time| *time >= start)?, entry)))
        .filter(|(_, entry)| !has_windows(entry.pid))
        .collect();
    children.sort_by_key(|(time, _)| *time);
    children.into_iter().map(|(_, entry)| entry).collect()
}

/// Whether a program only waits for the one it started. In Chat over ACP our
/// helper is the program of the terminal: it takes the messages, and the agent
/// has no terminal. With OpenCode the helper leaves the terminal to its TUI.
fn passes_on(name: &str, arguments: impl FnOnce() -> Option<Vec<Vec<u8>>>) -> bool {
    if name == "gladterm-acp" {
        return arguments().is_none_or(|args| args.get(1).is_some_and(|arg| arg == b"--opencode"));
    }
    SHELLS.contains(&name) || name.starts_with("gladterm")
}

/// Windows has no foreground process groups. Shells and our launchers wait for
/// the latest program they started, so follow those.
pub fn foreground(leader: u32) -> Option<u32> {
    let table = table();
    let mut current = table.iter().find(|entry| entry.pid == leader)?;
    // A cycle cannot exist, but numbers can be reused.
    for _ in 0..64 {
        if !passes_on(stem(&current.name), || arguments(current.pid)) {
            break;
        }
        let Some(next) = children(&table, current.pid).pop() else {
            break;
        };
        current = next;
    }
    Some(current.pid)
}

/// The program of a session by its first process. See `session_program`. It can
/// also be behind the program with which Git for Windows starts its Bash.
pub fn of_session(first: u32) -> u32 {
    let table = table();
    let name = |pid| {
        let entry = table.iter().find(|entry| entry.pid == pid)?;
        Some(stem(&entry.name).to_owned())
    };
    let started = |pid| {
        children(&table, pid)
            .iter()
            .map(|entry| entry.pid)
            .collect()
    };
    let program = gladterm_control::session_program(first, name, started);
    let wrapper = name(program).is_some_and(|name| name == "bash")
        && executable(program).is_some_and(|path| {
            path.ends_with("bin\\bash.exe") && !path.ends_with("usr\\bin\\bash.exe")
        });
    let bash = || Some(children(&table, program).first()?.pid);
    wrapper.then(bash).flatten().unwrap_or(program)
}

/// Whether one process is another one or was started below it.
pub fn descends(pid: u32, ancestor: u32) -> bool {
    let mut next = identity(pid);
    for _ in 0..256 {
        let Some(process) = next else { return false };
        if process.pid == ancestor {
            return true;
        }
        next = identity(process.parent);
    }
    false
}

/// Only skip the warning for an interactive shell without other programs.
pub fn is_idle_shell(_: u32, pid: u32, program: &str) -> bool {
    is_interactive_shell(pid, program) && children(&snapshot(), pid).is_empty()
}

/// Whether this shell waits for the next command after the one that runs.
pub fn stays_after_commands(pid: u32, program: &str) -> bool {
    let keeps = |args: Vec<Vec<u8>>| {
        let mut options = args.iter().map(|arg| arg.to_ascii_lowercase());
        options
            .find(|arg| arg.starts_with(b"/c") || arg.starts_with(b"/k"))
            .is_some_and(|arg| arg.starts_with(b"/k"))
    };
    is_interactive_shell(pid, program) || program == "cmd" && arguments(pid).is_some_and(keeps)
}

/// Whether PowerShell got something to run before its first prompt.
pub fn began_with_command(pid: u32) -> bool {
    arguments(pid).is_some_and(|args| stays_open(&args))
}

/// Without a command nobody needs this option.
fn stays_open(args: &[Vec<u8>]) -> bool {
    args.iter().any(|arg| arg.eq_ignore_ascii_case(b"-noexit"))
}

/// Whether this is a shell without a script or a command to run.
pub fn is_interactive_shell(pid: u32, program: &str) -> bool {
    if !SHELLS.contains(&program) {
        return false;
    }
    let Some(args) = arguments(pid) else {
        return false;
    };
    let args: Vec<_> = args[1..]
        .iter()
        .map(|arg| String::from_utf8_lossy(arg).to_lowercase())
        .collect();
    let has = |option: &str| args.iter().any(|arg| arg == option);
    match program {
        "cmd" => !args
            .iter()
            .any(|arg| arg.starts_with("/c") || arg.starts_with("/k")),
        "powershell" | "pwsh" => args.is_empty() || args == ["-nologo"] || has("-noexit"),
        _ => args
            .iter()
            .all(|arg| matches!(arg.as_str(), "-i" | "-l" | "--login")),
    }
}

/// The name of a program by its file, without the extension of programs.
pub fn program(executable: &Path) -> Option<String> {
    Some(stem(&executable.file_name()?.to_str()?.to_lowercase()).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    #[test]
    fn a_shell_that_stays_after_its_first_command_is_known() {
        let args = |line: &str| -> Vec<_> { line.split(' ').map(|arg| arg.into()).collect() };
        assert!(stays_open(&args("pwsh -NoExit -Command Start-Sleep 600")));
        assert!(!stays_open(&args("pwsh -NoLogo")));
    }

    #[test]
    fn the_helper_of_an_acp_agent_stays_in_front() {
        let helper = |args: &[&str]| {
            let args = args.iter().map(|arg| arg.as_bytes().to_vec()).collect();
            passes_on("gladterm-acp", || Some(args))
        };
        assert!(!helper(&["gladterm-acp.exe", r"C:\project", "kimi", "acp"]));
        assert!(!helper(&[
            "gladterm-acp.exe",
            "--resume",
            "1",
            r"C:\project",
            "kimi"
        ]));
        assert!(helper(&[
            "gladterm-acp.exe",
            "--opencode",
            r"C:\project",
            "opencode"
        ]));
        let others = |name| passes_on(name, || unreachable!());
        assert!(others("cmd") && others("gladterm") && others("gladterm-claude"));
        assert!(!others("node"));
    }

    #[test]
    fn reads_another_process_until_its_end() {
        let dir = tempfile::tempdir().unwrap();
        let mut child = Command::new("cmd.exe")
            .args(["/d", "/k", "rem", "a b"])
            .env("GLADTERM_LAST", "声音")
            .current_dir(dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        // The program loader needs a moment.
        let end = Instant::now() + Duration::from_secs(10);
        // It can also change what was just read, so each value is kept.
        let (place, args) = loop {
            if let (Some(place), Some(args)) = (directory(pid), arguments(pid)) {
                break (place, args);
            }
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(50));
        };
        let place = place.canonicalize().unwrap();
        assert_eq!(place, dir.path().canonicalize().unwrap());
        assert_eq!(program(&executable(pid).unwrap()).unwrap(), "cmd");
        assert_eq!(args[1..], [&b"/d"[..], b"/k", b"rem", b"a b"]);
        assert_eq!(variable(pid, "GLADTERM_LAST").unwrap(), "声音");
        let own = std::process::id();
        assert_eq!(identity(pid).unwrap().parent, own);
        assert_eq!(subsystem(pid), Some(3));
        assert!(descends(pid, own) && !descends(own, pid));
        // Another test keeps an old list for a while.
        look_again();
        assert_eq!(foreground(pid), Some(pid));
        assert!(!is_idle_shell(pid, pid, "cmd"));
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(identity(pid), None);
        assert_eq!(directory(pid), None);
        assert_eq!(executable(pid), None);
    }
}
