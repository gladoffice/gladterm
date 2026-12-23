//! Linux rules for sockets, paths and executables.
pub use crate::unix::*;
use rustix::fs::{Mode, OFlags, open};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

/// Program directories a desktop launch can miss on PATH.
pub fn program_dirs() -> Vec<PathBuf> {
    Vec::new()
}

/// This executable, with symbolic links resolved.
pub fn executable() -> io::Result<PathBuf> {
    env::current_exe()
}

/// Parent of the private runtime directory when XDG_RUNTIME_DIR is unset.
pub fn runtime_parent() -> PathBuf {
    "/tmp".into()
}

/// Identity of a socket. Holding the inode open prevents its reuse after unlink.
#[derive(Debug)]
pub struct SocketFile(fs::File);

impl SocketFile {
    pub fn open(path: &Path) -> io::Result<Self> {
        let flags = OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        Ok(Self(open(path, flags, Mode::empty())?.into()))
    }

    pub fn metadata(&self) -> io::Result<fs::Metadata> {
        self.0.metadata()
    }
}

/// Linux reports a full listen queue as WouldBlock, so a listener needs no mark.
pub struct Listening;

impl Listening {
    pub fn mark(_: &Path) -> io::Result<Self> {
        Ok(Self)
    }
}

pub fn remove_stale(socket: &Path) -> io::Result<()> {
    fs::remove_file(socket)
}

pub fn connect_error(_: &Path, error: io::Error) -> io::Error {
    error
}

/// The process at the other end of a connected socket.
pub fn peer_pid(socket: &UnixStream) -> io::Result<u32> {
    let peer = rustix::net::sockopt::socket_peercred(socket)?;
    Ok(peer.pid.as_raw_nonzero().get() as u32)
}
