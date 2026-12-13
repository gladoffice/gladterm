//! One pull reader and one ordered control stream per attached tab.
//! Only the pull reader holds the delta base. Dropping the tab releases both.
use async_channel::{Receiver, Sender};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    thread::{self, Thread},
    time::{Duration, Instant},
};

// Parse colours once on the frame reader. Unchanged rows share the result.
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
    pub String,
    #[serde(deserialize_with = "color")] pub u32,
    #[serde(deserialize_with = "color")] pub u32,
    pub u8,
    pub usize,
);

type Row = Arc<Vec<Run>>;

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Frame<R = Row> {
    pub seq: u64,
    pub cols: usize,
    pub rows: usize,
    pub offset: usize,
    pub history: usize,
    pub cursor: Option<(usize, usize)>,
    pub modes: Vec<String>,
    pub lines: Vec<R>,
    pub wraps: Vec<usize>,
    pub exit: Option<String>,
}

impl Frame {
    pub fn mode(&self, name: &str) -> bool {
        self.modes.iter().any(|m| m == name)
    }

    // A redraw or an input-only revision can advance seq without changing
    // what the terminal shows. Delta frames share unchanged rows by Arc.
    pub fn same_grid(&self, next: &Self) -> bool {
        self.cursor == next.cursor
            && self.cols == next.cols
            && self.rows == next.rows
            && self.offset == next.offset
            && self.history == next.history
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

impl Frame<Option<Vec<Run>>> {
    fn apply(self, base: &[Row]) -> io::Result<Frame> {
        let lines = self
            .lines
            .into_iter()
            .enumerate()
            .map(|(i, row)| {
                row.map(Arc::new)
                    .or_else(|| base.get(i).cloned())
                    .ok_or_else(|| io::Error::other("missing initial row"))
            })
            .collect::<io::Result<Vec<_>>>()?;
        Ok(Frame {
            lines,
            seq: self.seq,
            cols: self.cols,
            rows: self.rows,
            offset: self.offset,
            history: self.history,
            cursor: self.cursor,
            modes: self.modes,
            wraps: self.wraps,
            exit: self.exit,
        })
    }
}

struct Connection(BufReader<UnixStream>);

impl Connection {
    fn open(path: &str) -> io::Result<Self> {
        let s = UnixStream::connect(path)?;
        s.set_read_timeout(Some(Duration::from_secs(4)))?;
        s.set_write_timeout(Some(Duration::from_secs(4)))?;
        Ok(Self(BufReader::new(s)))
    }
    fn call(&mut self, data: &impl Serialize) -> io::Result<Vec<u8>> {
        let mut message = serde_json::to_vec(data)?;
        message.push(b'\n');
        self.0.get_mut().write_all(&message)?;
        let mut reply = Vec::new();
        self.0
            .by_ref()
            .take(16 * 1024 * 1024)
            .read_until(b'\n', &mut reply)?;
        if !reply.ends_with(b"\n") {
            return Err(io::Error::other("incomplete frame or daemon disconnected"));
        }
        Ok(reply)
    }
}

type Event = Result<Frame, String>;
pub struct Session {
    pub view: View,
    pub frame: Frame,
    pub updates: Receiver<Event>,
}

#[derive(Deserialize)]
pub struct Entry {
    pub id: u64,
    pub pid: u32,
    pub exit: Option<String>,
    pub controlled: bool,
}

pub struct SessionList {
    pub entries: Vec<Entry>,
    control: Connection,
}

impl SessionList {
    pub fn load(path: &str) -> io::Result<Self> {
        #[derive(Deserialize)]
        struct Reply {
            sessions: Vec<Entry>,
        }
        let mut control = Connection::open(path)?;
        let reply: Reply = serde_json::from_slice(&control.call(&json!({"op":"list"}))?)?;
        let mut entries = reply.sessions;
        entries.sort_unstable_by_key(|s| s.id);
        Ok(Self { entries, control })
    }

    // Claim over the connection that supplied these IDs. A replacement
    // daemon at the same path may already have reused the same numbers.
    pub fn attach(self, path: &str, id: u64) -> io::Result<Session> {
        View::attach(path, id, self.control)
    }
}

#[derive(Serialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Command {
    Input {
        id: u64,
        data: Vec<u8>,
        expected: Option<u64>,
    },
    Scroll {
        id: u64,
        delta: i32,
    },
    Resize {
        id: u64,
        cols: usize,
        rows: usize,
    },
}
type Accepted = Result<(), String>;
type Outbound = (Command, Option<Sender<Accepted>>);
pub struct View {
    pub id: u64,
    commands: Sender<Outbound>,
    interval_us: Arc<AtomicU32>,
    reader: Thread,
    events: Sender<Event>,
}
impl View {
    pub fn shell(path: &str, (cols, rows): (usize, usize)) -> io::Result<Session> {
        let mut control = Connection::open(path)?;
        let response: Value = serde_json::from_slice(&control.call(&json!({
            "op":"spawn", "argv":[], "cols":cols, "rows":rows
        }))?)?;
        let id = response["id"].as_u64().ok_or_else(|| {
            io::Error::other(
                response["error"]
                    .as_str()
                    .unwrap_or("Cannot create shell")
                    .to_owned(),
            )
        })?;
        Self::attach(path, id, control)
    }

    pub fn connect(path: &str, id: u64) -> io::Result<Session> {
        Self::attach(path, id, Connection::open(path)?)
    }

