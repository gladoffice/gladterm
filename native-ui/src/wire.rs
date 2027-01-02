//! One pull reader and one ordered control stream per attached tab.
//! Only the pull reader holds the delta base. Dropping the tab releases both.
pub mod host;
use crate::platform::{files, local, transcript::Claude};
use crate::worker::SessionKey;
use async_channel::{Receiver, Sender};
use async_io::Timer;
use futures_lite::{
    future,
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
};
use gladterm_control::{
    commands::{Call, Code, Failure},
    permission::{Query, Question, Reply, Verdict},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

// Parse colors once on the frame reader. Unchanged rows share the result.
fn color<'de, D: serde::Deserializer<'de>>(input: D) -> Result<u32, D::Error> {
    let text = <&str>::deserialize(input)?;
    let hex = text
        .strip_prefix('#')
        .filter(|s| s.len() == 6)
        .ok_or_else(|| serde::de::Error::custom("expected #rrggbb"))?;
    u32::from_str_radix(hex, 16).map_err(serde::de::Error::custom)
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Run(
    pub usize,
    pub gpui::SharedString,
    #[serde(deserialize_with = "color")] pub u32,
    #[serde(deserialize_with = "color")] pub u32,
    pub u8,
    pub usize,
    // Rendering metadata only. Chat and plugins read the unmodified RGB above.
    #[serde(default)] pub [Option<u8>; 2],
);

// Dense styled screens contain thousands of single-cell runs. Keep short
// text inline and share exact-size rows between the reader and the UI.
type Row = Arc<[Run]>;

// The terminal may give parts of one syllable or emoji separate cell spans.
// Shape and copy it as one grapheme without changing any following column.
fn join_clusters(runs: &mut Vec<Run>) {
    use unicode_segmentation::{GraphemeCursor, GraphemeIncomplete};
    runs.dedup_by(|next, prev| {
        if next.1.is_ascii()
            || prev.1.is_ascii()
            || prev.0.checked_add(prev.5) != Some(next.0)
            || (prev.2, prev.3, prev.4, prev.6) != (next.2, next.3, next.4, next.6)
        {
            return false;
        }
        // Ask Unicode for the exact boundary between two existing strings.
        // Only allocate when a join is needed, even for long CJK rows.
        let split = prev.1.len();
        let mut cursor = GraphemeCursor::new(split, split + next.1.len(), true);
        if let Err(GraphemeIncomplete::PreContext(_)) = cursor.is_boundary(&next.1, split) {
            cursor.provide_context(&prev.1, 0);
        }
        if cursor.is_boundary(&next.1, split) != Ok(false) {
            return false;
        }
        prev.1 = format!("{}{}", prev.1, next.1).into();
        prev.5 += next.5;
        true
    });
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Inline {
    events: String,
    pub reader: String,
    pub directory: String,
}

impl Inline {
    pub fn local_path(&self, socket: &str) -> Option<PathBuf> {
        local_events(socket, &self.events)
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Frame<R = Row, I = Arc<crate::grid::pictures::Picture>> {
    #[serde(default)]
    pub terminal: crate::terminal::Terminal,
    #[serde(default)]
    pub pictures: Vec<(u64, I)>,
    pub inline: Option<Box<Inline>>,
    pub seq: u64,
    pub cols: usize,
    pub rows: usize,
    pub offset: usize,
    pub history: usize,
    /// Rows dropped from a full history. Older services never report them.
    #[serde(default)]
    pub evicted: usize,
    pub cursor: Option<(usize, usize)>,
    pub modes: Vec<String>,
    pub lines: Vec<R>,
    pub wraps: Vec<usize>,
    pub exit: Option<String>,
    /// The first screen after a pause, or one asked for before it. What it reports
    /// can be old.
    #[serde(skip)]
    pub resumed: bool,
}

impl Frame {
    pub fn mode(&self, name: &str) -> bool {
        self.modes.iter().any(|m| m == name)
    }

    // A redraw or an input-only revision can advance seq without changing
    // what the terminal shows. Delta frames share unchanged rows by Arc.
    pub fn same_grid(&self, next: &Self) -> bool {
        self.terminal == next.terminal
            && self.pictures == next.pictures
            && self.cursor == next.cursor
            && self.cols == next.cols
            && self.rows == next.rows
            && self.offset == next.offset
            && self.history == next.history
            && self.evicted == next.evicted
            && self.exit == next.exit
            && self.modes == next.modes
            && self.wraps == next.wraps
            && self.lines == next.lines
    }

    pub fn logical_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        let mut current = String::new();
        for (i, row) in self.lines.iter().enumerate() {
            for run in row.iter() {
                current.push_str(&run.1);
            }
            if self.wraps.binary_search(&i).is_err() {
                lines.push(std::mem::take(&mut current));
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
        lines
    }
}

// Decode runs directly from JSON without buffering the whole row to try
// multiple enum variants. A numeric index always refers to the previous frame.
enum Delta {
    Previous(usize),
    Updated(Vec<Run>),
}

impl<'de> Deserialize<'de> for Delta {
    fn deserialize<D: serde::Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = Delta;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a terminal row or previous row index")
            }

            fn visit_u64<E: serde::de::Error>(self, i: u64) -> Result<Delta, E> {
                usize::try_from(i).map(Delta::Previous).map_err(E::custom)
            }

            fn visit_seq<A: serde::de::SeqAccess<'de>>(self, rows: A) -> Result<Delta, A::Error> {
                Vec::deserialize(serde::de::value::SeqAccessDeserializer::new(rows))
                    .map(Delta::Updated)
            }
        }
        input.deserialize_any(Visitor)
    }
}

type WireFrame = Frame<Option<Delta>, String>;

// Runs are ordered, never overlap or lack a width, and end inside the grid.
fn fits(runs: &[Run], cols: usize) -> bool {
    runs.iter()
        .try_fold(0, |end, run| {
            (run.0 >= end && run.5 > 0 && run.5 <= cols.saturating_sub(run.0))
                .then(|| run.0 + run.5)
        })
        .is_some()
}

impl WireFrame {
    fn apply(
        mut self,
        base: &[Row],
        pictures: &crate::grid::pictures::Pictures,
    ) -> io::Result<Frame> {
        // Painting and selection index these cells. A faulty host must not
        // crash or stall local tabs. The service has the same size limits.
        let invalid = || io::Error::other("Invalid terminal frame");
        if !(1..=400).contains(&self.cols)
            || !(1..=200).contains(&self.rows)
            || self.lines.len() != self.rows
            || self
                .cursor
                .is_some_and(|(x, y)| x >= self.cols || y >= self.rows)
        {
            return Err(invalid());
        }
        let mut lines: Vec<Row> = Vec::with_capacity(self.rows);
        for (i, row) in self.lines.into_iter().enumerate() {
            let line = match row.unwrap_or(Delta::Previous(i)) {
                Delta::Previous(index) => base
                    .get(index)
                    // It was checked against the width of the previous frame.
                    .filter(|row| row.last().is_none_or(|run| run.0 + run.5 <= self.cols))
                    .cloned()
                    .ok_or_else(|| io::Error::other("missing initial row"))?,
                // Runs are row-relative. Wraps still belong to each physical row.
                Delta::Updated(mut runs) => {
                    if !fits(&runs, self.cols) {
                        return Err(invalid());
                    }
                    join_clusters(&mut runs);
                    match lines.last() {
                        Some(last) if last.as_ref() == runs.as_slice() => last.clone(),
                        _ => runs.into(),
                    }
                }
            };
            lines.push(line);
        }
        Ok(Frame {
            pictures: crate::grid::pictures::resolve(&mut self.terminal, &self.pictures, pictures),
            terminal: self.terminal,
            lines,
            inline: self.inline,
            seq: self.seq,
            cols: self.cols,
            rows: self.rows,
            offset: self.offset,
            history: self.history,
            evicted: self.evicted,
            cursor: self.cursor,
            modes: self.modes,
            wraps: self.wraps,
            exit: self.exit,
            resumed: false,
        })
    }
}

/// No service sends a longer line.
const MAX_REPLY: usize = 16 * 1024 * 1024;

struct Connection(BufReader<local::Stream>);

pub struct Capture {
    connection: Connection,
    instance: String,
    id: u64,
    seq: u64,
}

impl Capture {
    pub async fn open(path: &str, instance: String, id: u64, seq: u64) -> io::Result<Self> {
        Ok(Self {
            connection: Connection::open(path).await?,
            instance,
            id,
            seq,
        })
    }

    pub async fn page(&mut self, start: usize) -> io::Result<Frame> {
        let reply = self
            .connection
            .call(&json!({
                "op": "capture", "instance": self.instance, "id": self.id,
                "seq": self.seq, "start": start,
            }))
            .await?;
        let frame: WireFrame = decode_reply(&reply)?;
        if frame.seq != self.seq || frame.rows > 128 {
            return Err(io::Error::other("Invalid terminal frame"));
        }
        frame.apply(&[], &Vec::new())
    }
}

/// Read the current screen of a session whose hidden view no longer polls.
pub async fn screen(path: &str, instance: &str, id: u64) -> io::Result<Frame> {
    let reply = Connection::open(path)
        .await?
        .ask_screen(&json!({
            "op": "poll", "instance": instance, "id": id, "after": 0,
            "palette": true, "graphics": true, "wait": 0,
        }))
        .await?;
    decode_reply::<WireFrame>(&reply)?.apply(&[], &Vec::new())
}

// Check the deadline first. A delayed executor may see both the timeout
// and a reply as ready, but that reply must not release queued input.
async fn timed<T>(operation: impl Future<Output = io::Result<T>>) -> io::Result<T> {
    within(4, operation).await
}

pub(crate) async fn within<T>(
    seconds: u64,
    operation: impl Future<Output = io::Result<T>>,
) -> io::Result<T> {
    let timeout = async {
        Timer::after(Duration::from_secs(seconds)).await;
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "Session service did not respond",
        ))
    };
    future::or(timeout, operation).await
}

/// The service can have done it although no answer came. The window shows the
/// same text as before, and a command gets the exit code for it.
fn unconfirmed(e: io::Error) -> io::Error {
    io::Error::new(e.kind(), Failure::new(Code::Unknown, e.to_string()))
}

fn decode_reply<T: DeserializeOwned>(bytes: &[u8]) -> io::Result<T> {
    serde_json::from_slice(bytes).map_err(|e| {
        serde_json::from_slice::<Value>(bytes)
            .ok()
            .and_then(|v| v["error"].as_str().map(io::Error::other))
            .unwrap_or_else(|| io::Error::other(e))
    })
}

// A separate connection keeps event reads off the keyboard and frame paths.
pub struct RemoteLog<'a> {
    connection: Connection,
    instance: &'a str,
    id: u64,
}

impl<'a> RemoteLog<'a> {
    pub async fn open(socket: &str, instance: &'a str, id: u64) -> io::Result<Self> {
        Ok(Self {
            connection: Connection::open(socket).await?,
            instance,
            id,
        })
    }

    pub async fn commands(&mut self) -> io::Result<Vec<(String, String)>> {
        let bytes = self
            .connection
            .call(&json!({
                "op":"chat_commands", "instance":self.instance, "id":self.id
            }))
            .await?;
        decode_reply(&bytes)
    }

    pub async fn read(&mut self, after: u64) -> io::Result<crate::event_log::Batch> {
        let bytes = self
            .connection
            .call(&json!({
                "op":"chat_events", "instance":self.instance, "id":self.id, "after":after
            }))
            .await?;
        let batch: crate::event_log::Batch = decode_reply(&bytes)?;
        if batch.base.checked_add(batch.revision.bytes).is_none()
            || batch.offset > batch.revision.bytes
            || batch.text.len() as u64 > batch.revision.bytes - batch.offset
            || (batch.more && batch.text.is_empty())
            || (!batch.text.is_empty() && !batch.text.ends_with('\n'))
            || (batch.start() != after && !(batch.offset == 0 && batch.base > 0))
        {
            return Err(io::Error::other(
                "Invalid host event stream. Use F6 for Terminal.",
            ));
        }
        Ok(batch)
    }
}

