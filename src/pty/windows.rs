//! Pseudoconsoles of Windows. A console host translates between the program
//! and two pipes, of which we hold the other ends.
use crate::{
    job::{self, Job},
    process,
    screen::Size,
};
use gladterm_control::{add_folders, batch, find_program, program_in, user_variables};
use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString, c_void},
    fmt,
    io::{self, Write},
    mem::MaybeUninit,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    rc::Rc,
    sync::{LazyLock, Mutex},
    time::Duration,
};
use tokio::{
    io::Interest,
    net::windows::named_pipe::{ClientOptions, NamedPipeClient},
    process::Command,
    sync::oneshot,
};
use windows_sys::{
    Win32::{
        Foundation::{E_OUTOFMEMORY, HANDLE, INVALID_HANDLE_VALUE},
        Storage::FileSystem::{
            FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND, PIPE_ACCESS_OUTBOUND,
        },
        System::{
            Console::{COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, ResizePseudoConsole},
            Pipes::{CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE},
            Threading::{
                CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
                EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE,
                InitializeProcThreadAttributeList, PROC_THREAD_ATTRIBUTE_JOB_LIST,
                PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, PROCESS_INFORMATION,
                RegisterWaitForSingleObject, STARTF_USESTDHANDLES, STARTUPINFOEXW,
                UnregisterWaitEx, UpdateProcThreadAttribute, WT_EXECUTEONLYONCE,
            },
        },
    },
    core::BOOL,
};

/// How long the last output can take after the program has ended. The console
/// host first ends the other programs and draws once more.
pub const DRAIN: Duration = Duration::from_secs(3);

/// ERROR_NO_SYSTEM_RESOURCES as the consoles report it.
const NO_RESOURCES: i32 = 0x800705AA_u32 as i32;

fn check(result: BOOL) -> io::Result<()> {
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn check_result(result: i32) -> io::Result<()> {
    if result < 0 {
        return Err(io::Error::from_raw_os_error(result));
    }
    Ok(())
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn owned(handle: HANDLE) -> io::Result<OwnedHandle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: callers pass a new handle that nothing else owns.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

fn wide(text: impl AsRef<OsStr>) -> io::Result<Vec<u16>> {
    let mut wide: Vec<_> = text.as_ref().encode_wide().collect();
    if wide.contains(&0) {
        return Err(invalid("An argument contains a NUL character."));
    }
    wide.push(0);
    Ok(wide)
}

/// The end for the console host blocks, ours does not. The pipe has a random
/// name and room for one client, which is us.
fn pipe(output: bool) -> io::Result<(NamedPipeClient, OwnedHandle)> {
    let id = u128::from_ne_bytes(gladterm_control::random()?);
    let name = format!(r"\\.\pipe\gladterm-{id:032x}");
    let access = if output {
        PIPE_ACCESS_OUTBOUND
    } else {
        PIPE_ACCESS_INBOUND
    };
    const SIZE: u32 = 64 * 1024;
    let path = wide(&name)?;
    // SAFETY: the name ends with a zero.
    let host = owned(unsafe {
        CreateNamedPipeW(
            path.as_ptr(),
            access | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            SIZE,
            SIZE,
            0,
            null(),
        )
    })?;
    let ours = ClientOptions::new()
        .read(output)
        .write(!output)
        .open(&name)?;
    Ok((ours, host))
}

/// Our end of the terminal.
pub struct Master {
    input: NamedPipeClient,
    output: NamedPipeClient,
    /// None after the end of the program.
    console: Mutex<Option<HPCON>>,
    leader: u32,
}

impl Master {
    fn close_console(&self) {
        if let Some(console) = self.console.lock().unwrap().take() {
            // Older versions of Windows wait here until somebody has read the
            // rest of the output, so never do it on the thread that reads.
            // SAFETY: nobody else can still take this console.
            std::thread::spawn(move || unsafe { ClosePseudoConsole(console) });
        }
    }
}

impl Drop for Master {
    fn drop(&mut self) {
        self.close_console();
    }
}

impl Write for &Master {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.input.try_write(data)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The same interface as `AsyncFd` on Unix.
pub struct Pty(Master);

impl Pty {
    pub fn get_ref(&self) -> &Master {
        &self.0
    }

    pub async fn async_io<R>(
        &self,
        interest: Interest,
        mut io: impl FnMut(&Master) -> io::Result<R>,
    ) -> io::Result<R> {
        loop {
            if interest.is_readable() {
                self.0.output.readable().await?;
            } else {
                self.0.input.writable().await?;
            }
            match io(&self.0) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                result => return result,
            }
        }
    }

    pub fn try_io<R>(
        &self,
        _: Interest,
        io: impl FnOnce(&Master) -> io::Result<R>,
    ) -> io::Result<R> {
        io(&self.0)
    }
}

pub fn read<'a>(pty: &Master, buf: &'a mut [MaybeUninit<u8>]) -> io::Result<&'a mut [u8]> {
    buf.fill(MaybeUninit::new(0));
    // SAFETY: every byte has a value now.
    let buf = unsafe { &mut *(&raw mut *buf as *mut [u8]) };
    let len = pty.output.try_read(buf)?;
    Ok(&mut buf[..len])
}

