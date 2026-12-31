//! The few requests that Chat makes to the local service of OpenCode. One
//! connection serves one request, because an answer can take long and the
//! service can restart at any time.
use super::Result;
use base64::prelude::*;
use gladterm_control::json::repair;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::{
    net::{IpAddr, SocketAddr},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
    time::{Instant, timeout, timeout_at},
};

/// Messages can contain whole pictures, which are skipped while reading.
const LARGEST: u64 = 64 * 1024 * 1024;
const HEAD: u64 = 64 * 1024;
const PATIENCE: Duration = Duration::from_secs(5);

/// Where the service listens, and its password. Neither is ever printed.
#[derive(Clone, PartialEq)]
pub struct Service {
    address: SocketAddr,
    authorization: String,
}

/// The service answered, but not with what was asked for.
#[derive(Debug, PartialEq)]
pub struct Status(pub u16);

impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "OpenCode answered with status {}.", self.0)
    }
}

impl std::error::Error for Status {}

/// The interface is not the one that we know.
#[derive(Debug)]
pub struct Strange;

impl std::fmt::Display for Strange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Unknown version of OpenCode.")
    }
}

impl std::error::Error for Strange {}

impl Service {
    /// Accept a plain address on this computer only. The password must not
    /// travel anywhere else.
    pub fn new(url: &str, password: &str) -> Option<Self> {
        let address: SocketAddr = url
            .strip_prefix("http://")?
            .trim_end_matches('/')
            .parse()
            .ok()?;
        let local = match address.ip() {
            IpAddr::V4(ip) => ip.is_loopback(),
            IpAddr::V6(ip) => ip.is_loopback(),
        };
        (local && address.port() != 0).then(|| Self {
            address,
            authorization: BASE64_STANDARD.encode(format!("opencode:{password}")),
        })
    }

    async fn open(&self, method: &str, path: &str, body: Option<&Value>) -> Result<(u16, Body)> {
        // An identifier of the service must not change the request.
        if !path.bytes().all(|c| c.is_ascii_graphic()) {
            return Err(Strange.into());
        }
        let mut stream = TcpStream::connect(self.address).await?;
        #[cfg(target_os = "linux")]
        listener::check(self.address)?;
        let body = body.map(Value::to_string).unwrap_or_default();
        let head = format!(
            "{method} {path} HTTP/1.1\r\nHost: {}\r\nAuthorization: Basic {}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            self.address,
            self.authorization,
            body.len()
        );
        stream.write_all(head.as_bytes()).await?;
        stream.write_all(body.as_bytes()).await?;
        Body::start(stream).await
    }

    async fn send(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Vec<u8>> {
        let (status, body) = self.open(method, path, body).await?;
        if !(200..300).contains(&status) {
            return Err(Status(status).into());
        }
        body.all().await
    }

    /// For what Chat only displays.
    pub async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        Ok(self.read(path).await?.0)
    }

    /// The answer, and whether half a character was replaced in it.
    pub async fn read<T: DeserializeOwned>(&self, path: &str) -> Result<(T, bool)> {
        let bytes = timeout(PATIENCE, self.send("GET", path, None))
            .await
            .map_err(|_| "OpenCode did not answer in time.")??;
        Ok(repair(&bytes)?)
    }

    /// Every change is sent once. An error other than `Status` leaves open
    /// whether it arrived.
    pub async fn change(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
        until: Instant,
    ) -> Result<()> {
        timeout_at(until, self.send(method, path, body))
            .await
            .map_err(|_| "OpenCode did not answer in time.")??;
        Ok(())
    }

    pub async fn events(&self, path: &str) -> Result<Events> {
        let (status, body) = timeout(PATIENCE, self.open("GET", path, None))
            .await
            .map_err(|_| "OpenCode did not answer in time.")??;
        match status {
            200 => {}
            // It does not know one of the events that we ask for.
            400 => return Err(Strange.into()),
            _ => return Err(Status(status).into()),
        }
        Ok(Events {
            body,
            line: Vec::new(),
        })
    }
}

/// The program that listens at an address of this computer.
#[cfg(target_os = "linux")]
mod listener {
    use std::{
        fs, io,
        net::{IpAddr, Ipv6Addr, SocketAddr},
    };

    /// Accept only a program of this user.
    pub fn check(address: SocketAddr) -> io::Result<()> {
        // SAFETY: this only returns a number.
        let user = unsafe { libc::getuid() };
        let mut table = fs::read_to_string("/proc/net/tcp")?;
        // Missing without IPv6.
        table += &fs::read_to_string("/proc/net/tcp6").unwrap_or_default();
        if owned(&table, address, user) {
            Ok(())
        } else {
            Err(io::ErrorKind::ConnectionRefused.into())
        }
    }