impl Connection {
    /// One more line after the first reply.
    async fn line(&mut self) -> io::Result<Value> {
        let mut line = Vec::new();
        (&mut self.0)
            .take(MAX_REPLY as u64)
            .read_until(b'\n', &mut line)
            .await?;
        if !line.ends_with(b"\n") {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(serde_json::from_slice(&line)?)
    }

    async fn open(path: &str) -> io::Result<Self> {
        let socket = timed(local::connect(path)).await?;
        Ok(Self(BufReader::new(socket)))
    }

    async fn call(&mut self, data: &impl Serialize) -> io::Result<Vec<u8>> {
        self.ask(4, data).await
    }

    /// Ask for a screen. The service answers once it has parsed the output that
    /// it read, which can take a while for one busy terminal.
    async fn ask_screen(&mut self, data: &impl Serialize) -> io::Result<Vec<u8>> {
        self.ask(30, data).await
    }

    async fn ask(&mut self, seconds: u64, data: &impl Serialize) -> io::Result<Vec<u8>> {
        let mut message = serde_json::to_vec(data)?;
        message.push(b'\n');
        self.exchange(seconds, &message).await
    }

    /// An empty message only waits for the answer to an earlier one.
    async fn exchange(&mut self, seconds: u64, message: &[u8]) -> io::Result<Vec<u8>> {
        let mut reply = Vec::new();
        within(seconds, async {
            self.0.get_mut().write_all(message).await?;
            self.0.fill_buf().await.map(|_| ())
        })
        .await?;
        // A picture may take long on a slow link. Give up only once it stops.
        loop {
            let bytes = timed(self.0.fill_buf()).await?;
            let end = bytes.iter().position(|b| *b == b'\n').map(|i| i + 1);
            let read = end.unwrap_or(bytes.len());
            reply.extend_from_slice(&bytes[..read]);
            self.0.consume(read);
            if end.is_some() {
                return Ok(reply);
            }
            if read == 0 || reply.len() >= MAX_REPLY {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "Connection closed before the reply finished.",
                ));
            }
        }
    }

    /// Without a whole answer the next one on this connection could belong to
    /// this request, so only what the service itself refuses is an ordinary error.
    async fn confirmed<T: DeserializeOwned>(&mut self, request: &impl Serialize) -> io::Result<T> {
        let bytes = self.call(request).await.map_err(unconfirmed)?;
        let garbled = |e: serde_json::Error| unconfirmed(e.into());
        let reply: Value = serde_json::from_slice(&bytes).map_err(garbled)?;
        if let Some(error) = reply["error"].as_str() {
            return Err(io::Error::other(error));
        }
        serde_json::from_value(reply).map_err(garbled)
    }

    async fn command(&mut self, request: &impl Serialize) -> io::Result<()> {
        let response: Value = self.confirmed(request).await?;
        if response["ok"] != true {
            return Err(io::Error::other("Command rejected"));
        }
        Ok(())
    }

    async fn check_idle(&mut self, id: u64) -> io::Result<Answer> {
        let request = Command::Foreground {
            id,
            check_idle: true,
        };
        let reply: Answer = self.confirmed(&request).await?;
        if reply.ok != Some(true) {
            return Err(io::Error::other("Session closed"));
        }
        Ok(reply)
    }

    async fn close_session(&mut self, id: u64, mode: End) -> io::Result<()> {
        let mut request = json!({"op":"close_running","id":id,"require_control":true});
        if let End::Idle { caller } = mode {
            // A service of 1.0.0-alpha.1 ignores `idle`, so look right before.
            let reply = self.check_idle(id).await?;
            let own = caller.is_some() && reply.target.as_ref().map(|t| t.group) == caller;
            if reply.exit.is_none() && !reply.idle_shell && !own {
                return Err(io::Error::other(
                    "A program started in this terminal. Close it again to review.",
                ));
            }
            request["idle"] = true.into();
            request["caller"] = caller.into();
        }
        if !matches!(mode, End::Explicit) {
            match self.command(&request).await {
                Err(e) if e.to_string().starts_with("unknown variant `close_running`") => {}
                result => return result,
            }
            // A service still hosting pre-upgrade shells only understands close.
            // Keep the original claim and check for finished history on that stream.
            let list: ListReply = self.confirmed(&json!({"op":"list"})).await?;
            let Some(entry) = list.sessions.iter().find(|s| s.id == id) else {
                return Ok(());
            };
            if entry.exit.is_some() {
                return Ok(());
            }
            if !entry.controlled {
                return Err(io::Error::other(
                    "Take control of every pane before ending this tab. Reconnect any offline panes first.",
                ));
            }
        }
        self.command(&json!({"op":"close","id":id,"require_control":true}))
            .await
    }
}

// A managed ACP socket is a sibling of the private, daemon-selected log.
// Verify that the socket belongs to the foreground helper before sending text.
pub(crate) async fn acp(
    path: &Path,
    pid: u32,
    cmd: &crate::worker::acp::Command,
) -> io::Result<crate::worker::acp::Reply> {
    let path = path.with_file_name("acp.sock");
    let mut conn = Connection::open(
        path.to_str()
            .ok_or_else(|| io::Error::other("Use a UTF-8 session path."))?,
    )
    .await?;
    local::verify_peer(conn.0.get_ref(), pid)?;
    Ok(serde_json::from_slice(&conn.call(cmd).await?)?)
}

type Event = Result<Frame, String>;

/// Either the writer takes a guarded write or whoever sent it withdraws it.
#[derive(Clone, Default)]
pub struct Claim(Arc<AtomicBool>);

impl Claim {
    pub fn take(&self) -> bool {
        !self.0.swap(true, Relaxed)
    }

    fn taken(&self) -> bool {
        self.0.load(Relaxed)
    }
}

struct Done {
    reply: Sender<Response>,
    claim: Claim,
}

/// The reply to a command. Without it a guarded write is withdrawn, if it did
/// not start.
pub struct Waiting {
    reply: Receiver<Response>,
    pub claim: Claim,
}

impl Drop for Waiting {
    fn drop(&mut self) {
        self.claim.take();
    }
}

impl std::ops::Deref for Done {
    type Target = Sender<Response>;
    fn deref(&self) -> &Self::Target {
        &self.reply
    }
}

impl std::ops::Deref for Waiting {
    type Target = Receiver<Response>;
    fn deref(&self) -> &Self::Target {
        &self.reply
    }
}

fn replies() -> (Done, Waiting) {
    let (sender, reply) = async_channel::bounded(1);
    let claim = Claim::default();
    let done = Done {
        reply: sender,
        claim: claim.clone(),
    };
    (done, Waiting { reply, claim })
}

/// A message or a key for an agent. It is written once the current screen of
/// its program is known.
struct Prompt {
    id: u64,
    instance: String,
    harness: crate::chat::Harness,
    inline: Option<Box<Inline>>,
    review: crate::feed::Review,
    target: Foreground,
    /// A key works beside a draft. A message needs an empty prompt.
    key: bool,
    /// The program runs on this computer, so its files can be read.
    local: bool,
    /// See `Conversation::named`.
    named: Option<SessionKey>,
    data: Vec<u8>,
}

impl Prompt {
    /// The only write, if the program still takes it as it was reviewed. The
    /// service accepts it only for exactly this screen. This reads files.
    fn checked(self, latest: &Frame) -> Option<Command> {
        use crate::{chat::Harness, feed::Review};
        let ready = if self.key {
            self.harness.shows_prompt(latest)
        } else {
            self.harness.accepts_prompt(latest)
        };
        let group = self.target.group;
        if self.inline != latest.inline
            || !ready
            || !self.review.holds(group, latest)
            || self.local && self.harness == Harness::Claude && Claude::strays(group, self.named)
        {
            return None;
        }
        Some(match self.review {
            Review::Log(revision) => Command::ChatInput {
                id: self.id,
                instance: self.instance,
                expected: latest.seq,
                target: self.target,
                revision,
                data: self.data,
            },
            Review::Transcript(_) | Review::Viewport(_) | Review::Thread(_) => Command::Input {
                movement: false,
                id: self.id,
                errors: 0,
                expected: Some(latest.seq),
                target: Some(self.target),
                data: self.data,
            },
        })
    }
}

/// A prompt that waits for the current screen of its program.
struct Check {
    prompt: Prompt,
    done: Option<Done>,
    screen: future::Boxed<io::Result<Frame>>,
}

impl Check {
    /// A busy terminal can take long to answer. A connection of its own keeps
    /// the ordered commands going.
    fn start(socket: &str, prompt: Prompt, done: Option<Done>) -> Self {
        let request = json!({
            "op": "poll", "instance": prompt.instance, "id": prompt.id, "after": 0,
            "palette": true, "wait": 0,
        });
        let socket = socket.to_owned();
        let screen = Box::pin(async move {
            let bytes = Connection::open(&socket)
                .await?
                .ask_screen(&request)
                .await?;
            decode_reply::<WireFrame>(&bytes)?.apply(&[], &Vec::new())
        });
        Self {
            prompt,
            done,
            screen,
        }
    }
}

/// Whoever sent it no longer waits, as after a switch to Terminal. The draft
/// is still there, so a late prompt could be sent twice.
fn abandoned(done: &Option<Done>) -> bool {
    done.as_ref().is_some_and(|done| done.claim.taken())
}

/// Nothing was written. Chat may try again for a moment and repeats every check.
fn refuse(done: Option<Done>) {
    if let Some(done) = done {
        let _ = done.try_send(Err(crate::chat::PROMPT_CHANGED.into()));
    }
}

/// The 16 ANSI colors, text, background and cursor of the terminals in all
/// windows of this process. The service answers questions of programs with them.
type Colors = [u32; 19];
static COLORS: Mutex<Option<Colors>> = Mutex::new(None);

pub fn set_colors(theme: &crate::theme::library::Terminal) {
    let own = [theme.foreground, theme.background, theme.cursor];
    let all = theme.ansi.iter().chain(&own).map(|color| color.0);
    *COLORS.lock().unwrap() = all.collect::<Vec<_>>().try_into().ok();
}

fn colors() -> Option<Colors> {
    *COLORS.lock().unwrap()
}

static ENGINE: Mutex<Option<crate::theme::TerminalEngine>> = Mutex::new(None);

/// For the sessions that this process starts from now on.
pub fn set_engine(engine: crate::theme::TerminalEngine) {
    *ENGINE.lock().unwrap() = Some(engine);
}

/// Proves to the service that a new connection belongs to the same view, so that
/// it can replace a lost one that still has control. Never show or log it.
pub type Secret = [u8; 16];

/// The secrets of closed views that had control. SSH can hold the dead connection
/// of such a view for hours, and a new view must be able to replace that one, too.
static LEFT: Mutex<BTreeMap<(String, u64), Arc<Secret>>> = Mutex::new(BTreeMap::new());

/// The secret of a closed view. An open view keeps its own to itself.
fn left(instance: &str, id: u64) -> Option<Arc<Secret>> {
    let left = LEFT.lock().unwrap();
    let secret = left.get(&(instance.to_owned(), id))?;
    (Arc::strong_count(secret) == 1).then(|| secret.clone())
}

/// The secret of a new view. One that only watches leaves that of a closed view
/// to others until it asks for control.
fn secret_for(access: Access, instance: Option<&str>, id: u64) -> io::Result<Arc<Secret>> {
    let left = instance
        .filter(|_| access == Access::Control)
        .and_then(|instance| left(instance, id));
    left.map_or_else(|| gladterm_control::random().map(Arc::new), Ok)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    Control,
    Watch,
}

impl Access {
    fn command(self, id: u64, instance: Option<&str>, secret: Option<Secret>) -> Command {
        match self {
            Self::Watch => Command::Watch { id },
            Self::Control => Command::Claim {
                id,
                instance: instance.map(str::to_owned),
                colors: colors(),
                secret,
            },
        }
    }
}

pub struct Session {
    pub id: u64,
    socket: String,
    pub instance: String,
    pub remote_chat: Option<crate::chat::Harness>,
    pub directory: Option<String>,
    pub events: Option<(PathBuf, String)>,
    /// The agent whose original program this window started here.
    pub launched: Option<crate::agents::Launch>,
    pub access: Access,
    secret: Arc<Secret>,
    /// What the claim sent, or older ones.
    colors: Option<Colors>,
    frame: Frame,
    control: Connection,
    frames: Connection,
}

// A forwarded service cannot choose an arbitrary file on the control machine.
// Only recognize a private sibling of our local socket with a fixed leaf name.
fn local_events(socket: &str, name: &str) -> Option<PathBuf> {
    let tag = name.strip_prefix("events-")?;
    if tag.len() != 16 || !tag.bytes().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let parent = Path::new(socket).parent()?;
    let dir = parent.join(name);
    if !files::private_dir(parent) || !files::private_dir(&dir) {
        return None;
    }
    Some(dir.join("events.jsonl"))
}

// Only an installed Lua adapter can be selected by name. Never pass a
// program or a path from the service directly to Worker::start.
fn local_reader(name: &str) -> Option<String> {
    if crate::chat::Harness::lookup(name).is_some()
        || (std::env::var_os("GLADTERM_LAUNCHERS").is_some()
            && crate::worker::profile::acp_name(name).is_some())
    {
        return Some(name.to_owned());
    }
    let adapter = name.strip_suffix(".chat.lua")?;
    crate::plugins::adapter(adapter)
        .ok()?
        .into_os_string()
        .into_string()
        .ok()
}

fn unknown_state() -> crate::overview::State {
    crate::overview::State::Unknown
}

#[derive(Deserialize)]
pub struct Entry {
    // The lightweight list and the activity snapshot arrive separately.
    #[serde(skip, default = "unknown_state")]
    pub state: crate::overview::State,
    pub id: u64,
    pub name: Option<String>,
    pub workspace: Option<String>,
    /// Where the session started.
    pub directory: Option<String>,
    /// Missing unless asked for, after the end and in answers of older services.
    #[serde(rename = "current_directory")]
    pub current: Option<String>,
    /// The repository of the current folder.
    pub project: Option<String>,
    pub program: Option<String>,
    pub agent: Option<String>,
    pub pid: u32,
    pub exit: Option<String>,
    pub controlled: bool,
}

impl Entry {
    pub fn folder(&self) -> Option<&String> {
        self.current.as_ref().or(self.directory.as_ref())
    }

    pub fn project(&self) -> Option<&String> {
        self.project.as_ref().or(self.folder())
    }
}

/// Shared, because the answer can arrive after the pane is gone.
pub type LastFolder = Arc<Mutex<Option<String>>>;

/// Remember where a session on this computer is now, by its first process. This
/// only reads the name of the folder, which can be on a network drive that does
/// not answer.
pub fn note_folder(first: u32, found: &LastFolder) {
    let folder = crate::platform::process::session_directory(first).ok();
    if let Some(folder) = folder.and_then(|path| path.into_os_string().into_string().ok()) {
        *found.lock().unwrap() = Some(folder);
    }
}

#[derive(Deserialize)]
pub struct Transcript {
    pub seq: u64,
    pub offset: i32,
    pub lines: Vec<(i32, String)>,
    #[serde(default)]
    pub wraps: Vec<(usize, usize)>,
}

impl Transcript {
    /// The physical row of a byte, counted from the first line, and the
    /// place of that byte in the row.
    pub fn row(&self, line: usize, byte: usize) -> (usize, usize) {
        let above = self.wraps.partition_point(|&at| at <= (line, byte));
        let start = above
            .checked_sub(1)
            .map(|i| self.wraps[i])
            .filter(|&(i, _)| i == line)
            .map_or(0, |(_, b)| b);
        (line + above, byte - start)
    }

    /// The logical line at a physical row, and the byte where the row starts.
    pub fn line_at(&self, row: usize) -> (usize, usize) {
        // Wrap i starts the row `line + i + 1`.
        let (mut above, mut end) = (0, self.wraps.len());
        while above < end {
            let i = (above + end) / 2;
            if self.wraps[i].0 + i < row {
                above = i + 1;
            } else {
                end = i;
            }
        }
        match above.checked_sub(1).map(|i| self.wraps[i]) {
            Some((line, byte)) if line + above == row => (line, byte),
            _ => (row - above, 0),
        }
    }

    pub fn jump_delta(&self, line: usize, byte: usize) -> i32 {
        let start = self.wraps.partition_point(|&(i, _)| i < line);
        let rows = self.wraps[start..].partition_point(|&(i, b)| i == line && b <= byte);
        self.lines[line]
            .0
            .saturating_sub(rows as i32)
            .max(0)
            .saturating_sub(self.offset)
    }

