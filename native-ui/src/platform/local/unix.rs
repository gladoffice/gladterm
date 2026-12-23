//! Unix sockets of Linux and macOS.
use async_io::Async;
use std::{
    io,
    os::{
        fd::AsRawFd,
        unix::net::{UnixListener, UnixStream},
    },
};

pub type Stream = Async<UnixStream>;

pub async fn connect(path: &str) -> io::Result<Stream> {
    Stream::connect(path).await
}

pub struct Listener(Async<UnixListener>);

impl Listener {
    pub fn new(socket: UnixListener) -> io::Result<Self> {
        Ok(Self(Async::new(socket)?))
    }

    pub async fn accept(&self) -> io::Result<Stream> {
        Ok(self.0.accept().await?.0)
    }
}

#[cfg(target_os = "macos")]
pub(super) fn peer(stream: &Stream) -> io::Result<u32> {
    // SAFETY: macOS writes a pid_t for LOCAL_PEERPID.
    unsafe { option::<libc::pid_t>(stream, libc::SOL_LOCAL, libc::LOCAL_PEERPID) }
        .map(|pid| pid as u32)
}

#[cfg(not(target_os = "macos"))]
pub(super) fn peer(stream: &Stream) -> io::Result<u32> {
    // SAFETY: Linux writes a ucred for SO_PEERCRED.
    unsafe { option::<libc::ucred>(stream, libc::SOL_SOCKET, libc::SO_PEERCRED) }
        .map(|peer| peer.pid as u32)
}

/// # Safety
/// T must be the plain C type that the system writes for this option.
unsafe fn option<T>(stream: &Stream, level: i32, name: i32) -> io::Result<T> {
    let mut value = std::mem::MaybeUninit::<T>::uninit();
    let mut len = size_of::<T>() as libc::socklen_t;
    // SAFETY: the system writes at most len bytes and fills in the value on success.
    unsafe {
        if libc::getsockopt(
            stream.as_raw_fd(),
            level,
            name,
            value.as_mut_ptr().cast(),
            &mut len,
        ) != 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(value.assume_init())
    }
}

/// The first user of a Linux host is 1000, but 501 on macOS.
pub(super) fn remote_user() -> u32 {
    if cfg!(target_os = "macos") {
        1000
    } else {
        // SAFETY: getuid has no preconditions.
        unsafe { libc::getuid() }
    }
}

#[cfg(test)]
pub fn pair() -> io::Result<(Stream, Stream)> {
    Stream::pair()
}
