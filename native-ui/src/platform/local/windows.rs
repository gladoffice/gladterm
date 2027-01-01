//! Local byte transport. Windows waits for a Unix socket as for every other
//! stream socket, so the same type also carries a port that ssh forwards.
use async_io::Async;
use gladterm_control::{UnixListener, UnixStream};
use std::{
    io,
    net::TcpStream,
    os::windows::io::{AsRawSocket, BorrowedSocket},
    path::Path,
};

pub type Stream = Async<TcpStream>;

pub async fn connect(path: &str) -> io::Result<Stream> {
    // The host list and the ssh route name a local port like this.
    if let Some(address) = path.strip_prefix(PORT) {
        let address: std::net::SocketAddr = address.parse().map_err(io::Error::other)?;
        return Stream::connect(address).await;
    }
    // A local connection is refused or ready at once.
    adopt(gladterm_control::stream(Path::new(path))?)
}

/// Marks an address of this computer instead of a socket file.
pub const PORT: &str = "tcp:";

fn adopt(stream: UnixStream) -> io::Result<Stream> {
    Stream::new(stream.into())
}

pub struct Listener {
    socket: UnixListener,
    /// A second handle that only waits.
    ready: Async<TcpStream>,
}

impl Listener {
    pub fn new(socket: UnixListener) -> io::Result<Self> {
        socket.set_nonblocking(true)?;
        // SAFETY: the socket stays open until the copy exists.
        let copy = unsafe { BorrowedSocket::borrow_raw(socket.as_raw_socket()) };
        let ready = Async::new(copy.try_clone_to_owned()?.into())?;
        Ok(Self { socket, ready })
    }

    pub async fn accept(&self) -> io::Result<Stream> {
        loop {
            match self.socket.accept() {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => self.ready.readable().await?,
                // The client has already gone. Windows documents a reset for it.
                Err(e) if e.kind() == io::ErrorKind::ConnectionReset => {}
                result => return adopt(result?.0),
            }
        }
    }
}

pub(super) fn peer(stream: &Stream) -> io::Result<u32> {
    gladterm_control::peer_pid(stream.get_ref())
}

/// The host is another system. This is the first user of a Linux host.
pub(super) fn remote_user() -> u32 {
    1000
}

#[cfg(test)]
pub fn pair() -> io::Result<(Stream, Stream)> {
    let (near, far) = UnixStream::pair()?;
    Ok((adopt(near)?, adopt(far)?))
}