    pub async fn load(path: &str, instance: &str, id: u64) -> io::Result<Self> {
        let mut connection = Connection::open(path).await?;
        let data = connection
            .call(&json!({"op":"transcript", "id":id, "instance":instance}))
            .await?;
        decode_reply(&data)
    }
}

#[derive(Deserialize)]
struct ListReply {
    instance: String,
    /// Only a service on macOS says no, see `SessionList::desktop`.
    #[serde(default = "yes")]
    desktop: bool,
    sessions: Vec<Entry>,
}

fn yes() -> bool {
    true
}

pub struct SessionList {
    pub instance: String,
    /// Whether the service belongs to the login session of the desktop. macOS
    /// refuses others the login keychain.
    pub desktop: bool,
    pub entries: Vec<Entry>,
    control: Connection,
}

/// How a program asked its terminal to start it again.
#[derive(Deserialize)]
pub struct Program {
    /// Missing in the answers of older services.
    pub pid: Option<u32>,
    pub argv: Vec<String>,
    pub directory: Option<PathBuf>,
    /// How the service started the terminal. Older ones do not say it.
    #[serde(default)]
    pub started: Vec<String>,
}

#[derive(Default, Deserialize)]
pub struct Programs {
    pub instance: String,
    pub programs: std::collections::BTreeMap<u64, Program>,
}

pub async fn programs(path: &str) -> io::Result<Programs> {
    let mut control = Connection::open(path).await?;
    let data = control.call(&json!({"op":"programs"})).await?;
    decode_reply(&data)
}

/// Ask the service about the process behind a window command.
pub async fn authorize(path: &str, query: &Query) -> io::Result<Verdict> {
    #[derive(Serialize)]
    struct Message<'a> {
        op: &'static str,
        #[serde(flatten)]
        query: &'a Query,
    }
    let mut control = Connection::open(path).await?;
    let op = "authorize";
    decode_reply(&control.call(&Message { op, query }).await?)
}

/// Run a command that the service answers, however long it takes. Dropping this
/// cancels a wait.
pub async fn command(path: &str, call: &Call) -> Result<Value, Failure> {
    #[derive(Serialize)]
    struct Message<'a> {
        op: &'static str,
        #[serde(flatten)]
        call: &'a Call,
    }
    let mut control = Connection::open(path).await.map_err(Failure::before)?;
    let op = "command";
    let accepted = control.call(&Message { op, call }).await;
    let accepted: Value =
        serde_json::from_slice(&accepted.map_err(Failure::lost)?).map_err(Failure::lost)?;
    if let Some(e) = Failure::reply(&accepted) {
        return Err(e.into());
    }
    let mut reply = control.line().await.map_err(Failure::lost)?;
    match Failure::deserialize(&reply) {
        Ok(failure) => Err(failure),
        Err(_) => Ok(reply["ok"].take()),
    }
}

/// The changes of all sessions, for `gladterm events`.
pub struct Changes {
    service: Connection,
    /// The service that answered. Another one can follow it at the same path.
    pub instance: String,
}

impl Changes {
    pub async fn open(path: &str) -> io::Result<Self> {
        Self::follow(path, json!({"op":"changes"})).await
    }

    /// Without the status of agents, for which the service looks at every session
    /// once a second. An older service sends that too.
    pub async fn without_statuses(path: &str) -> io::Result<Self> {
        Self::follow(path, json!({"op":"changes", "statuses":false})).await
    }

    /// The OSC 99 notifications of all sessions.
    pub async fn notices(path: &str) -> io::Result<Self> {
        Self::follow(path, json!({"op":"notices"})).await
    }

    async fn follow(path: &str, request: Value) -> io::Result<Self> {
        #[derive(Deserialize)]
        struct Hello {
            instance: String,
        }
        let mut service = Connection::open(path).await?;
        let hello = service.call(&request).await?;
        // A service without this feature answers. Tell that from a broken line.
        let Hello { instance } =
            decode_reply(&hello).map_err(|e| io::Error::new(io::ErrorKind::Unsupported, e))?;
        Ok(Self { service, instance })
    }

    /// The next change. The end of the service is an error.
    pub async fn next(&mut self) -> io::Result<Value> {
        self.service.line().await
    }
}

/// What the user has to decide.
pub async fn question(path: &str, number: u64) -> io::Result<Question> {
    let mut control = Connection::open(path).await?;
    decode_reply(
        &control
            .call(&json!({"op":"question","question":number}))
            .await?,
    )
}

/// The user allowed it.
pub async fn answer(path: &str, number: u64, reply: Reply) -> io::Result<()> {
    let mut control = Connection::open(path).await?;
    let message = json!({"op":"answer","question":number,"reply":reply});
    let done: Value = decode_reply(&control.call(&message).await?)?;
    match done["error"].as_str() {
        Some(error) => Err(io::Error::other(error)),
        None => Ok(()),
    }
}

pub async fn overview(path: &str, instance: &str) -> io::Result<crate::overview::Overview> {
    let mut control = Connection::open(path).await?;
    let data = control.call(&json!({"op":"overview"})).await?;
    let board: crate::overview::Overview = serde_json::from_slice(&data).map_err(|_| {
        io::Error::other("Overview unavailable. Check the service version on this host.")
    })?;
    if board.instance != instance {
        return Err(io::Error::other(
            "Service changed. Reconnect this tab before opening a session.",
        ));
    }
    Ok(board)
}

/// What the service knows about the agent in a session.
#[derive(Clone, Deserialize)]
pub struct Agent {
    pub rule: Option<ScreenRule>,
    pub agent: Option<String>,
    pub state: crate::overview::State,
    /// `events`, `program`, `shell`, `screen`, `exit` or `none`.
    pub source: String,
    /// The last significant event, so that two turns are distinct.
    pub notice: Option<(u64, crate::overview::State)>,
    pub directory: Option<String>,
    place: Place,
}

#[derive(Clone, Deserialize)]
pub struct ScreenRule {
    file: String,
    id: String,
    state: crate::overview::State,
}

impl ScreenRule {
    pub fn advice(&self) -> Option<&'static str> {
        if self.state != crate::overview::State::Blocked {
            return None;
        }
        // User rules may replace a built-in rule under the same ID.
        Some(match (self.file.as_str(), self.id.as_str()) {
            ("vendor/herdr/codex.toml", "trust_directory")
            | ("vendor/herdr/antigravity.toml", "trust_prompt") => {
                "Folder trust · Answer in Terminal"
            }
            ("vendor/herdr/codex.toml", "startup_update") => "Update prompt · Answer in Terminal",
            ("vendor/herdr/claude.toml", "dynamic_workflow_prompt") => {
                "Workflow approval · Answer in Terminal"
            }
            ("vendor/herdr/claude.toml", "mcp_elicitation_prompt") => {
                "MCP input request · Answer in Terminal"
            }
            ("vendor/herdr/claude.toml", "bash_permission_prompt") => {
                "Shell command approval · Answer in Terminal"
            }
            _ => return None,
        })
    }
}

#[derive(Clone, Deserialize)]
struct Place {
    target: Option<Foreground>,
    events: Option<String>,
    reader: Option<String>,
}

impl Agent {
    pub fn target(&self) -> Option<&Foreground> {
        self.place.target.as_ref()
    }

    /// Which start of our launcher this is, without a look at its files.
    pub fn launch(&self) -> Option<(String, String)> {
        self.place.events.clone().zip(self.place.reader.clone())
    }

    /// The event log of our launcher and its reader.
    pub fn log(&self, socket: &str) -> Option<(PathBuf, String)> {
        let file = local_events(socket, self.place.events.as_deref()?)?;
        Some((file, local_reader(self.place.reader.as_deref()?)?))
    }
}

/// Ask about several agents, or about one again and again.
pub struct Agents(Connection);

impl Agents {
    /// A new service counts its sessions from 1 again. This connection stays with
    /// the one that has the session numbers of the caller.
    pub async fn open(path: &str, instance: &str) -> io::Result<Self> {
        let mut service = Connection::open(path).await?;
        // It only reads. Older services answer this too.
        let reply: Answer = decode_reply(&service.call(&json!({"op":"watch"})).await?)?;
        if reply.instance.as_deref() != Some(instance) {
            return Err(io::Error::other(
                "Session service changed. Open a new session list.",
            ));
        }
        Ok(Self(service))
    }

    pub async fn get(&mut self, id: u64) -> io::Result<Agent> {
        let request = json!({"op":"explain", "id":id, "log":true});
        decode_reply(&self.0.call(&request).await?)
    }
}

impl SessionList {
    pub async fn check_idle(&mut self, id: u64) -> io::Result<Answer> {
        self.control.check_idle(id).await
    }

    pub async fn load(path: &str) -> io::Result<Self> {
        Self::fetch(path, true, false).await
    }

    /// For Sessions. The current folders cost the service a little more.
    pub async fn shown(path: &str, folders: bool) -> io::Result<Self> {
        Self::fetch(path, true, folders).await
    }

    /// Names and current folders, without looking for agents.
    pub async fn named(path: &str) -> io::Result<Self> {
        Self::fetch(path, false, true).await
    }

    pub(crate) async fn brief(path: &str) -> io::Result<Self> {
        Self::fetch(path, false, false).await
    }

    async fn fetch(path: &str, agents: bool, folders: bool) -> io::Result<Self> {
        let mut control = Connection::open(path).await?;
        let reply: ListReply = decode_reply(
            &control
                .call(&json!({"op":"list", "agents": agents, "folders": folders}))
                .await?,
        )?;
        let mut entries = reply.sessions;
        entries.sort_unstable_by_key(|s| s.id);
        Ok(Self {
            entries,
            control,
            instance: reply.instance,
            desktop: reply.desktop,
        })
    }
}

/// Keep the same read-only connection from identity check to last lookup.
/// A replacement service may have assigned this number to a different shell.
pub(crate) struct FolderSource {
    control: Connection,
    id: u64,
}

impl FolderSource {
    pub async fn open(path: &str, instance: &str, id: u64) -> io::Result<Self> {
        let list = SessionList::brief(path).await?;
        if list.instance != instance || !list.entries.iter().any(|e| e.id == id && e.exit.is_none())
        {
            return Err(io::Error::other("Session closed"));
        }
        Ok(Self {
            control: list.control,
            id,
        })
    }

    pub async fn group(&mut self) -> io::Result<Option<u32>> {
        let reply = self.control.check_idle(self.id).await?;
        if reply.exit.is_some() {
            return Err(io::Error::other("Session closed"));
        }
        Ok(reply.target.map(|t| t.group))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Foreground {
    pub group: u32,
    pub program: String,
}

impl Foreground {
    pub fn acp_helper(&self) -> bool {
        // Linux appends this suffix after a per-user binary upgrade.
        // Control also requires matching the live peer's PID on the socket.
        matches!(
            self.program.as_str(),
            "gladterm-acp" | "gladterm-acp (deleted)"
        )
    }
}

#[derive(Clone, Copy)]
pub(crate) enum End {
    Explicit,
    Running,
    /// Like `Running`, but only a shell that still waits. Nobody was asked. A
    /// refused end leaves the view connected. The program with the number
    /// `caller` may run: it asks for the end itself.
    Idle {
        caller: Option<u32>,
    },
}

#[derive(Serialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Command {
    #[serde(skip)]
    End(End),
    #[serde(skip)]
    Folder {
        id: u64,
        found: LastFolder,
    },
    #[serde(skip)]
    Directory {
        id: u64,
    },
    #[serde(skip)]
    Prompt(Prompt),
    Watch {
        id: u64,
    },
    ChatInput {
        instance: String,
        id: u64,
        expected: u64,
        target: Foreground,
        revision: crate::event_log::Revision,
        data: Vec<u8>,
    },
    Focus {
        id: u64,
        active: bool,
    },
    Notified {
        id: u64,
        number: u64,
        opened: bool,
    },
    Claim {
        id: u64,
        instance: Option<String>,
        colors: Option<Colors>,
        secret: Option<Secret>,
    },
    Colors {
        id: u64,
        colors: Option<Colors>,
    },
    Rename {
        id: u64,
        instance: String,
        name: String,
    },
    Foreground {
        id: u64,
        check_idle: bool,
    },
    Input {
        id: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        target: Option<Foreground>,
        data: Vec<u8>,
        expected: Option<u64>,
        /// How many errors the window had shown when the user typed this.
        #[serde(skip)]
        errors: u64,
        /// Only reports of a moved mouse, which the service may drop. An older
        /// service ignores this.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        movement: bool,
    },
    ClearScrollback {
        id: u64,
    },
    TakeCopy {
        id: u64,
    },
    Scroll {
        id: u64,
        delta: i32,
        expected: Option<u64>,
    },
    Resize {
        id: u64,
        cols: usize,
        rows: usize,
    },
}

#[derive(Default, Deserialize)]
pub struct Answer {
    ok: Option<bool>,
    error: Option<String>,
    pub target: Option<Foreground>,
    /// Only for `Command::Directory`.
    #[serde(skip)]
    pub working_directory: Option<PathBuf>,
    #[serde(default)]
    pub idle_shell: bool,
    pub exit: Option<String>,
    instance: Option<String>,
    chat: Option<String>,
    events: Option<String>,
    reader: Option<String>,
    pub directory: Option<String>,
    pub copy: Option<Copied>,
}

/// Text a program copied with OSC 52.
#[derive(Deserialize)]
pub struct Copied {
    pub primary: bool,
    pub text: String,
}

impl Answer {
    pub fn local_events(&self, socket: &str) -> Option<(PathBuf, String)> {
        let file = local_events(socket, self.events.as_deref()?)?;
        Some((file, local_reader(self.reader.as_deref()?)?))
    }
}

/// The most bytes in one input.
pub const MAX_INPUT: usize = 128 * 1024;
pub const TOO_LONG: &str = "Paste in chunks smaller than 128 KiB.";
/// How many requests can wait for the service.
const WAITING: usize = 128;

type Accepted = Result<(), String>;
pub(crate) type Response = Result<Answer, String>;
/// The user can know an error after this time.
const NOTICED: Duration = Duration::from_secs(1);

type Outbound = (Command, Option<Done>);
pub struct View {
    pub access: Access,
    pub id: u64,
    pub instance: String,
    pub secret: Arc<Secret>,
    /// Where the session started, or a later folder once somebody looked.
    pub folder: LastFolder,
    /// The colors that the service got from here.
    colors: Option<Colors>,
    commands: Sender<Outbound>,
    pacing: Sender<Duration>,
    /// How often the screen was hidden.
    hides: Arc<AtomicU64>,
    errors: u64,
    /// When the window showed the last one.
    warned: Option<Instant>,
    _io: gpui::Task<()>,
}

impl Session {
    pub async fn spawn(
        path: &str,
        (cols, rows): (usize, usize),
        instance: Option<&str>,
        parent: Option<u64>,
        argv: &[&str],
        events: Option<&str>,
        cwd: Option<&str>,
    ) -> io::Result<Session> {
        let engine = *ENGINE.lock().unwrap();
        let mut control = Connection::open(path).await?;
        let reply = control
            .call(&json!({
                "op":"spawn", "instance":instance, "argv":argv, "cols":cols, "rows":rows,
                "cwd":cwd, "cwd_from":parent.filter(|_|cwd.is_none()), "events":events,
                "colors":colors(), "engine":engine
            }))
            .await
            .map_err(unconfirmed)?;
        let response: Value = serde_json::from_slice(&reply)?;
        let id = response["id"].as_u64().ok_or_else(|| {
            Failure::reply(&response).unwrap_or_else(|| io::Error::other("Cannot create shell"))
        })?;
        // The program runs, whatever happens now.
        Self::attach(path, id, control, Access::Control, instance, None)
            .await
            .map_err(unconfirmed)
    }