    pub fn owned(table: &str, address: SocketAddr, user: u32) -> bool {
        let mut owners = table
            .lines()
            .filter_map(listening)
            .filter(|(ip, port, _)| {
                *port == address.port()
                    && (*ip == address.ip().to_canonical() || ip.is_unspecified())
            })
            .map(|(.., owner)| owner)
            .peekable();
        owners.peek().is_some() && owners.all(|owner| owner == user)
    }

    /// Address, port and user of a line, if it is a listening socket.
    fn listening(line: &str) -> Option<(IpAddr, u16, u32)> {
        let mut fields = line.split_ascii_whitespace().skip(1);
        let (ip, port) = fields.next()?.split_once(':')?;
        let state = fields.nth(1)?;
        let owner = fields.nth(3)?.parse().ok()?;
        let port = u16::from_str_radix(port, 16).ok()?;
        // Each group of 32 bits has the byte order of this computer.
        let word = |i: usize| {
            let digits = ip.get(i * 8..i * 8 + 8)?;
            Some(u32::from_str_radix(digits, 16).ok()?.to_ne_bytes())
        };
        let ip = if ip.len() == 8 {
            IpAddr::from(word(0)?)
        } else {
            let words = [word(0)?, word(1)?, word(2)?, word(3)?];
            let bytes: [u8; 16] = words.concat().try_into().ok()?;
            IpAddr::from(Ipv6Addr::from(bytes)).to_canonical()
        };
        (state == "0A").then_some((ip, port, owner))
    }
}

struct Body {
    input: BufReader<TcpStream>,
    chunked: bool,
    /// Bytes left in this chunk, or in the whole answer.
    left: u64,
    /// The size of a chunk comes after the end of the one before.
    first: bool,
}

impl Body {
    async fn start(stream: TcpStream) -> Result<(u16, Self)> {
        let mut input = BufReader::new(stream);
        let mut budget = HEAD;
        let first = line(&mut input, &mut budget).await?;
        let status = first
            .strip_prefix("HTTP/1.1 ")
            .or_else(|| first.strip_prefix("HTTP/1.0 "))
            .and_then(|rest| rest.get(..3)?.parse().ok())
            .ok_or("OpenCode did not answer with HTTP.")?;
        let (mut chunked, mut length) = (false, None);
        loop {
            let header = line(&mut input, &mut budget).await?;
            if header.is_empty() {
                break;
            }
            let (name, value) = header.split_once(':').ok_or("Invalid HTTP header.")?;
            let value = value.trim();
            if name.eq_ignore_ascii_case("transfer-encoding") {
                chunked = value.eq_ignore_ascii_case("chunked");
            } else if name.eq_ignore_ascii_case("content-length") {
                length = Some(value.parse()?);
            }
        }
        let left = match length {
            _ if chunked || status == 204 => 0,
            Some(length) => length,
            // The connection closes after the answer.
            None => u64::MAX,
        };
        let body = Self {
            input,
            chunked,
            left,
            first: true,
        };
        Ok((status, body))
    }

    /// Add the next bytes. `false` is the end.
    async fn more(&mut self, out: &mut Vec<u8>) -> Result<bool> {
        if self.left == 0 {
            if !self.chunked {
                return Ok(false);
            }
            let mut budget = 1024;
            if !std::mem::take(&mut self.first) {
                line(&mut self.input, &mut budget).await?;
            }
            let size = line(&mut self.input, &mut budget).await?;
            let size = size.split(';').next().unwrap_or_default().trim();
            self.left = u64::from_str_radix(size, 16)?;
            if self.left == 0 {
                self.chunked = false;
                return Ok(false);
            }
        }
        let bytes = self.input.fill_buf().await?;
        if bytes.is_empty() {
            return if self.left == u64::MAX {
                Ok(false)
            } else {
                Err("OpenCode closed the connection.".into())
            };
        }
        let count = bytes.len().min(self.left.try_into().unwrap_or(usize::MAX));
        out.extend_from_slice(&bytes[..count]);
        self.input.consume(count);
        if self.left != u64::MAX {
            self.left -= count as u64;
        }
        Ok(true)
    }

    async fn all(mut self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        while self.more(&mut out).await? {
            if out.len() as u64 > LARGEST {
                return Err("This answer of OpenCode is too large.".into());
            }
        }
        Ok(out)
    }
}

async fn line(input: &mut BufReader<TcpStream>, budget: &mut u64) -> Result<String> {
    let mut bytes = Vec::new();
    let count = input.take(*budget).read_until(b'\n', &mut bytes).await? as u64;
    *budget -= count;
    if bytes.pop() != Some(b'\n') {
        return Err("Invalid HTTP answer.".into());
    }
    if bytes.last() == Some(&b'\r') {
        bytes.pop();
    }
    Ok(String::from_utf8(bytes)?)
}

/// Events of one `data:` line each, and whether half a character was replaced
/// in it. An event above the limit is `None`.
pub struct Events {
    body: Body,
    line: Vec<u8>,
}

