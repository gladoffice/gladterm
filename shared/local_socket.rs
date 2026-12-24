//! Unix sockets for the asynchronous programs. Tokio has none on Windows.
#![allow(dead_code)]
use std::{io, path::Path};

#[cfg(unix)]
#[allow(unused_imports)]
pub use tokio::net::{UnixListener, UnixStream};
#[cfg(windows)]
#[allow(unused_imports)]
pub use windows::{UnixListener, UnixStream};

pub async fn connect(path: &Path) -> io::Result<UnixStream> {
    #[cfg(unix)]
    return UnixStream::connect(path).await;
    #[cfg(windows)]
    windows::adopt(gladterm_control::stream(path)?)
}

/// The process at the other end.
pub fn peer_pid(stream: &UnixStream) -> io::Result<u32> {
    #[cfg(unix)]
    let pid = stream
        .peer_cred()?
        .pid()
        .and_then(|pid| pid.try_into().ok());
    #[cfg(windows)]
    let pid = Some(gladterm_control::peer_pid(stream)?).filter(|pid| *pid != 0);
    pid.ok_or_else(|| io::Error::other("Cannot identify the calling process."))
}

/// Whether a listener can go on after this error once others release resources.
pub fn exhausted(error: &io::Error) -> bool {
    #[cfg(unix)]
    let codes = [libc::EMFILE, libc::ENFILE, libc::ENOBUFS, libc::ENOMEM];
    // WSAEMFILE, WSAENOBUFS
    #[cfg(windows)]
    let codes = [10024, 10055];
    error
        .raw_os_error()
        .is_some_and(|code| codes.contains(&code))
}

#[cfg(windows)]
mod windows {
    use std::{io, net::TcpStream, path::Path};
    use tokio::io::Interest;

    /// Windows waits for all kinds of stream sockets in the same way, and
    /// nothing here asks for an address.
    pub type UnixStream = tokio::net::TcpStream;

    pub fn adopt(stream: gladterm_control::UnixStream) -> io::Result<UnixStream> {
        stream.set_nonblocking(true)?;
        UnixStream::from_std(stream.into())
    }

    pub struct UnixListener {
        socket: gladterm_control::UnixListener,
        /// A second handle that only waits. `TcpListener` would fail to read
        /// the address of a client.
        ready: UnixStream,
    }

    impl UnixListener {
        pub fn bind(path: impl AsRef<Path>) -> io::Result<Self> {
            use std::os::windows::io::OwnedSocket;
            let socket = gladterm_control::UnixListener::bind(path)?;
            socket.set_nonblocking(true)?;
            let ready = TcpStream::from(OwnedSocket::from(socket.try_clone()?));
            Ok(Self {
                socket,
                ready: UnixStream::from_std(ready)?,
            })
        }

        pub async fn accept(&self) -> io::Result<(UnixStream, ())> {
            let accept = || self.socket.accept();
            let (stream, _) = self.ready.async_io(Interest::READABLE, accept).await?;
            Ok((adopt(stream)?, ()))
        }
    }
}