    pub async fn rename(path: &str, instance: &str, id: u64, name: &str) -> anyhow::Result<()> {
        let mut control = Connection::open(path).await?;
        control
            .command(&Command::Rename {
                id,
                instance: instance.to_owned(),
                name: name.to_owned(),
            })
            .await?;
        Ok(())
    }

    // Close itself is an administrative command. Claim first so a different
    // controller taking over since the picker opened prevents the close.
    pub async fn end_detached(path: &str, instance: &str, id: u64, mode: End) -> io::Result<()> {
        let mut control = Connection::open(path).await?;
        let secret = secret_for(Access::Control, Some(instance), id)?;
        let claim = Access::Control.command(id, Some(instance), Some(*secret));
        control.command(&claim).await?;
        control.close_session(id, mode).await
    }

    pub async fn attach_running(path: &str, instance: &str, id: u64) -> io::Result<Session> {
        let session = Self::connect(path, id, Access::Control, Some(instance)).await?;
        if session.frame.exit.is_some() {
            return Err(io::Error::other(
                "Session finished. Choose View to inspect its output.",
            ));
        }
        Ok(session)
    }

    pub async fn connect(
        path: &str,
        id: u64,
        access: Access,
        instance: Option<&str>,
    ) -> io::Result<Session> {
        let control = Connection::open(path).await?;
        Self::attach(path, id, control, access, instance, None).await
    }

    /// Connect a view again that has lost its connection. The service may not
    /// know that yet, and only this view can take its control back.
    pub async fn reconnect(
        path: &str,
        id: u64,
        access: Access,
        instance: &str,
        secret: Arc<Secret>,
    ) -> io::Result<Session> {
        let control = Connection::open(path).await?;
        Self::attach(path, id, control, access, Some(instance), Some(secret)).await
    }

    async fn attach(
        path: &str,
        id: u64,
        mut control: Connection,
        access: Access,
        expected: Option<&str>,
        secret: Option<Arc<Secret>>,
    ) -> io::Result<Session> {
        let secret = secret.map_or_else(|| secret_for(access, expected, id), Ok)?;
        // Before the claim reads them, so that no change is lost.
        let colors = colors();
        let claim = access.command(id, expected, Some(*secret));
        let response: Answer = serde_json::from_slice(&control.call(&claim).await?)?;
        if response.ok != Some(true) {
            return Err(io::Error::other(
                response
                    .error
                    .unwrap_or_else(|| "Cannot control session".into()),
            ));
        }
        let instance = response.instance.as_deref().ok_or_else(|| {
            io::Error::other(
                "Missing service identity. Use the same GladTerm version on both ends.",
            )
        })?;
        if expected.is_some_and(|id| id != instance) {
            return Err(io::Error::other(
                "Session service changed. Open a new session list.",
            ));
        }
        let mut frames = Connection::open(path).await?;
        // A new connection has no delta base. Get the first complete screen
        // before the window can deliver even a single keystroke. Pictures can
        // take long on a slow link, so the next poll brings them.
        let bytes = frames
            .ask_screen(&json!({"op":"poll","instance":instance,"id":id,"after":0,"delta":true,"palette":true,"wait":0}))
            .await?;
        let frame: WireFrame = decode_reply(&bytes)?;
        Ok(Self {
            id,
            socket: path.to_owned(),
            access,
            secret,
            colors,
            events: response.local_events(path),
            directory: response.directory,
            launched: None,
            remote_chat: response
                .chat
                .as_deref()
                .and_then(crate::chat::Harness::lookup),
            instance: instance.to_owned(),
            frame: frame.apply(&[], &Vec::new())?,
            control,
            frames,
        })
    }

    pub fn start(self, executor: &gpui::BackgroundExecutor) -> (View, Frame, Receiver<Event>) {
        let Self {
            id,
            socket,
            instance,
            remote_chat: _,
            launched: _,
            directory,
            events: _,
            access,
            secret,
            colors,
            frame,
            mut control,
            frames,
        } = self;
        let (commands, queue) = async_channel::bounded(WAITING);
        let (pacing, intervals) = async_channel::bounded(1);
        let hides = Arc::new(AtomicU64::new(1));
        let hidden = hides.clone();
        let (events, updates) = async_channel::bounded(1);
        let base = (frame.lines.clone(), frame.pictures.clone());
        let decoder = executor.clone();
        let task = executor.spawn(async move {
            // Control goes first when both streams are ready. If either fails,
            // cancel its sibling and release the claim, even on a hidden tab.
            // Decoding pictures can take a while. Input shares this task, so
            // it must not wait for them.
            let decode = |delta: WireFrame, lines: Vec<Row>, pictures| {
                let frame = async move { delta.apply(&lines, &pictures) };
                Box::pin(decoder.spawn(frame)) as future::Boxed<_>
            };
            let frames = poll(frames, id, 0, base, (intervals, &hidden), &events, decode);
            let result = serve_view(&socket, id, &mut control, &queue, &events, frames).await;
            if let Err(e) = result {
                let _ = events.send(Err(e.to_string())).await;
            }
        });
        let mut view = View {
            id,
            instance,
            access,
            secret,
            folder: Arc::new(Mutex::new(directory)),
            colors,
            commands,
            pacing,
            hides,
            errors: 0,
            warned: None,
            _io: task,
        };
        // The theme can have changed since the claim.
        view.tell_colors();
        (view, frame, updates)
    }
}

impl Drop for View {
    fn drop(&mut self) {
        if self.access == Access::Control {
            let session = (self.instance.clone(), self.id);
            LEFT.lock().unwrap().insert(session, self.secret.clone());
        }
    }
}

impl View {
    /// Whether movement of the mouse should be dropped. It is the only input that
    /// may be: the next movement or click tells the program the position again.
    pub fn is_behind(&self) -> bool {
        self.commands.len() >= WAITING / 4
    }
    pub fn detach(&self) {
        // A rendered frame can still hold the page after the tab is gone.
        self.commands.close();
    }

    fn send(&self, msg: Command, completion: Option<Done>) -> Accepted {
        if self.commands.is_closed() {
            return Err("Disconnected. Reattach to the session.".into());
        }
        if let Command::Input { data, .. } = &msg
            && data.len() > MAX_INPUT
        {
            return Err(TOO_LONG.into());
        }
        self.commands.try_send((msg, completion)).map_err(|_| {
            "Queue full. Some input was lost. Check the line before pressing Enter.".into()
        })
    }
    fn request(&self, command: Command) -> Result<Waiting, String> {
        let (done, rx) = replies();
        self.send(command, Some(done))?;
        Ok(rx)
    }
    pub fn foreground(&self) -> Result<Waiting, String> {
        self.request(Command::Foreground {
            id: self.id,
            check_idle: false,
        })
    }
    /// Where the foreground program of a local session is, before any later input.
    pub fn working_directory(&self) -> Result<Waiting, String> {
        self.request(Command::Directory { id: self.id })
    }
    pub fn check_idle(&self) -> Result<Waiting, String> {
        self.request(Command::Foreground {
            id: self.id,
            check_idle: true,
        })
    }
    pub fn change_access(&mut self, next: Access) -> Result<Waiting, String> {
        // The view that had control can have closed since this one opened.
        if next == Access::Control
            && let Some(secret) = left(&self.instance, self.id)
        {
            self.secret = secret;
        }
        self.request(next.command(self.id, Some(&self.instance), Some(*self.secret)))
    }
    /// Find the folder before a local session ends, so that its tab can open again.
    pub fn note_folder(&self) {
        let _ = self.send(
            Command::Folder {
                id: self.id,
                found: self.folder.clone(),
            },
            None,
        );
    }
    /// The code is `Unknown` if the session may have ended without an answer.
    pub fn end(&self, mode: End) -> impl Future<Output = Result<(), Failure>> + use<> {
        let reply = self.request(Command::End(mode));
        async move {
            let failed = |reason| Failure::new(Code::Failed, reason);
            match reply.map_err(failed)?.recv().await {
                Ok(answer) => answer.map(|_| ()).map_err(failed),
                Err(_) => Err(Failure::new(
                    Code::Unknown,
                    "Connection lost. Check the session list.",
                )),
            }
        }
    }
    pub fn rename(&self, name: &str) -> Result<Waiting, String> {
        self.request(Command::Rename {
            id: self.id,
            instance: self.instance.clone(),
            name: name.to_owned(),
        })
    }
    pub fn watching(&self) -> bool {
        self.access == Access::Watch
    }
    /// Whether the connection ended. Another client can have control by now.
    pub fn closed(&self) -> bool {
        self.commands.is_closed()
    }
    #[cfg(test)]
    pub fn unconnected(access: Access) -> (Self, impl Sized) {
        let (commands, writer) = async_channel::bounded(1);
        let view = Self {
            access,
            id: 1,
            instance: "a".into(),
            secret: Arc::default(),
            folder: Default::default(),
            colors: None,
            commands,
            pacing: async_channel::bounded(1).0,
            hides: Arc::default(),
            errors: 0,
            warned: None,
            _io: gpui::Task::ready(()),
        };
        (view, writer)
    }
    pub fn focus(&self, active: bool) -> Accepted {
        self.send(
            Command::Focus {
                id: self.id,
                active,
            },
            None,
        )
    }
    /// Tell a terminal under control the colors that `set_colors` got since.
    pub fn tell_colors(&mut self) {
        let (id, colors) = (self.id, colors());
        // Nobody waits for the answer. An older service refuses it.
        if self.access == Access::Control
            && self.colors != colors
            && self.request(Command::Colors { id, colors }).is_ok()
        {
            self.colors = colors;
        }
    }
    /// The user opened or removed a notification of the program.
    pub fn notified(&self, number: u64, opened: bool) -> Accepted {
        let id = self.id;
        let message = Command::Notified { id, number, opened };
        self.send(message, None)
    }
    /// The window shows an error of the service. Keys that the user typed before
    /// that and after a refused paste were meant for what it would have left.
    pub fn saw_error(&mut self) {
        self.errors += 1;
        self.warned = Some(Instant::now());
    }
    /// How often the tab was hidden.
    pub fn hides(&self) -> u64 {
        self.hides.load(Relaxed)
    }
    /// Whether the user cannot know the last error yet.
    pub fn just_warned(&self) -> bool {
        self.warned.is_some_and(|at| at.elapsed() < NOTICED)
    }
    /// The bytes of a paste. Typing goes on after a refused one, but a Return that
    /// was meant for the pasted text would run what is at the prompt.
    pub fn encode_paste(&mut self, text: &str, bracketed: bool) -> Result<Vec<u8>, &'static str> {
        crate::grid::paste(text, bracketed).inspect_err(|_| self.saw_error())
    }
    pub fn input(&self, data: Vec<u8>, target: Option<Foreground>, movement: bool) -> Accepted {
        // Nobody reads a message this fast, and Return would run what is left at
        // the prompt.
        if matches!(data[..], [b'\r' | b'\n']) && self.just_warned() {
            return Ok(());
        }
        self.send(
            Command::Input {
                movement,
                id: self.id,
                data,
                errors: self.errors,
                expected: None,
                target,
            },
            None,
        )
    }
    // A queued request can still be rejected by the daemon. While awaiting
    // this result the UI must not forward subsequent keys to the PTY.
    pub fn guarded(
        &self,
        data: Vec<u8>,
        expected: u64,
        target: Option<Foreground>,
    ) -> Result<Waiting, String> {
        self.request(Command::Input {
            movement: false,
            id: self.id,
            data,
            errors: self.errors,
            expected: Some(expected),
            target,
        })
    }
    #[allow(clippy::too_many_arguments)]
    pub fn prompt(
        &self,
        data: Vec<u8>,
        target: Foreground,
        harness: crate::chat::Harness,
        frame: &Frame,
        review: crate::feed::Review,
        key: bool,
        local: bool,
        named: Option<SessionKey>,
    ) -> Result<Waiting, String> {
        self.request(Command::Prompt(Prompt {
            instance: self.instance.clone(),
            id: self.id,
            harness,
            inline: frame.inline.clone(),
            review,
            target,
            key,
            local,
            named,
            data,
        }))
    }
    pub fn chat_input(
        &self,
        data: Vec<u8>,
        expected: u64,
        target: Foreground,
        revision: crate::event_log::Revision,
    ) -> Result<Waiting, String> {
        self.request(Command::ChatInput {
            instance: self.instance.clone(),
            id: self.id,
            data,
            expected,
            target,
            revision,
        })
    }

