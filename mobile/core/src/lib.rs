//! One paired or SSH connection to the restricted mobile bridge. UI callers
//! serialize operations off the main thread and discard the object on disconnect.
use gladterm_pair::{Invitation, Stream};
use russh::{
    ChannelStream, Preferred, client,
    keys::{Algorithm, HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKeyOrCertificate},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    borrow::Cow,
    collections::HashSet,
    fmt::Display,
    io::{self, BufRead, Read, Write},
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    runtime::Runtime,
    time::timeout,
};

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum MobileError {
    #[error("{reason}")]
    Disconnected { reason: String },
    #[error("{reason}")]
    Rejected { reason: String },
}
type Result<T> = std::result::Result<T, MobileError>;

// Both apps translate these fixed sentences. See mobile/tests/messages.py.
fn disconnected(sentence: &'static str) -> MobileError {
    MobileError::Disconnected {
        reason: sentence.into(),
    }
}

// The apps translate the first line and show the detail as received.
fn failed(sentence: &'static str, detail: impl Display) -> MobileError {
    MobileError::Disconnected {
        reason: format!("{sentence}\n{detail}"),
    }
}

fn key_failed(error: impl Display) -> MobileError {
    failed("Could not create a device key.", error)
}

fn session_refused(error: impl Display) -> MobileError {
    failed(
        "Could not open an SSH session. Check the SSH settings and this device’s authorization line on the host.",
        error,
    )
}

fn pairing_failed(error: impl Display) -> MobileError {
    failed(
        "Could not connect. Check the network and scan a new code from GladTerm.",
        error,
    )
}

fn lost(error: impl Display) -> MobileError {
    failed(
        "Connection lost. Reconnect and check the screen. Sent input may have taken effect.",
        error,
    )
}

fn unreadable(error: impl Display) -> MobileError {
    failed(
        "Could not read the host’s reply. Update GladTerm on the phone and the host.",
        error,
    )
}

#[derive(uniffi::Record)]
pub struct Identity {
    pub public_key: String,
    pub secret: String,
}
#[derive(uniffi::Record, Deserialize)]
pub struct Catalog {
    pub writable: bool,
    pub entries: Vec<SessionInfo>,
}
#[derive(uniffi::Record, Deserialize)]
pub struct SessionInfo {
    pub id: u64,
    pub pid: u32,
    pub controlled: bool,
    pub program: Option<String>,
    pub state: String,
}

#[derive(uniffi::Enum, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TerminalKey {
    Escape,
    Interrupt,
    Enter,
    Tab,
    Left,
    Up,
    Down,
    Right,
}

#[derive(uniffi::Record, Deserialize)]
pub struct Snapshot {
    pub text: String,
    pub revision: u64,
    pub offset: u32,
    pub controlled: bool,
    pub exit: Option<String>,
}

#[uniffi::export]
pub fn generate_identity() -> Result<Identity> {
    let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).map_err(key_failed)?;
    Ok(Identity {
        public_key: key.public_key().to_openssh().map_err(key_failed)?,
        secret: key
            .to_openssh(ssh_key::LineEnding::LF)
            .map_err(key_failed)?
            .to_string(),
    })
}

enum ServerKey {
    Inspect(Arc<OnceLock<String>>),
    Pinned(String),
}

impl client::Handler for ServerKey {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        key: &PublicKeyOrCertificate,
    ) -> std::result::Result<bool, Self::Error> {
        let fingerprint = key.public_key().fingerprint(HashAlg::Sha256).to_string();
        Ok(match self {
            Self::Pinned(saved) => *saved == fingerprint,
            Self::Inspect(observed) => {
                let _ = observed.set(fingerprint);
                // Only complete key exchange. No credentials in this connection.
                true
            }
        })
    }
}

fn runtime() -> Result<Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| failed("Could not start the connection. Try again.", e))
}

async fn connect(host: &str, port: u16, key: ServerKey) -> Result<client::Handle<ServerKey>> {
    let config = client::Config {
        preferred: Preferred {
            key: Cow::Borrowed(&[Algorithm::Ed25519]),
            ..Default::default()
        },
        ..Default::default()
    };
    client::connect(Arc::new(config), (host, port), key)
        .await
        .map_err(|e| {
            if matches!(e, russh::Error::UnknownKey) {
                disconnected(
                    "Host fingerprint mismatch. Connection blocked. Verify the key on the host.",
                )
            } else {
                failed(
                    "SSH connection failed. Check the address, port and Ed25519 host key.",
                    e,
                )
            }
        })
}

