//! Child ownership and process details from the Windows API. Command lines and
//! folders of other programs come from their process environment block, which
//! has kept its layout since Windows Vista.
use anyhow::Context as _;
use std::{
    ffi::OsString,
    fs,
    io::{self, Read as _, Seek as _, Write as _},
    os::windows::{
        ffi::OsStringExt,
        io::{AsRawHandle, IntoRawHandle},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::OnceLock,
    time::SystemTime,
};
use windows::{
    Wdk::System::Threading::{
        NtQueryInformationProcess, ProcessBasicInformation, ProcessCommandLineInformation,
    },
    Win32::{
        Foundation::{ERROR_INVALID_PARAMETER, FILETIME, HANDLE, HLOCAL, LocalFree, STILL_ACTIVE},
        Storage::FileSystem::{FILE_TYPE_DISK, FILE_TYPE_PIPE, GetFileType},
        System::{
            Console::{
                ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, SetStdHandle,
            },
            Diagnostics::{
                Debug::ReadProcessMemory,
                ToolHelp::{
                    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                    TH32CS_SNAPPROCESS,
                },
            },
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_JOB_MEMORY,
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                JobObjectExtendedLimitInformation, SetInformationJobObject,
            },
            ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
            Threading::*,
        },
        UI::Shell::CommandLineToArgvW,
    },
    core::{Owned, PCWSTR},
};

/// A preview tool opens the checked file by its path instead of this.
pub const STDIN: &str = "<stdin>";

/// Never show a console for a helper. `adopt` ends it with this process.
pub fn kill_with_parent(cmd: &mut Command) {
    cmd.creation_flags(CREATE_NO_WINDOW.0);
}

/// The same for a long helper that leaves the processor to others.
pub fn in_background(cmd: &mut Command) {
    cmd.creation_flags((CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS).0);
}

/// Closing it ends all processes in it.
pub struct Job(Owned<HANDLE>);
// SAFETY: every thread can use a job.
unsafe impl Send for Job {}
// SAFETY: every thread can use a job.
unsafe impl Sync for Job {}

/// Commands such as `--plugins` print to the terminal that started them.
pub fn use_console() -> bool {
    let command = std::env::args()
        .nth(1)
        .is_some_and(|arg| arg.starts_with("--"));
    if command {
        // Pipes already work, and without a console nobody reads the text.
        // SAFETY: the call takes only this constant.
        let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
    command
}

/// Nobody sees what a program with windows prints. Write errors, panics and the
/// warnings of GPUI to a file, unless a script reads them.
pub fn keep_log() {
    // SAFETY: the calls take only constants and a handle of this process.
    let read = unsafe {
        GetStdHandle(STD_ERROR_HANDLE)
            .is_ok_and(|handle| matches!(GetFileType(handle), FILE_TYPE_DISK | FILE_TYPE_PIPE))
    };
    if !read {
        let Ok(file) = log_file() else { return };
        // SAFETY: the file stays open until this process ends.
        let _ = unsafe { SetStdHandle(STD_ERROR_HANDLE, HANDLE(file.into_raw_handle())) };
        // The message of a panic can quote what a terminal or a file contains.
        std::panic::set_hook(Box::new(|panic| {
            if let Some(place) = panic.location() {
                eprintln!("Panic at {place}");
            }
        }));
    }
    if log::set_logger(&Warnings).is_ok() {
        log::set_max_level(log::LevelFilter::Warn);
    }
}

fn log_file() -> io::Result<fs::File> {
    let dir = gladterm_control::runtime_dir()?;
    gladterm_control::private_dir(&dir)?;
    let path = dir.join("desktop.log");
    // Several windows can write to it. Only an old, long one starts again.
    if path.metadata().is_ok_and(|info| info.len() > 1 << 20) {
        let _ = fs::remove_file(&path);
    }
    let mut file = fs::File::options().append(true).create(true).open(path)?;
    let time = jiff::Zoned::now().strftime("%F %T");
    writeln!(file, "{time} GladTerm {}", env!("CARGO_PKG_VERSION"))?;
    Ok(file)
}

struct Warnings;

impl log::Log for Warnings {
    fn enabled(&self, record: &log::Metadata) -> bool {
        record.level() <= log::Level::Warn
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            eprintln!("{} {}: {}", record.level(), record.target(), record.args());
        }
    }

    fn flush(&self) {}
}

