//! Rules that Linux and macOS share. The files of both systems reexport them.
use crate::{Shell, platform::SocketFile};
use rustix::{
    fs::{Access, Mode, OFlags, access, open},
    process::{geteuid, getuid, setsid},
};
use socket2::{Domain, SockAddr, Socket, Type};
use std::{
    env,
    ffi::OsString,
    fs,
    io::{self, ErrorKind, Read},
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, MetadataExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command},
};

pub use std::os::unix::net::{UnixListener, UnixStream};

pub const NODE: &str = "node";

pub fn home() -> Option<PathBuf> {
    env::var_os("HOME").map(PathBuf::from)
}

/// The folders in which this process looks for programs.
pub fn search_path() -> OsString {
    env::var_os("PATH").unwrap_or_default()
}

/// Parent of the user's settings when XDG_CONFIG_HOME is unset.
pub fn config_home() -> Option<PathBuf> {
    env::home_dir().map(|home| home.join(".config"))
}

/// The runtime directory of an application in a directory for all users.
pub fn runtime_name(app: &str) -> String {
    format!("{app}-{}", getuid().as_raw())
}

pub fn fold_case(path: PathBuf) -> PathBuf {
    path
}

/// This file if it is a program.
pub fn program_file(path: PathBuf) -> Option<PathBuf> {
    (path.is_file() && access(&path, Access::EXEC_OK).is_ok()).then_some(path)
}

pub fn program_command(program: &Path) -> Command {
    Command::new(program)
}

/// The file name of a program in an installation.
pub fn program_name(name: &str) -> String {
    name.into()
}

/// Installed shells to offer beside the user's own. Only Windows has several
/// kinds without a common place that lists them.
pub fn shells() -> Vec<Shell> {
    Vec::new()
}

/// Windows shows a console for a program that wants one. Prevent that.
pub fn without_console(command: &mut Command) -> &mut Command {
    command
}

/// Replace this process. Returns only an error.
pub fn exec(command: &mut Command) -> io::Error {
    command.exec()
}

pub fn random<const N: usize>() -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// Open the private runtime directory for the daemon or a window listener.
/// The file can be locked.
pub fn private_dir(path: &Path) -> io::Result<fs::File> {
    fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(path)?;
    let dir = open(
        path,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let dir = fs::File::from(dir);
    let meta = dir.metadata()?;
    if meta.uid() != getuid().as_raw() || meta.mode() & 0o077 != 0 {
        return Err(io::Error::new(
            ErrorKind::PermissionDenied,
            format!(
                "Use a private runtime directory owned by you (mode 0700): {}",
                path.display()
            ),
        ));
    }
    Ok(dir)
}

/// Whether only this user can open a directory.
pub fn is_private(path: &Path) -> io::Result<bool> {
    let meta = path.metadata()?;
    Ok(meta.mode() & 0o077 == 0 && meta.uid() == geteuid().as_raw())
}

/// Whether this process has rights that the user's other programs lack.
pub fn privileged() -> bool {
    geteuid().is_root()
}

/// Start a program that outlives this one and its terminal.
pub fn spawn_service(command: &mut Command) -> io::Result<Child> {
    // SAFETY: setsid is async-signal-safe. Keep the service independent of
    // the invoking shell's controlling terminal and foreground process group.
    unsafe {
        command.pre_exec(|| setsid().map(|_| ()).map_err(Into::into));
    }
    command.spawn()
}

/// Let the desktop take the place of this process. Returns only an error.
pub fn hand_over(command: &mut Command) -> io::Error {
    command.exec()
}

/// The file whose lock protects changes in a directory.
pub fn open_dir(path: &Path) -> io::Result<fs::File> {
    fs::File::open(path)
}

pub fn connect(path: &Path) -> io::Result<UnixStream> {
    // On Linux a blocking Unix connect waits indefinitely on a full listen
    // queue. SO_RCVTIMEO and SO_SNDTIMEO on an established stream are too late.
    let socket = Socket::new(Domain::UNIX, Type::STREAM, None)?;
    socket.set_nonblocking(true)?;
    socket.connect(&SockAddr::unix(path)?)?;
    socket.set_nonblocking(false)?;
    Ok(std::os::fd::OwnedFd::from(socket).into())
}

pub fn is_socket(entry: &fs::DirEntry) -> bool {
    entry.file_type().is_ok_and(|kind| kind.is_socket())
}

impl SocketFile {
    pub fn is_own_socket(&self) -> bool {
        self.metadata()
            .is_ok_and(|m| m.file_type().is_socket() && m.uid() == getuid().as_raw())
    }

    /// Whether this is still the file at this path and not a later one.
    pub fn is_at(&self, path: &Path) -> bool {
        matches!(
            (self.metadata(), path.symlink_metadata()),
            (Ok(a), Ok(b)) if (a.dev(), a.ino()) == (b.dev(), b.ino())
        )
    }
}

/// Private files and their locks.
pub mod file {
    use std::{
        fs::{File, Metadata, OpenOptions, TryLockError},
        io,
        os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt},
    };

    /// A new file is only for this user.
    pub fn private(options: &mut OpenOptions) -> &mut OpenOptions {
        options.mode(0o600)
    }

    /// Refuse a link and never wait for the other end of a pipe.
    pub fn no_follow(options: &mut OpenOptions) -> &mut OpenOptions {
        options.custom_flags(
            (rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32,
        )
    }

    /// Follow a link but never wait for the other end of a pipe.
    pub fn no_wait(options: &mut OpenOptions) -> &mut OpenOptions {
        options.custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32)
    }

    pub fn read_exact_at(file: &File, data: &mut [u8], offset: u64) -> io::Result<()> {
        file.read_exact_at(data, offset)
    }

    pub fn write_all_at(file: &File, data: &[u8], offset: u64) -> io::Result<()> {
        file.write_all_at(data, offset)
    }

    /// The device and number of a file and the time of its last change.
    pub fn identity(info: &Metadata) -> (u64, u64, (i64, i64)) {
        (info.dev(), info.ino(), (info.ctime(), info.ctime_nsec()))
    }

    /// Locks that only cooperating programs notice.
    pub fn lock(file: &File) -> io::Result<()> {
        file.lock()
    }

    pub fn lock_shared(file: &File) -> io::Result<()> {
        file.lock_shared()
    }

    pub fn try_lock_shared(file: &File) -> Result<(), TryLockError> {
        file.try_lock_shared()
    }

    pub fn unlock(file: &File) -> io::Result<()> {
        file.unlock()
    }
}