    pub fn clear_scrollback(&self) -> Result<Waiting, String> {
        self.request(Command::ClearScrollback { id: self.id })
    }
    pub fn take_copy(&self) -> Result<Waiting, String> {
        self.request(Command::TakeCopy { id: self.id })
    }
    pub fn scroll(&self, delta: i32) -> Accepted {
        self.send(
            Command::Scroll {
                id: self.id,
                delta,
                expected: None,
            },
            None,
        )
    }
    pub fn jump(&self, delta: i32, seq: u64) -> Result<Waiting, String> {
        self.request(Command::Scroll {
            id: self.id,
            delta,
            expected: Some(seq),
        })
    }
    pub fn resize(&self, cols: usize, rows: usize) -> Accepted {
        self.send(
            Command::Resize {
                id: self.id,
                cols,
                rows,
            },
            None,
        )
    }
    // Zero suspends polling. A missing display rate retains the 60 Hz default.
    pub fn set_pacing(&self, visible: bool, refresh: Option<Duration>) {
        let interval = if visible {
            Duration::from_micros(
                refresh.map_or(16_667, |d| d.as_micros().clamp(8_333, 33_333) as u64),
            )
        } else {
            self.hides.fetch_add(1, Relaxed);
            Duration::ZERO
        };
        // Only the most recent visibility/refresh change matters.
        let _ = self.pacing.force_send(interval);
    }
}

/// Send the commands and read `frames` until the view is gone or its session ends.
async fn serve_view(
    socket: &str,
    id: u64,
    control: &mut Connection,
    queue: &Receiver<Outbound>,
    events: &Sender<Event>,
    frames: impl Future<Output = io::Result<()>>,
) -> io::Result<()> {
    let mut frames = std::pin::pin!(async { frames.await.map(|()| None) });
    // The View retains a sender after disconnect. Wake callers waiting
    // for replies to commands that never reached the control stream.
    let leave = || {
        queue.close();
        while queue.try_recv().is_ok() {}
    };
    loop {
        let commands = write_commands(socket, control, queue, events);
        let (mode, done) = match future::or(commands, frames.as_mut()).await {
            Ok(Some(end)) => end,
            result => {
                leave();
                return result.map(|_| ());
            }
        };
        let idle = matches!(mode, End::Idle { .. });
        if !idle {
            leave();
        }
        // Closing wakes a pending poll with an error. Nobody reads that while
        // the command is on its way.
        let result = control.close_session(id, mode).await;
        let lost =
            |e: &io::Error| Failure::within(e).is_some_and(|failure| failure.code == Code::Unknown);
        let stays = idle && result.as_ref().is_err_and(|e| !lost(e));
        if !stays {
            leave();
        }
        // Without an answer, `View::end` only learns that `done` is gone.
        if !result.as_ref().is_err_and(lost) {
            let _ = done.try_send(
                result
                    .map(|()| Answer::default())
                    .map_err(|e| e.to_string()),
            );
        }
        if !stays {
            return Ok(());
        }
    }
}

async fn write_commands(
    socket: &str,
    control: &mut Connection,
    queue: &Receiver<Outbound>,
    output: &Sender<Event>,
) -> io::Result<Option<(End, Done)>> {
    let mut pending: Option<Outbound> = None;
    let mut check: Option<Check> = None;
    let mut batch = 0;
    // The value of `errors` in a refused paste. The user typed keys with the same
    // value before the window knew, for what the paste would have left.
    let mut refused = None;
    loop {
        // With no outstanding request, a readable control stream means
        // disconnect or a protocol error. Watch it even while frames sleep.
        let mut screen = None;
        let (mut request, done) = if let Some(first) = pending.take() {
            first
        } else {
            let closed = async {
                control.0.fill_buf().await?;
                Err(io::Error::other(
                    "Connection closed or sent an unexpected reply.",
                ))
            };
            let checked = async {
                match &mut check {
                    Some(check) => screen = Some(check.screen.as_mut().await),
                    None => future::pending().await,
                }
                Ok(None)
            };
            // Keys that wait already come before a prompt that is ready.
            let command = async { Ok(Some(queue.recv().await)) };
            let next = future::or(command, future::or(closed, checked)).await?;
            match next {
                Some(Ok(command)) => command,
                Some(Err(_)) => break,
                None => {
                    let Check { prompt, done, .. } = check.take().unwrap();
                    (Command::Prompt(prompt), done)
                }
            }
        };
        if queue.is_closed() {
            break;
        }
        if let (Some(old), Command::Input { errors, .. }) = (refused, &request)
            && done.is_none()
        {
            if *errors <= old {
                continue;
            }
            refused = None;
        }
        // How many keys waited at the last reply. Anything between ends their batch.
        let waiting = std::mem::take(&mut batch);
        // After a release another client can type. Nobody may try the prompt
        // again, even if this client takes control back.
        if matches!(request, Command::Watch { .. })
            && let Some(Check {
                done: Some(done), ..
            }) = check.take()
        {
            let _ = done.try_send(Err(crate::chat::RELEASED.into()));
        }
        // A prompt was meant for the program as it was before these.
        if matches!(
            request,
            Command::End(_) | Command::Input { .. } | Command::ChatInput { .. }
        ) && let Some(check) = check.take()
        {
            refuse(check.done);
        }
        if let Command::End(mode) = request {
            return Ok(done.map(|done| (mode, done)));
        }
        if let Command::Folder { id, found } = request {
            let data = control.call(&json!({"op":"overview", "id":id})).await?;
            // The end of the session must not depend on this answer.
            let overview = serde_json::from_slice::<crate::overview::Overview>(&data).ok();
            let session = overview.and_then(|o| o.sessions.into_iter().find(|s| s.id == id));
            if let Some(session) = session
                && session.state != crate::overview::State::Exited
            {
                note_folder(session.pid, &found);
            }
            continue;
        }
        if let Command::Directory { id } = request {
            // A `cd` typed after the click waits in the queue. This only reads
            // the name of the folder, as `note_folder` does.
            let request = Command::Foreground {
                id,
                check_idle: false,
            };
            let mut answer: Answer = serde_json::from_slice(&control.call(&request).await?)?;
            let job = answer
                .target
                .as_ref()
                .filter(|job| !matches!(job.program.as_str(), "ssh" | "mosh-client" | "telnet"));
            answer.working_directory =
                job.and_then(|job| crate::platform::process::working_directory(job.group).ok());
            if let Some(done) = done {
                let _ = done.try_send(Ok(answer));
            }
            continue;
        }
        if let Command::Prompt(prompt) = request {
            // Spinners and status lines outrun the paint stream, so sample once.
            let Some(latest) = screen else {
                // One that was given up makes room for the next.
                if check.as_ref().is_some_and(|c| !abandoned(&c.done)) {
                    refuse(done);
                } else {
                    check = Some(Check::start(socket, prompt, done));
                }
                continue;
            };
            // From here to the write nothing waits.
            let write = latest.ok().and_then(|latest| prompt.checked(&latest));
            let Some(write) = write else {
                refuse(done);
                continue;
            };
            request = write;
        }
        // From here on nobody can withdraw a guarded write, for example because
        // the user leaves Chat. The checks above can take long.
        if let Command::Input {
            expected: Some(_), ..
        }
        | Command::ChatInput { .. } = &request
            && done.as_ref().is_some_and(|done| !done.claim.take())
        {
            continue;
        }
        // Only combine keys waiting at the previous input reply. A slow wake
        // must never fold a whole line into the first key. Return stays separate.
        if waiting > 0
            && let Command::Input {
                data,
                expected: None,
                target,
                movement,
                ..
            } = &mut request
            && !stands_alone(data)
        {
            for _ in 0..waiting {
                let Ok(next) = queue.try_recv() else { break };
                match next {
                    (
                        Command::Input {
                            data: more,
                            target: next_target,
                            expected: None,
                            movement: moved,
                            ..
                        },
                        None,
                    ) if *target == next_target
                        && data.len() + more.len() <= 4095
                        && !stands_alone(&more) =>
                    {
                        data.extend(more);
                        // Together with a key it must arrive.
                        *movement &= moved;
                    }
                    other => {
                        pending = Some(other);
                        break;
                    }
                }
            }
        }
        let response: Answer = serde_json::from_slice(&control.call(&request).await?)?;
        let accepted = if response.ok == Some(true) {
            Ok(response)
        } else {
            Err(response.error.unwrap_or_else(|| "Command rejected".into()))
        };
        if let Some(done) = done {
            let _ = done.try_send(accepted);
        } else if let Err(e) = accepted {
            // A queued Return cannot follow a rejected prefix. Drop the
            // stream and any remaining input before another key can be sent.
            if let Command::Input { data, errors, .. } = &request {
                if !crate::input::needs_brackets(data) {
                    return Err(io::Error::other(format!("Input rejected: {e}")));
                }
                refused = Some(*errors);
            }
            if output.send(Err(e)).await.is_err() {
                break;
            }
        }
        if pending.is_none() && matches!(request, Command::Input { expected: None, .. }) {
            batch = queue.len().saturating_sub(1);
        }
    }
    Ok(None)
}

/// Return, and a paste that the service can refuse.
fn stands_alone(data: &[u8]) -> bool {
    crate::input::is_paste(data) || data.contains(&b'\r') || data.contains(&b'\n')
}

