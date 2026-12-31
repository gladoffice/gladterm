//! Windows rules for sockets, paths and executables. Windows 10 1809 and later
//! have Unix sockets and pseudoconsoles.
use crate::Shell;
use std::{
    env,
    ffi::{OsStr, OsString, c_void},
    fs,
    io::{self, ErrorKind, Read, Write},
    mem::MaybeUninit,
    net::TcpStream,
    ops::Deref,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::{MetadataExt, OpenOptionsExt},
        io::{AsRawHandle, AsRawSocket, FromRawHandle, OwnedHandle, OwnedSocket, RawSocket},
        process::CommandExt,
    },
    path::{Component, Path, PathBuf},
    process::{Child, Command, Stdio},
    ptr::{null, null_mut},
    time::Duration,
};
use windows_sys::{
    Win32::{
        Foundation::{
            ERROR_ALREADY_EXISTS, ERROR_SUCCESS, FILETIME, HANDLE, HANDLE_FLAG_INHERIT, LocalFree,
            SetHandleInformation,
        },
        Networking::WinSock::{POLLRDNORM, SIO_AF_UNIX_GETPEERPID, WSAIoctl, WSAPOLLFD, WSAPoll},
        Security::{
            ACCESS_ALLOWED_ACE, ACL,
            Authorization::{
                ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
                GetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT,
            },
            Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom},
            DACL_SECURITY_INFORMATION, EqualSid, GetAce, GetTokenInformation, INHERIT_ONLY_ACE,
            IsWellKnownSid, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
            SECURITY_ATTRIBUTES, TOKEN_ACCESS_MASK, TOKEN_DUPLICATE, TOKEN_ELEVATION_TYPE,
            TOKEN_INFORMATION_CLASS, TOKEN_QUERY, TOKEN_USER, TokenElevation, TokenElevationType,
            TokenElevationTypeFull, TokenUser, WinBuiltinAdministratorsSid, WinLocalSystemSid,
        },
        Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, CreateDirectoryW, FILE_ATTRIBUTE_REPARSE_POINT,
            FILE_ATTRIBUTE_TAG_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
            FILE_READ_ATTRIBUTES, FileAttributeTagInfo, GetFileInformationByHandle,
            GetFileInformationByHandleEx, GetShortPathNameW,
        },
        System::{
            Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT, SetConsoleCtrlHandler},
            Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock},
            Registry::{
                HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_DWORD,
                RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
            },
            SystemServices::{
                ACCESS_ALLOWED_ACE_TYPE, ACCESS_DENIED_ACE_TYPE, IO_REPARSE_TAG_AF_UNIX,
            },
            Threading::{
                CREATE_BREAKAWAY_FROM_JOB, CREATE_NO_WINDOW, GetCurrentProcess, GetCurrentThread,
                GetProcessHandleCount, GetThreadTimes, OpenProcessToken,
            },
        },
    },
    core::BOOL,
};

pub const NODE: &str = "node.exe";

fn wide(text: impl AsRef<OsStr>) -> io::Result<Vec<u16>> {
    let mut wide: Vec<_> = text.as_ref().encode_wide().collect();
    if wide.contains(&0) {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "A name contains a NUL character.",
        ));
    }
    wide.push(0);
    Ok(wide)
}

fn check(result: BOOL) -> io::Result<()> {
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn status(code: u32) -> io::Result<()> {
    if code != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(code as i32));
    }
    Ok(())
}

// Folders

/// This executable. A canonical path would start with `\\?\`, which many
/// programs do not accept.
pub fn executable() -> io::Result<PathBuf> {
    env::current_exe()
}

pub fn home() -> Option<PathBuf> {
    env::home_dir()
}

fn app_data(variable: &str, name: &str) -> Option<PathBuf> {
    env::var_os(variable)
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| Some(home()?.join("AppData").join(name)))
}

/// Parent of the user's settings when XDG_CONFIG_HOME is unset.
pub fn config_home() -> Option<PathBuf> {
    app_data("APPDATA", "Roaming")
}

/// Parent of the private runtime directory when XDG_RUNTIME_DIR is unset.
/// Unlike TEMP, nothing cleans it.
pub fn runtime_parent() -> PathBuf {
    app_data("LOCALAPPDATA", "Local").unwrap_or_else(env::temp_dir)
}

/// The runtime directory of an application in a directory of this user.
pub fn runtime_name(app: &str) -> String {
    format!("{app}\\run")
}