/// Let the program next to this one start the service and open the window.
pub fn start_service() -> anyhow::Result<()> {
    let program = std::env::current_exe()?.with_file_name("gladterm.exe");
    let mut cmd = Command::new(&program);
    gladterm_control::without_console(&mut cmd);
    // The service and the window can keep a pipe open.
    let mut errors = tempfile::tempfile()?;
    let status = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(errors.try_clone()?)
        .status()
        .with_context(|| program.display().to_string())?;
    let mut text = String::new();
    errors.rewind()?;
    errors.read_to_string(&mut text)?;
    anyhow::ensure!(status.success(), "{}", text.trim());
    Ok(())
}

impl Job {
    /// Its processes may use this much memory together.
    pub fn new(memory: Option<u64>) -> Option<Self> {
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if let Some(memory) = memory {
            limits.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_JOB_MEMORY;
            limits.JobMemoryLimit = memory as usize;
        }
        // SAFETY: the structure belongs to this information class.
        unsafe {
            let job = Owned::new(CreateJobObjectW(None, PCWSTR::null()).ok()?);
            SetInformationJobObject(
                *job,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            )
            .ok()?;
            Some(Self(job))
        }
    }

    pub fn add(&self, child: &Child) -> io::Result<()> {
        // SAFETY: both handles are open.
        let added = unsafe { AssignProcessToJobObject(*self.0, HANDLE(child.as_raw_handle())) };
        // A helper that already ended needs no owner.
        match added {
            Err(_) if !Processes::running(child.id()) => Ok(()),
            result => Ok(result?),
        }
    }
}

/// The system closes the job with this process and ends all helpers in it.
pub fn adopt(child: &Child) -> io::Result<()> {
    static JOB: OnceLock<Option<Job>> = OnceLock::new();
    let job = JOB.get_or_init(|| Job::new(None));
    job.as_ref().ok_or(io::ErrorKind::Unsupported)?.add(child)
}

/// Check exceeds_memory instead.
pub fn limit_memory(_: &mut Command, _: u64) {}

pub fn exceeds_memory(pid: u32, bytes: u64) -> bool {
    let Ok(process) = open(pid, PROCESS_QUERY_LIMITED_INFORMATION) else {
        return false;
    };
    let mut usage = PROCESS_MEMORY_COUNTERS::default();
    // SAFETY: the call knows the size of the structure.
    unsafe {
        K32GetProcessMemoryInfo(*process, &mut usage, size_of_val(&usage) as u32).as_bool()
            && usage.PagefileUsage as u64 > bytes
    }
}

/// Let the index work in the background, also on the disk.
pub fn lower_priority() {
    // SAFETY: this handle always means the current thread.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
    }
}

fn open(pid: u32, rights: PROCESS_ACCESS_RIGHTS) -> io::Result<Owned<HANDLE>> {
    // SAFETY: the new handle belongs to the result.
    unsafe {
        OpenProcess(rights, false, pid)
            .map(|process| Owned::new(process))
            // Keep the plain number of the error, which `exists` compares.
            .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xffff))
    }
}

fn inspect(pid: u32) -> io::Result<Owned<HANDLE>> {
    open(pid, PROCESS_QUERY_INFORMATION | PROCESS_VM_READ)
}

/// Copy memory of another process.
fn copy(process: HANDLE, address: usize, bytes: usize) -> io::Result<Vec<u8>> {
    let mut data = vec![0; bytes];
    let mut read = 0;
    // SAFETY: the system checks the address in the other process.
    unsafe {
        ReadProcessMemory(
            process,
            address as *const _,
            data.as_mut_ptr().cast(),
            bytes,
            Some(&mut read),
        )
    }?;
    data.truncate(read);
    Ok(data)
}

