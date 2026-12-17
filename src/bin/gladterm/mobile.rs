//! An SSH forced command for a single paired phone. Never forward a packet
//! verbatim, consult SSH_ORIGINAL_COMMAND, or give the phone a daemon socket.
use super::{Result, connect};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    path::Path,
    time::Duration,
};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    Sessions,
    Watch { id: u64 },
    Poll,
    Claim,
    Release,
    Live,
    Send { text: String, revision: u64 },
    Press { key: String, revision: u64 },
}

#[derive(Clone, Copy)]
struct Screen {
    id: u64,
    seq: u64,
    controlled: bool,
    live: bool,
    app_cursor: bool,
}

pub(super) struct Bridge {
    socket: BufReader<UnixStream>,
    writable: bool,
    screen: Option<Screen>,
}

/// The phone apps translate these sentences. Update their catalogs when editing one.
fn reject(message: &str) -> Value {
    json!({"error":message})
}

impl Bridge {
    fn call(&mut self, packet: Value) -> Result<Value> {
        let mut bytes = serde_json::to_vec(&packet)?;
        bytes.push(b'\n');
        self.socket.get_mut().write_all(&bytes)?;
        bytes.clear();
        (&mut self.socket)
            .take(16 * 1024 * 1024)
            .read_until(b'\n', &mut bytes)?;
        if !bytes.ends_with(b"\n") {
            return Err("Daemon disconnected or screen too large".into());
        }
        Ok(serde_json::from_slice(&bytes)?)
    }

    fn release(&mut self) -> Result<()> {
        if self.call(json!({"op":"watch"}))?["ok"] != true {
            return Err("Cannot release control".into());
        }
        self.screen = None;
        Ok(())
    }

    fn frame(&mut self, id: u64, controlled: bool, after: u64) -> Result<Value> {
        let frame = self.call(json!({"op":"poll", "id":id, "after":after, "wait":0}))?;
        let Some(seq) = frame["seq"].as_u64() else {
            // The chosen PTY may have vanished. Never keep a blind claim.
            self.release()?;
            return Ok(reject(
                "This session is no longer available. Go back and refresh the session list.",
            ));
        };
        if seq == after {
            return Ok(json!({"result":null}));
        }
        let mut text = String::new();
        for (i, row) in frame["lines"]
            .as_array()
            .ok_or("Missing terminal lines")?
            .iter()
            .enumerate()
        {
            if i != 0 {
                text.push('\n');
            }
            for run in row.as_array().ok_or("Missing terminal row")? {
                text.push_str(run[1].as_str().ok_or("Missing terminal text")?);
            }
        }
        let offset = frame["offset"].as_u64().ok_or("Missing scroll position")?;
        self.screen = Some(Screen {
            id,
            seq,
            controlled,
            live: offset == 0 && frame["exit"].is_null(),
            app_cursor: frame["modes"]
                .as_array()
                .ok_or("Missing terminal modes")?
                .iter()
                .any(|mode| mode == "app_cursor"),
        });
        Ok(
            json!({"result":{"revision":seq, "text":text, "controlled":controlled, "offset":offset, "exit":frame["exit"]}}),
        )
    }

    fn send(&mut self, screen: Screen, revision: u64, data: &str) -> Result<Value> {
        if !screen.live || revision != screen.seq {
            return Ok(reject(
                "Return to the live screen and check the latest output before sending.",
            ));
        }
        let reply = self.call(
            json!({"op":"input","id":screen.id,"data":data.as_bytes(),"expected":revision}),
        )?;
        if reply["ok"] != true {
            return Ok(reject(
                "The screen changed or the terminal cannot accept input. Check it and try again.",
            ));
        }
        Ok(json!({"result":null}))
    }