/// Program directories a desktop launch can miss on PATH.
pub fn program_dirs() -> Vec<PathBuf> {
    [
        config_home().map(|dir| dir.join("npm")),
        app_data("LOCALAPPDATA", "Local").map(|dir| dir.join("pnpm")),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The variables that Windows gives to a new program of this user. Those of
/// this process are as old as the process.
pub fn user_variables() -> io::Result<Vec<(OsString, OsString)>> {
    let token = own_token(TOKEN_QUERY | TOKEN_DUPLICATE)?;
    let mut block = null_mut();
    // SAFETY: the token is open. The system returns a block to free.
    check(unsafe { CreateEnvironmentBlock(&mut block, token.as_raw_handle(), 0) })?;
    let mut variables = vec![];
    let mut next = block.cast::<u16>().cast_const();
    loop {
        // SAFETY: the block has strings that end with a zero, then an empty one.
        let entry = unsafe {
            let len = (0..).take_while(|&i| *next.add(i) != 0).count();
            std::slice::from_raw_parts(next, len)
        };
        if entry.is_empty() {
            break;
        }
        // Hidden variables such as `=C:` start with the sign.
        if let Some(end) = entry.iter().skip(1).position(|&c| c == u16::from(b'=')) {
            let (name, value) = (&entry[..=end], &entry[end + 2..]);
            variables.push((OsString::from_wide(name), OsString::from_wide(value)));
        }
        // SAFETY: another string follows each one that is not empty.
        next = unsafe { next.add(entry.len() + 1) };
    }
    // SAFETY: nothing points into the block any more.
    unsafe { DestroyEnvironmentBlock(block) };
    Ok(variables)
}

/// Add the folders of another PATH that this one lacks.
pub fn add_folders(path: &OsStr, other: &OsStr) -> OsString {
    let key = |dir: &Path| {
        let name = dir.to_string_lossy().to_lowercase();
        name.trim_end_matches('\\').to_owned()
    };
    let mut known: Vec<_> = env::split_paths(path).map(|dir| key(&dir)).collect();
    let mut all = path.to_owned();
    for dir in env::split_paths(other) {
        let name = key(&dir);
        if name.is_empty() || known.contains(&name) {
            continue;
        }
        known.push(name);
        if !all.is_empty() {
            all.push(";");
        }
        let quote = if dir.to_string_lossy().contains(';') {
            "\""
        } else {
            ""
        };
        all.push(quote);
        all.push(&dir);
        all.push(quote);
    }
    all
}

/// PATH of this process with the folders that installers have added since.
pub fn search_path() -> OsString {
    let path = env::var_os("PATH").unwrap_or_default();
    let now = user_variables().unwrap_or_default();
    match now
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("PATH"))
    {
        Some((_, now)) => add_folders(&path, now),
        None => path,
    }
}

/// NTFS ignores the case of names.
pub fn fold_case(path: PathBuf) -> PathBuf {
    path.to_string_lossy().to_lowercase().into()
}

// Permissions

fn own_token(access: TOKEN_ACCESS_MASK) -> io::Result<OwnedHandle> {
    let mut handle = null_mut();
    // SAFETY: the pseudohandle needs no closing. The new handle is ours.
    unsafe {
        check(OpenProcessToken(GetCurrentProcess(), access, &mut handle))?;
        Ok(OwnedHandle::from_raw_handle(handle))
    }
}

fn token<T>(class: TOKEN_INFORMATION_CLASS) -> io::Result<Box<T>> {
    let handle = own_token(TOKEN_QUERY)?;
    let mut data = Box::<T>::new_uninit();
    let mut size = 0;
    // SAFETY: the system writes at most the given size and T has only integers
    // and pointers, which are valid once the call succeeds.
    unsafe {
        check(GetTokenInformation(
            handle.as_raw_handle(),
            class,
            data.as_mut_ptr().cast(),
            size_of::<T>() as u32,
            &mut size,
        ))?;
        Ok(data.assume_init())
    }
}

/// The account of this process. The SID follows the structure that points to it.
#[repr(C)]
struct User {
    user: TOKEN_USER,
    sid: MaybeUninit<[u8; 68]>,
}

impl User {
    fn get() -> io::Result<Box<Self>> {
        token(TokenUser)
    }

    fn text(&self) -> io::Result<String> {
        let mut text = null_mut();
        // SAFETY: the SID is valid. The system returns a string to free.
        unsafe {
            check(ConvertSidToStringSidW(self.user.User.Sid, &mut text))?;
            let len = (0..).take_while(|&i| *text.add(i) != 0).count();
            let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
            LocalFree(text.cast());
            Ok(sid)
        }
    }
}

/// Whether User Account Control gives other programs of this account fewer
/// rights than its elevated ones. It spares the system and, by default, the
/// built-in Administrator, whose SID ends with 500 on every computer.
fn splits_rights(sid: &str, policy: impl Fn(&str) -> Option<u32>) -> bool {
    let builtin = sid.starts_with("S-1-5-21-") && sid.ends_with("-500");
    sid != "S-1-5-18"
        && policy("EnableLUA") != Some(0)
        && (!builtin || policy("FilterAdministratorToken").is_some_and(|on| on != 0))
}

/// Only an administrator can change these settings.
fn account_policy(name: &str) -> Option<u32> {
    let path = wide(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System").ok()?;
    let name = wide(name).ok()?;
    let mut number = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: both names end with a zero. The system writes at most one number.
    status(unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            path.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut number).cast(),
            &mut size,
        )
    })
    .ok()?;
    Some(number)
}

/// GladTerm uses settings, plugins and an environment that all programs of the
/// user can change. Every program that opens a window, starts the service or
/// connects to it calls this first. No option or variable turns it off.
pub fn refuse_elevated() -> io::Result<()> {
    // The default type only says that the token has no linked one. A login over
    // the network, such as SSH, can be elevated without a link.
    let kind = *token::<TOKEN_ELEVATION_TYPE>(TokenElevationType)?;
    if kind == TokenElevationTypeFull
        || *token::<u32>(TokenElevation)? != 0
            && splits_rights(&User::get()?.text()?, account_policy)
    {
        return Err(io::Error::new(ErrorKind::PermissionDenied, crate::ELEVATED));
    }
    Ok(())
}

struct Descriptor(PSECURITY_DESCRIPTOR);

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: the system allocated it for us.
        unsafe { LocalFree(self.0) };
    }
}

/// Create or check a directory that only this user can open. Windows does not
/// check the parents of a path, so the entries inherit the same rule. The
/// returned file stands for the directory, which cannot be locked itself.
pub fn private_dir(path: &Path) -> io::Result<fs::File> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let sid = User::get()?.text()?;
    let rule = wide(format!("O:{sid}D:P(A;OICI;FA;;;{sid})(A;OICI;FA;;;SY)"))?;
    let mut descriptor = null_mut();
    // SAFETY: the text ends with a zero. The descriptor is freed below.
    let descriptor = unsafe {
        check(ConvertStringSecurityDescriptorToSecurityDescriptorW(
            rule.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        ))?;
        Descriptor(descriptor)
    };
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    };
    let name = wide(path)?;
    // SAFETY: both arguments live until the call returns.
    if let Err(e) = check(unsafe { CreateDirectoryW(name.as_ptr(), &attributes) })
        && e.raw_os_error() != Some(ERROR_ALREADY_EXISTS as i32)
    {
        return Err(e);
    }
    if !path.symlink_metadata()?.is_dir() || !is_private(path)? {
        return Err(io::Error::new(
            ErrorKind::PermissionDenied,
            format!(
                "Use a private runtime directory that only you can open: {}",
                path.display()
            ),
        ));
    }
    open_dir(path)
}