/// The console host has closed its end.
pub fn ended(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::BrokenPipe
}

/// The program has ended, but the console host waits for others. Without this
/// the output has no end.
pub fn finish(pty: &Pty) {
    pty.0.close_console();
}

fn coordinates(Size(cols, rows): Size) -> COORD {
    // A checked size is far below the limit.
    COORD {
        X: cols as i16,
        Y: rows as i16,
    }
}

pub fn resize(pty: &Master, size: Size) -> io::Result<()> {
    match *pty.console.lock().unwrap() {
        // SAFETY: the lock keeps the console open.
        Some(console) => check_result(unsafe { ResizePseudoConsole(console, coordinates(size)) }),
        None => Ok(()),
    }
}

pub fn foreground(pty: &Master) -> Option<u32> {
    process::foreground(pty.leader)
}

/// The console host has no limit for a line.
pub fn collects_lines(_: &Master) -> io::Result<bool> {
    Ok(false)
}

/// The console host does not tell whether a program turned echo off.
pub fn hides_input(_: &Master) -> bool {
    false
}

/// Waits for the end of a program without a thread of its own.
struct ExitWait {
    process: OwnedHandle,
    wait: HANDLE,
    sender: *mut Option<oneshot::Sender<()>>,
    receiver: Option<oneshot::Receiver<()>>,
}

unsafe extern "system" fn exited(sender: *mut c_void, _: bool) {
    // SAFETY: the system calls this once while the wait is registered. Until
    // then nothing else touches the sender.
    if let Some(sender) = unsafe { (&mut *sender.cast::<Option<oneshot::Sender<()>>>()).take() } {
        let _ = sender.send(());
    }
}

impl ExitWait {
    fn new(process: OwnedHandle) -> io::Result<Self> {
        let (sender, receiver) = oneshot::channel();
        let sender = Box::into_raw(Box::new(Some(sender)));
        let mut wait = null_mut();
        // SAFETY: the process and the sender live until drop ends the wait.
        let result = check(unsafe {
            RegisterWaitForSingleObject(
                &mut wait,
                process.as_raw_handle(),
                Some(exited),
                sender.cast(),
                INFINITE,
                WT_EXECUTEONLYONCE,
            )
        });
        if let Err(e) = result {
            // SAFETY: nobody else knows it.
            drop(unsafe { Box::from_raw(sender) });
            return Err(e);
        }
        Ok(Self {
            process,
            wait,
            sender,
            receiver: Some(receiver),
        })
    }

    async fn exited(&mut self) {
        if let Some(receiver) = &mut self.receiver {
            let _ = receiver.await;
            self.receiver = None;
        }
    }
}

impl Drop for ExitWait {
    fn drop(&mut self) {
        // SAFETY: this waits for a running callback, which never blocks. After
        // that nobody else uses the sender.
        unsafe {
            UnregisterWaitEx(self.wait, INVALID_HANDLE_VALUE);
            drop(Box::from_raw(self.sender));
        }
    }
}

/// Waits for the end of another program.
pub struct Watch(ExitWait);

impl Watch {
    pub fn new(pid: u32) -> io::Result<Self> {
        ExitWait::new(process::open_to_wait(pid)?).map(Self)
    }

    pub async fn exited(&mut self) {
        self.0.exited().await;
    }
}

/// The exit code with the words of Unix, on which the desktop relies.
pub struct ExitStatus(u32);

impl fmt::Display for ExitStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "exit status: {}", self.0 as i32)
    }
}

/// The first program of a terminal. A job collects everything it starts.
pub struct Child {
    pid: u32,
    wait: ExitWait,
    job: Job,
}

impl Child {
    pub fn id(&self) -> Option<u32> {
        Some(self.pid)
    }

