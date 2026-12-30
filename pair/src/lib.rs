//! An invitation is a one-use bearer secret. Keep it off the wire and out of
//! logs. The caller owns expiration and must retire it on successful accept.
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use rustls::{ClientConfig, RootCertStore, crypto::ring, pki_types::DnsName};
use std::{
    io::{self, Cursor, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs},
    time::{Duration, Instant},
};
use tungstenite::{
    Connector, Message, WebSocket, accept_with_config, client_tls_with_config, http::Uri,
    protocol::WebSocketConfig, stream::MaybeTlsStream,
};

type Socket = WebSocket<MaybeTlsStream<Timed>>;
const PREFIX: &str = "gladterm://pair/";
const HANDSHAKE: Duration = Duration::from_secs(5);
// A slow phone or host may use the full wait for its upgrade, key and proof.
const ACCEPT: Duration = Duration::from_secs(15);
const MAX: usize = u16::MAX as usize; // Noise ciphertext limit, including the 16-byte tag.

pub struct Invitation {
    endpoint: Uri,
    key: [u8; 32],
}

// Both phone targets use ring. Select it explicitly when other libraries
// also enable a different rustls provider.
#[allow(deprecated)]
fn provider() -> rustls::crypto::CryptoProvider {
    ring::default_provider()
}

fn invalid() -> io::Error {
    io::Error::other("Invalid invitation. Scan a new code from GladTerm.")
}

fn endpoint(url: &str) -> io::Result<Uri> {
    let uri: Uri = url.parse().map_err(|_| invalid())?;
    let host = uri.host().ok_or_else(invalid)?;
    let auth = uri.authority().ok_or_else(invalid)?;
    if uri.path() != "/"
        || uri.query().is_some()
        || auth.as_str().contains('@')
        || (auth.as_str() != host && uri.port_u16().is_none())
        || uri.port_u16() == Some(0)
        || url.contains('#')
    {
        return Err(invalid());
    }
    let local = host
        .parse::<Ipv4Addr>()
        .is_ok_and(|ip| ip.is_private() || ip.is_loopback() || ip.is_link_local());
    match uri.scheme_str() {
        Some("ws") if local => Ok(uri),
        Some("wss") if DnsName::try_from(host).is_ok() => Ok(uri),
        _ => Err(invalid()),
    }
}

impl Invitation {
    pub fn new(url: &str) -> io::Result<Self> {
        let mut key = [0; 32];
        provider()
            .secure_random
            .fill(&mut key)
            .map_err(|_| io::Error::other("Cannot generate a pairing secret"))?;
        Ok(Self {
            endpoint: endpoint(url)?,
            key,
        })
    }

    pub fn code(&self) -> String {
        format!(
            "{PREFIX}{}#{}",
            B64.encode(self.endpoint.to_string()),
            B64.encode(self.key)
        )
    }

    pub fn parse(code: &str) -> io::Result<Self> {
        let (url, secret) = code
            .trim()
            .strip_prefix(PREFIX)
            .and_then(|s| s.split_once('#'))
            .ok_or_else(invalid)?;
        let url = B64.decode(url).map_err(|_| invalid())?;
        let key = B64
            .decode(secret)
            .map_err(|_| invalid())?
            .try_into()
            .map_err(|_| invalid())?;
        Ok(Self {
            endpoint: endpoint(std::str::from_utf8(&url).map_err(|_| invalid())?)?,
            key,
        })
    }

