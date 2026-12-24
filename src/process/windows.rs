//! Process details from the process table and the memory of a process.
use super::Identity;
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
        Foundation::{
            FILETIME, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, LocalFree, UNICODE_STRING,
        },
        Security::{EqualSid, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser},
        System::{
            Diagnostics::{
                Debug::ReadProcessMemory,
                ToolHelp::{
                    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                    TH32CS_SNAPPROCESS,
                },
            },
            Threading::{
                GetCurrentProcess, GetProcessTimes, OpenProcess, OpenProcessToken,
                PROCESS_BASIC_INFORMATION, PROCESS_QUERY_INFORMATION,
                PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
                PROCESS_VM_READ, QueryFullProcessImageNameW, TerminateProcess,
            },
        },
        UI::{
            Shell::CommandLineToArgvW,
            WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible},
        },
    },
    core::BOOL,
};

/// `collects_lines` is never true here, so nothing reaches this limit.
pub const CANONICAL_LINE: usize = 32 * 1024;

fn open(pid: u32, access: u32) -> Option<OwnedHandle> {
    // SAFETY: a new handle belongs to us.
    unsafe {
        let handle = OpenProcess(access, 0, pid);
        (!handle.is_null()).then(|| OwnedHandle::from_raw_handle(handle))
    }
}

pub fn open_to_wait(pid: u32) -> io::Result<OwnedHandle> {
    open(pid, PROCESS_SYNCHRONIZE).ok_or_else(io::Error::last_os_error)
}

pub fn kill(pid: u32) {
    if let Some(process) = open(pid, PROCESS_TERMINATE) {
        // SAFETY: the handle is open.
        unsafe { TerminateProcess(process.as_raw_handle(), 1) };
    }
}

/// End a program and what it started, but not a program with its own windows.
pub fn kill_tree(pid: u32) {
    let table = snapshot();
    let mut tree = vec![pid];
    let mut next = 0;
    while let Some(parent) = tree.get(next).copied() {
        next += 1;
        for child in children(&table, parent) {
            if !tree.contains(&child.pid) {
                tree.push(child.pid);
            }
        }
    }
    tree.into_iter().for_each(kill);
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

    fn open(pid: u32) -> Option<Self> {
        let process = open(pid, PROCESS_QUERY_INFORMATION | PROCESS_VM_READ)?;
        started(&process)?;
        let peb = basic(&process)?.PebBaseAddress as usize;
        let mut parameters = Self {
            process,
            address: peb,
        };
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

struct Entry {
    pid: u32,
    parent: u32,
    name: String,
}

type Table = Arc<Vec<Entry>>;

/// All processes. An overview asks for every terminal in a row, so keep the
/// answer for that long. A check before input must not get an old one.
fn table() -> Table {
    static TABLE: Mutex<Option<(Instant, Table)>> = Mutex::new(None);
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

fn snapshot() -> Vec<Entry> {
    let mut entries = Vec::new();
    // SAFETY: the new handle is ours. The record tells its size.
    unsafe {
        let handle = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if handle == INVALID_HANDLE_VALUE {
            return entries;
        }
        let handle = OwnedHandle::from_raw_handle(handle);
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(handle.as_raw_handle(), &mut entry);
        while more != 0 {
            let name = &entry.szExeFile;
            let len = name.iter().position(|c| *c == 0).unwrap_or(name.len());
            entries.push(Entry {
                pid: entry.th32ProcessID,
                parent: entry.th32ParentProcessID,
                name: String::from_utf16_lossy(&name[..len]).to_lowercase(),
            });
            more = Process32NextW(handle.as_raw_handle(), &mut entry);
        }
    }
    entries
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

/// Whether a program has windows instead of a console, by the header of its file.
fn has_windows(pid: u32) -> bool {
    let subsystem = || {
        use std::io::{Read, Seek, SeekFrom};
        let mut file = std::fs::File::open(executable(pid)?).ok()?;
        let mut header = [0; 64];
        file.read_exact(&mut header).ok()?;
        let place = u32::from_le_bytes(*header.last_chunk()?);
        file.seek(SeekFrom::Start(u64::from(place) + 24 + 68))
            .ok()?;
        let mut subsystem = [0; 2];
        file.read_exact(&mut subsystem).ok()?;
        Some(u16::from_le_bytes(subsystem))
    };
    subsystem() == Some(2)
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

/// Windows has no foreground process groups. Shells and our launchers wait for
/// the latest program they started, so follow those.
pub fn foreground(leader: u32) -> Option<u32> {
    let table = table();
    let mut current = table.iter().find(|entry| entry.pid == leader)?;
    // A cycle cannot exist, but numbers can be reused.
    for _ in 0..64 {
        let name = stem(&current.name);
        if !SHELLS.contains(&name) && !name.starts_with("gladterm") {
            break;
        }
        let Some(next) = children(&table, current.pid).pop() else {
            break;
        };
        current = next;
    }
    Some(current.pid)
}

/// The shell behind the first program of a terminal: our launcher or the
/// program with which Git for Windows starts its Bash.
pub fn shell(leader: u32) -> u32 {
    let table = table();
    let Some(entry) = table.iter().find(|entry| entry.pid == leader) else {
        return leader;
    };
    let wrapper = match stem(&entry.name) {
        name if name.starts_with("gladterm") => true,
        "bash" => executable(leader).is_some_and(|path| {
            path.ends_with("bin\\bash.exe") && !path.ends_with("usr\\bin\\bash.exe")
        }),
        _ => false,
    };
    let inner = || Some(children(&table, leader).first()?.pid);
    wrapper.then(inner).flatten().unwrap_or(leader)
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

/// Those of the processes that show a window, with what they started.
pub fn with_windows(pids: &[u32]) -> Vec<u32> {
    unsafe extern "system" fn visit(window: HWND, found: LPARAM) -> BOOL {
        let mut pid = 0;
        // SAFETY: the caller passes its vector, which nobody else uses.
        unsafe {
            if IsWindowVisible(window) != 0 {
                GetWindowThreadProcessId(window, &mut pid);
                (&mut *(found as *mut Vec<u32>)).push(pid);
            }
        }
        1
    }
    let mut found: Vec<u32> = Vec::new();
    // SAFETY: the vector lives until the call returns.
    unsafe { EnumWindows(Some(visit), (&raw mut found) as LPARAM) };
    found.retain(|pid| pids.contains(pid));
    let table = snapshot();
    let mut next = 0;
    while let Some(parent) = found.get(next).copied() {
        next += 1;
        for entry in table.iter().filter(|entry| entry.parent == parent) {
            if pids.contains(&entry.pid) && !found.contains(&entry.pid) {
                found.push(entry.pid);
            }
        }
    }
    found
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
        std::thread::sleep(Duration::from_millis(300));
        let place = directory(pid).unwrap().canonicalize().unwrap();
        assert_eq!(place, dir.path().canonicalize().unwrap());
        assert_eq!(program(&executable(pid).unwrap()).unwrap(), "cmd");
        assert_eq!(
            arguments(pid).unwrap()[1..],
            [&b"/d"[..], b"/k", b"rem", b"a b"]
        );
        assert_eq!(variable(pid, "GLADTERM_LAST").unwrap(), "声音");
        let own = std::process::id();
        assert_eq!(identity(pid).unwrap().parent, own);
        assert!(descends(pid, own) && !descends(own, pid));
        assert_eq!(foreground(pid), Some(pid));
        assert!(!is_idle_shell(pid, pid, "cmd"));
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(identity(pid), None);
        assert_eq!(directory(pid), None);
        assert_eq!(executable(pid), None);
    }
}