    fn attach(path: &str, id: u64, mut control: Connection) -> io::Result<Session> {
        let response: Value =
            serde_json::from_slice(&control.call(&json!({"op":"claim","id":id}))?)?;
        if response["ok"] != true {
            return Err(io::Error::other(
                response["error"]
                    .as_str()
                    .unwrap_or("Cannot control session")
                    .to_owned(),
            ));
        }
        let mut frames = Connection::open(path)?;
        let (commands, queue) = async_channel::bounded::<Outbound>(128);
        let (events, receiver) = async_channel::bounded(1);
        let output = events.clone();
        thread::Builder::new()
            .name("gladterm-input".into())
            .spawn(move || {
                while let Ok((request, completion)) = queue.recv_blocking() {
                    if queue.is_closed() {
                        break;
                    }
                    match control
                        .call(&request)
                        .and_then(|b| Ok(serde_json::from_slice::<Value>(&b)?))
                    {
                        Ok(response) => {
                            let accepted = if response["ok"] == true {
                                Ok(())
                            } else {
                                Err(response["error"]
                                    .as_str()
                                    .unwrap_or("Command rejected")
                                    .to_owned())
                            };
                            if let Some(done) = completion {
                                let _ = done.try_send(accepted);
                            } else if let Err(e) = accepted
                                && output.send_blocking(Err(e)).is_err()
                            {
                                break;
                            }
                        }
                        Err(e) => {
                            let _ = output.send_blocking(Err(e.to_string()));
                            output.close();
                            break;
                        }
                    }
                }
            })?;
        let interval_us = Arc::new(AtomicU32::new(16_667));
        let pace = interval_us.clone();
        let output = events.clone();
        let input = commands.clone();
        let reader = thread::Builder::new()
            .name("gladterm-frames".into())
            .spawn(move || {
                if let Err(e) = poll(&mut frames, id, &pace, &output) {
                    input.close();
                    let _ = output.send_blocking(Err(e.to_string()));
                    output.close();
                }
            })?
            .thread()
            .clone();
        let view = Self {
            id,
            commands,
            interval_us,
            reader,
            events,
        };
        // Connect off the UI thread. The first key must have the same modes
        // as the first frame, even when X11 sends keys during window creation.
        let frame = receiver
            .recv_blocking()
            .map_err(io::Error::other)?
            .map_err(io::Error::other)?;
        Ok(Session {
            view,
            frame,
            updates: receiver,
        })
    }

    fn send(&self, msg: Command, completion: Option<Sender<Accepted>>) -> Accepted {
        if self.events.is_closed() {
            return Err("Disconnected. Reattach to the session.".into());
        }
        if let Command::Input { data, .. } = &msg
            && data.len() > 128 * 1024
        {
            return Err("Paste in chunks smaller than 128 KiB.".into());
        }
        self.commands
            .try_send((msg, completion))
            .map_err(|_| "Input dropped. Wait for the process to catch up.".into())
    }
    pub fn input(&self, data: Vec<u8>) -> Accepted {
        self.send(
            Command::Input {
                id: self.id,
                data,
                expected: None,
            },
            None,
        )
    }
    // A queued request can still be rejected by the daemon. While awaiting
    // this result the UI must not forward subsequent keys to the PTY.
    pub fn guarded(&self, data: Vec<u8>, expected: u64) -> Result<Receiver<Accepted>, String> {
        let (done, rx) = async_channel::bounded(1);
        self.send(
            Command::Input {
                id: self.id,
                data,
                expected: Some(expected),
            },
            Some(done),
        )?;
        Ok(rx)
    }
    pub fn scroll(&self, delta: i32) -> Accepted {
        self.send(Command::Scroll { id: self.id, delta }, None)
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
        let us = if visible {
            refresh.map_or(16_667, |d| d.as_micros().clamp(8_333, 33_333) as u32)
        } else {
            0
        };
        if self.interval_us.swap(us, Ordering::AcqRel) == 0 && visible {
            self.reader.unpark();
        }
    }
}

impl Drop for View {
    fn drop(&mut self) {
        self.commands.close();
        self.events.close();
        self.reader.unpark();
    }
}

fn poll(
    conn: &mut Connection,
    id: u64,
    interval_us: &AtomicU32,
    output: &Sender<Event>,
) -> io::Result<()> {
    let mut seq = 0;
    let mut base = Vec::new();
    while !output.is_closed() {
        let interval = interval_us.load(Ordering::Acquire);
        if interval == 0 {
            thread::park();
            continue;
        }
        let start = Instant::now();
        let bytes =
            conn.call(&json!({"op":"poll","id":id,"after":seq,"delta":true,"wait":1000}))?;
        let frame = match serde_json::from_slice::<Frame<Option<Vec<Run>>>>(&bytes) {
            Ok(delta) => delta.apply(&base)?,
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
        seq = frame.seq;
        base.clone_from(&frame.lines);
        if output.send_blocking(Ok(frame)).is_err() {
            break;
        }
        thread::sleep(Duration::from_micros(interval.into()).saturating_sub(start.elapsed()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unchanged_rows_are_shared_but_blanks_replace_text() {
        let packet = r##"{"seq":2,"cols":10,"rows":3,"offset":0,"history":1,"cursor":[1,2],"modes":[],"lines":[null,[[0,"é","#dddddd","#10151e",0,1]],[]],"wraps":[0],"exit":null}"##;
        let row = Arc::new(vec![Run(0, "中文".into(), 0xffffff, 0x10151e, 0, 4)]);
        let frame = serde_json::from_slice::<Frame<Option<Vec<Run>>>>(packet.as_bytes())
            .unwrap()
            .apply(&[row.clone(), row.clone(), row.clone()])
            .unwrap();
        assert!(Arc::ptr_eq(&row, &frame.lines[0]));
        assert_eq!(
            (frame.lines[1][0].2, frame.lines[1][0].3),
            (0xdddddd, 0x10151e)
        );
        assert_eq!(frame.logical_lines(), ["中文é", ""]);
    }
}