    fn handle(&mut self, request: Request) -> Result<Value> {
        // Use the same stream throughout. On service replacement the old
        // connection closes and no numeric ID is reused on the new service.
        match (request, self.screen) {
            (Request::Sessions, _) => {
                self.release()?;
                let overview = self.call(json!({"op":"overview"}))?;
                // Only expose the program name and activity alongside control
                // metadata. Keep host paths, workspace names and notices local.
                let entries: Vec<_> = overview["sessions"]
                    .as_array()
                    .ok_or("Missing session overview")?
                    .iter()
                    .map(|s| {
                        json!({
                            "id": s["id"], "pid": s["pid"], "controlled": s["controlled"],
                            "program": s["agent"].as_str().or_else(|| s["program"].as_str())
                                .and_then(|name| Path::new(name).file_name()?.to_str())
                                .filter(|name| !name.chars().any(char::is_control)),
                            "state": s["state"],
                        })
                    })
                    .collect();
                Ok(json!({"result":{"writable":self.writable,"entries":entries}}))
            }
            (Request::Watch { id }, _) | (Request::Release, Some(Screen { id, .. })) => {
                self.release()?;
                self.frame(id, false, 0)
            }
            (_, None) => Ok(reject("Select a terminal from the session list first.")),
            (Request::Poll, Some(s)) => self.frame(s.id, s.controlled, s.seq),
            _ if !self.writable => Ok(reject(
                "This device has read-only access. Change its authorization on the host, then reconnect.",
            )),
            (Request::Claim, Some(Screen { id, .. })) => {
                let response = self.call(json!({"op":"claim","id":id}))?;
                if response["ok"] != true {
                    return Ok(reject(
                        "Could not take control. Release control in the original window, then try again.",
                    ));
                }
                self.frame(id, true, 0)
            }
            (
                _,
                Some(Screen {
                    controlled: false, ..
                }),
            ) => Ok(reject("Take control of the session first.")),
            (Request::Live, Some(Screen { id, seq, .. })) => {
                let reply =
                    self.call(json!({"op":"scroll","id":id,"delta":i32::MIN,"expected":seq}))?;
                if reply["ok"] != true {
                    return Ok(reject("The screen changed. Refresh and try again."));
                }
                self.frame(id, true, 0)
            }
            (Request::Send { text, revision }, Some(s)) => {
                if !valid_input(&text) {
                    return Ok(reject(
                        "Enter one line of up to 4095 bytes. Press Enter separately.",
                    ));
                }
                self.send(s, revision, &text)
            }
            (Request::Press { key, revision }, Some(s)) => {
                let bytes = match key.as_str() {
                    "enter" => "\r",
                    "escape" => "\x1b",
                    "interrupt" => "\x03",
                    "tab" => "\t",
                    "up" if s.app_cursor => "\x1bOA",
                    "down" if s.app_cursor => "\x1bOB",
                    "right" if s.app_cursor => "\x1bOC",
                    "left" if s.app_cursor => "\x1bOD",
                    "up" => "\x1b[A",
                    "down" => "\x1b[B",
                    "right" => "\x1b[C",
                    "left" => "\x1b[D",
                    _ => {
                        return Ok(reject(
                            "Unknown key. Check the GladTerm versions on the phone and the host.",
                        ));
                    }
                };
                self.send(s, revision, bytes)
            }
        }
    }
}

fn valid_input(text: &str) -> bool {
    !text.is_empty() && text.len() <= 4095 && !text.chars().any(char::is_control)
}

impl Bridge {
    pub(super) fn open(path: &Path, writable: bool) -> Result<Self> {
        let stream = connect(path)?;
        let timeout = Some(Duration::from_secs(5));
        stream.set_read_timeout(timeout)?;
        stream.set_write_timeout(timeout)?;
        Ok(Self {
            socket: BufReader::new(stream),
            writable,
            screen: None,
        })
    }

    pub(super) fn reply(&mut self, bytes: &[u8]) -> Result<Value> {
        match serde_json::from_slice(bytes) {
            Ok(request) => self.handle(request),
            Err(_) => Ok(reject("Unknown request. Update both GladTerm devices.")),
        }
    }
}

pub(super) fn serve(path: &Path, writable: bool) -> Result<()> {
    let mut bridge = Bridge::open(path, writable)?;
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        (&mut input).take(32 * 1024).read_until(b'\n', &mut bytes)?;
        if !bytes.ends_with(b"\n") {
            return Ok(());
        }
        let response = bridge.reply(&bytes)?;
        // This dedicated, single-process SSH command exits on a stalled phone,
        // including a blocked stdout. Closing the socket releases its claim.
        // SAFETY: alarm has no pointer arguments. No other timer is installed.
        unsafe {
            libc::alarm(if bridge.screen.as_ref().is_some_and(|s| s.controlled) {
                30
            } else {
                0
            })
        };
        serde_json::to_writer(&mut output, &response)?;
        output.write_all(b"\n")?;
        output.flush()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_cannot_smuggle_an_enter_or_a_control_sequence() {
        for text in [
            "",
            "hi\r",
            "x\ny",
            "\x1b[A",
            "\0",
            "\r",
            "\t",
            "\x03",
            "\x1b",
            &"你".repeat(1366),
        ] {
            assert!(!valid_input(text));
        }
        for text in ["你好 🙂", &"你".repeat(1365)] {
            assert!(valid_input(text));
        }
    }
}