/// How long most answers may take.
const ANSWER: Duration = Duration::from_secs(10);
/// How long the first screen may take. The host waits up to 30 seconds for a
/// terminal that is busy with its output.
const SCREEN: Duration = Duration::from_secs(35);

async fn timed<T>(
    limit: Duration,
    expired: MobileError,
    task: impl Future<Output = Result<T>>,
) -> Result<T> {
    timeout(limit, task).await.map_err(|_| expired)?
}

fn unreachable_host() -> MobileError {
    disconnected("The host did not respond. Check the address, port and network.")
}

#[uniffi::export]
pub fn host_fingerprint(host: String, port: u16) -> Result<String> {
    let observed = Arc::new(OnceLock::new());
    runtime()?.block_on(timed(
        ANSWER,
        unreachable_host(),
        connect(&host, port, ServerKey::Inspect(observed.clone())),
    ))?;
    observed
        .get()
        .cloned()
        .ok_or_else(|| disconnected("No host fingerprint received."))
}

struct Link {
    _ssh: client::Handle<ServerKey>,
    stream: BufReader<ChannelStream<client::Msg>>,
}

impl Link {
    async fn open(
        host: &str,
        port: u16,
        user: String,
        fingerprint: String,
        secret: &str,
    ) -> Result<Self> {
        let key = PrivateKey::from_openssh(secret).map_err(|_| {
            disconnected("Invalid device key. Create a new one under Device public key.")
        })?;
        let mut ssh = connect(host, port, ServerKey::Pinned(fingerprint)).await?;
        let key = PrivateKeyWithHashAlg::new(Arc::new(key), None);
        if !ssh
            .authenticate_publickey(user, key)
            .await
            .map_err(session_refused)?
            .success()
        {
            return Err(disconnected(
                "Authentication failed. Check the username and install this device’s authorization line on the host.",
            ));
        }
        let channel = ssh.channel_open_session().await.map_err(session_refused)?;
        // A restricted key replaces this with the exact command chosen on the host.
        channel
            .exec(true, "~/.local/bin/gladterm mobile")
            .await
            .map_err(session_refused)?;
        Ok(Self {
            _ssh: ssh,
            stream: BufReader::new(channel.into_stream()),
        })
    }

    async fn exchange(&mut self, bytes: &mut Vec<u8>) -> Result<()> {
        self.stream.get_mut().write_all(bytes).await.map_err(lost)?;
        bytes.clear();
        (&mut self.stream)
            .take(MAX_REPLY)
            .read_until(b'\n', bytes)
            .await
            .map_err(lost)?;
        Ok(())
    }
}

const MAX_REPLY: u64 = 16 * 1024 * 1024;

struct Ssh {
    link: Option<Link>,
    runtime: Runtime,
}

// russh schedules a channel-close task from ChannelStream::drop. Both FFI
// destructors and transport errors normally run outside the Tokio context.
impl Drop for Ssh {
    fn drop(&mut self) {
        let _entered = self.runtime.enter();
        self.link.take();
    }
}

enum Transport {
    Ssh(Box<Ssh>),
    Paired(Box<io::BufReader<Stream>>),
}

impl Transport {
    fn request(&mut self, request: Value) -> Result<Value> {
        let limit = match request["op"].as_str() {
            Some("watch" | "claim" | "release" | "live") => SCREEN,
            _ => ANSWER,
        };
        let mut bytes = request.to_string().into_bytes();
        bytes.push(b'\n');
        match self {
            Self::Ssh(ssh) => {
                let link = ssh.link.as_mut().expect("link lives until drop");
                let expired = disconnected(
                    "Connection timed out. Reconnect and check the screen. Sent input may have taken effect.",
                );
                ssh.runtime
                    .block_on(timed(limit, expired, link.exchange(&mut bytes)))?;
            }
            Self::Paired(stream) => {
                stream.get_mut().set_deadline(limit);
                stream.get_mut().write_all(&bytes).map_err(lost)?;
                bytes.clear();
                stream
                    .by_ref()
                    .take(MAX_REPLY)
                    .read_until(b'\n', &mut bytes)
                    .map_err(lost)?;
            }
        }
        if !bytes.ends_with(b"\n") {
            return Err(disconnected(
                "Host connection closed. Check that the host runs an updated GladTerm service.",
            ));
        }
        let mut value: Value = serde_json::from_slice(&bytes).map_err(unreadable)?;
        if let Some(reason) = value.get("error").and_then(Value::as_str) {
            return Err(MobileError::Rejected {
                reason: reason.to_string(),
            });
        }
        Ok(value["result"].take())
    }
}