    pub async fn wait(&mut self) -> io::Result<ExitStatus> {
        self.wait.exited().await;
        let mut code = 0;
        // SAFETY: the process handle stays open.
        check(unsafe { GetExitCodeProcess(self.wait.process.as_raw_handle(), &mut code) })?;
        Ok(ExitStatus(code))
    }

    pub async fn kill(&mut self) -> io::Result<()> {
        job::kill(self.pid);
        self.wait.exited().await;
        Ok(())
    }
}

/// End what a closed terminal leaves behind.
pub fn end_descendants(child: &Child) {
    child.job.end();
}

/// Options for the start of a process that need memory of their own.
struct Attributes(Vec<usize>);

impl Attributes {
    fn new(count: u32) -> io::Result<Self> {
        let mut size = 0;
        // SAFETY: the first call only tells the size, which the second has.
        unsafe {
            InitializeProcThreadAttributeList(null_mut(), count, 0, &mut size);
            let mut list = vec![0usize; size.div_ceil(size_of::<usize>())];
            check(InitializeProcThreadAttributeList(
                list.as_mut_ptr().cast(),
                count,
                0,
                &mut size,
            ))?;
            Ok(Self(list))
        }
    }

    /// # Safety
    /// The value must have the type of this attribute and outlive the list.
    unsafe fn set(&mut self, attribute: u32, value: *const c_void, size: usize) -> io::Result<()> {
        check(unsafe {
            UpdateProcThreadAttribute(
                self.0.as_mut_ptr().cast(),
                0,
                attribute as usize,
                value,
                size,
                null_mut(),
                null(),
            )
        })
    }
}

impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: `new` initialized the list.
        unsafe { DeleteProcThreadAttributeList(self.0.as_mut_ptr().cast()) };
    }
}

/// Quote one argument as the C runtime of the program expects it.
fn quote(line: &mut OsString, arg: &OsStr) {
    let bare = !arg.is_empty()
        && !arg
            .encode_wide()
            .any(|c| u8::try_from(c).is_ok_and(|c| b" \t\n\x0b\"".contains(&c)));
    if bare {
        line.push(arg);
        return;
    }
    line.push("\"");
    let mut slashes = 0;
    let mut part = Vec::new();
    for c in arg.encode_wide() {
        if c == u16::from(b'\\') {
            slashes += 1;
        } else {
            if c == u16::from(b'"') {
                // Double the backslashes before a quote and add one for it.
                part.extend(std::iter::repeat_n(u16::from(b'\\'), slashes + 1));
            }
            slashes = 0;
        }
        part.push(c);
    }
    part.extend(std::iter::repeat_n(u16::from(b'\\'), slashes));
    line.push(<OsString as std::os::windows::ffi::OsStringExt>::from_wide(
        &part,
    ));
    line.push("\"");
}

/// The file to run and its command line.
fn command_line(program: &Path, args: &[OsString]) -> io::Result<(PathBuf, OsString)> {
    let mut args = args.to_vec();
    let mut program = find_program(program).ok_or(io::ErrorKind::NotFound)?;
    if let Some((target, script)) = batch::npm_target(&program) {
        program = target;
        if let Some(script) = script {
            args.insert(0, script.into());
        }
    } else if batch::is_batch(&program) {
        let line = batch::line(&program, &args)?;
        let shell = find_program("cmd.exe".as_ref()).ok_or(io::ErrorKind::NotFound)?;
        return Ok((shell, line));
    }
    let mut line = OsString::new();
    quote(&mut line, program.as_os_str());
    for arg in &args {
        line.push(" ");
        quote(&mut line, arg);
    }
    Ok((program, line))
}

/// Names in capitals, since Windows ignores their case, with the variables.
type Variables = BTreeMap<String, (OsString, OsString)>;

fn key(name: &OsStr) -> String {
    name.to_string_lossy().to_uppercase()
}

fn by_name(all: impl IntoIterator<Item = (OsString, OsString)>) -> Variables {
    all.into_iter()
        .map(|(name, value)| (key(&name), (name, value)))
        .collect()
}

/// What Windows gave to new programs when this service started.
static AT_START: LazyLock<Variables> =
    LazyLock::new(|| by_name(user_variables().unwrap_or_default()));

/// Remember the variables of the user before anybody changes them.
pub fn start_service() {
    LazyLock::force(&AT_START);
}