    pub fn connect(&self) -> io::Result<Stream> {
        self.connect_with_roots(|| {
            RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned())
        })
    }

    fn connect_with_roots(&self, roots: impl FnOnce() -> RootCertStore) -> io::Result<Stream> {
        let secure = self.endpoint.scheme_str() == Some("wss");
        let port = self
            .endpoint
            .port_u16()
            .unwrap_or(if secure { 443 } else { 80 });
        let addrs: Vec<_> = (self.endpoint.host().unwrap(), port)
            .to_socket_addrs()?
            .collect();
        let tcp = reach(&addrs).ok_or_else(|| {
            io::Error::other("Cannot reach GladTerm. Check your Wi-Fi or tunnel and scan again.")
        })?;
        prepare(&tcp)?;
        let connector = secure.then(|| {
            let config = ClientConfig::builder_with_provider(provider().into())
                .with_safe_default_protocol_versions()
                .unwrap()
                .with_root_certificates(roots())
                .with_no_client_auth();
            Connector::Rustls(config.into())
        });
        let tcp = Timed {
            tcp,
            deadline: Some(Instant::now() + ACCEPT),
            step: HANDSHAKE,
        };
        let (socket, _) =
            client_tls_with_config(self.endpoint.clone(), tcp, Some(config()), connector).map_err(
                |_| io::Error::other("Cannot open a WebSocket. Check the host or tunnel settings."),
            )?;
        self.authenticate(socket, true)
    }

    pub fn accept(&self, tcp: TcpStream) -> io::Result<Stream> {
        prepare(&tcp)?;
        let tcp = Timed {
            tcp,
            deadline: Some(Instant::now() + ACCEPT),
            step: HANDSHAKE,
        };
        let socket = accept_with_config(MaybeTlsStream::Plain(tcp), Some(config()))
            .map_err(|_| io::Error::other("Expected a GladTerm WebSocket connection"))?;
        self.authenticate(socket, false)
    }

    fn authenticate(&self, mut socket: Socket, client: bool) -> io::Result<Stream> {
        let builder = snow::Builder::new("Noise_NNpsk0_25519_ChaChaPoly_SHA256".parse().unwrap())
            .prologue(b"GladTerm pair v1")
            .map_err(io::Error::other)?
            .psk(0, &self.key)
            .map_err(io::Error::other)?;
        let mut handshake = if client {
            builder.build_initiator()
        } else {
            builder.build_responder()
        }
        .map_err(io::Error::other)?;
        let mut buf = [0; 128];
        for send in [client, !client] {
            if send {
                let n = handshake
                    .write_message(&[], &mut buf)
                    .map_err(io::Error::other)?;
                socket
                    .send(Message::binary(buf[..n].to_vec()))
                    .map_err(io::Error::other)?;
            } else {
                let msg = binary(&mut socket)?;
                handshake
                    .read_message(&msg, &mut [])
                    .map_err(|_| invalid())?;
            }
        }
        let mut stream = Stream {
            socket,
            noise: handshake.into_transport_mode().map_err(io::Error::other)?,
            pending: Cursor::default(),
        };
        // Require proof of the fresh session keys before consuming an invitation.
        if client {
            stream.write_all(b"pair")?;
        } else {
            let mut proof = [0; 4];
            stream.read_exact(&mut proof)?;
            if &proof != b"pair" {
                return Err(invalid());
            }
        }
        stream.set_timeout(Duration::from_secs(30))?;
        Ok(stream)
    }
}

/// Try each address in turn. A silent one leaves the others their share of the time.
fn reach(addrs: &[SocketAddr]) -> Option<TcpStream> {
    let deadline = Instant::now() + HANDSHAKE;
    (1..=addrs.len() as u32)
        .rev()
        .zip(addrs)
        .find_map(|(left, addr)| {
            let time = deadline.saturating_duration_since(Instant::now()) / left;
            TcpStream::connect_timeout(addr, time).ok()
        })
}

/// While a deadline is set, slow or partial traffic cannot extend it.
struct Timed {
    tcp: TcpStream,
    deadline: Option<Instant>,
    /// The longest silence before that.
    step: Duration,
}

impl Timed {
    fn limit(&self) -> io::Result<()> {
        if let Some(deadline) = self.deadline {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            self.set_timeout(left.min(self.step))?;
        }
        Ok(())
    }

    fn set_timeout(&self, timeout: Duration) -> io::Result<()> {
        self.tcp.set_read_timeout(Some(timeout))?;
        self.tcp.set_write_timeout(Some(timeout))
    }
}