#[derive(uniffi::Object)]
pub struct Mobile {
    link: Mutex<Option<Transport>>,
}

#[uniffi::export]
pub fn connect_pair(invitation: String) -> Result<Arc<Mobile>> {
    let offer = Invitation::parse(&invitation)
        .map_err(|_| disconnected("Invalid pairing code. Scan a new code from GladTerm."))?;
    let mut stream = offer.connect().map_err(|_| {
        disconnected("Could not connect. Check the network and scan a new code from GladTerm.")
    })?;
    stream.set_deadline(ANSWER);
    stream.write_all(b"mobile\n").map_err(pairing_failed)?;
    let mut reply = [0; 3];
    stream.read_exact(&mut reply).map_err(pairing_failed)?;
    if &reply != b"ok\n" {
        return Err(disconnected(
            "Pairing was not accepted. Scan a new code from GladTerm.",
        ));
    }
    Ok(Mobile::with_transport(Transport::Paired(Box::new(
        io::BufReader::new(stream),
    ))))
}

impl Mobile {
    fn with_transport(link: Transport) -> Arc<Self> {
        Arc::new(Self {
            link: Mutex::new(Some(link)),
        })
    }

    fn call<T: serde::de::DeserializeOwned>(&self, request: Value) -> Result<T> {
        let mut guard = self
            .link
            .lock()
            .map_err(|_| disconnected("Reconnect to continue."))?;
        let link = guard
            .as_mut()
            .ok_or_else(|| disconnected("Reconnect to continue."))?;
        let response = link
            .request(request)
            .and_then(|v| serde_json::from_value(v).map_err(unreadable));
        // A partial read or write makes the stream unusable. Never retry input.
        if matches!(response, Err(MobileError::Disconnected { .. })) {
            *guard = None;
        }
        response
    }
}

#[uniffi::export]
impl Mobile {
    #[uniffi::constructor]
    pub fn new(
        host: String,
        port: u16,
        user: String,
        fingerprint: String,
        secret: String,
    ) -> Result<Arc<Self>> {
        let runtime = runtime()?;
        let link = runtime.block_on(timed(
            ANSWER,
            unreachable_host(),
            Link::open(&host, port, user, fingerprint, &secret),
        ))?;
        Ok(Self::with_transport(Transport::Ssh(Box::new(Ssh {
            link: Some(link),
            runtime,
        }))))
    }

