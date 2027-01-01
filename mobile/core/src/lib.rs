//! One paired or SSH connection to the restricted mobile bridge. UI callers
//! serialize operations off the main thread and discard the object on disconnect.
use gladterm_pair::{Invitation, Stream};
use russh::{
    ChannelStream, Preferred, client,
    keys::{Algorithm, HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKeyOrCertificate},
};
use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    borrow::Cow,
    collections::HashSet,
    fmt::Display,
    io::{self, BufRead, Read, Write},
    net::SocketAddr,
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpStream, lookup_host},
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
    /// Nobody answered an invitation, so its code is still unused.
    #[error("{reason}")]
    Unanswered { reason: String },
}
type Result<T> = std::result::Result<T, MobileError>;

// Both apps translate these fixed sentences. See mobile/tests/messages.py.
fn disconnected(sentence: &'static str) -> MobileError {
    MobileError::Disconnected {
        reason: sentence.into(),
    }
}

fn unanswered(sentence: &'static str) -> MobileError {
    MobileError::Unanswered {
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

/// What an authorized key runs on the host. Packages, the installer, Homebrew, Nix
/// and Snap use different folders, and SSH often gets a shorter PATH than a terminal.
/// sh makes this work in every login shell of Linux and macOS.
fn host_command(control: bool) -> String {
    let mode = if control { " --control" } else { "" };
    format!(
        "sh -c 'PATH=$HOME/.local/bin:$PATH:$HOME/.nix-profile/bin:\
         /nix/var/nix/profiles/default/bin:/opt/homebrew/bin:/usr/local/bin:\
         /home/linuxbrew/.linuxbrew/bin:/snap/bin; exec gladterm mobile{mode}'"
    )
}

/// The line for ~/.ssh/authorized_keys. The command contains no double quote,
/// because OpenSSH ends the option there.
#[uniffi::export]
pub fn authorization(public_key: String, control: bool) -> String {
    format!(
        "restrict,command=\"{}\" {public_key}",
        host_command(control)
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
    /// Without the empty rows at its end, because the apps show the end first.
    #[serde(deserialize_with = "trimmed")]
    pub text: String,
    pub revision: u64,
    pub offset: u32,
    pub controlled: bool,
    pub exit: Option<String>,
}

fn trimmed<'de, D: Deserializer<'de>>(text: D) -> std::result::Result<String, D::Error> {
    let mut text = String::deserialize(text)?;
    text.truncate(text.trim_end_matches('\n').len());
    Ok(text)
}

/// The host applies the same rule. An empty draft is valid but cannot be sent.
#[uniffi::export]
pub fn valid_draft(text: String) -> bool {
    text.len() <= 4095 && !text.chars().any(char::is_control)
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

/// Try each address in turn, as pairing does. A silent one leaves the others and the
/// handshake their share of the time. The caller limits the last one.
async fn reach(addrs: &[SocketAddr]) -> io::Result<TcpStream> {
    let share = ANSWER / 2 / addrs.len().max(1) as u32;
    let (last, others) = addrs.split_last().ok_or(io::ErrorKind::NotFound)?;
    for addr in others {
        if let Ok(Ok(tcp)) = timeout(share, TcpStream::connect(addr)).await {
            return Ok(tcp);
        }
    }
    TcpStream::connect(last).await
}

async fn connect(host: &str, port: u16, key: ServerKey) -> Result<client::Handle<ServerKey>> {
    let config = client::Config {
        preferred: Preferred {
            key: Cow::Borrowed(&[Algorithm::Ed25519]),
            ..Default::default()
        },
        ..Default::default()
    };
    let connected = async {
        let addrs: Vec<_> = lookup_host((host, port)).await?.collect();
        let tcp = reach(&addrs).await?;
        client::connect_stream(Arc::new(config), tcp, key).await
    };
    connected.await.map_err(|e| {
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
            .exec(true, host_command(false))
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
    #[cfg(test)]
    Fixture {
        replies: &'static [u8],
        sent: Arc<Mutex<Vec<u8>>>,
    },
}

// Both poll and input can return null. An absent, duplicate or ambiguous
// result must never look like an unchanged screen or a successful write.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Reply<T> {
    Result(T),
    Error(String),
}

fn read_reply(stream: impl BufRead, bytes: &mut Vec<u8>) -> Result<()> {
    bytes.clear();
    stream
        .take(MAX_REPLY)
        .read_until(b'\n', bytes)
        .map_err(lost)?;
    Ok(())
}

impl Transport {
    fn request<T: DeserializeOwned>(&mut self, request: Value) -> Result<T> {
        let op = request["op"].as_str().unwrap_or_default();
        let limit = match op {
            "watch" | "claim" | "release" | "live" => SCREEN,
            _ => ANSWER,
        };
        // The host may have taken the input before its answer went missing.
        let input = matches!(op, "send" | "press");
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
                read_reply(stream, &mut bytes)?;
            }
            #[cfg(test)]
            Self::Fixture { replies, sent } => {
                sent.lock().unwrap().extend_from_slice(&bytes);
                read_reply(replies, &mut bytes)?;
            }
        }
        if !bytes.ends_with(b"\n") {
            if input {
                return Err(lost(io::Error::from(io::ErrorKind::UnexpectedEof)));
            }
            return Err(disconnected(
                "Host connection closed. Check the program in the authorization line and update GladTerm on the host.",
            ));
        }
        let reply = serde_json::from_slice(&bytes);
        match reply.map_err(|e| if input { lost(e) } else { unreadable(e) })? {
            Reply::Result(result) => Ok(result),
            Reply::Error(reason) => Err(MobileError::Rejected { reason }),
        }
    }
}

struct Connection {
    transport: Transport,
    // The host checks again against the live PTY at the instant of input.
    screen: Option<(u64, bool)>,
}

impl Connection {
    fn screen(&mut self, request: Value, controlled: bool) -> Result<Snapshot> {
        let frame: Snapshot = self.transport.request(request)?;
        if frame.controlled != controlled || frame.revision == 0 {
            return Err(unreadable("Unexpected terminal state"));
        }
        self.screen = Some((frame.revision, controlled));
        Ok(frame)
    }

    fn input(&mut self, revision: u64, request: Value) -> Result<()> {
        if self.screen != Some((revision, true)) {
            return Err(MobileError::Rejected {
                reason: "The screen changed. Refresh and try again.".into(),
            });
        }
        self.transport.request(request)
    }
}

#[derive(uniffi::Object)]
pub struct Mobile {
    link: Mutex<Option<Connection>>,
}

#[uniffi::export]
pub fn connect_pair(invitation: String) -> Result<Arc<Mobile>> {
    let offer = Invitation::parse(&invitation)
        .map_err(|_| disconnected("Invalid pairing code. Scan a new code from GladTerm."))?;
    let mut stream = offer.connect().map_err(|_| {
        unanswered("Could not connect. Check the network and scan a new code from GladTerm.")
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
            link: Mutex::new(Some(Connection {
                transport: link,
                screen: None,
            })),
        })
    }

    fn call<T>(&self, action: impl FnOnce(&mut Connection) -> Result<T>) -> Result<T> {
        let mut guard = self
            .link
            .lock()
            .map_err(|_| disconnected("Reconnect to continue."))?;
        let link = guard
            .as_mut()
            .ok_or_else(|| disconnected("Reconnect to continue."))?;
        let response = action(link);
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
        let mut catalog: Catalog = self.call(|link| {
            let catalog = link.transport.request(json!({"op":"sessions"}))?;
            link.screen = None;
            Ok(catalog)
        })?;
        // The lists of the apps need a different ID for every entry.
        let mut seen = HashSet::new();
        catalog.entries.retain(|entry| seen.insert(entry.id));
        Ok(catalog)
    }
    pub fn watch(&self, id: u64) -> Result<Snapshot> {
        self.call(|link| link.screen(json!({"op":"watch","id":id}), false))
    }
    pub fn poll(&self) -> Result<Option<Snapshot>> {
        self.call(|link| {
            let frame: Option<Snapshot> = link.transport.request(json!({"op":"poll"}))?;
            if let Some(frame) = &frame {
                if !link.screen.is_some_and(|(revision, controlled)| {
                    frame.revision > revision && frame.controlled == controlled
                }) {
                    return Err(unreadable("Unexpected terminal update"));
                }
                link.screen = Some((frame.revision, frame.controlled));
            }
            Ok(frame)
        })
    }
    pub fn claim(&self) -> Result<Snapshot> {
        self.call(|link| link.screen(json!({"op":"claim"}), true))
    }
    pub fn release(&self) -> Result<Snapshot> {
        self.call(|link| link.screen(json!({"op":"release"}), false))
    }
    pub fn live(&self) -> Result<Snapshot> {
        self.call(|link| link.screen(json!({"op":"live"}), true))
    }
    pub fn send(&self, text: String, revision: u64) -> Result<()> {
        self.call(|link| {
            link.input(
                revision,
                json!({"op":"send","text":text,"revision":revision}),
            )
        })
    }
    /// Ctrl+C needs control but no current screen. It answers no prompt, and a
    /// program that keeps drawing would never leave time for it.
    pub fn press(&self, key: TerminalKey, revision: u64) -> Result<()> {
        self.call(|link| {
            let revision = match (&key, link.screen) {
                (TerminalKey::Interrupt, Some((shown, _))) => shown,
                _ => revision,
            };
            link.input(
                revision,
                json!({"op":"press","key":key,"revision":revision}),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{net::TcpListener, thread, time::Instant};

    // Exercise the same framing and public calls as a phone without a listener.
    fn fixture(replies: &'static [u8]) -> (Arc<Mobile>, Arc<Mutex<Vec<u8>>>) {
        let sent = Arc::default();
        let phone = Mobile::with_transport(Transport::Fixture {
            replies,
            sent: Arc::clone(&sent),
        });
        (phone, sent)
    }

    fn requests(sent: &Mutex<Vec<u8>>) -> Vec<Value> {
        serde_json::Deserializer::from_slice(&sent.lock().unwrap())
            .into_iter()
            .map(|message| message.unwrap())
            .collect()
    }

    #[test]
    fn held_enter_and_send_do_not_follow_a_changed_prompt() {
        let (phone, sent) = fixture(
            b"\
            {\"result\":{\"text\":\"First?\",\"revision\":4,\"offset\":0,\"controlled\":true}}\n\
            {\"result\":{\"text\":\"Second?\",\"revision\":5,\"offset\":0,\"controlled\":true}}\n\
            {\"result\":null}\n",
        );
        let down = phone.claim().unwrap();
        let up = phone.poll().unwrap().unwrap();
        assert_eq!(up.text, "Second?");
        assert!(matches!(
            phone.press(TerminalKey::Enter, down.revision),
            Err(MobileError::Rejected { .. })
        ));
        assert!(matches!(
            phone.send("y".into(), down.revision),
            Err(MobileError::Rejected { .. })
        ));
        phone.press(TerminalKey::Escape, up.revision).unwrap();
        assert_eq!(
            requests(&sent),
            [
                json!({"op":"claim"}),
                json!({"op":"poll"}),
                json!({"op":"press","revision":5,"key":"escape"}),
            ]
        );
    }

    #[test]
    fn only_interrupt_reaches_a_program_that_keeps_drawing() {
        let (phone, sent) = fixture(
            b"\
            {\"result\":{\"text\":\"1\",\"revision\":4,\"offset\":0,\"controlled\":true}}\n\
            {\"result\":{\"text\":\"2\",\"revision\":5,\"offset\":0,\"controlled\":true}}\n\
            {\"result\":null}\n\
            {\"result\":{\"text\":\"2\",\"revision\":5,\"offset\":0,\"controlled\":false}}\n",
        );
        let old = phone.claim().unwrap().revision;
        phone.poll().unwrap();
        assert!(phone.press(TerminalKey::Escape, old).is_err());
        phone.press(TerminalKey::Interrupt, old).unwrap();
        phone.release().unwrap();
        assert!(phone.press(TerminalKey::Interrupt, 5).is_err());
        let sent = requests(&sent);
        assert_eq!(sent.len(), 4);
        assert_eq!(
            sent[2],
            json!({"op":"press","revision":5,"key":"interrupt"})
        );
    }

    #[test]
    fn releasing_control_cancels_input_even_if_the_screen_did_not_change() {
        let (phone, sent) = fixture(
            b"\
            {\"result\":{\"text\":\"Ready\",\"revision\":3,\"offset\":0,\"controlled\":true}}\n\
            {\"result\":{\"text\":\"Ready\",\"revision\":3,\"offset\":0,\"controlled\":false}}\n",
        );
        let down = phone.claim().unwrap();
        assert!(!phone.release().unwrap().controlled);
        assert!(matches!(
            phone.press(TerminalKey::Enter, down.revision),
            Err(MobileError::Rejected { .. })
        ));
        assert_eq!(requests(&sent).len(), 2);
    }

    #[test]
    fn reconnect_after_an_ambiguous_write_starts_read_only_without_replay() {
        let (phone, first) = fixture(
            b"\
            {\"result\":{\"text\":\"$\",\"revision\":2,\"offset\":0,\"controlled\":true}}\n\
            {\"result\":null}",
        );
        let screen = phone.claim().unwrap();
        assert!(matches!(
            phone.send("x".into(), screen.revision),
            Err(MobileError::Disconnected { .. })
        ));
        assert!(matches!(
            phone.poll(),
            Err(MobileError::Disconnected { .. })
        ));
        assert_eq!(
            requests(&first),
            [
                json!({"op":"claim"}),
                json!({"op":"send","revision":2,"text":"x"})
            ]
        );

        let (again, second) = fixture(
            b"\
            {\"result\":{\"text\":\"$ x\",\"revision\":2,\"offset\":0,\"controlled\":false}}\n",
        );
        assert_eq!(again.watch(9).unwrap().text, "$ x");
        assert!(matches!(
            again.send("x".into(), screen.revision),
            Err(MobileError::Rejected { .. })
        ));
        assert_eq!(requests(&second), [json!({"op":"watch","id":9})]);
    }

    #[test]
    fn a_draft_is_one_line_that_the_host_accepts() {
        for text in ["", "你好 🙂", &"你".repeat(1365)] {
            assert!(valid_draft(text.into()));
        }
        for text in ["你\r", "a\tb", "\u{9b}A", &"你".repeat(1366)] {
            assert!(!valid_draft(text.into()));
        }
    }

    #[test]
    fn only_an_explicit_null_confirms_input() {
        let (phone, sent) = fixture(
            b"\
            {\"result\":{\"text\":\"Confirm?\",\"revision\":7,\"offset\":0,\"controlled\":true}}\n\
            {\"error\":\"Review the prompt.\"}\n\
            {}\n",
        );
        let prompt = phone.claim().unwrap();
        assert!(matches!(
            phone.send("n".into(), prompt.revision),
            Err(MobileError::Rejected { reason }) if reason == "Review the prompt."
        ));
        assert!(matches!(
            phone.press(TerminalKey::Escape, prompt.revision),
            Err(MobileError::Disconnected { .. })
        ));
        assert!(matches!(
            phone.press(TerminalKey::Enter, prompt.revision),
            Err(MobileError::Disconnected { .. })
        ));
        assert_eq!(requests(&sent).len(), 3);
    }

    #[test]
    fn input_without_a_whole_answer_may_have_arrived() {
        for answer in ["", "{\"result\":null}", "{}\n", "garbage\n"] {
            for key in [None, Some(TerminalKey::Enter)] {
                let replies = format!(
                    "{{\"result\":{{\"text\":\"$\",\"revision\":2,\"offset\":0,\"controlled\":true}}}}\n{answer}"
                );
                let (phone, sent) = fixture(replies.leak().as_bytes());
                phone.claim().unwrap();
                let result = match key {
                    Some(key) => phone.press(key, 2),
                    None => phone.send("x".into(), 2),
                };
                assert!(
                    matches!(result, Err(MobileError::Disconnected { reason })
                        if reason.contains("Sent input may have taken effect.")),
                    "{answer}"
                );
                assert_eq!(requests(&sent).len(), 2);
            }
        }
    }

    #[test]
    fn malformed_replies_are_never_successful_null_results() {
        for bytes in [
            &b"{}\n"[..],
            b"null\n",
            b"[]\n",
            b"{\"error\":false}\n",
            b"{\"result\":null,\"error\":\"refused\"}\n",
            b"{\"result\":null,\"result\":null}\n",
            b"{\"result\":{\"text\":\"missing fields\"}}\n",
            b"{\"result\":\"\xff\"}\n",
            b"{\"result\":null",
            b"{\"result\":null}",
        ] {
            let (phone, sent) = fixture(bytes);
            assert!(
                matches!(phone.poll(), Err(MobileError::Disconnected { .. })),
                "{bytes:?}"
            );
            assert!(matches!(
                phone.sessions(),
                Err(MobileError::Disconnected { .. })
            ));
            assert_eq!(requests(&sent), [json!({"op":"poll"})]);
        }
    }

    #[test]
    fn a_prompt_cannot_change_under_the_same_revision_or_grant_control() {
        for replies in [
            &b"{\"result\":{\"text\":\"watch\",\"revision\":7,\"offset\":0,\"controlled\":false}}\n\
            {\"result\":{\"text\":\"changed\",\"revision\":7,\"offset\":0,\"controlled\":false}}\n"[..],
            b"{\"result\":{\"text\":\"watch\",\"revision\":7,\"offset\":0,\"controlled\":false}}\n\
            {\"result\":{\"text\":\"changed\",\"revision\":8,\"offset\":0,\"controlled\":true}}\n",
        ] {
            let (phone, _) = fixture(replies);
            phone.watch(1).unwrap();
            assert!(matches!(phone.poll(), Err(MobileError::Disconnected { .. })));
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_authorization_line_runs_the_program_of_every_installation() {
        use std::{env, fs, os::unix::fs::PermissionsExt, process::Command};

        let root = env::temp_dir().join(format!("gladterm phone {}", std::process::id()));
        let install = |folder: &str| {
            let folder = root.join(folder);
            fs::create_dir_all(&folder).unwrap();
            let program = folder.join("gladterm");
            fs::write(&program, "#!/bin/sh\necho \"$0 $*\"\n").unwrap();
            fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
            program
        };
        let run = |control| {
            let line = authorization("ssh-ed25519 AAAA".into(), control);
            let (command, key) = line
                .strip_prefix("restrict,command=\"")
                .and_then(|rest| rest.split_once('"'))
                .unwrap();
            assert_eq!(key, " ssh-ed25519 AAAA");
            // The server starts the login shell of the account in this way.
            let output = Command::new("/bin/sh")
                .args(["-c", command])
                .env("HOME", root.join("home"))
                .env("PATH", format!("{}:/bin", root.join("usr").display()))
                .output()
                .unwrap();
            String::from_utf8(output.stdout).unwrap()
        };
        let package = install("usr");
        assert_eq!(run(false), format!("{} mobile\n", package.display()));
        assert_eq!(
            run(true),
            format!("{} mobile --control\n", package.display())
        );
        // An installation in the home folder goes first, as in a terminal.
        let own = install("home/.local/bin");
        assert_eq!(run(false), format!("{} mobile\n", own.display()));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn expired_invitation_requires_a_fresh_code() {
        // Expiration closes the listener on the host. The code itself has no clock.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let offer = Invitation::new(&format!("ws://{}", listener.local_addr().unwrap())).unwrap();
        drop(listener);
        assert!(
            matches!(connect_pair(offer.code()), Err(MobileError::Unanswered {reason})
            if reason.contains("scan a new code") && !reason.contains(&offer.code()))
        );
    }

    #[test]
    fn scanner_does_not_display_secret_from_an_invalid_invitation() {
        let Err(error) = connect_pair("gladterm://pair/invalid#secret".into()) else {
            panic!("accepted malformed invitation");
        };
        assert!(error.to_string().contains("Scan a new code"));
        assert!(!error.to_string().contains("secret"));
    }

    #[test]
    fn a_silent_address_leaves_time_for_the_next() {
        // Linux drops new connections while the queue of a listener is full.
        let silent = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = silent.local_addr().unwrap();
        let mut queue = Vec::new();
        while let Ok(tcp) = std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(200))
        {
            queue.push(tcp);
            assert!(queue.len() < 10_000);
        }
        let open = TcpListener::bind("127.0.0.1:0").unwrap();
        let open_addr = open.local_addr().unwrap();
        let found = runtime().unwrap().block_on(async {
            timeout(ANSWER, reach(&[addr, open_addr]))
                .await
                .expect("The silent address used up the time")
        });
        assert_eq!(found.unwrap().peer_addr().unwrap(), open_addr);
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
            let screen = json!({"text":"\nready\n\n","revision":1,"offset":0,"controlled":false});
            let reply = json!({ "result": screen });
            host.get_mut()
                .write_all(format!("{reply}\n").as_bytes())
                .unwrap();
        });
        assert_eq!(phone.watch(1).unwrap().text, "\nready");
    }
}