fn number(data: &[u8], at: usize) -> io::Result<usize> {
    data.get(at..at + 8)
        .and_then(|bytes| Some(u64::from_le_bytes(bytes.try_into().ok()?) as usize))
        .ok_or(io::ErrorKind::InvalidData.into())
}

fn text(data: &[u8]) -> OsString {
    let units: Vec<_> = data
        .as_chunks()
        .0
        .iter()
        .map(|unit| u16::from_le_bytes(*unit))
        .collect();
    OsString::from_wide(&units)
}

/// RTL_USER_PROCESS_PARAMETERS of a 64-bit process.
fn parameters(process: HANDLE) -> io::Result<Vec<u8>> {
    let mut basic = PROCESS_BASIC_INFORMATION::default();
    // SAFETY: this class fills in the structure.
    unsafe {
        NtQueryInformationProcess(
            process,
            ProcessBasicInformation,
            (&raw mut basic).cast(),
            size_of_val(&basic) as u32,
            &mut 0,
        )
    }
    .ok()?;
    let block = copy(process, basic.PebBaseAddress as usize, 0x28)?;
    copy(process, number(&block, 0x20)?, 0x3f8)
}

pub fn working_directory(pid: u32) -> io::Result<PathBuf> {
    let process = inspect(pid)?;
    let parameters = parameters(*process)?;
    // UNICODE_STRING CurrentDirectory.DosPath
    let bytes = number(&parameters, 0x38)? & 0xffff;
    let path = PathBuf::from(text(&copy(*process, number(&parameters, 0x40)?, bytes)?));
    if path.as_os_str().is_empty() {
        return Err(io::ErrorKind::NotFound.into());
    }
    // The system adds a separator at the end.
    Ok(path.components().collect())
}

fn command_line(pid: u32) -> io::Result<Vec<u16>> {
    let process = open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    // A UNICODE_STRING and then its text. It needs an alignment of 8 bytes.
    let mut data = vec![0u64; 9 * 1024];
    // SAFETY: the call knows the size of the buffer.
    unsafe {
        NtQueryInformationProcess(
            *process,
            ProcessCommandLineInformation,
            data.as_mut_ptr().cast(),
            (data.len() * 8) as u32,
            &mut 0,
        )
    }
    .ok()?;
    let units = (data[0] & 0xffff) as usize / 2;
    // SAFETY: the text follows the structure in the same buffer.
    let text = unsafe { std::slice::from_raw_parts(data.as_ptr().add(2).cast::<u16>(), units) };
    Ok(text.to_vec())
}

fn split(mut line: Vec<u16>) -> io::Result<Vec<Vec<u8>>> {
    if line.is_empty() {
        return Ok(Vec::new());
    }
    line.push(0);
    let mut count = 0;
    // SAFETY: the line ends with zero. The call returns as many texts as it
    // counts in one block, which is freed after the copy.
    unsafe {
        let words = CommandLineToArgvW(PCWSTR(line.as_ptr()), &mut count);
        if words.is_null() {
            return Err(io::Error::last_os_error());
        }
        let copy = (0..count as usize)
            .map(|i| {
                let word = OsString::from_wide((*words.add(i)).as_wide());
                word.to_string_lossy().into_owned().into_bytes()
            })
            .collect();
        LocalFree(Some(HLOCAL(words.cast())));
        Ok(copy)
    }
}

/// Every argument including the program name.
pub fn arguments(pid: u32) -> Option<Vec<Vec<u8>>> {
    split(command_line(pid).ok()?).ok()
}

fn environment(pid: u32) -> io::Result<Vec<u8>> {
    let process = inspect(pid)?;
    let parameters = parameters(*process)?;
    let bytes = number(&parameters, 0x3f0)?.min(1 << 20);
    let block = text(&copy(*process, number(&parameters, 0x80)?, bytes)?);
    Ok(block.to_string_lossy().into_owned().into_bytes())
}

/// Whether the program started with this NAME=value entry.
pub fn has_environment(pid: u32, entry: &[u8]) -> bool {
    environment(pid).is_ok_and(|all| all.split(|b| *b == 0).any(|found| found == entry))
}

fn ticks(time: FILETIME) -> u64 {
    u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
}

