//! An SSH forced command for a single paired phone. Never forward a packet
//! verbatim, consult SSH_ORIGINAL_COMMAND, or give the phone a daemon socket.
use super::{
    Result,
    alarm::alarm,
    connect,
    input::{Key, Modes},
};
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
    modes: Modes,
}

pub(super) struct Bridge {
    socket: BufReader<UnixStream>,
    writable: bool,
    screen: Option<Screen>,
    /// The last screen that the phone got.
    shown: Value,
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
            if frame["error"] == gladterm_control::BUSY {
                return Ok(reject("This terminal is busy with its output. Try again."));
            }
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
        let modes = frame["modes"].as_array().ok_or("Missing terminal modes")?;
        let level = |name: &str| frame["terminal"][name].as_u64().unwrap_or(0) as u8;
        self.screen = Some(Screen {
            id,
            seq,
            controlled,
            live: offset == 0 && frame["exit"].is_null(),
            modes: Modes {
                app_cursor: modes.iter().any(|mode| mode == "app_cursor"),
                keyboard: level("keyboard"),
                modify_keys: level("modify_keys"),
            },
        });
        Ok(
            json!({"result":{"revision":seq, "text":text, "controlled":controlled, "offset":offset, "exit":frame["exit"]}}),
        )
    }

    fn send(&mut self, screen: Screen, revision: Option<u64>, data: &[u8]) -> Result<Value> {
        if !screen.live || revision.is_some_and(|revision| revision != screen.seq) {
            return Ok(reject(
                "Return to the live screen and check the latest output before sending.",
            ));
        }
        let mut packet = json!({"op":"input","id":screen.id,"data":data});
        if let Some(revision) = revision {
            packet["expected"] = json!(revision);
        } else {
            // The program can have changed since the last screen, so the service
            // encodes Ctrl+C itself. DATA is for a service that cannot.
            packet["interrupt"] = json!(true);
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
            (Request::Watch { id }, _) => {
                self.release()?;
                self.frame(id, false, 0)
            }
            (Request::Release, Some(screen)) => {
                // Giving control back never waits for a busy terminal. The next
                // poll brings what has changed.
                self.release()?;
                self.screen = Some(Screen {
                    controlled: false,
                    ..screen
                });
                self.shown["controlled"] = json!(false);
                Ok(json!({"result":self.shown}))
            }
            (_, None) => Ok(reject("Select a terminal from the session list first.")),
            (Request::Poll, Some(s)) => self.frame(s.id, s.controlled, s.seq),
            _ if !self.writable => Ok(reject(
                "This device has read-only access. Change its authorization on the host, then reconnect.",
            )),
            (Request::Claim, Some(shown)) => {
                // Wait for a busy terminal before taking control, not with it.
                let mut reply = self.frame(shown.id, false, 0)?;
                if reply["error"].is_string() {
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
            (Request::Live, Some(Screen { id, seq, .. })) => {
                // This answers no prompt, so it needs no current screen. The phone
                // gets the new one before it can send anything to it.
                let reply = self.call(json!({"op":"scroll","id":id,"delta":i32::MIN}))?;
                if reply["ok"] != true {
                    return Ok(reject("The screen changed. Refresh and try again."));
                }
                // Do not wait for a busy terminal here. The phone may leave, and only
                // the end of this request lets it give control back.
                let mut reply = self.frame(id, true, seq)?;
                if reply["result"].is_null() && reply["error"].is_null() {
                    reply["result"] = self.shown.clone();
                }
                Ok(reply)
            }
            (Request::Send { text, revision }, Some(s)) => {
                if !valid_input(&text) {
                    return Ok(reject(
                        "Enter one line of up to 4095 bytes. Press Enter separately.",
                    ));
                }
                self.send(s, Some(revision), text.as_bytes())
            }
            (Request::Press { key, revision }, Some(s)) => {
                let interrupt = key == "interrupt";
                let name = match key.as_str() {
                    "interrupt" => "c",
                    "enter" | "escape" | "tab" | "up" | "down" | "right" | "left" => key.as_str(),
                    _ => {
                        return Ok(reject(
                            "Unknown key. Check the GladTerm versions on the phone and the host.",
                        ));
                    }
                };
                let key = Key {
                    name,
                    control: interrupt,
                    ..Key::default()
                };
                let bytes = key.pressed(s.modes).ok_or("Missing key code")?;
                // Ctrl+C answers no prompt. It must also reach a program that never
                // stops drawing.
                self.send(s, (!interrupt).then_some(revision), &bytes)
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
            shown: Value::Null,
        })
    }

    pub(super) fn reply(&mut self, bytes: &[u8]) -> Result<Value> {
        let reply = match serde_json::from_slice(bytes) {
            Ok(request) => self.handle(request)?,
            Err(_) => reject("Unknown request. Update both GladTerm devices."),
        };
        if reply["result"]["revision"].is_u64() {
            self.shown = reply["result"].clone();
        }
        Ok(reply)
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

    /// A bridge whose phone sees screen 3, and the requests that the service got.
    /// ANSWER gives the reply to a poll. Everything else succeeds.
    #[cfg(unix)]
    fn bridge(
        controlled: bool,
        mut answer: impl FnMut() -> Value + Send + 'static,
    ) -> (Bridge, std::thread::JoinHandle<Vec<Value>>) {
        let (stream, service) = UnixStream::pair().unwrap();
        let service = std::thread::spawn(move || {
            let mut service = BufReader::new(service);
            let mut asked = Vec::new();
            let mut line = String::new();
            while service.read_line(&mut line).unwrap() > 0 {
                let request: Value = serde_json::from_str(&line).unwrap();
                line.clear();
                let reply = if request["op"] == "poll" {
                    answer()
                } else {
                    json!({"ok":true})
                };
                asked.push(request);
                writeln!(service.get_mut(), "{reply}").unwrap();
            }
            asked
        });
        let bridge = Bridge {
            socket: BufReader::new(stream),
            writable: true,
            screen: Some(Screen {
                id: 1,
                seq: 3,
                controlled,
                live: true,
                modes: Modes::default(),
            }),
            shown: json!({"revision":3, "text":"$", "controlled":controlled, "offset":0, "exit":null}),
        };
        (bridge, service)
    }

    #[cfg(unix)]
    fn screen(seq: u64, modes: &[&str], keyboard: u8) -> Value {
        json!({"seq":seq, "lines":[], "offset":0, "exit":null, "modes":modes,
            "terminal":{"keyboard":keyboard, "modify_keys":0}})
    }

    #[cfg(unix)]
    fn ops(service: std::thread::JoinHandle<Vec<Value>>) -> Vec<String> {
        let asked = service.join().unwrap();
        let op = |request: &Value| request["op"].as_str().unwrap().to_owned();
        asked.iter().map(op).collect()
    }

    #[cfg(unix)]
    #[test]
    fn a_busy_terminal_is_shown_before_the_phone_takes_control() {
        let (mut bridge, service) = bridge(false, || {
            std::thread::sleep(Duration::from_secs(6));
            screen(7, &[], 0)
        });
        let reply = bridge.reply(br#"{"op":"claim"}"#).unwrap();
        assert_eq!(reply["result"]["revision"], 7);
        assert_eq!(reply["result"]["controlled"], true);
        assert!(bridge.screen.is_some_and(|s| s.controlled && s.seq == 7));
        drop(bridge);
        assert_eq!(ops(service), ["poll", "claim"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_busy_terminal_is_not_a_lost_one() {
        let (mut bridge, service) = bridge(false, || json!({"error":gladterm_control::BUSY}));
        let reply = bridge.reply(br#"{"op":"claim"}"#).unwrap();
        assert!(reply["error"].as_str().unwrap().contains("busy"));
        // The phone still watches the same screen and does not control it.
        assert!(bridge.screen.is_some_and(|s| !s.controlled && s.seq == 3));
        drop(bridge);
        assert_eq!(ops(service), ["poll"]);

        let (mut bridge, _service) = self::bridge(true, || json!({"error":"no session 1"}));
        let reply = bridge.reply(br#"{"op":"poll"}"#).unwrap();
        assert!(reply["error"].as_str().unwrap().contains("no longer"));
        assert!(bridge.screen.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_release_does_not_wait_for_the_terminal() {
        let (mut bridge, service) = bridge(true, || screen(4, &[], 0));
        let reply = bridge.reply(br#"{"op":"release"}"#).unwrap();
        assert_eq!(reply["result"]["controlled"], false);
        assert_eq!(reply["result"]["revision"], 3);
        let press = br#"{"op":"press","key":"enter","revision":3}"#;
        assert!(bridge.reply(press).unwrap()["error"].is_string());
        // What changed since then follows.
        let reply = bridge.reply(br#"{"op":"poll"}"#).unwrap();
        assert_eq!(reply["result"]["revision"], 4);
        assert_eq!(reply["result"]["controlled"], false);
        drop(bridge);
        assert_eq!(ops(service), ["watch", "poll"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_busy_terminal_does_not_hold_up_the_return_to_the_live_screen() {
        // The service answers a poll with the known number while it is busy.
        let (mut bridge, service) = bridge(true, || json!({"seq":3}));
        let reply = bridge.reply(br#"{"op":"live"}"#).unwrap();
        assert_eq!(reply["result"]["revision"], 3);
        assert_eq!(reply["result"]["controlled"], true);
        drop(bridge);
        let asked = service.join().unwrap();
        assert_eq!(asked[1]["after"], 3, "This would wait for a whole screen");
    }

    #[cfg(unix)]
    #[test]
    fn keys_follow_the_modes_of_the_program() {
        for (modes, keyboard, key, expected) in [
            (&[][..], 0, "escape", "\x1b"),
            (&[], 0, "interrupt", "\x03"),
            (&[], 0, "up", "\x1b[A"),
            (&["app_cursor"], 0, "up", "\x1bOA"),
            (&[], 1, "escape", "\x1b[27u"),
            (&[], 1, "interrupt", "\x1b[99;5u"),
            (&[], 1, "enter", "\r"),
            (&[], 1, "tab", "\t"),
        ] {
            let (mut bridge, service) = bridge(true, move || screen(4, modes, keyboard));
            bridge.reply(br#"{"op":"poll"}"#).unwrap();
            let press = json!({"op":"press", "key":key, "revision":4});
            let reply = bridge.reply(press.to_string().as_bytes()).unwrap();
            assert_eq!(reply, json!({"result":null}), "{key}");
            drop(bridge);
            let sent = service.join().unwrap().pop().unwrap();
            assert_eq!(sent["data"], json!(expected.as_bytes()), "{key} {keyboard}");
            assert_eq!(sent["interrupt"] == true, key == "interrupt");
        }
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