/// The service lives for days, while installers and the user change variables.
/// Follow those changes, but keep what was different when the service started.
fn follow(own: &mut Variables, before: &Variables, now: Variables) {
    let value = |all: &Variables, name: &str| all.get(name).map(|(_, value)| value.clone());
    if now.is_empty() {
        return;
    }
    own.retain(|name, (_, old)| {
        now.contains_key(name) || value(before, name).as_ref() != Some(&*old)
    });
    for (name, (spelling, new)) in now {
        let old = value(own, &name);
        if old == value(before, &name) {
            own.insert(name, (spelling, new));
        } else if name == "PATH"
            && let Some(old) = old
        {
            own.insert(name, (spelling, add_folders(&old, &new)));
        }
    }
}

/// The variables of the user with the changes of a command, ordered as Windows
/// wants them.
fn environment(cmd: &std::process::Command) -> io::Result<Vec<u16>> {
    let mut variables = by_name(std::env::vars_os());
    follow(
        &mut variables,
        &AT_START,
        by_name(user_variables().unwrap_or_default()),
    );
    for (name, value) in cmd.get_envs() {
        match value {
            Some(value) => variables.insert(key(name), (name.to_owned(), value.to_owned())),
            None => variables.remove(&key(name)),
        };
    }
    let mut block = Vec::new();
    for (name, value) in variables.into_values() {
        let mut variable = name;
        variable.push("=");
        variable.push(value);
        block.extend(wide(variable)?);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    Ok(block)
}

/// Most programs do not accept a folder that starts with `\\?\`.
fn plain(dir: &Path) -> &Path {
    dir.to_str()
        .and_then(|dir| dir.strip_prefix(r"\\?\"))
        .filter(|dir| dir.as_bytes().get(1) == Some(&b':'))
        .map_or(dir, Path::new)
}

/// Start a program in a new terminal.
pub fn spawn(cmd: Command, size: Size) -> io::Result<(Pty, Child)> {
    let cmd = cmd.as_std();
    start(cmd, size).map_err(|e| super::cannot_start(cmd.get_program(), e))
}

/// The program of a command. A relative path starts at the folder of the
/// command and not at the one of this service.
fn program_path(cmd: &std::process::Command) -> io::Result<PathBuf> {
    let program = Path::new(cmd.get_program());
    match cmd.get_current_dir() {
        Some(dir) => program_in(plain(dir), program),
        None => Ok(program.to_owned()),
    }
}

fn start(cmd: &std::process::Command, size: Size) -> io::Result<(Pty, Child)> {
    let args: Vec<_> = cmd.get_args().map(OsStr::to_owned).collect();
    let (program, line) = command_line(&program_path(cmd)?, &args)?;
    let program = wide(program)?;
    let mut line = wide(line)?;
    let environment = environment(cmd)?;
    let directory = cmd
        .get_current_dir()
        .map(|dir| wide(plain(dir)))
        .transpose()?;

    let (input, host_input) = pipe(false)?;
    let (output, host_output) = pipe(true)?;
    let mut console: HPCON = 0;
    // SAFETY: the console host gets its own copies of both handles.
    check_result(unsafe {
        CreatePseudoConsole(
            coordinates(size),
            host_input.as_raw_handle(),
            host_output.as_raw_handle(),
            0,
            &mut console,
        )
    })
    .map_err(|e| match e.raw_os_error() {
        // There is no fixed limit, only memory and the handles of the system.
        Some(E_OUTOFMEMORY | NO_RESOURCES) => super::none_left(e),
        _ => e,
    })?;
    // From here on the value closes the console after an error.
    let mut master = Master {
        input,
        output,
        console: Mutex::new(Some(console)),
        leader: 0,
    };
    let job = Job::new(0)?;
    let jobs = [job.handle()];
    let mut attributes = Attributes::new(2)?;
    // SAFETY: a console is passed as the value itself. The array of jobs lives
    // until the process has started.
    unsafe {
        attributes.set(
            PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE,
            console as *const c_void,
            size_of::<HPCON>(),
        )?;
        attributes.set(
            PROC_THREAD_ATTRIBUTE_JOB_LIST,
            jobs.as_ptr().cast(),
            size_of_val(&jobs),
        )?;
    }
    let mut startup = STARTUPINFOEXW::default();
    startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    // Otherwise the program could get the standard handles of this service
    // instead of those of its console.
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.StartupInfo.hStdInput = INVALID_HANDLE_VALUE;
    startup.StartupInfo.hStdOutput = INVALID_HANDLE_VALUE;
    startup.StartupInfo.hStdError = INVALID_HANDLE_VALUE;
    startup.lpAttributeList = attributes.0.as_mut_ptr().cast();
    let mut started = PROCESS_INFORMATION::default();
    // SAFETY: all strings end with a zero and everything lives until the call
    // returns. The process inherits no handles.
    check(unsafe {
        CreateProcessW(
            program.as_ptr(),
            line.as_mut_ptr(),
            null(),
            null(),
            0,
            EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
            environment.as_ptr().cast(),
            directory.as_ref().map_or(null(), |dir| dir.as_ptr()),
            &startup.StartupInfo,
            &mut started,
        )
    })?;
    drop(owned(started.hThread)?);
    master.leader = started.dwProcessId;
    let child = Child {
        pid: started.dwProcessId,
        wait: ExitWait::new(owned(started.hProcess)?)?,
        job,
    };
    Ok((Pty(master), child))
}

/// Whether a program runs in the foreground of the terminal that `leader` opened.
pub fn in_foreground(pty: &Master, _: u32, pid: u32) -> io::Result<bool> {
    // The launcher itself is no shell, so it is what runs in the foreground.
    Ok(process::descends(pid, pty.leader))
}

/// Windows cannot give a program another console while it runs.
pub struct Inline {
    pub master: Rc<Pty>,
}

impl Inline {
    pub fn open(_: Size) -> io::Result<(Self, String)> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Windows cannot show Chat for this program in the same terminal. Use gladterm claude or gladterm codex for a new tab.",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_survive_the_command_line() {
        // The standard library splits its own command line in the same way as
        // the C runtime. `--list` prints nothing for a filter without a match.
        let mut line = OsString::new();
        for arg in ["a", "", "a b", r"a\", r"a b\", r#"a"b"#, r#"a\"b"#, "声音"] {
            quote(&mut line, arg.as_ref());
            line.push(" ");
        }
        assert_eq!(
            line,
            OsStr::new(r#"a "" "a b" a\ "a b\\" "a\"b" "a\\\"b" 声音 "#)
        );
    }

    #[test]
    fn a_relative_program_belongs_to_the_folder_of_its_command() {
        let path = |program: &str, dir: &str| {
            let mut cmd = std::process::Command::new(program);
            program_path(cmd.current_dir(dir)).unwrap()
        };
        let project = r"C:\work\project";
        for dir in [project, r"\\?\C:\work\project"] {
            assert_eq!(
                path(r".\tool.exe", dir),
                Path::new(r"C:\work\project\tool.exe")
            );
        }
        assert_eq!(
            path(r"..\bin\tool", project),
            Path::new(r"C:\work\bin\tool")
        );
        // A plain name comes from PATH.
        assert_eq!(path("tool", project), Path::new("tool"));
        assert_eq!(path(r"D:\a\b.exe", project), Path::new(r"D:\a\b.exe"));
        // Without a separator after the drive the path is still relative.
        assert_eq!(
            path("c:tool.exe", project),
            Path::new(r"C:\work\project\tool.exe")
        );
        assert_eq!(path("D:tool.exe", project), Path::new(r"D:\tool.exe"));
    }

    #[test]
    fn a_service_follows_the_variables_of_the_user() {
        let all = |text: &str| {
            by_name(text.split_whitespace().map(|entry| {
                let (name, value) = entry.split_once('=').unwrap();
                (name.into(), value.into())
            }))
        };
        let before = all(r"Path=C:\a A=1 B=1 GONE=1 KEPT=1");
        let now = all(r"Path=C:\a;C:\new A=2 B=2 NEW=1");
        for (path, expected) in [
            (r"C:\a", r"C:\a;C:\new"),
            (r"C:\mine;C:\a", r"C:\mine;C:\a;C:\new"),
        ] {
            // The service was started with values of its own for two of them.
            let mut own = all(&format!("Path={path} a=1 B=own GONE=1 KEPT=own ONLY=1"));
            follow(&mut own, &before, now.clone());
            let wanted = format!("Path={expected} A=2 B=own KEPT=own NEW=1 ONLY=1");
            assert_eq!(own, all(&wanted));
        }
    }

    #[test]
    fn variables_ignore_case() {
        let mut cmd = std::process::Command::new("x");
        cmd.env("path", "one")
            .env("GLADTERM_TEST", "two")
            .env_remove("SystemRoot");
        let block = String::from_utf16(&environment(&cmd).unwrap()).unwrap();
        let entries: Vec<_> = block.split('\0').collect();
        let found = |name: &str| {
            entries
                .iter()
                .filter(|entry| entry.to_uppercase().starts_with(&format!("{name}=")))
                .count()
        };
        assert!(entries.contains(&"path=one") && entries.contains(&"GLADTERM_TEST=two"));
        assert_eq!((found("PATH"), found("SYSTEMROOT")), (1, 0));
        assert!(block.ends_with("\0\0"));
    }
}