async fn poll(
    mut conn: Connection,
    id: u64,
    mut seq: u64,
    mut base: (Vec<Row>, crate::grid::pictures::Pictures),
    (intervals, hides): (Receiver<Duration>, &AtomicU64),
    output: &Sender<Event>,
    decode: impl Fn(
        WireFrame,
        Vec<Row>,
        crate::grid::pictures::Pictures,
    ) -> future::Boxed<io::Result<Frame>>,
) -> io::Result<()> {
    let mut interval = Duration::ZERO;
    // The value of `hides` for the last screen that was asked for.
    let mut known = 0;
    loop {
        if let Ok(next) = intervals.try_recv() {
            interval = next;
        }
        if interval.is_zero() {
            let Ok(next) = intervals.recv().await else {
                break;
            };
            interval = next;
            continue;
        }
        let start = Instant::now();
        // Without a known screen, the service waits until it has a whole one.
        let limit = if seq == 0 { 30 } else { 4 };
        // What changed during a pause comes at once and is marked. A short one can
        // begin and end while the service still waits for a change.
        let begun = hides.load(Relaxed);
        let paused = std::mem::replace(&mut known, begun) != begun;
        let wait = if paused { 0 } else { 1000 };
        let bytes = conn
            .ask(limit, &json!({"op":"poll","id":id,"after":seq,"delta":true,"row_refs":true,"palette":true,"graphics":true,"wait":wait}))
            .await?;
        let mut frame = match serde_json::from_slice::<WireFrame>(&bytes) {
            Ok(delta) if delta.pictures.is_empty() => delta.apply(&base.0, &base.1)?,
            Ok(delta) => {
                let (lines, pictures) = std::mem::take(&mut base);
                decode(delta, lines, pictures).await?
            }
            Err(e) => {
                let status = serde_json::from_slice::<Value>(&bytes)?;
                if status == json!({"seq":seq}) {
                    continue;
                }
                return Err(io::Error::other(
                    status["error"]
                        .as_str()
                        .map(String::from)
                        .unwrap_or_else(|| e.to_string()),
                ));
            }
        };
        frame.resumed = paused || hides.load(Relaxed) != begun;
        seq = frame.seq;
        base.0.clone_from(&frame.lines);
        base.1.clone_from(&frame.pictures);
        if output.send(Ok(frame)).await.is_err() {
            break;
        }
        if start.elapsed() < interval {
            Timer::at(start + interval).await;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_specific_builtin_wait_names_the_screen() {
        let mut rule: ScreenRule = serde_json::from_value(serde_json::json!({
            "file":"vendor/herdr/codex.toml", "id":"trust_directory", "state":"blocked"
        }))
        .unwrap();
        assert_eq!(rule.advice(), Some("Folder trust · Answer in Terminal"));
        rule.state = crate::overview::State::Ready;
        assert_eq!(rule.advice(), None);
        rule.state = crate::overview::State::Blocked;
        rule.file = "custom.toml".into();
        assert_eq!(rule.advice(), None);
        rule.file = "vendor/herdr/codex.toml".into();
        rule.id = "weak_blocker".into();
        assert_eq!(rule.advice(), None);
    }

    #[test]
    fn a_late_reply_cannot_revive_an_expired_connection() {
        async_io::block_on(async {
            let (client, mut peer) = local::pair().unwrap();
            let mut connection = Connection(BufReader::new(client));
            let mut reply = std::pin::pin!(connection.call(&Command::Watch { id: 1 }));
            assert!(future::poll_once(reply.as_mut()).await.is_none());
            // Leave the client unscheduled until the deadline and reply are both ready.
            Timer::after(Duration::from_secs(4)).await;
            peer.write_all(b"{\"ok\":true}\n").await.unwrap();
            assert_eq!(reply.await.unwrap_err().kind(), io::ErrorKind::TimedOut);
        });
    }

    #[test]
    fn a_change_that_never_ends_is_an_error() {
        async_io::block_on(async {
            let (client, mut host) = local::pair().unwrap();
            let mut changes = Changes {
                service: Connection(BufReader::new(client)),
                instance: String::new(),
            };
            host.write_all(b"{\"session\":1}\n").await.unwrap();
            assert_eq!(changes.next().await.unwrap()["session"], 1);
            // The host keeps the connection open and sends no line break.
            let flood = async {
                host.write_all(&vec![b' '; MAX_REPLY]).await.unwrap();
                future::pending().await
            };
            let result = future::or(changes.next(), flood).await;
            assert_eq!(result.unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
        });
    }

    #[test]
    fn an_old_service_differs_from_a_broken_connection() {
        use gladterm_control::UnixListener;
        use std::io::Read;
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("control");
        let listener = UnixListener::bind(&path).unwrap();
        let replies: [&[u8]; 3] = [b"{\"error\":\"unknown\"}\n", b"", b"{\"instance\":\"a\"}\n"];
        let service = std::thread::spawn(move || {
            for reply in replies {
                let mut peer = listener.accept().unwrap().0;
                let _ = peer.read(&mut [0; 256]).unwrap();
                std::io::Write::write_all(&mut peer, reply).unwrap();
            }
        });
        let open = || {
            let opened = async_io::block_on(Changes::notices(path.to_str().unwrap()));
            opened.map(|c| c.instance).map_err(|e| e.kind())
        };
        assert_eq!(open(), Err(io::ErrorKind::Unsupported));
        assert!(open().is_err_and(|kind| kind != io::ErrorKind::Unsupported));
        assert_eq!(open(), Ok("a".into()));
        service.join().unwrap();
        assert!(open().is_err_and(|kind| kind != io::ErrorKind::Unsupported));
    }

    /// Answer the requests of a client in order, and return them.
    async fn answer(
        peer: impl futures_lite::AsyncRead + futures_lite::AsyncWrite + Unpin,
        replies: &[Value],
    ) -> Vec<Value> {
        let mut peer = BufReader::new(peer);
        let mut requests = Vec::new();
        for reply in replies {
            let mut packet = String::new();
            peer.read_line(&mut packet).await.unwrap();
            let reply = format!("{reply}\n");
            peer.get_mut().write_all(reply.as_bytes()).await.unwrap();
            requests.push(serde_json::from_str(&packet).unwrap());
        }
        requests
    }

    fn state(idle: bool, group: u32) -> Value {
        json!({"ok":true, "idle_shell":idle, "target":{"group":group, "program":"a"}})
    }

    #[test]
    fn only_a_close_that_nobody_confirmed_wants_an_idle_shell() {
        let ok = json!({"ok":true});
        let idle = |caller| End::Idle { caller };
        // An older service has no check of its own, so the last look counts.
        for (mode, replies, expected) in [
            (
                idle(None),
                vec![state(true, 5), ok.clone()],
                Some((true, None)),
            ),
            (
                idle(Some(7)),
                vec![state(false, 7), ok.clone()],
                Some((true, Some(7))),
            ),
            (idle(Some(7)), vec![state(false, 8)], None),
            (idle(None), vec![state(false, 7)], None),
            (End::Running, vec![ok.clone()], Some((false, None))),
        ] {
            let (client, server) = local::pair().unwrap();
            let mut connection = Connection(BufReader::new(client));
            let close = connection.close_session(1, mode);
            let (closed, sent) = async_io::block_on(future::zip(close, answer(server, &replies)));
            assert_eq!(closed.is_ok(), expected.is_some());
            let last = sent.last().unwrap();
            if let Some((idle, caller)) = expected {
                assert_eq!(last["op"], "close_running");
                assert_eq!(last["idle"] == true, idle);
                assert_eq!(last["caller"].as_u64(), caller);
            } else {
                assert_eq!(last["op"], "foreground");
            }
        }
    }

    #[test]
    fn a_session_opened_again_replaces_only_the_connection_of_a_closed_view() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("control");
        let listener = gladterm_control::UnixListener::bind(&path).unwrap();
        let path = path.to_str().unwrap();
        // The secret that a new view sends. The service refuses it.
        let claimed = |instance: &str| {
            let connect = Session::connect(path, 1, Access::Control, Some(instance));
            let (session, claim) = std::thread::scope(|threads| {
                let session = threads.spawn(|| async_io::block_on(connect).is_ok());
                let mut peer = std::io::BufReader::new(listener.accept().unwrap().0);
                let mut claim = String::new();
                std::io::BufRead::read_line(&mut peer, &mut claim).unwrap();
                std::io::Write::write_all(peer.get_mut(), b"{\"error\":\"no\"}\n").unwrap();
                (session.join().unwrap(), claim)
            });
            assert!(!session);
            let claim: Value = serde_json::from_str(&claim).unwrap();
            serde_json::from_value::<Secret>(claim["secret"].clone()).unwrap()
        };
        let view = |access, secret: Arc<Secret>| {
            let (mut view, _) = View::unconnected(access);
            (view.instance, view.secret) = ("closed".into(), secret);
            view
        };
        let secret = Arc::new([7; 16]);
        drop(view(Access::Watch, secret.clone()));
        let open = view(Access::Control, secret);
        assert_ne!(claimed("closed"), [7; 16]);
        // After F5 the old view goes, and the new one has the secret.
        let again = view(Access::Control, open.secret.clone());
        drop(open);
        assert_ne!(claimed("closed"), [7; 16]);
        drop(again);
        assert_ne!(claimed("other"), [7; 16]);
        // Also a second time, when the network was still gone at the first.
        assert_eq!(claimed("closed"), [7; 16]);
        assert_eq!(claimed("closed"), [7; 16]);
        // A new view that only watches leaves it to the one that takes control.
        let other = secret_for(Access::Watch, Some("closed"), 1).unwrap();
        assert_ne!(*other, [7; 16]);
        // A view that watched all the time takes it with control, and keeps it.
        let mut watcher = view(Access::Watch, Arc::new([8; 16]));
        let _ = watcher.change_access(Access::Control);
        assert_eq!(*watcher.secret, [7; 16]);
        let _ = watcher.change_access(Access::Control);
        assert_eq!(*watcher.secret, [7; 16]);
        assert_ne!(claimed("closed"), [7; 16]);
    }

    #[test]
    fn a_refused_close_leaves_the_view_connected() {
        let (client, server) = local::pair().unwrap();
        let mut control = Connection(BufReader::new(client));
        let (commands, queue) = async_channel::bounded(8);
        let (events, _updates) = async_channel::bounded(1);
        let (frame, frames) = async_channel::bounded::<()>(1);
        let polled = std::cell::Cell::new(0);
        let poll = async {
            while frames.recv().await.is_ok() {
                polled.set(polled.get() + 1);
            }
            Ok(())
        };
        let refusal = json!({"error":"A program started in this terminal."});
        let ok = json!({"ok":true});
        let answers = [state(true, 5), refusal, ok.clone(), state(true, 5), ok];
        let ask = async || {
            let (done, reply) = replies();
            let end = Command::End(End::Idle { caller: None });
            commands.try_send((end, Some(done))).unwrap();
            reply.recv().await.unwrap()
        };
        let user = async {
            assert!(ask().await.is_err());
            // Keys and frames still work, and so does the next close.
            assert!(!commands.is_closed());
            frame.send(()).await.unwrap();
            let focus = Command::Focus {
                id: 1,
                active: true,
            };
            commands.try_send((focus, None)).unwrap();
            assert!(ask().await.is_ok());
        };
        let view = serve_view("", 1, &mut control, &queue, &events, poll);
        let all = future::zip(view, future::zip(user, answer(server, &answers)));
        let (left, ((), sent)) = async_io::block_on(all);
        left.unwrap();
        let ops: Vec<_> = sent.iter().map(|request| &request["op"]).collect();
        let close = ["foreground", "close_running"];
        assert_eq!(ops, [close[0], close[1], "focus", close[0], close[1]]);
        assert_eq!(polled.get(), 1);
        assert!(commands.is_closed());
    }

    /// The answer can still come, and the next command must not take it.
    #[test]
    fn an_unanswered_look_ends_the_connection() {
        for answers in [&[json!("half")][..], &[]] {
            let (client, server) = local::pair().unwrap();
            let mut control = Connection(BufReader::new(client));
            let (commands, queue) = async_channel::bounded(8);
            let (events, _updates) = async_channel::bounded(1);
            let (done, reply) = replies();
            let end = Command::End(End::Idle { caller: None });
            commands.try_send((end, Some(done))).unwrap();
            let frames = future::pending();
            let view = serve_view("", 1, &mut control, &queue, &events, frames);
            let late = Timer::after(Duration::from_secs(20));
            let view = future::or(async { Some(view.await) }, async {
                late.await;
                None
            });
            let service = async {
                let mut server = server;
                answer(&mut server, answers).await;
                server
            };
            let (left, _server) = async_io::block_on(future::zip(view, service));
            assert!(left.is_some() && commands.is_closed());
            assert!(async_io::block_on(reply.recv()).is_err());
        }
    }

    #[test]
    fn a_delayed_writer_keeps_the_first_key_and_return_separate() {
        async_io::block_on(async {
            let (client, server) = local::pair().unwrap();
            let mut connection = Connection(BufReader::new(client));
            let mut peer = BufReader::new(server);
            let (tx, rx) = async_channel::bounded(8);
            let (events, _updates) = async_channel::bounded(1);
            let mut writer = std::pin::pin!(write_commands("", &mut connection, &rx, &events));
            // The writer sleeps until after all four keystrokes have arrived.
            assert!(future::poll_once(writer.as_mut()).await.is_none());
            for byte in b" ab\r" {
                let key = Command::Input {
                    movement: false,
                    id: 1,
                    errors: 0,
                    data: vec![*byte],
                    target: None,
                    expected: None,
                };
                tx.try_send((key, None)).unwrap();
            }
            for expected in [b" ".as_slice(), b"ab"] {
                assert!(future::poll_once(writer.as_mut()).await.is_none());
                let mut packet = String::new();
                peer.read_line(&mut packet).await.unwrap();
                assert_eq!(
                    serde_json::from_str::<Value>(&packet).unwrap()["data"],
                    json!(expected)
                );
                peer.get_mut().write_all(b"{\"ok\":true}\n").await.unwrap();
            }
            // Detach before the writer processes the second reply.
            tx.close();
            assert!(writer.await.unwrap().is_none());
            assert!(future::poll_once(peer.fill_buf()).await.is_none());
        });
    }

    #[test]
    fn return_waits_until_the_user_can_know_an_error() {
        // The queue has room for one.
        let (mut view, _writer) = View::unconnected(Access::Control);
        let input = |view: &View, text: &str| view.input(text.into(), None, false).is_ok();
        view.saw_error();
        assert!(input(&view, "\r") && input(&view, "\r") && input(&view, "a"));
        view.warned = Instant::now().checked_sub(NOTICED);
        assert!(!input(&view, "\r"));
    }

    #[test]
    fn movement_during_a_stall_leaves_room_for_clicks_and_keys() {
        let (mut view, _) = View::unconnected(Access::Control);
        let (commands, queue) = async_channel::bounded(WAITING);
        view.commands = commands;
        for column in 1..1000 {
            if !view.is_behind() {
                let report = format!("\x1b[<35;{column};1M");
                view.input(report.into(), None, true).unwrap();
            }
        }
        let typed = ["\x1b[<0;9;1M", "\x1b[<0;9;1m", "l", "s", "\r"];
        for data in typed {
            view.input(data.into(), None, false).unwrap();
        }
        let sent: Vec<_> = std::iter::from_fn(|| queue.try_recv().ok())
            .filter_map(|(command, _)| match command {
                Command::Input { data, .. } => Some(String::from_utf8(data).unwrap()),
                _ => None,
            })
            .collect();
        assert!(sent.ends_with(&typed.map(String::from)));
        // The program saw where the movement began.
        assert_eq!(sent[0], "\x1b[<35;1;1M");
    }

    #[test]
    fn a_return_after_a_refused_paste_runs_nothing() {
        let (mut view, _writer) = View::unconnected(Access::Control);
        let long = "a".repeat(200 * 1024);
        assert_eq!(view.encode_paste(&long, true), Err(TOO_LONG));
        view.input(b"\r".into(), None, false).unwrap();
        assert_eq!(view.commands.len(), 0);
        view.input(b"a".into(), None, false).unwrap();
        assert_eq!(view.commands.len(), 1);
    }

    #[test]
    fn only_movement_alone_is_marked_for_the_service() {
        async_io::block_on(async {
            let (client, server) = local::pair().unwrap();
            let mut connection = Connection(BufReader::new(client));
            let mut peer = BufReader::new(server);
            let (mut view, _) = View::unconnected(Access::Control);
            let (commands, queue) = async_channel::bounded(8);
            view.commands = commands;
            let (events, _updates) = async_channel::bounded(1);
            let user = async {
                // The first goes alone. What waits at its reply goes together.
                for batch in [[true; 3], [true, true, false], [false, true, true]] {
                    for movement in batch {
                        view.input(b"m".into(), None, movement).unwrap();
                    }
                    for part in [&batch[..1], &batch[1..]] {
                        let mut packet = String::new();
                        peer.read_line(&mut packet).await.unwrap();
                        let sent: Value = serde_json::from_str(&packet).unwrap();
                        assert_eq!(sent["data"].as_array().unwrap().len(), part.len());
                        let marked = sent.get("movement") == Some(&json!(true));
                        assert_eq!(marked, part.iter().all(|&m| m), "{packet}");
                        peer.get_mut().write_all(b"{\"ok\":true}\n").await.unwrap();
                    }
                    Timer::after(Duration::from_millis(50)).await;
                }
            };
            let writer = async {
                let _ = write_commands("", &mut connection, &queue, &events).await;
                panic!("the connection ended");
            };
            future::or(user, writer).await;
        });
    }

    #[test]
    fn the_directory_is_read_before_later_input() {
        async_io::block_on(async {
            let (client, server) = local::pair().unwrap();
            let mut connection = Connection(BufReader::new(client));
            let mut peer = BufReader::new(server);
            let (tx, rx) = async_channel::bounded(8);
            let (events, _updates) = async_channel::bounded(1);
            let (done, answer) = replies();
            tx.try_send((Command::Directory { id: 1 }, Some(done)))
                .unwrap();
            let key = Command::Input {
                movement: false,
                id: 1,
                errors: 0,
                data: b"cd /\r".to_vec(),
                target: None,
                expected: None,
            };
            tx.try_send((key, None)).unwrap();
            let service = async {
                let mut packet = String::new();
                peer.read_line(&mut packet).await.unwrap();
                assert!(packet.contains("foreground"), "{packet}");
                let program = json!({"group": std::process::id(), "program": "bash"});
                let reply = format!("{}\n", json!({"ok": true, "target": program}));
                peer.get_mut().write_all(reply.as_bytes()).await.unwrap();
                packet.clear();
                peer.read_line(&mut packet).await.unwrap();
                assert!(packet.contains("input"), "{packet}");
                // The shell has not seen the input yet.
                let folder = answer
                    .try_recv()
                    .unwrap()
                    .unwrap()
                    .working_directory
                    .unwrap();
                assert_eq!(folder, std::env::current_dir().unwrap());
            };
            let writer = async {
                let _ = write_commands("", &mut connection, &rx, &events).await;
                panic!("the connection ended");
            };
            future::or(service, writer).await;
        });
    }

    #[test]
    fn only_keys_that_waited_behind_a_refused_paste_are_dropped() {
        async_io::block_on(async {
            let (client, server) = local::pair().unwrap();
            let mut connection = Connection(BufReader::new(client));
            let mut peer = BufReader::new(server);
            let (tx, rx) = async_channel::bounded(8);
            let (events, updates) = async_channel::bounded::<Event>(1);
            let input = |text: &str, errors| {
                let key = Command::Input {
                    movement: false,
                    id: 1,
                    errors,
                    data: text.into(),
                    target: None,
                    expected: None,
                };
                tx.try_send((key, None)).unwrap();
            };
            let user = async {
                input("\x1b[200~one\ttwo\x1b[201~", 3);
                input("a", 3);
                let mut packet = String::new();
                peer.read_line(&mut packet).await.unwrap();
                let sent: Value = serde_json::from_str(&packet).unwrap();
                assert_eq!(sent["data"][0], 0x1b);
                let refusal = format!("{}\n", json!({"error": crate::input::PASTE_BLOCKED}));
                peer.get_mut().write_all(refusal.as_bytes()).await.unwrap();
                let error = updates.recv().await.unwrap().unwrap_err();
                assert_eq!(error, crate::input::PASTE_BLOCKED);
                // The window has not shown the message yet, but does for `y`.
                input("\r", 3);
                input("y", 4);
                packet.clear();
                peer.read_line(&mut packet).await.unwrap();
                let sent: Value = serde_json::from_str(&packet).unwrap();
                assert_eq!(sent["data"], json!(b"y"));
            };
            let writer = async {
                let end = write_commands("", &mut connection, &rx, &events).await;
                panic!("ended early: {}", end.is_ok());
            };
            future::or(writer, user).await;
        });
    }

    #[test]
    fn screens_from_before_the_tab_was_shown_are_marked() {
        let screen = |seq: u64| {
            format!(
                "{}\n",
                json!({"seq": seq, "cols": 1, "rows": 1, "offset": 0, "history": 0,
                    "cursor": null, "modes": [], "wraps": [], "exit": null, "inline": null,
                    "lines": [[]]})
            )
        };
        async_io::block_on(async {
            let (client, server) = local::pair().unwrap();
            let mut peer = BufReader::new(server);
            let (pacing, intervals) = async_channel::bounded(1);
            let (events, updates) = async_channel::bounded::<Event>(1);
            let base = (vec![Arc::default()], Vec::new());
            let hides = AtomicU64::new(1);
            let frames = Connection(BufReader::new(client));
            let reader = async {
                let end = poll(
                    frames,
                    1,
                    4,
                    base,
                    (intervals, &hides),
                    &events,
                    |_, _, _| unreachable!(),
                )
                .await;
                panic!("ended early: {}", end.is_ok());
            };
            let window = async {
                pacing.send(Duration::from_millis(1)).await.unwrap();
                // How often the tab was hidden before the reply, the reply and
                // whether its screen can be old. `None` is no screen.
                for (n, (hidden, reply, resumed)) in [
                    (0, "{\"seq\":4}\n".to_owned(), None),
                    (0, screen(5), Some(false)),
                    // It was hidden and shown again while the service waited.
                    (1, screen(6), Some(true)),
                    (0, screen(7), Some(true)),
                    (0, screen(8), Some(false)),
                ]
                .into_iter()
                .enumerate()
                {
                    let mut packet = String::new();
                    peer.read_line(&mut packet).await.unwrap();
                    let asked: Value = serde_json::from_str(&packet).unwrap();
                    let first = matches!(n, 0 | 3);
                    assert_eq!(asked["wait"], if first { 0 } else { 1000 }, "{n}");
                    hides.fetch_add(hidden, Relaxed);
                    pacing.force_send(Duration::from_millis(1)).unwrap();
                    peer.get_mut().write_all(reply.as_bytes()).await.unwrap();
                    if let Some(resumed) = resumed {
                        let frame = updates.recv().await.unwrap().unwrap();
                        assert_eq!(frame.resumed, resumed, "{n}");
                    }
                }
            };
            future::or(reader, window).await;
        });
    }

    fn prompt() -> Command {
        Command::Prompt(Prompt {
            id: 1,
            instance: "a".into(),
            harness: crate::chat::Harness::Claude,
            inline: None,
            review: crate::feed::Review::Viewport(1),
            target: Foreground {
                group: 1,
                program: "claude".into(),
            },
            key: false,
            local: true,
            named: None,
            data: b"prompt\r".to_vec(),
        })
    }

    #[test]
    fn a_release_drops_a_prompt_that_waits_for_its_screen() {
        async_io::block_on(async {
            let (client, server) = local::pair().unwrap();
            let mut connection = Connection(BufReader::new(client));
            let mut peer = BufReader::new(server);
            let (tx, rx) = async_channel::bounded(3);
            let (events, _updates) = async_channel::bounded(1);
            let (done, waiting) = replies();
            tx.try_send((prompt(), Some(done))).unwrap();
            tx.try_send((Command::Watch { id: 1 }, None)).unwrap();
            let mut writer = std::pin::pin!(write_commands("", &mut connection, &rx, &events));
            assert!(future::poll_once(writer.as_mut()).await.is_none());
            let mut packet = String::new();
            peer.read_line(&mut packet).await.unwrap();
            assert!(packet.contains("watch"), "{packet}");
            let refused = waiting.try_recv().unwrap().err();
            assert_eq!(refused.as_deref(), Some(crate::chat::RELEASED));
            assert_eq!(
                crate::chat::refused_before_writing(crate::chat::RELEASED),
                None
            );
        });
    }

    #[cfg(unix)]
    #[test]
    fn a_new_service_is_not_asked_about_an_agent_of_the_old_one() {
        use std::io::{BufRead, BufReader, Write};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("control");
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let service = std::thread::spawn(move || {
            [(); 2].map(|()| {
                let (stream, _) = listener.accept().unwrap();
                let mut lines = BufReader::new(&stream).lines();
                assert!(lines.next().unwrap().unwrap().contains("watch"));
                let reply = b"{\"ok\":true,\"instance\":\"new\"}\n";
                (&stream).write_all(reply).unwrap();
                lines.count()
            })
        });
        let open = |instance| async_io::block_on(Agents::open(path.to_str().unwrap(), instance));
        assert!(open("new").is_ok());
        assert!(open("old").is_err());
        assert_eq!(service.join().unwrap(), [0, 0]);
    }

    /// The reply with a screen of Claude Code that takes a message.
    fn empty_prompt() -> String {
        let run = |col: usize, text: &str, width: usize| {
            json!([col, text, "#ffffff", "#000000", 0, width])
        };
        let border = json!([run(0, "────", 4)]);
        let screen = json!({
            "seq": 7, "cols": 4, "rows": 3, "offset": 0, "history": 0, "cursor": [2, 1],
            "modes": ["bracketed"], "wraps": [], "exit": null, "inline": null,
            "lines": [border, [run(0, "❯", 1), run(1, "\u{a0}", 1)], border],
        });
        format!("{screen}\n")
    }

    #[test]
    fn a_prompt_that_nobody_waits_for_is_never_submitted() {
        let screen = empty_prompt();
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("control");
        let service = gladterm_control::UnixListener::bind(&path).unwrap();
        async_io::block_on(async {
            let service = local::Listener::new(service).unwrap();
            for again in [false, true] {
                let (client, server) = local::pair().unwrap();
                let mut connection = Connection(BufReader::new(client));
                let mut peer = BufReader::new(server);
                let (tx, rx) = async_channel::bounded(8);
                let (events, _updates) = async_channel::bounded(1);
                let user = async {
                    let mut packet = String::new();
                    let (done, waiting) = replies();
                    tx.try_send((prompt(), Some(done))).unwrap();
                    let mut busy = BufReader::new(service.accept().await.unwrap());
                    busy.read_line(&mut packet).await.unwrap();
                    // The user leaves Chat before the screen arrives.
                    drop(waiting);
                    if again {
                        let (done, waiting) = replies();
                        tx.try_send((prompt(), Some(done))).unwrap();
                        let mut busy = BufReader::new(service.accept().await.unwrap());
                        busy.read_line(&mut packet).await.unwrap();
                        busy.get_mut().write_all(screen.as_bytes()).await.unwrap();
                        packet.clear();
                        peer.read_line(&mut packet).await.unwrap();
                        let sent: Value = serde_json::from_str(&packet).unwrap();
                        assert_eq!(sent["data"], json!(b"prompt\r"));
                        assert_eq!(sent["expected"], 7);
                        peer.get_mut().write_all(b"{\"ok\":true}\n").await.unwrap();
                        assert!(waiting.recv().await.unwrap().is_ok());
                    } else {
                        busy.get_mut().write_all(screen.as_bytes()).await.unwrap();
                        // The connection closes once the screen was read.
                        assert_eq!(busy.read_line(&mut packet).await.unwrap(), 0);
                    }
                    // The next command is the first thing to follow.
                    let focus = Command::Focus {
                        id: 1,
                        active: true,
                    };
                    tx.try_send((focus, None)).unwrap();
                    packet.clear();
                    peer.read_line(&mut packet).await.unwrap();
                    let sent: Value = serde_json::from_str(&packet).unwrap();
                    assert_eq!(sent["op"], "focus");
                };
                let writer = async {
                    let path = path.to_str().unwrap();
                    let end = write_commands(path, &mut connection, &rx, &events).await;
                    panic!("ended early: {}", end.is_ok());
                };
                future::or(writer, user).await;
            }
        });
    }

    #[test]
    fn either_the_writer_or_the_user_gets_a_guarded_write() {
        // A copy that Chat keeps does not keep the write alive.
        let (done, waiting) = replies();
        let kept = waiting.claim.clone();
        drop(waiting);
        assert!(!done.claim.take() && !kept.take());
        let (done, waiting) = replies();
        assert!(done.claim.take());
        assert!(!waiting.claim.take(), "the user withdrew a running write");
    }

    #[test]
    fn a_queued_message_is_not_written_after_the_user_left_chat() {
        let target = || Foreground {
            group: 1,
            program: "agent".into(),
        };
        let adapter = Command::Input {
            movement: false,
            id: 1,
            errors: 0,
            data: b"message\r".to_vec(),
            expected: Some(7),
            target: Some(target()),
        };
        let logged = Command::ChatInput {
            id: 1,
            instance: "a".into(),
            data: b"message\r".to_vec(),
            expected: 7,
            target: target(),
            revision: crate::event_log::Revision::new(&std::fs::metadata(".").unwrap()),
        };
        async_io::block_on(async {
            for message in [adapter, logged] {
                let (client, server) = local::pair().unwrap();
                let mut connection = Connection(BufReader::new(client));
                let mut peer = BufReader::new(server);
                let (tx, rx) = async_channel::bounded(2);
                let (events, _updates) = async_channel::bounded(1);
                let (done, waiting) = replies();
                tx.try_send((message, Some(done))).unwrap();
                drop(waiting);
                let after = Command::ClearScrollback { id: 1 };
                tx.try_send((after, None)).unwrap();
                let user = async {
                    let mut packet = String::new();
                    peer.read_line(&mut packet).await.unwrap();
                    assert!(packet.contains("clear_scrollback"), "{packet}");
                };
                let writer = async {
                    let _ = write_commands("", &mut connection, &rx, &events).await;
                    panic!("ended early");
                };
                future::or(writer, user).await;
            }
        });
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_prompt_never_reaches_a_conversation_that_chat_does_not_show() {
        let screen = empty_prompt();
        let home = tempfile::tempdir().unwrap();
        let me = std::process::id();
        let stat = std::fs::read_to_string("/proc/self/stat").unwrap();
        let start = stat.rsplit_once(')').unwrap().1.split_whitespace().nth(19);
        let info = json!({"pid": me, "procStart": start, "sessionId": "f00",
            "cwd": "/work", "status": "idle"});
        let mut parked = info.clone();
        parked["parkedJobId"] = "0a1b2c3d".into();
        std::fs::create_dir(home.path().join("sessions")).unwrap();
        let file = home.path().join(format!("sessions/{me}.json"));
        crate::platform::transcript::HOME.set(Some(home.path().into()));
        let path = home.path().join("control");
        let service = gladterm_control::UnixListener::bind(&path).unwrap();
        async_io::block_on(async {
            let service = local::Listener::new(service).unwrap();
            let named = |id: &str| Some(SessionKey::new(id));
            for (text, here, shown, sent) in [
                (info.to_string(), true, None, true),
                (parked.to_string(), true, None, false),
                (info.to_string()[1..].to_owned(), true, None, false),
                // Another computer can have a process of the same number.
                (parked.to_string(), false, None, true),
                // After a copy the file has to name the conversation in Chat.
                (info.to_string(), true, named("f00"), true),
                (info.to_string(), true, named("b00"), false),
                (parked.to_string(), true, named("f00"), false),
                ("{}".into(), true, named("f00"), false),
                ("{}".into(), true, None, true),
            ] {
                std::fs::write(&file, &text).unwrap();
                let (client, server) = local::pair().unwrap();
                let mut connection = Connection(BufReader::new(client));
                let mut peer = BufReader::new(server);
                let (tx, rx) = async_channel::bounded(1);
                let (events, _updates) = async_channel::bounded(1);
                let (done, waiting) = replies();
                let mut request = prompt();
                if let Command::Prompt(prompt) = &mut request {
                    prompt.target.group = me;
                    prompt.local = here;
                    prompt.named = shown;
                }
                tx.try_send((request, Some(done))).unwrap();
                let user = async {
                    let mut packet = String::new();
                    let mut ask = BufReader::new(service.accept().await.unwrap());
                    ask.read_line(&mut packet).await.unwrap();
                    ask.get_mut().write_all(screen.as_bytes()).await.unwrap();
                    packet.clear();
                    let refused = async { waiting.recv().await.unwrap().is_err() };
                    let written = async { peer.read_line(&mut packet).await.unwrap() == 0 };
                    assert_eq!(future::or(refused, written).await, !sent, "{text}");
                };
                let writer = async {
                    let path = path.to_str().unwrap();
                    let _ = write_commands(path, &mut connection, &rx, &events).await;
                    panic!("ended early");
                };
                future::or(writer, user).await;
            }
        });
        crate::platform::transcript::HOME.set(None);
    }

    #[test]
    fn a_prompt_that_waits_for_its_screen_neither_blocks_nor_follows_keys() {
        // This service accepts connections but never sends a screen.
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("control");
        let _service = gladterm_control::UnixListener::bind(&path).unwrap();
        async_io::block_on(async {
            let (client, server) = local::pair().unwrap();
            let mut connection = Connection(BufReader::new(client));
            let mut peer = BufReader::new(server);
            let (tx, rx) = async_channel::bounded(8);
            let (events, _updates) = async_channel::bounded(1);
            let (first, waiting) = replies();
            let (second, refused) = replies();
            tx.try_send((prompt(), Some(first))).unwrap();
            tx.try_send((prompt(), Some(second))).unwrap();
            let user = async {
                let changed = |reply: Response| reply.err().unwrap() == crate::chat::PROMPT_CHANGED;
                assert!(changed(refused.recv().await.unwrap()));
                assert!(waiting.is_empty());
                let key = Command::Input {
                    movement: false,
                    id: 1,
                    errors: 0,
                    data: b"x".to_vec(),
                    target: None,
                    expected: None,
                };
                tx.try_send((key, None)).unwrap();
                let mut packet = String::new();
                peer.read_line(&mut packet).await.unwrap();
                assert_eq!(
                    serde_json::from_str::<Value>(&packet).unwrap()["data"],
                    json!(b"x")
                );
                assert!(changed(waiting.recv().await.unwrap()));
                peer.get_mut().write_all(b"{\"ok\":true}\n").await.unwrap();
                tx.close();
                future::pending::<()>().await;
            };
            let writer = async {
                let path = path.to_str().unwrap();
                write_commands(path, &mut connection, &rx, &events)
                    .await
                    .unwrap();
            };
            future::or(writer, user).await;
            // The prompt itself never reached the terminal.
            assert!(future::poll_once(peer.fill_buf()).await.is_none());
        });
    }

    #[test]
    fn a_session_cannot_choose_an_arbitrary_local_plugin() {
        for value in [
            "/tmp/tool",
            "tool",
            "tasks.lua",
            "../a.chat.lua",
            "/tmp/tool.chat.lua",
            ".chat.lua",
        ] {
            assert!(local_reader(value).is_none());
        }
        assert!(local_reader("builtin").is_none());
        assert!(
            local_reader("build.chat.lua")
                .unwrap()
                .replace('\\', "/")
                .ends_with("/gladterm/plugins/build.chat.lua")
        );
    }
    #[test]
    fn changed_acp_helper_receives_no_prompt_bytes() {
        use gladterm_control::UnixListener;
        use std::io::Read;
        let home = tempfile::tempdir().unwrap();
        let listener = UnixListener::bind(home.path().join("acp.sock")).unwrap();
        let command = crate::worker::acp::Command::Prompt {
            after: 0,
            text: "local draft".into(),
        };
        let other_pid = std::process::id() + 1;
        let error = async_io::block_on(acp(&home.path().join("events.jsonl"), other_pid, &command))
            .unwrap_err();
        assert!(error.to_string().contains("ACP process changed"));
        let (mut stream, _) = listener.accept().unwrap();
        let mut bytes = vec![];
        stream.read_to_end(&mut bytes).unwrap();
        assert!(bytes.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn managed_log_stays_next_to_the_private_control_socket() {
        use std::{
            fs,
            os::unix::fs::{PermissionsExt, symlink},
        };
        let home = tempfile::tempdir().unwrap();
        fs::set_permissions(home.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let socket = home.path().join("control");
        let path = socket.to_str().unwrap();
        let name = "events-Abcdef1234567890";
        let dir = home.path().join(name);
        fs::create_dir(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(local_events(path, name), Some(dir.join("events.jsonl")));
        assert!(local_events(path, "events-../private/pathx").is_none());
        assert!(local_events(path, dir.to_str().unwrap()).is_none());
        let alias = "events-0123456789abcdef";
        symlink(&dir, home.path().join(alias)).unwrap();
        assert!(local_events(path, alias).is_none());
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(local_events(path, name).is_none());
    }

    #[test]
    fn spacing_marks_conjuncts_and_hangul_jamo_keep_their_full_cell_spans() {
        let run = |col, text: &str| Run(col, text.into(), 1, 2, 0, 1, [None; 2]);
        let mut line = ["क", "ि", "क्", "ष", "ᄀ", "ᅡ", "ᆨ", "ข", "ำ", "门", "本"]
            .into_iter()
            .enumerate()
            .map(|(i, s)| run(i, s))
            .collect();
        join_clusters(&mut line);
        let spans = line
            .iter()
            .map(|r| (r.0, r.1.as_str(), r.5))
            .collect::<Vec<_>>();
        assert_eq!(
            spans,
            [
                (0, "कि", 2),
                (2, "क्ष", 2),
                (4, "각", 3),
                (7, "ขำ", 2),
                (9, "门", 1),
                (10, "本", 1),
            ]
        );
        let mut split = vec![run(0, "क"), run(1, "ि"), run(2, "क"), run(4, "ि")];
        split[1].4 = 1;
        join_clusters(&mut split);
        assert_eq!(split.len(), 4);
    }

    #[test]
    fn emoji_sequences_keep_the_terminal_cursor_and_column_after_the_cluster() {
        let packet = r##"{
            "seq":1,"cols":12,"rows":1,"offset":0,"history":0,"cursor":[9,0],"modes":[],
            "lines":[[[0,"👩‍","#ffffff","#10151e",0,2],[2,"💻","#ffffff","#10151e",0,2],
                [4,"🇨","#ffffff","#10151e",0,1],[5,"🇦","#ffffff","#10151e",0,1],
                [6,"门","#ffffff","#10151e",0,2],[8,"!","#ffffff","#10151e",0,1]]],
            "wraps":[],"exit":null
        }"##;
        let frame = serde_json::from_slice::<WireFrame>(packet.as_bytes())
            .unwrap()
            .apply(&[], &Vec::new())
            .unwrap();
        let runs = &frame.lines[0];
        assert_eq!((runs[0].1.as_str(), runs[0].5), ("👩‍💻", 4));
        assert_eq!((runs[1].1.as_str(), runs[1].5), ("🇨🇦", 2));
        assert_eq!((runs[2].0, runs[3].0, frame.cursor), (6, 8, Some((9, 0))));
        assert_eq!(frame.logical_lines(), ["👩‍💻🇨🇦门!"]);
    }

    #[test]
    fn initial_screen_shares_adjacent_rows_only_when_text_rgb_and_palette_match() {
        let packet = r##"{
            "seq":1,"cols":2,"rows":5,"offset":0,"history":0,"cursor":null,"modes":[],
            "lines":[
                [[0,"中","#ffffff","#10151e",0,2,[null,17]]],
                [[0,"中","#ffffff","#10151e",0,2,[null,17]]],
                [[0,"文","#ffffff","#10151e",0,2,[null,17]]],
                [[0,"文","#dd0000","#10151e",0,2,[null,17]]],
                [[0,"文","#dd0000","#10151e",0,2,[1,17]]]
            ],"wraps":[0],"exit":null
        }"##;
        let frame = serde_json::from_slice::<WireFrame>(packet.as_bytes())
            .unwrap()
            .apply(&[], &Vec::new())
            .unwrap();
        assert!(Arc::ptr_eq(&frame.lines[0], &frame.lines[1]));
        assert_eq!(frame.logical_lines(), ["中中", "文", "文", "文"]);
        assert_eq!(frame.lines[2][0].2, 0xffffff);
        assert_eq!(frame.lines[3][0].2, 0xdd0000);
        assert_eq!(frame.lines[3][0].6, [None, Some(17)]);
        assert_eq!(frame.lines[4][0].6, [Some(1), Some(17)]);
    }

    #[test]
    fn scroll_references_use_the_previous_viewport_even_when_the_source_row_was_replaced() {
        let packet = r##"{
            "seq":2,"cols":8,"rows":3,"offset":1,"history":1,"cursor":null,"modes":[],
            "lines":[[[0,"before","#ffffff","#10151e",0,6]],0,1],"wraps":[1],"exit":null
        }"##;
        let row: Row = vec![Run(0, "中文".into(), 0xffffff, 0x10151e, 0, 4, [None; 2])].into();
        let next: Row = vec![Run(0, "done".into(), 0xffffff, 0x10151e, 0, 4, [None; 2])].into();
        let base = [row, next, Arc::default()];
        let parse = |packet: &str| {
            serde_json::from_str::<WireFrame>(packet)
                .unwrap()
                .apply(&base, &Vec::new())
        };
        let frame = parse(packet).unwrap();
        assert!(Arc::ptr_eq(&base[0], &frame.lines[1]));
        assert!(Arc::ptr_eq(&base[1], &frame.lines[2]));
        assert_eq!(frame.logical_lines(), ["before", "中文done"]);
        assert!(parse(&packet.replace(",0,1]", ",0,3]")).is_err());
    }

    #[test]
    fn delta_can_repeat_a_base_row_and_erase_the_following_rows() {
        let packet = r##"{
            "seq":2,"cols":10,"rows":4,"offset":0,"history":0,"cursor":null,"modes":[],
            "lines":[null,[[0,"ok","#ffffff","#10151e",0,2]],[],[]],"wraps":[],"exit":null
        }"##;
        let row: Row = vec![Run(0, "ok".into(), 0xffffff, 0x10151e, 0, 2, [None; 2])].into();
        let frame = serde_json::from_slice::<WireFrame>(packet.as_bytes())
            .unwrap()
            .apply(
                &[row.clone(), Arc::default(), row.clone(), row.clone()],
                &Vec::new(),
            )
            .unwrap();
        assert!(Arc::ptr_eq(&row, &frame.lines[1]));
        assert!(Arc::ptr_eq(&frame.lines[2], &frame.lines[3]));
        assert_eq!(frame.logical_lines(), ["ok", "ok", "", ""]);
    }

    #[test]
    fn a_damaged_frame_is_refused_or_stays_inside_the_grid() {
        let packet =
            r##"{"seq":2,"cols":6,"rows":3,"offset":0,"history":1,"cursor":[3,1],"modes":[],
            "lines":[[[0,"中","#ffffff","#10151e",0,2],[2,"ab","#ffffff","#10151e",0,2]],0,null],
            "wraps":[0]}"##
                .as_bytes();
        let row: Row = vec![Run(0, "before".into(), 1, 2, 0, 6, [None; 2])].into();
        let base = [row.clone(), row.clone(), row];
        let apply = |data: &[u8]| decode_reply::<WireFrame>(data)?.apply(&base, &Vec::new());
        let whole = apply(packet).unwrap();
        assert_eq!(whole.logical_lines(), ["中abbefore", "before"]);
        for at in 0..packet.len() {
            assert!(apply(&packet[..at]).is_err());
            for bit in 0..8 {
                let mut data = packet.to_vec();
                data[at] ^= 1 << bit;
                let Ok(frame) = apply(&data) else {
                    continue;
                };
                let text = String::from_utf8_lossy(&data);
                assert_eq!(frame.rows, frame.lines.len(), "{text}");
                let inside = |(x, y)| x < frame.cols && y < frame.rows;
                assert!(frame.cursor.is_none_or(inside), "{text}");
                for line in &frame.lines {
                    let end = line.iter().fold(0, |end, run| {
                        assert!(run.0 >= end && run.5 > 0, "{text}");
                        run.0 + run.5
                    });
                    assert!(end <= frame.cols, "{text}");
                }
            }
        }
    }

    #[test]
    fn a_cursor_outside_the_grid_is_rejected() {
        let apply = |x: usize, y: usize| {
            let packet = format!(
                r##"{{"seq":1,"cols":8,"rows":1,"offset":0,"history":0,"cursor":[{x},{y}],
                    "modes":[],"lines":[[]],"wraps":[],"exit":null}}"##
            );
            serde_json::from_str::<WireFrame>(&packet)
                .unwrap()
                .apply(&[], &Vec::new())
        };
        assert_eq!(apply(7, 0).unwrap().cursor, Some((7, 0)));
        for (x, y) in [(8, 0), (0, 1), (usize::MAX, 0), (0, usize::MAX)] {
            assert!(apply(x, y).is_err(), "{x},{y}");
        }
    }

    #[test]
    fn a_frame_outside_the_grid_limits_is_rejected() {
        let apply = |cols: usize, runs: &str| {
            let packet = format!(
                r##"{{"seq":1,"cols":{cols},"rows":1,"offset":0,"history":0,"cursor":null,
                    "modes":[],"lines":[{runs}],"wraps":[],"exit":null}}"##
            );
            serde_json::from_str::<WireFrame>(&packet)
                .unwrap()
                .apply(&[], &Vec::new())
        };
        let run =
            |x: usize, width: usize| format!(r##"[{x},"a:1","#ffffff","#000000",0,{width}]"##);
        assert_eq!(apply(400, "[]").unwrap().evicted, 0);
        assert!(apply(8, &format!("[{},{}]", run(0, 3), run(5, 3))).is_ok());
        for cols in [0, 401, 1_000_000_000_000_000] {
            assert!(apply(cols, "[]").is_err());
        }
        for runs in [
            run(0, 9),
            run(9, 0),
            run(8, usize::MAX),
            format!("{},{}", run(0, 3), run(2, 3)),
            format!("{},{}", run(5, 3), run(0, 3)),
        ] {
            assert!(apply(8, &format!("[{runs}]")).is_err(), "{runs}");
        }
    }

    #[test]
    fn unchanged_rows_are_shared_but_blanks_replace_text() {
        let packet = r##"{"seq":2,"cols":10,"rows":3,"offset":0,"history":1,"cursor":[1,2],"modes":[],"lines":[null,[[0,"é","#dddddd","#10151e",0,1]],[]],"wraps":[0],"exit":null}"##;
        let row: Row = vec![Run(0, "中文".into(), 0xffffff, 0x10151e, 0, 4, [None; 2])].into();
        let frame = serde_json::from_slice::<WireFrame>(packet.as_bytes())
            .unwrap()
            .apply(&[row.clone(), row.clone(), row.clone()], &Vec::new())
            .unwrap();
        assert!(Arc::ptr_eq(&row, &frame.lines[0]));
        assert_eq!(
            (frame.lines[1][0].2, frame.lines[1][0].3),
            (0xdddddd, 0x10151e)
        );
        assert_eq!(frame.logical_lines(), ["中文é", ""]);
    }
}