/// The start in intervals of 100 ns since 1601.
fn started(pid: u32) -> io::Result<u64> {
    let process = open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let mut start = FILETIME::default();
    let mut other = [FILETIME::default(); 3];
    let [exit, kernel, user] = &mut other;
    // SAFETY: the call fills in the four times.
    unsafe { GetProcessTimes(*process, &mut start, exit, kernel, user) }?;
    Ok(ticks(start))
}

const TO_1970: u64 = 116_444_736_000_000_000;
/// From the year 1 of .NET to 1601.
const FROM_YEAR_1: u64 = 504_911_232_000_000_000;

/// Whether the process started at the time that Claude Code recorded for it.
/// Accept the usual numbers for a time. Another form proves nothing.
pub fn started_at(pid: u32, recorded: &str) -> bool {
    started(pid).is_ok_and(|start| same_time(start, recorded))
}

fn same_time(start: u64, recorded: &str) -> bool {
    let Ok(number) = recorded.trim().parse::<u64>() else {
        return false;
    };
    let milliseconds = start.saturating_sub(TO_1970) / 10_000;
    number == start
        || number == start + FROM_YEAR_1
        || number == milliseconds
        || number == milliseconds / 1000
}

/// The running programs, for a search that must not miss one.
pub struct Processes(io::Result<Vec<Entry>>);

struct Entry {
    pid: u32,
    parent: u32,
    name: String,
}

/// Programs that agents run in. One of them that hides its details, for
/// example because an administrator runs it, could show any conversation.
const AGENTS: &[&str] = &[
    "claude",
    "codex",
    "opencode",
    "node",
    "bun",
    "deno",
    "python",
    "gladterm-acp",
    "gladterm-codex",
];

impl Processes {
    pub fn new() -> Self {
        Self(Self::read())
    }

    fn read() -> io::Result<Vec<Entry>> {
        // SAFETY: the snapshot belongs to this function, and the entry has the
        // size that the calls expect.
        unsafe {
            let snapshot = Owned::new(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?);
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut found = Vec::new();
            let mut next = Process32FirstW(*snapshot, &mut entry);
            while next.is_ok() {
                let end = entry.szExeFile.iter().position(|c| *c == 0);
                let name = &entry.szExeFile[..end.unwrap_or(entry.szExeFile.len())];
                found.push(Entry {
                    pid: entry.th32ProcessID,
                    parent: entry.th32ParentProcessID,
                    name: program_name(&String::from_utf16_lossy(name)),
                });
                next = Process32NextW(*snapshot, &mut entry);
            }
            Ok(found)
        }
    }

    fn entry(&self, pid: u32) -> io::Result<&Entry> {
        let all = self.0.as_ref().map_err(|e| io::Error::from(e.kind()))?;
        all.iter()
            .find(|entry| entry.pid == pid)
            .ok_or(io::ErrorKind::NotFound.into())
    }

    fn running(pid: u32) -> bool {
        let Ok(process) = open(pid, PROCESS_QUERY_LIMITED_INFORMATION) else {
            return false;
        };
        let mut code = 0;
        // SAFETY: the handle is open.
        unsafe { GetExitCodeProcess(*process, &mut code) }.is_ok() && code == STILL_ACTIVE.0 as u32
    }

    /// Those that can be listed, and whether that is all.
    pub fn list(&self) -> io::Result<(Vec<u32>, bool)> {
        let all = self.0.as_ref().map_err(|e| io::Error::from(e.kind()))?;
        Ok((all.iter().map(|entry| entry.pid).collect(), true))
    }

    /// Only processes of this user can be inspected.
    pub fn own(&self, pid: u32) -> bool {
        inspect(pid).is_ok()
            || self
                .entry(pid)
                .is_ok_and(|entry| AGENTS.iter().any(|name| entry.name.starts_with(name)))
    }

    pub fn exists(&self, pid: u32) -> bool {
        match open(pid, PROCESS_QUERY_LIMITED_INFORMATION) {
            Ok(_) => Self::running(pid),
            Err(e) => e.raw_os_error() != Some(ERROR_INVALID_PARAMETER.0 as i32),
        }
    }

