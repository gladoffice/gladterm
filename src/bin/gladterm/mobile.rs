//! An SSH forced command for a single paired phone. Never forward a packet
//! verbatim, consult SSH_ORIGINAL_COMMAND, or give the phone a daemon socket.
use super::{Result, alarm::alarm, connect};
use gladterm_control::UnixStream;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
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
        // Without a known screen, the service waits up to 25 seconds for a whole one.
        let limit = if packet["after"] == 0 { 30 } else { 5 };
        (self.socket.get_ref()).set_read_timeout(Some(Duration::from_secs(limit)))?;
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

    fn send(&mut self, screen: Screen, revision: Option<u64>, data: &str) -> Result<Value> {
        if !screen.live || revision.is_some_and(|revision| revision != screen.seq) {
            return Ok(reject(
                "Return to the live screen and check the latest output before sending.",
            ));
        }
        let mut packet = json!({"op":"input","id":screen.id,"data":data.as_bytes()});
        if let Some(revision) = revision {
            packet["expected"] = json!(revision);
        }
        let reply = self.call(packet)?;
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
            (Request::Claim, Some(shown)) => {
                // Wait for a busy terminal before taking control, not with it.
                let mut reply = self.frame(shown.id, false, 0)?;
                if self.screen.is_none() {
                    return Ok(reply);
                }
                let response = self.call(json!({"op":"claim","id":shown.id}))?;
                if response["ok"] != true {
                    // The phone never sees the new screen, so the next poll brings it.
                    self.screen = Some(shown);
                    return Ok(reject(
                        "Could not take control. Release control in the original window, then try again.",
                    ));
                }
                self.screen = self.screen.map(|screen| Screen {
                    controlled: true,
                    ..screen
                });
                reply["result"]["controlled"] = json!(true);
                Ok(reply)
            }
            (
                _,
                Some(Screen {
                    controlled: false, ..
                }),
            ) => Ok(reject("Take control of the session first.")),
            (Request::Live, Some(Screen { id, .. })) => {
                // This answers no prompt, so it needs no current screen. The phone
                // gets the new one before it can send anything to it.
                let reply = self.call(json!({"op":"scroll","id":id,"delta":i32::MIN}))?;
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
                self.send(s, Some(revision), &text)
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
                // Ctrl+C answers no prompt. It must also reach a program that never
                // stops drawing.
                self.send(s, (key != "interrupt").then_some(revision), bytes)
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
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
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
        alarm(if bridge.screen.as_ref().is_some_and(|s| s.controlled) {
            30
        } else {
            0
        });
        serde_json::to_writer(&mut output, &response)?;
        output.write_all(b"\n")?;
        output.flush()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_busy_terminal_is_shown_before_the_phone_takes_control() {
        let (stream, service) = UnixStream::pair().unwrap();
        let service = std::thread::spawn(move || {
            let mut service = BufReader::new(service);
            let mut asked = Vec::new();
            let mut line = String::new();
            while service.read_line(&mut line).unwrap() > 0 {
                let request: Value = serde_json::from_str(&line).unwrap();
                line.clear();
                let op = request["op"].as_str().unwrap().to_owned();
                let reply = if op == "poll" {
                    if asked.is_empty() {
                        std::thread::sleep(Duration::from_secs(6));
                    }
                    json!({"seq":7, "lines":[], "offset":0, "exit":null, "modes":[]})
                } else {
                    json!({"ok":true})
                };
                asked.push(op);
                writeln!(service.get_mut(), "{reply}").unwrap();
            }
            asked
        });
        let screen = Screen {
            id: 1,
            seq: 3,
            controlled: false,
            live: true,
            app_cursor: false,
        };
        let mut bridge = Bridge {
            socket: BufReader::new(stream),
            writable: true,
            screen: Some(screen),
        };
        let reply = bridge.reply(br#"{"op":"claim"}"#).unwrap();
        assert_eq!(reply["result"]["revision"], 7);
        assert_eq!(reply["result"]["controlled"], true);
        assert!(bridge.screen.is_some_and(|s| s.controlled && s.seq == 7));
        drop(bridge);
        assert_eq!(service.join().unwrap(), ["poll", "claim"]);
    }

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