/// Whether only this user, administrators and the system can open a file.
fn only_ours(name: &[u16]) -> io::Result<bool> {
    let user = User::get()?;
    let trusted = |sid: PSID| {
        // SAFETY: callers pass a SID from a valid descriptor.
        unsafe {
            EqualSid(sid, user.user.User.Sid) != 0
                || IsWellKnownSid(sid, WinLocalSystemSid) != 0
                || IsWellKnownSid(sid, WinBuiltinAdministratorsSid) != 0
        }
    };
    let mut owner = null_mut();
    let mut list: *mut ACL = null_mut();
    let mut descriptor = null_mut();
    // SAFETY: the name ends with a zero. Owner and list point into the
    // descriptor, which lives to the end of this function.
    unsafe {
        status(GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            &mut list,
            null_mut(),
            &mut descriptor,
        ))?;
        let _descriptor = Descriptor(descriptor);
        // Without a list everybody has access.
        if !trusted(owner) || list.is_null() {
            return Ok(false);
        }
        for index in 0..u32::from((*list).AceCount) {
            let mut entry = null_mut();
            check(GetAce(list, index, &mut entry))?;
            let entry: *const ACCESS_ALLOWED_ACE = entry.cast();
            let kind = u32::from((*entry).Header.AceType);
            if kind == ACCESS_DENIED_ACE_TYPE
                || u32::from((*entry).Header.AceFlags) & INHERIT_ONLY_ACE != 0
            {
                continue;
            }
            if kind != ACCESS_ALLOWED_ACE_TYPE
                || !trusted((&raw const (*entry).SidStart).cast_mut().cast())
            {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// Whether programs of others stay out.
pub fn is_private(path: &Path) -> io::Result<bool> {
    only_ours(&wide(path)?)
}

/// Whether this process has rights that the user's other programs lack.
/// `refuse_elevated` has already ended such a process.
pub fn privileged() -> bool {
    false
}

/// The file whose lock protects changes in a directory.
pub fn open_dir(path: &Path) -> io::Result<fs::File> {
    fs::File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path.join(".lock"))
}

pub fn random<const N: usize>() -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    // SAFETY: the system writes N bytes.
    let status = unsafe {
        BCryptGenRandom(
            null_mut(),
            bytes.as_mut_ptr(),
            N as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status < 0 {
        return Err(io::Error::other("Cannot get random numbers."));
    }
    Ok(bytes)
}

// Sockets. The standard library has these types only in nightly versions.

/// A connected Unix socket. It offers what `TcpStream` does without addresses.
#[derive(Debug)]
pub struct UnixStream(TcpStream);

impl UnixStream {
    pub fn try_clone(&self) -> io::Result<Self> {
        self.0.try_clone().map(Self)
    }

    /// Wait for data or the end within the time limit for reading. A read that
    /// waits by itself misses one in a hundred to a thousand closed connections
    /// and then never returns. The socket must be a blocking one.
    fn wait(&self) -> io::Result<()> {
        let limit = match self.0.read_timeout()? {
            Some(limit) => limit.as_millis().try_into().unwrap_or(i32::MAX),
            None => -1,
        };
        let mut poll = WSAPOLLFD {
            fd: self.as_raw_socket() as _,
            events: POLLRDNORM,
            revents: 0,
        };
        // SAFETY: one record of an open socket.
        match unsafe { WSAPoll(&mut poll, 1, limit) } {
            0 => Err(ErrorKind::TimedOut.into()),
            1 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    }

    /// Two sockets that are connected to each other.
    pub fn pair() -> io::Result<(Self, Self)> {
        let name = u64::from_ne_bytes(random()?);
        let path = env::temp_dir().join(format!("gladterm-{name:016x}"));
        let listener = UnixListener::bind(&path)?;
        let near = connect(&path);
        let far = listener.accept();
        fs::remove_file(path)?;
        Ok((near?, far?.0))
    }
}

impl Deref for UnixStream {
    type Target = TcpStream;
    fn deref(&self) -> &TcpStream {
        &self.0
    }
}

impl From<Socket> for UnixStream {
    fn from(socket: Socket) -> Self {
        Self(socket.into())
    }
}

impl From<UnixStream> for TcpStream {
    fn from(stream: UnixStream) -> Self {
        stream.0
    }
}

impl AsRawSocket for UnixStream {
    fn as_raw_socket(&self) -> RawSocket {
        self.0.as_raw_socket()
    }
}

impl Read for &UnixStream {
    fn read(&mut self, data: &mut [u8]) -> io::Result<usize> {
        self.wait()?;
        (&self.0).read(data)
    }
}

impl Write for &UnixStream {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        (&self.0).write(data)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Read for UnixStream {
    fn read(&mut self, data: &mut [u8]) -> io::Result<usize> {
        (&*self).read(data)
    }
}

impl Write for UnixStream {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.0.write(data)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

use socket2::{Domain, SockAddr, Socket, Type};

#[derive(Debug)]
pub struct UnixListener(Socket);

impl UnixListener {
    pub fn bind(path: impl AsRef<Path>) -> io::Result<Self> {
        let socket = Socket::new(Domain::UNIX, Type::STREAM, None)?;
        socket.bind(&SockAddr::unix(path)?)?;
        socket.listen(128)?;
        Ok(Self(socket))
    }

    /// The address of a client is always empty.
    pub fn accept(&self) -> io::Result<(UnixStream, SockAddr)> {
        let (socket, address) = self.0.accept()?;
        // It has the mode of the listener at first.
        socket.set_nonblocking(false)?;
        Ok((socket.into(), address))
    }

    pub fn incoming(&self) -> impl Iterator<Item = io::Result<UnixStream>> {
        std::iter::repeat_with(|| self.accept().map(|(stream, _)| stream))
    }

    pub fn set_nonblocking(&self, nonblocking: bool) -> io::Result<()> {
        self.0.set_nonblocking(nonblocking)
    }

    pub fn try_clone(&self) -> io::Result<Self> {
        self.0.try_clone().map(Self)
    }
}

impl From<UnixListener> for OwnedSocket {
    fn from(listener: UnixListener) -> Self {
        listener.0.into()
    }
}

impl AsRawSocket for UnixListener {
    fn as_raw_socket(&self) -> RawSocket {
        self.0.as_raw_socket()
    }
}

pub fn connect(path: &Path) -> io::Result<UnixStream> {
    let socket = Socket::new(Domain::UNIX, Type::STREAM, None)?;
    socket.connect(&SockAddr::unix(path)?)?;
    Ok(socket.into())
}

/// Identity of a socket. NTFS does not reuse a file number for a long time.
#[derive(Debug)]
pub struct SocketFile {
    id: (u32, u32, u32),
    socket: bool,
}

impl SocketFile {
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = fs::File::options()
            .access_mode(FILE_READ_ATTRIBUTES)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        let mut tag = FILE_ATTRIBUTE_TAG_INFO::default();
        // SAFETY: the handle is open and both records have the expected size.
        unsafe {
            check(GetFileInformationByHandle(file.as_raw_handle(), &mut info))?;
            check(GetFileInformationByHandleEx(
                file.as_raw_handle(),
                FileAttributeTagInfo,
                (&raw mut tag).cast(),
                size_of_val(&tag) as u32,
            ))?;
        }
        Ok(Self {
            id: (
                info.dwVolumeSerialNumber,
                info.nFileIndexHigh,
                info.nFileIndexLow,
            ),
            socket: tag.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
                && tag.ReparseTag == IO_REPARSE_TAG_AF_UNIX,
        })
    }

    /// Others cannot create a socket in a private directory.
    pub fn is_own_socket(&self) -> bool {
        self.socket
    }

    /// Whether this is still the file at this path and not a later one.
    pub fn is_at(&self, path: &Path) -> bool {
        Self::open(path).is_ok_and(|other| other.id == self.id)
    }
}

pub fn is_socket(entry: &fs::DirEntry) -> bool {
    SocketFile::open(&entry.path()).is_ok_and(|file| file.socket)
}

fn lock_path(socket: &Path) -> PathBuf {
    let mut name = OsString::from(socket);
    name.push(".lock");
    name.into()
}

fn remove_lock(path: &Path) -> io::Result<()> {
    fs::remove_file(path).or_else(|e| match e.kind() {
        ErrorKind::NotFound => Ok(()),
        _ => Err(e),
    })
}

pub fn remove_stale(socket: &Path) -> io::Result<()> {
    remove_lock(&lock_path(socket))?;
    fs::remove_file(socket)
}

/// Windows refuses a connection both when nobody listens and when the listen
/// queue is full. A listener holds a lock beside its socket, so that a busy
/// one is never mistaken for a stale socket and replaced.
pub struct Listening {
    path: PathBuf,
    file: Option<fs::File>,
}

impl Listening {
    /// Call after binding the socket. Only then is any older lock file stale.
    pub fn mark(socket: &Path) -> io::Result<Self> {
        let path = lock_path(socket);
        remove_lock(&path)?;
        let file = fs::File::options()
            .write(true)
            .create_new(true)
            .open(&path)?;
        file.lock()?;
        Ok(Self {
            path,
            file: Some(file),
        })
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        // Closing releases the lock. A replacement listener can already hold a
        // new file.
        self.file.take();
        if !held(&self.path) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn held(lock: &Path) -> bool {
    fs::File::open(lock)
        .is_ok_and(|file| matches!(file.try_lock_shared(), Err(fs::TryLockError::WouldBlock)))
}

/// Windows reports a missing file like a socket without a listener.
pub fn connect_error(socket: &Path, error: io::Error) -> io::Error {
    match SocketFile::open(socket) {
        Err(e) if e.kind() == ErrorKind::NotFound => e,
        Ok(file) if file.socket && held(&lock_path(socket)) => ErrorKind::WouldBlock.into(),
        _ => error,
    }
}

/// The process at the other end of a connected socket.
pub fn peer_pid(socket: &impl AsRawSocket) -> io::Result<u32> {
    let mut pid = 0u32;
    let mut size = 0;
    // SAFETY: the system writes at most four bytes and returns at once.
    let result = unsafe {
        WSAIoctl(
            socket.as_raw_socket() as _,
            SIO_AF_UNIX_GETPEERPID,
            null(),
            0,
            (&raw mut pid).cast::<c_void>(),
            size_of_val(&pid) as u32,
            &mut size,
            null_mut(),
            None,
        )
    };
    if result != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(pid)
}

// Programs

/// The 8.3 name of an existing file, if its drive has them.
pub fn short_path(path: &Path) -> Option<PathBuf> {
    let path = wide(path).ok()?;
    let mut short = [0u16; 1024];
    // SAFETY: the system writes at most the given number of characters.
    let len = unsafe { GetShortPathNameW(path.as_ptr(), short.as_mut_ptr(), short.len() as u32) };
    let short = short
        .get(..len as usize)
        .filter(|short| !short.is_empty())?;
    Some(OsString::from_wide(short).into())
}

/// The file name of a program in an installation.
pub fn program_name(name: &str) -> String {
    format!("{name}.exe")
}

/// This file if it is a program, or the one that Windows starts for this name.
/// npm puts a script for Unix shells without an extension beside its launcher.
pub fn program_file(path: PathBuf) -> Option<PathBuf> {
    // The aliases of store applications have no content that can be opened.
    let exists = |path: &Path| {
        path.symlink_metadata()
            .is_ok_and(|meta| !meta.is_dir() && (!meta.is_symlink() || path.is_file()))
    };
    let known = path.extension().is_some_and(|ext| {
        ["exe", "com", "cmd", "bat"]
            .iter()
            .any(|e| ext.eq_ignore_ascii_case(e))
    });
    if known && exists(&path) {
        return Some(path);
    }
    ["exe", "cmd", "bat", "com"].into_iter().find_map(|ext| {
        let mut name = path.clone().into_os_string();
        name.push(".");
        name.push(ext);
        Some(PathBuf::from(name)).filter(|path| exists(path))
    })
}

/// Look up a program as a shell does. Never search the current directory.
pub fn find_program(program: &Path) -> Option<PathBuf> {
    if program.components().count() > 1 || program.is_absolute() {
        return program_file(program.to_owned());
    }
    let find = |path: OsString| {
        env::split_paths(&path)
            .filter(|dir| dir.is_absolute())
            .find_map(|dir| program_file(dir.join(program)))
    };
    env::var_os("PATH")
        .and_then(find)
        .or_else(|| find(search_path()))
}

/// The path of a program that a command names from its folder. A plain name
/// stays, because it comes from PATH.
pub fn program_in(dir: &Path, program: &Path) -> io::Result<PathBuf> {
    let mut parts = program.components();
    let path = match (parts.next(), parts.as_path()) {
        // C:tool.exe starts at the folder if that is on the same drive.
        (Some(drive @ Component::Prefix(_)), rest) if !program.has_root() => {
            if dir.components().next() == Some(drive) {
                dir.join(rest)
            } else {
                PathBuf::from_iter([drive, Component::RootDir]).join(rest)
            }
        }
        (_, rest) if rest.as_os_str().is_empty() => return Ok(program.to_owned()),
        _ => dir.join(program),
    };
    std::path::absolute(path)
}

/// A launcher from npm starts through its script and not through cmd.exe.
pub fn program_command(program: &Path) -> Command {
    let program = find_program(program).unwrap_or_else(|| program.to_owned());
    if let Some((node, script)) = batch::npm_target(&program) {
        let mut cmd = Command::new(node);
        cmd.args(script);
        return cmd;
    }
    // The standard library quotes the arguments of a batch file for cmd.exe
    // and refuses what cannot be quoted.
    Command::new(program)
}

/// Batch files run in cmd.exe, which has its own quoting and expands variables
/// even inside quotes.
pub mod batch {
    use super::*;

    pub fn is_batch(program: &Path) -> bool {
        program
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"))
    }

    /// What the launcher of an npm package runs: a program and possibly the
    /// script to pass to it. None for any other batch file.
    pub fn npm_target(launcher: &Path) -> Option<(PathBuf, Option<PathBuf>)> {
        if !is_batch(launcher) {
            return None;
        }
        let mut text = String::new();
        fs::File::open(launcher)
            .ok()?
            .take(8192)
            .read_to_string(&mut text)
            .ok()?;
        let dir = launcher.parent()?;
        let (script, runs_node) = parse(&text)?;
        let target = dir.join(script);
        if !target.is_file() {
            return None;
        }
        if !runs_node {
            let exe = target.extension()?.eq_ignore_ascii_case("exe");
            return exe.then_some((target, None));
        }
        let node = Some(dir.join(NODE))
            .filter(|node| node.is_file())
            .or_else(|| find_program(NODE.as_ref()))?;
        Some((node, Some(target)))
    }

    /// The last line of a launcher written by npm's cmd-shim: the relative path
    /// of its target and whether Node.js runs it.
    pub(super) fn parse(text: &str) -> Option<(&str, bool)> {
        // pnpm sets a search path for modules that must not get lost.
        if text.contains("NODE_PATH") {
            return None;
        }
        let line = text.lines().rfind(|line| line.trim_end().ends_with("%*"))?;
        let line = line.trim_end().strip_suffix("%*")?.trim_end();
        let (before, target) = line.strip_suffix('"')?.rsplit_once('"')?;
        let target = target
            .strip_prefix("%dp0%\\")
            .or_else(|| target.strip_prefix("%~dp0\\"))?;
        if target.contains('%') {
            return None;
        }
        let before = before.trim();
        let runs_node = before.ends_with("\"%_prog%\"");
        if runs_node && !text.contains("SET \"_prog=node\"") {
            return None;
        }
        // Anything else before the target, such as an option of Node.js, needs
        // the original launcher. Without Node.js, so does any other command.
        // People write such files to set variables for a program.
        let alone = || {
            matches!(before, "" | "@") && text.lines().filter(|line| !is_frame(line)).count() == 1
        };
        (runs_node || alone()).then_some((target, runs_node))
    }

    /// Whether npm, pnpm or Yarn write this line around a program that needs no
    /// Node.js. None of these lines changes what the program gets.
    fn is_frame(line: &str) -> bool {
        let line = line.trim();
        let line = line.strip_prefix('@').unwrap_or(line);
        [
            "",
            "echo off",
            "goto start",
            ":start",
            "setlocal",
            "endlocal",
            "call :find_dp0",
            ":find_dp0",
            "set dp0=%~dp0",
            "exit /b",
            "exit /b %errorlevel%",
        ]
        .iter()
        .any(|known| line.eq_ignore_ascii_case(known))
    }

    /// The command line for a batch file. The character that ends a quoted
    /// argument and those that expand variables have no reliable escape.
    pub fn line(script: &Path, args: &[OsString]) -> io::Result<OsString> {
        let mut line = OsString::from("cmd.exe /e:ON /v:OFF /d /c \"");
        for (index, part) in std::iter::once(script.as_os_str())
            .chain(args.iter().map(OsString::as_os_str))
            .enumerate()
        {
            let unsafe_character =
                |c: u16| c < 0x20 || c == u16::from(b'"') || c == u16::from(b'%') || c == 0x7f;
            if part.encode_wide().any(unsafe_character) {
                return Err(io::Error::new(
                    ErrorKind::InvalidInput,
                    "Cannot pass quotes, percent signs or control characters to a batch file safely. Start its program directly.",
                ));
            }
            if index > 0 {
                line.push(" ");
            }
            line.push("\"");
            line.push(part);
            // A backslash before the final quote would escape it.
            let slashes = part.encode_wide().rev_count(|c| c == u16::from(b'\\'));
            line.push("\\".repeat(slashes));
            line.push("\"");
        }
        line.push("\"");
        Ok(line)
    }

    trait RevCount {
        fn rev_count(self, matches: impl Fn(u16) -> bool) -> usize;
    }

    impl<I: Iterator<Item = u16>> RevCount for I {
        /// How many items at the end match.
        fn rev_count(self, matches: impl Fn(u16) -> bool) -> usize {
            self.fold(0, |n, c| if matches(c) { n + 1 } else { 0 })
        }
    }
}

/// Windows shows a console for a program that wants one. Prevent that.
pub fn without_console(command: &mut Command) -> &mut Command {
    command.creation_flags(CREATE_NO_WINDOW)
}

/// Pass no handle on that this process got from its parent. PowerShell gives
/// its own output to every program, too, and whoever reads that output must not
/// wait for the end of a service that starts here. Call this before anything
/// else runs. The standard library gives programs copies of the handles that
/// they need.
pub fn keep_handles() {
    let mut left = 0;
    // SAFETY: the pseudohandle needs no closing.
    unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut left) };
    // Handles are multiples of four with gaps. The limit is far above those of
    // a shell, in case one closes meanwhile.
    for value in (4..0x40000_usize).step_by(4) {
        if left == 0 {
            break;
        }
        // SAFETY: a value without a handle is only an error.
        let known = unsafe { SetHandleInformation(value as HANDLE, HANDLE_FLAG_INHERIT, 0) };
        left -= u32::from(known != 0);
    }
}

/// Start a program without a console that outlives this one and its terminal.
pub fn spawn_service(command: &mut Command) -> io::Result<Child> {
    // Its own hidden console keeps the Ctrl+C of this one away. A new process
    // group would also turn off Ctrl+C for all programs of the service.
    let flags = CREATE_NO_WINDOW;
    // The end of a job, such as that of an editor's terminal, ends all its
    // programs. Not every job lets them leave.
    command
        .creation_flags(flags | CREATE_BREAKAWAY_FROM_JOB)
        .spawn()
        .or_else(|e| match e.kind() {
            ErrorKind::PermissionDenied => command.creation_flags(flags).spawn(),
            _ => Err(e),
        })
}

/// Start the desktop and end this process, as Explorer does with programs that
/// have windows. Returns only an error.
pub fn hand_over(command: &mut Command) -> io::Error {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match spawn_service(command) {
        Ok(_) => std::process::exit(0),
        Err(e) => e,
    }
}

/// How long this thread has used a processor.
pub fn thread_time() -> Duration {
    let mut times = [FILETIME::default(); 4];
    let [start, exit, kernel, user] = &mut times;
    // SAFETY: the system fills in four records. The pseudohandle needs no
    // closing. The call cannot fail for it, and zero would only allow more.
    unsafe { GetThreadTimes(GetCurrentThread(), start, exit, kernel, user) };
    let steps =
        |time: &FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    Duration::from_nanos(100 * (steps(kernel) + steps(user)))
}

/// Leave Ctrl+C to the program that this process started in the same console.
pub fn ignore_interrupts() {
    // SAFETY: the handler only looks at its argument.
    unsafe { SetConsoleCtrlHandler(Some(leave_interrupts), 1) };
}

unsafe extern "system" fn leave_interrupts(event: u32) -> BOOL {
    BOOL::from(matches!(event, CTRL_C_EVENT | CTRL_BREAK_EVENT))
}

/// Windows cannot replace a process. Wait for the program and end with its
/// exit code. Returns only an error.
pub fn exec(command: &mut Command) -> io::Error {
    ignore_interrupts();
    match command.status() {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(e) => e,
    }
}

// Shells

struct Key(HKEY);

impl Key {
    fn open(root: HKEY, path: &str) -> Option<Self> {
        let path = wide(path).ok()?;
        let mut key = null_mut();
        // SAFETY: the path ends with a zero. The new key is closed on drop.
        status(unsafe { RegOpenKeyExW(root, path.as_ptr(), 0, KEY_READ, &mut key) }).ok()?;
        Some(Self(key))
    }

    fn names(&self) -> Vec<String> {
        let mut names = Vec::new();
        let mut name = [0u16; 256];
        loop {
            let mut len = name.len() as u32;
            // SAFETY: the system writes at most len characters.
            let result = unsafe {
                RegEnumKeyExW(
                    self.0,
                    names.len() as u32,
                    name.as_mut_ptr(),
                    &mut len,
                    null(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            };
            if result != ERROR_SUCCESS {
                return names;
            }
            names.push(String::from_utf16_lossy(&name[..len as usize]));
        }
    }

    fn text(&self, path: &str, value: &str) -> Option<OsString> {
        let (path, value) = (wide(path).ok()?, wide(value).ok()?);
        let mut text = [0u16; 1024];
        let mut size = size_of_val(&text) as u32;
        // SAFETY: the system writes at most size bytes with a final zero.
        status(unsafe {
            RegGetValueW(
                self.0,
                path.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                null_mut(),
                text.as_mut_ptr().cast(),
                &mut size,
            )
        })
        .ok()?;
        let len = text.iter().position(|c| *c == 0)?;
        (len > 0).then(|| OsString::from_wide(&text[..len]))
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: only this value owns the key.
        unsafe { RegCloseKey(self.0) };
    }
}

fn system(path: &str) -> Option<PathBuf> {
    let root = env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    Some(PathBuf::from(root).join("System32").join(path)).filter(|path| path.is_file())
}

fn shell(name: impl Into<String>, program: PathBuf, args: &[&str]) -> Option<Shell> {
    let mut argv = vec![program.into_os_string().into_string().ok()?];
    argv.extend(args.iter().map(|arg| (*arg).to_owned()));
    Some(Shell {
        name: name.into(),
        argv,
    })
}

fn powershell() -> Option<Shell> {
    let installed = || {
        let root = env::var_os("ProgramFiles")?;
        program_file(PathBuf::from(root).join("PowerShell\\7\\pwsh"))
    };
    let program = find_program("pwsh".as_ref()).or_else(installed)?;
    shell("PowerShell", program, &["-NoLogo"])
}

fn git_bash() -> Option<Shell> {
    let registered = |root| Key::open(root, "SOFTWARE\\GitForWindows")?.text("", "InstallPath");
    let root = registered(HKEY_LOCAL_MACHINE)
        .or_else(|| registered(HKEY_CURRENT_USER))
        .map(PathBuf::from)
        // Git\cmd\git.exe is on PATH.
        .or_else(|| {
            let git = find_program("git".as_ref())?;
            Some(git.parent()?.parent()?.to_owned())
        })?;
    let program = Some(root.join("bin\\bash.exe")).filter(|path| path.is_file())?;
    shell("Git Bash", program, &["--login", "-i"])
}

fn distributions() -> Vec<Shell> {
    let Some(program) = system("wsl.exe") else {
        return Vec::new();
    };
    let path = "Software\\Microsoft\\Windows\\CurrentVersion\\Lxss";
    let Some(key) = Key::open(HKEY_CURRENT_USER, path) else {
        return Vec::new();
    };
    key.names()
        .iter()
        .filter_map(|id| key.text(id, "DistributionName")?.into_string().ok())
        // Docker Desktop keeps its own data there.
        .filter(|name| !name.starts_with("docker-desktop"))
        .filter_map(|name| shell(name.clone(), program.clone(), &["-d", &name]))
        .collect()
}

/// The installed shells. The first one is the default.
pub fn shells() -> Vec<Shell> {
    let own = env::var_os("SHELL")
        // Git Bash and MSYS2 set it for their own programs, not as a choice.
        .filter(|_| env::var_os("MSYSTEM").is_none())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute() && path.is_file())
        .and_then(|path| shell(path.file_stem()?.to_str()?.to_owned(), path.clone(), &[]));
    let mut shells: Vec<_> = [
        own,
        powershell(),
        system("WindowsPowerShell\\v1.0\\powershell.exe")
            .and_then(|path| shell("Windows PowerShell", path, &["-NoLogo"])),
        system("cmd.exe").and_then(|path| shell("Command Prompt", path, &[])),
        git_bash(),
    ]
    .into_iter()
    .flatten()
    .collect();
    shells.extend(distributions());
    shells
}

/// Private files and their locks.
pub mod file {
    use super::*;
    use std::{
        fs::{File, Metadata, OpenOptions, TryLockError},
        os::windows::fs::FileExt,
    };
    use windows_sys::Win32::{
        Foundation::ERROR_LOCK_VIOLATION,
        Storage::FileSystem::{
            LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY, LockFileEx, UnlockFileEx,
        },
        System::IO::OVERLAPPED,
    };

    /// A new file inherits the rules of its private directory.
    pub fn private(options: &mut OpenOptions) -> &mut OpenOptions {
        options
    }

    /// Open a link itself, which has no content.
    pub fn no_follow(options: &mut OpenOptions) -> &mut OpenOptions {
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
    }

    /// Files on Windows never wait for another program.
    pub fn no_wait(options: &mut OpenOptions) -> &mut OpenOptions {
        options
    }

    pub fn read_exact_at(file: &File, mut data: &mut [u8], mut offset: u64) -> io::Result<()> {
        while !data.is_empty() {
            match file.seek_read(data, offset)? {
                0 => return Err(ErrorKind::UnexpectedEof.into()),
                n => {
                    data = &mut data[n..];
                    offset += n as u64;
                }
            }
        }
        Ok(())
    }

    pub fn write_all_at(file: &File, mut data: &[u8], mut offset: u64) -> io::Result<()> {
        while !data.is_empty() {
            match file.seek_write(data, offset)? {
                0 => return Err(ErrorKind::WriteZero.into()),
                n => {
                    data = &data[n..];
                    offset += n as u64;
                }
            }
        }
        Ok(())
    }

    /// The creation time stands for the number of a file, which the standard
    /// library does not tell, followed by the time of its last change.
    pub fn identity(info: &Metadata) -> (u64, u64, (i64, i64)) {
        (0, info.creation_time(), (info.last_write_time() as i64, 0))
    }

    /// Windows enforces a lock on everybody who reads or writes the same bytes.
    /// Lock one byte far behind the end, so only cooperating programs notice.
    fn range() -> OVERLAPPED {
        let mut place = OVERLAPPED::default();
        place.Anonymous.Anonymous.OffsetHigh = 0x4000_0000;
        place
    }

    fn acquire(file: &File, flags: u32) -> io::Result<()> {
        // SAFETY: the handle is synchronous, so the call ends before the range.
        check(unsafe { LockFileEx(file.as_raw_handle(), flags, 0, 1, 0, &mut range()) })
    }

    pub fn lock(file: &File) -> io::Result<()> {
        acquire(file, LOCKFILE_EXCLUSIVE_LOCK)
    }

    pub fn lock_shared(file: &File) -> io::Result<()> {
        acquire(file, 0)
    }

    pub fn try_lock_shared(file: &File) -> Result<(), TryLockError> {
        acquire(file, LOCKFILE_FAIL_IMMEDIATELY).map_err(|e| {
            if e.raw_os_error() == Some(ERROR_LOCK_VIOLATION as i32) {
                TryLockError::WouldBlock
            } else {
                TryLockError::Error(e)
            }
        })
    }

    pub fn unlock(file: &File) -> io::Result<()> {
        // SAFETY: as above.
        check(unsafe { UnlockFileEx(file.as_raw_handle(), 0, 1, 0, &mut range()) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn a_private_directory_refuses_others() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("run");
        private_dir(&dir).unwrap();
        private_dir(&dir).unwrap();
        // Entries have the same rule. A socket needs it, because Windows does
        // not check the directories of a path.
        let socket = dir.join("socket");
        let _listener = UnixListener::bind(&socket).unwrap();
        assert!(only_ours(&wide(&socket).unwrap()).unwrap());
        // Everybody may read it now.
        let run = |args: &[&str]| {
            let tool = system("icacls.exe").unwrap();
            assert!(
                Command::new(tool)
                    .arg(&dir)
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            );
        };
        run(&["/grant", "*S-1-1-0:(OI)(CI)R"]);
        let error = private_dir(&dir).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::PermissionDenied);
        run(&["/remove", "*S-1-1-0"]);
        private_dir(&dir).unwrap();
        let link = temp.path().join("link");
        let junction = Command::new(system("cmd.exe").unwrap())
            .args(["/d", "/c", "mklink", "/J"])
            .args([&link, &dir])
            .status();
        assert!(junction.unwrap().success());
        assert!(private_dir(&link).is_err());
    }

    #[test]
    fn only_accounts_with_two_sets_of_rights_are_refused() {
        let user = "S-1-5-21-1-2-3-1001";
        let builtin = "S-1-5-21-1-2-3-500";
        let policy = |lua, filter| {
            move |name: &str| match name {
                "EnableLUA" => lua,
                "FilterAdministratorToken" => filter,
                _ => panic!("{name}"),
            }
        };
        // Windows turns User Account Control on if the setting is missing.
        for on in [None, Some(1)] {
            assert!(splits_rights(user, policy(on, None)));
            assert!(!splits_rights(builtin, policy(on, None)));
            assert!(!splits_rights(builtin, policy(on, Some(0))));
            assert!(splits_rights(builtin, policy(on, Some(1))));
            assert!(!splits_rights("S-1-5-18", policy(on, Some(1))));
        }
        assert!(!splits_rights(user, policy(Some(0), Some(1))));
        assert!(!splits_rights(builtin, policy(Some(0), Some(1))));
        // The number at the end is only part of this one.
        assert!(splits_rights("S-1-5-21-1-2-3-1500", policy(None, None)));
    }

    #[test]
    fn a_full_queue_is_busy_and_a_dead_listener_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("声音 socket");
        assert_eq!(
            crate::stream(&path).unwrap_err().kind(),
            ErrorKind::NotFound
        );
        let listener = UnixListener::bind(&path).unwrap();
        let mark = Listening::mark(&path).unwrap();
        let mut waiting = Vec::new();
        let error = loop {
            match crate::stream(&path) {
                Ok(stream) => waiting.push(stream),
                Err(error) => break error,
            }
            assert!(waiting.len() < 4096);
        };
        assert_eq!(error.kind(), ErrorKind::WouldBlock);
        drop((listener, mark, waiting));
        assert!(!lock_path(&path).exists());
        let error = crate::stream(&path).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::ConnectionRefused, "{error}");
        remove_stale(&path).unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn both_ends_know_each_other() {
        let (mut near, far) = UnixStream::pair().unwrap();
        assert_eq!(peer_pid(&near).unwrap(), std::process::id());
        assert_eq!(peer_pid(&far).unwrap(), std::process::id());
        near.write_all(b"last words").unwrap();
        drop(near);
        let mut text = String::new();
        (&far).read_to_string(&mut text).unwrap();
        assert_eq!(text, "last words");
        let (near, _far) = UnixStream::pair().unwrap();
        near.set_read_timeout(Some(Duration::from_millis(20)))
            .unwrap();
        let error = (&near).read(&mut [0]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::TimedOut);
    }

    #[test]
    fn a_reader_always_learns_that_its_peer_closed() {
        thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    for _ in 0..1000 {
                        let (near, far) = UnixStream::pair().unwrap();
                        scope.spawn(move || (&far).write_all(b"last").unwrap());
                        // Without a limit a missed end would stop the test forever.
                        near.set_read_timeout(Some(Duration::from_secs(10)))
                            .unwrap();
                        let mut text = String::new();
                        (&near).read_to_string(&mut text).unwrap();
                        assert_eq!(text, "last");
                    }
                });
            }
        });
    }

    #[test]
    fn launchers_of_npm_start_without_cmd() {
        let shim = "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\n\
            SETLOCAL\r\nCALL :find_dp0\r\n\r\nIF EXIST \"%dp0%\\node.exe\" (\r\n  \
            SET \"_prog=%dp0%\\node.exe\"\r\n) ELSE (\r\n  SET \"_prog=node\"\r\n)\r\n\r\n\
            endLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \
            \"%dp0%\\node_modules\\a\\bin\\a.js\" %*\r\n";
        assert_eq!(
            batch::parse(shim),
            Some(("node_modules\\a\\bin\\a.js", true))
        );
        let options = shim.replace("\"%_prog%\"  ", "\"%_prog%\"  --no-warnings ");
        assert_eq!(batch::parse(&options), None);
        assert_eq!(batch::parse(&shim.replace("=node\"", "=sh\"")), None);
        let native = "@ECHO off\r\nCALL :find_dp0\r\n\"%dp0%\\node_modules\\a\\a.exe\"   %*\r\n";
        assert_eq!(
            batch::parse(native),
            Some(("node_modules\\a\\a.exe", false))
        );
        assert_eq!(batch::parse("@echo %*\r\n"), None);
        // cmd-shim 4 and later, 3, 2 with Yarn, and pnpm.
        let target = "node_modules\\a\\a.exe";
        for native in [
            "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\n\
             SETLOCAL\r\nCALL :find_dp0\r\n\"%dp0%\\node_modules\\a\\a.exe\"   %*\r\n",
            "@ECHO off\r\nSETLOCAL\r\nCALL :find_dp0\r\n\
             \"%dp0%\\node_modules\\a\\a.exe\"   %*\r\nENDLOCAL\r\nEXIT /b %errorlevel%\r\n\
             :find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n",
            "@\"%~dp0\\node_modules\\a\\a.exe\"   %*\r\n",
            "@SETLOCAL\r\n@\"%~dp0\\node_modules\\a\\a.exe\"   %*\r\n",
        ] {
            assert_eq!(batch::parse(native), Some((target, false)), "{native}");
        }

        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path();
        fs::create_dir_all(bin.join("node_modules\\a\\bin")).unwrap();
        for name in ["node_modules\\a\\bin\\a.js", "node.exe", "a"] {
            fs::write(bin.join(name), "").unwrap();
        }
        fs::write(bin.join("a.cmd"), shim).unwrap();
        // The file without an extension is for Unix shells.
        assert_eq!(program_file(bin.join("a")), Some(bin.join("a.cmd")));
        let command = program_command(&bin.join("a"));
        assert_eq!(command.get_program(), bin.join("node.exe"));
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            [bin.join("node_modules\\a\\bin\\a.js")]
        );
    }

    #[test]
    fn a_path_gets_only_the_folders_it_lacks() {
        let add = |a: &str, b: &str| add_folders(a.as_ref(), b.as_ref());
        assert_eq!(
            add(
                r"C:\mine;C:\Windows\",
                r#"c:\windows;C:\New;;"C:\a;b";C:\new\"#
            ),
            r#"C:\mine;C:\Windows\;C:\New;"C:\a;b""#
        );
        assert_eq!(add("", r"C:\New"), r"C:\New");
        assert_eq!(add(r"C:\New", ""), r"C:\New");
    }

    #[test]
    fn windows_tells_the_variables_of_the_user() {
        let variables = user_variables().unwrap();
        let value = |name: &str| {
            let mut all = variables
                .iter()
                .filter(|(key, _)| key.eq_ignore_ascii_case(name));
            let value = all.next().map(|(_, value)| value.clone());
            assert!(all.next().is_none(), "{name}");
            value
        };
        assert_eq!(value("SystemRoot"), env::var_os("SystemRoot"));
        assert_eq!(value("USERPROFILE"), env::var_os("USERPROFILE"));
        assert!(value("PATH").is_some_and(|path| !path.is_empty()));
    }

    #[test]
    fn a_batch_file_of_the_user_runs_all_its_lines() {
        let start = "\"%~dp0\\claude-real.exe\" %*\r\n";
        assert!(batch::parse(start).is_some());
        for text in [
            format!("@echo off\r\nset HTTPS_PROXY=http://localhost:8080\r\n{start}"),
            format!("@set HTTPS_PROXY=http://localhost:8080& {start}"),
            format!("@echo off\r\n{start}echo done\r\n"),
            format!("@echo off\r\nif not defined CI {start}"),
            format!("@if defined CI \"%~dp0\\other.exe\" %*\r\n@{start}"),
            // Added to a launcher of npm.
            format!("@ECHO off\r\nCALL :find_dp0\r\nSET A=1\r\n{start}"),
        ] {
            assert_eq!(batch::parse(&text), None, "{text}");
        }
    }

    #[test]
    fn arguments_cannot_leave_a_batch_file() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("a b.cmd");
        fs::write(&script, "@echo \"%~1\" \"%~2\"\r\n").unwrap();
        let run = |args: &[&str]| {
            let args: Vec<_> = args.iter().map(OsString::from).collect();
            let line = batch::line(&script, &args)?;
            let line = line.to_str().unwrap().strip_prefix("cmd.exe ").unwrap();
            let output = Command::new(system("cmd.exe").unwrap())
                .raw_arg(line)
                .output()?;
            io::Result::Ok(String::from_utf8(output.stdout).unwrap())
        };
        assert_eq!(
            run(&["a&echo b", "c\\"]).unwrap(),
            "\"a&echo b\" \"c\\\\\"\r\n"
        );
        assert_eq!(run(&["^|>x", ""]).unwrap(), "\"^|>x\" \"\"\r\n");
        for text in ["\"&calc", "%PATH%", "a\nb"] {
            assert_eq!(run(&[text]).unwrap_err().kind(), ErrorKind::InvalidInput);
        }
    }

    #[test]
    fn the_system_has_a_default_shell() {
        let shells = shells();
        assert!(shells.iter().any(|shell| shell.name == "Command Prompt"));
        for shell in shells {
            assert!(Path::new(&shell.argv[0]).is_absolute(), "{shell:?}");
        }
    }

    #[test]
    fn locks_do_not_stop_readers() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(b"text").unwrap();
        let other = fs::File::options()
            .read(true)
            .write(true)
            .open(file.path())
            .unwrap();
        file::lock(file.as_file()).unwrap();
        assert!(matches!(
            file::try_lock_shared(&other),
            Err(fs::TryLockError::WouldBlock)
        ));
        let mut text = [0; 4];
        file::read_exact_at(&other, &mut text, 0).unwrap();
        assert_eq!(&text, b"text");
        file::unlock(file.as_file()).unwrap();
        file::try_lock_shared(&other).unwrap();
    }
}