    pub fn sessions(&self) -> Result<Catalog> {
        let mut catalog: Catalog = self.call(json!({"op":"sessions"}))?;
        // The lists of the apps need a different ID for every entry.
        let mut seen = HashSet::new();
        catalog.entries.retain(|entry| seen.insert(entry.id));
        Ok(catalog)
    }
    pub fn watch(&self, id: u64) -> Result<Snapshot> {
        self.call(json!({"op":"watch","id":id}))
    }
    pub fn poll(&self) -> Result<Option<Snapshot>> {
        self.call(json!({"op":"poll"}))
    }
    pub fn claim(&self) -> Result<Snapshot> {
        self.call(json!({"op":"claim"}))
    }
    pub fn release(&self) -> Result<Snapshot> {
        self.call(json!({"op":"release"}))
    }
    pub fn live(&self) -> Result<Snapshot> {
        self.call(json!({"op":"live"}))
    }
    pub fn send(&self, text: String, revision: u64) -> Result<()> {
        self.call(json!({"op":"send","text":text,"revision":revision}))
    }
    pub fn press(&self, key: TerminalKey, revision: u64) -> Result<()> {
        self.call(json!({"op":"press","key":key,"revision":revision}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{net::TcpListener, thread, time::Instant};

    #[test]
    fn scanner_does_not_display_secret_from_an_invalid_invitation() {
        let Err(error) = connect_pair("gladterm://pair/invalid#secret".into()) else {
            panic!("accepted malformed invitation");
        };
        assert!(error.to_string().contains("Scan a new code"));
        assert!(!error.to_string().contains("secret"));
    }

    #[test]
    fn refused_connection_keeps_its_detail_below_the_fixed_sentence() {
        let closed = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = closed.local_addr().unwrap().port();
        drop(closed);
        let Err(MobileError::Disconnected { reason }) = host_fingerprint("127.0.0.1".into(), port)
        else {
            panic!("connected to a closed port");
        };
        let (sentence, detail) = reason.split_once('\n').unwrap();
        assert!(sentence.starts_with("SSH connection failed."));
        assert!(!detail.is_empty());
    }

    #[test]
    fn phone_checks_mobile_handshake_before_opening_a_session() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let offer = Invitation::new(&format!("ws://{}", listener.local_addr().unwrap())).unwrap();
        let code = offer.code();
        let server = thread::spawn(move || {
            let mut socket = offer.accept(listener.accept().unwrap().0).unwrap();
            let mut hello = [0; 7];
            socket.read_exact(&mut hello).unwrap();
            assert_eq!(&hello, b"mobile\n");
            socket.write_all(b"no\n").unwrap();
        });
        let result = connect_pair(code);
        server.join().unwrap();
        assert!(
            matches!(result, Err(MobileError::Disconnected { reason }) if reason.contains("not accepted"))
        );
    }

    /// Pair with a host that answers each request as told.
    fn paired(answer: impl FnOnce(io::BufReader<Stream>) + Send + 'static) -> Arc<Mobile> {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let offer = Invitation::new(&format!("ws://{}", listener.local_addr().unwrap())).unwrap();
        let code = offer.code();
        thread::spawn(move || {
            let mut stream =
                io::BufReader::new(offer.accept(listener.accept().unwrap().0).unwrap());
            stream.read_line(&mut String::new()).unwrap();
            stream.get_mut().write_all(b"ok\n").unwrap();
            answer(stream);
        });
        connect_pair(code).unwrap()
    }

    #[test]
    fn the_catalog_lists_every_session_once() {
        let phone = paired(|mut host| {
            host.read_line(&mut String::new()).unwrap();
            let entry = |id, pid| json!({"id":id,"pid":pid,"controlled":false,"state":"ready"});
            let entries = [entry(2, 10), entry(1, 11), entry(2, 12)];
            let reply = json!({"result":{"writable":false,"entries":entries}});
            host.get_mut()
                .write_all(format!("{reply}\n").as_bytes())
                .unwrap();
        });
        let entries = phone.sessions().unwrap().entries;
        let entries: Vec<_> = entries.iter().map(|entry| (entry.id, entry.pid)).collect();
        assert_eq!(entries, [(2, 10), (1, 11)]);
    }

    #[test]
    fn a_reply_that_never_ends_does_not_hold_up_the_phone() {
        let phone = paired(|mut host| {
            host.read_line(&mut String::new()).unwrap();
            for _ in 0..20 {
                if host.get_mut().write_all(b" ").is_err() {
                    break;
                }
                thread::sleep(Duration::from_secs(1));
            }
        });
        let start = Instant::now();
        assert!(matches!(
            phone.poll(),
            Err(MobileError::Disconnected { .. })
        ));
        assert!(start.elapsed() < Duration::from_secs(15));
    }

    #[test]
    fn the_first_screen_of_a_busy_session_may_take_longer() {
        let phone = paired(|mut host| {
            host.read_line(&mut String::new()).unwrap();
            thread::sleep(Duration::from_secs(12));
            let screen = json!({"text":"ready","revision":1,"offset":0,"controlled":false});
            let reply = json!({ "result": screen });
            host.get_mut()
                .write_all(format!("{reply}\n").as_bytes())
                .unwrap();
        });
        assert_eq!(phone.watch(1).unwrap().text, "ready");
    }
}