impl Read for Timed {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.limit()?;
        self.tcp.read(buf)
    }
}

impl Write for Timed {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.limit()?;
        self.tcp.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.tcp.flush()
    }
}

fn timed(socket: &mut Socket) -> &mut Timed {
    match socket.get_mut() {
        MaybeTlsStream::Plain(tcp) => tcp,
        MaybeTlsStream::Rustls(tls) => &mut tls.sock,
        _ => unreachable!(),
    }
}

fn prepare(tcp: &TcpStream) -> io::Result<()> {
    tcp.set_nodelay(true)?;
    tcp.set_read_timeout(Some(HANDSHAKE))?;
    tcp.set_write_timeout(Some(HANDSHAKE))
}

fn config() -> WebSocketConfig {
    WebSocketConfig::default()
        .read_buffer_size(8192)
        .write_buffer_size(0)
        .max_message_size(Some(MAX))
        .max_frame_size(Some(MAX))
}

fn binary(socket: &mut Socket) -> io::Result<tungstenite::Bytes> {
    let start = Instant::now();
    let timeout = timed(socket).tcp.read_timeout()?;
    loop {
        match socket.read().map_err(|error| match error {
            tungstenite::Error::Io(error) => error,
            other => io::Error::other(other),
        })? {
            Message::Binary(bytes) => return Ok(bytes),
            // Keepalives from a peer or proxy do not count as a message.
            Message::Ping(_) | Message::Pong(_)
                if timeout.is_none_or(|limit| start.elapsed() < limit) => {}
            Message::Ping(_) | Message::Pong(_) => return Err(io::ErrorKind::TimedOut.into()),
            Message::Close(_) => return Err(io::ErrorKind::UnexpectedEof.into()),
            _ => return Err(invalid()),
        }
    }
}

pub struct Stream {
    socket: Socket,
    noise: snow::TransportState,
    pending: Cursor<Vec<u8>>,
}

impl Stream {
    /// Limit each read and write from now on.
    pub fn set_timeout(&mut self, timeout: Duration) -> io::Result<()> {
        let tcp = timed(&mut self.socket);
        tcp.deadline = None;
        tcp.set_timeout(timeout)
    }

    /// Limit everything from now on together, such as a request and its reply.
    pub fn set_deadline(&mut self, limit: Duration) {
        let tcp = timed(&mut self.socket);
        tcp.deadline = Some(Instant::now() + limit);
        tcp.step = limit;
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if self.pending.position() == self.pending.get_ref().len() as u64 {
            let msg = binary(&mut self.socket)?;
            let mut data = vec![0; msg.len()];
            let len = self
                .noise
                .read_message(&msg, &mut data)
                .map_err(io::Error::other)?;
            if len == 0 {
                return Err(invalid());
            }
            data.truncate(len);
            self.pending = Cursor::new(data);
        }
        self.pending.read(buf)
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = buf.len().min(MAX - 16);
        if n == 0 {
            return Ok(0);
        }
        let mut data = vec![0; n + 16];
        self.noise
            .write_message(&buf[..n], &mut data)
            .map_err(io::Error::other)?;
        self.socket
            .send(Message::binary(data))
            .map_err(io::Error::other)?;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tunnel;

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn a_silent_address_leaves_time_for_the_next() {
        // Linux drops new connections while the queue of a listener is full.
        let silent = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = silent.local_addr().unwrap();
        let mut queue = Vec::new();
        while let Ok(tcp) = TcpStream::connect_timeout(&addr, Duration::from_millis(200)) {
            queue.push(tcp);
            assert!(queue.len() < 10_000);
        }
        let open = TcpListener::bind("127.0.0.1:0").unwrap();
        let open_addr = open.local_addr().unwrap();
        let found = reach(&[addr, open_addr]).unwrap();
        assert_eq!(found.peer_addr().unwrap(), open_addr);
    }
}