    /// The file name of the program without its ending.
    pub fn name(&self, pid: u32) -> io::Result<String> {
        Ok(self.entry(pid)?.name.clone())
    }

    /// Claude Code can also run behind an interpreter.
    pub fn is_claude(&self, pid: u32) -> io::Result<bool> {
        if self.name(pid)? == "claude" {
            return Ok(true);
        }
        let words = split(command_line(pid)?)?;
        Ok(words
            .iter()
            .filter(|word| !word.starts_with(b"-"))
            .take(2)
            .any(|word| {
                let word = String::from_utf8_lossy(word).to_ascii_lowercase();
                program_name(&word) == "claude" || word.contains("claude-code")
            }))
    }

    /// Each argument with a zero byte.
    pub fn command(&self, pid: u32) -> io::Result<Vec<u8>> {
        let mut all = Vec::new();
        for word in split(command_line(pid)?)? {
            all.extend(word);
            all.push(0);
        }
        Ok(all)
    }

    pub fn environment(&self, pid: u32) -> io::Result<Vec<u8>> {
        environment(pid)
    }

    pub fn folder(&self, pid: u32) -> io::Result<PathBuf> {
        working_directory(pid)
    }

    pub fn parent(&self, pid: u32) -> io::Result<u32> {
        Ok(self.entry(pid)?.parent)
    }

    /// Seconds since the process started. After the clock went back, nobody
    /// knows, so call it old.
    pub fn age(&self, pid: u32) -> io::Result<f64> {
        let start = std::time::Duration::from_nanos(started(pid)?.saturating_sub(TO_1970) * 100);
        let age = (SystemTime::UNIX_EPOCH + start).elapsed();
        Ok(age.map_or(f64::INFINITY, |age| age.as_secs_f64()))
    }

    /// The system tells the open files of another program only through calls
    /// that can hang. The caller then asks the user.
    pub fn files(&self, _: u32) -> io::Result<Vec<PathBuf>> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

fn program_name(path: &str) -> String {
    let name = Path::new(path).file_name().unwrap_or_default();
    let name = name.to_string_lossy().to_lowercase();
    name.strip_suffix(".exe").unwrap_or(&name).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Stdio;

    #[test]
    fn a_child_tells_its_arguments_folder_and_environment() {
        let dir = super::super::super::files::tempdir().unwrap();
        let mut cmd = Command::new("cmd");
        cmd.args(["/d", "/k", "rem", "a b", "中文"])
            .current_dir(dir.path())
            .env("GLADTERM_TEST", "yes")
            .stdin(Stdio::piped())
            .stdout(Stdio::null());
        kill_with_parent(&mut cmd);
        let mut child = cmd.spawn().unwrap();
        adopt(&child).unwrap();
        let pid = child.id();
        // The parameters exist before the first instruction runs.
        let all = Processes::new();
        let words = arguments(pid).unwrap();
        assert_eq!(
            words[1..],
            [&b"/d"[..], b"/k", b"rem", b"a b", "中文".as_bytes()]
        );
        assert_eq!(working_directory(pid).unwrap(), dir.path());
        assert!(has_environment(pid, b"GLADTERM_TEST=yes"));
        assert!(!has_environment(pid, b"GLADTERM_TEST=no"));
        assert_eq!(all.name(pid).unwrap(), "cmd");
        assert_eq!(all.parent(pid).unwrap(), std::process::id());
        assert!(all.own(pid) && all.exists(pid));
        assert!(all.age(pid).unwrap() < 60.);
        assert!(started_at(pid, &started(pid).unwrap().to_string()));
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(!all.exists(pid));
    }

    #[test]
    fn the_start_is_compared_in_the_usual_units() {
        let start = TO_1970 + 17_000_000_001_234_567;
        for text in [
            "133444736001234567",
            "638355968001234567",
            "1700000000123",
            "1700000000",
        ] {
            assert!(same_time(start, text), "{text}");
        }
        for text in ["", "1700000001", "Tue Nov 14 22:13:20 2023"] {
            assert!(!same_time(start, text), "{text}");
        }
    }
}