impl Events {
    const LINE: usize = 4 * 1024 * 1024;

    pub async fn next(&mut self) -> Result<Option<(Value, bool)>> {
        let mut from = 0;
        let mut skipped = false;
        loop {
            if let Some(end) = memchr::memchr(b'\n', &self.line[from..]) {
                let rest = self.line.split_off(from + end + 1);
                let line = std::mem::replace(&mut self.line, rest);
                from = 0;
                if std::mem::take(&mut skipped) {
                    return Ok(None);
                }
                // Other lines are comments that keep the connection open.
                if let Some(data) = line.strip_prefix(b"data:") {
                    return Ok(Some(repair(data)?));
                }
                continue;
            }
            from = self.line.len();
            if from > Self::LINE {
                self.line = Vec::new();
                from = 0;
                skipped = true;
            }
            if !self.body.more(&mut self.line).await? {
                return Err("OpenCode closed the connection.".into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tokio::net::TcpListener;

    #[test]
    fn the_password_stays_on_this_computer() {
        for url in ["http://127.0.0.1:49374", "http://[::1]:80/"] {
            assert!(Service::new(url, "x").is_some(), "{url}");
        }
        for url in [
            "http://192.0.2.1:80",
            "http://localhost:80",
            "https://127.0.0.1:80",
            "http://127.0.0.1:80@192.0.2.1:80",
            "http://127.0.0.1:80/other",
            "http://127.0.0.1",
        ] {
            assert!(Service::new(url, "x").is_none(), "{url}");
        }
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn only_a_listener_of_this_user_counts() {
        for address in ["127.0.0.1:0", "[::1]:0"] {
            let Ok(socket) = TcpListener::bind(address).await else {
                continue; // no IPv6 here
            };
            let address = socket.local_addr().unwrap();
            assert!(listener::check(address).is_ok(), "{address}");
            drop(socket);
            assert!(listener::check(address).is_err(), "{address}");
        }
        if cfg!(target_endian = "little") {
            let line = |ip: &str, state, user| {
                format!("0: {ip}:0050 00000000:0000 {state} 0:0 00:0 0 {user} 0 1\n")
            };
            let address = "127.0.0.1:80".parse().unwrap();
            let owned = |table: String| listener::owned(&table, address, 7);
            let ours = line("0100007F", "0A", 7);
            assert!(owned(ours.clone()));
            assert!(!owned(line("0100007F", "0A", 8)));
            assert!(!owned(line("0100007F", "01", 7)));
            let all = "00000000000000000000000000000000";
            assert!(!owned(ours + &line(all, "0A", 8)));
        }
    }

    async fn answers(parts: &'static [&'static str]) -> Service {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = [0; 4096];
            let _ = stream.read(&mut request).await.unwrap();
            for part in parts {
                stream.write_all(part.as_bytes()).await.unwrap();
                stream.flush().await.unwrap();
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        });
        Service::new(&format!("http://{address}"), "x").unwrap()
    }

    #[tokio::test]
    async fn answers_can_arrive_in_any_pieces() {
        let service = answers(&[
            "HTTP/1.1 200 OK\r\ncontent-",
            "length: 7\r\n\r\n{\"a\"",
            ":1}!",
        ]);
        assert_eq!(service.await.get::<Value>("/").await.unwrap()["a"], 1);
        let service = answers(&[
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\n{\"a",
            "\r\n4\r\n\":1}\r\n0\r\n\r\n",
        ]);
        assert_eq!(service.await.get::<Value>("/").await.unwrap()["a"], 1);
        let service = answers(&["HTTP/1.1 404 Not Found\r\ncontent-length: 2\r\n\r\n{}"]);
        let error = service.await.get::<Value>("/").await.unwrap_err();
        assert_eq!(error.downcast_ref::<Status>(), Some(&Status(404)));
        let service = answers(&["HTTP/1.1 200 OK\r\ncontent-length: 9\r\n\r\n{}"]);
        assert!(service.await.get::<Value>("/").await.is_err());
    }

    #[tokio::test]
    async fn events_are_lines_across_chunks() {
        let service = answers(&[
            "HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n6\r\ndata: \r\n",
            "8\r\n{\"n\":1}\n\r\n1\r\n\n\r\n",
            // JavaScript can cut a text inside a character.
            "15\r\ndata: {\"n\":\"\\ud83d\"}\n\r\n",
            "b\r\n: keep\n\ndat\r\nb\r\na: {\"n\":2}\n\r\n0\r\n\r\n",
        ])
        .await;
        let mut events = service.events("/").await.unwrap();
        for (n, damaged) in [
            (json!(1), false),
            (json!("\u{fffd}"), true),
            (json!(2), false),
        ] {
            let event = events.next().await.unwrap().unwrap();
            assert_eq!(event, (json!({"n": n}), damaged));
        }
        assert!(events.next().await.is_err());
    }
}
