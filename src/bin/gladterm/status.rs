//! Explain or await the status of a session. Neither command sends input.
use crate::{Result, read, session_id};
use gladterm_control::commands::{
    Failure,
    agent::{Until, replaced},
};
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    path::Path,
    process::exit,
    thread,
    time::{Duration, Instant},
};

const WAIT: &str = "Usage: gladterm wait ID --until STATE[,STATE...] [--timeout SECONDS]
States: approval (also a question), ready, working, failed, exited";
/// The service reads a changing screen at most once a second.
const INTERVAL: Duration = Duration::from_millis(500);
/// A program can need this long to start or to draw something known.
const UNKNOWN: Duration = Duration::from_secs(5);

const TIMEOUT: i32 = 2;
const CLOSED: i32 = 3;
const UNDETERMINED: i32 = 4;

pub fn explain(socket: &Path, instance: Option<String>, args: &[String]) -> Result<()> {
    let (id, screen) = match args {
        [id] => (id, false),
        [id, flag] if flag == "--screen" => (id, true),
        _ => return Err(Failure::usage("Usage: gladterm explain ID [--screen]").into()),
    };
    let request = json!({"op":"explain", "id":session_id(id)?, "screen":screen});
    let reply = crate::commands::send_to(socket, instance, &request).map_err(crate::unanswered)?;
    crate::commands::say(&format!("{reply:#}\n"))?;
    Ok(())
}

struct Wait {
    id: u64,
    until: Vec<&'static str>,
    timeout: Option<Duration>,
}

impl Wait {
    fn parse(args: &[String]) -> Option<Self> {
        let (id, mut rest) = args.split_first()?;
        let mut until = Vec::new();
        let mut timeout = None;
        while let [flag, value, next @ ..] = rest {
            match flag.as_str() {
                "--until" => {
                    for name in value.split(',') {
                        until.extend(Until::named(name)?.states());
                    }
                }
                "--timeout" if timeout.is_none() => {
                    timeout = Some(Duration::from_secs(value.parse().ok()?));
                }
                _ => return None,
            }
            rest = next;
        }
        (rest.is_empty() && !until.is_empty()).then_some(Self {
            id: id.parse().ok()?,
            until,
            timeout,
        })
    }
}

pub fn wait(socket: &Path, args: &[String]) -> Result<()> {
    let wait = Wait::parse(args).ok_or(WAIT)?;
    let fail = |code, text: &str| {
        let _ = writeln!(io::stderr(), "{text}");
        exit(code)
    };
    let start = Instant::now();
    let mut known = start;
    let mut instance = Value::Null;
    let mut agent = None;
    loop {
        let reply = read(socket, json!({"op":"overview", "id":wait.id}))?;
        if instance.is_null() {
            instance = reply["instance"].clone();
        }
        let sessions = reply["sessions"].as_array();
        // An older service ignores the ID and lists every session.
        let session = sessions
            .filter(|_| reply["instance"] == instance)
            .and_then(|list| list.iter().find(|session| session["id"] == wait.id));
        let Some((session, state)) = session.and_then(|s| Some((s, s["state"].as_str()?))) else {
            fail(CLOSED, "Session closed or unknown. Use gladterm list.")
        };
        // The state of a shell or of another agent is not that of this one.
        let now = session["agent"].as_str().map(str::to_owned);
        let left = state != "exited" && replaced(&mut agent, now);
        if !left && wait.until.contains(&state) {
            crate::commands::say(&format!("{state}\n"))?;
            return Ok(());
        }
        if state == "exited" {
            fail(CLOSED, "Session exited before it reached that status.")
        }
        let now = Instant::now();
        if !left && !matches!(state, "unknown" | "unavailable" | "running") {
            known = now;
        } else if now - known >= UNKNOWN && !wait.until.contains(&"exited") {
            if left {
                let text = format!(
                    "The agent in session {} ended or left the foreground before it reached that state.",
                    wait.id
                );
                fail(CLOSED, &text)
            }
            let text = format!(
                "No status for this session ({state}). Check gladterm explain {}.",
                wait.id
            );
            fail(UNDETERMINED, &text)
        }
        let left = wait
            .timeout
            .map_or(INTERVAL, |limit| limit.saturating_sub(now - start));
        if left.is_zero() {
            fail(TIMEOUT, &format!("Timed out. The status is {state}."))
        }
        thread::sleep(left.min(INTERVAL));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wait_arguments_need_an_id_and_known_states() {
        let parse =
            |line: &str| Wait::parse(&line.split(' ').map(str::to_owned).collect::<Vec<_>>());
        let wait = parse("5 --until ready,approval --timeout 90").unwrap();
        assert_eq!(wait.id, 5);
        assert_eq!(wait.until, ["ready", "completed", "approval", "blocked"]);
        assert_eq!(wait.timeout, Some(Duration::from_secs(90)));
        assert!(
            parse("5 --until ready --until exited")
                .unwrap()
                .timeout
                .is_none()
        );
        for line in [
            "5",
            "--until ready",
            "x --until ready",
            "5 --until",
            "5 --until done",
            "5 --until ready,",
            "5 --timeout 3",
            "5 --until ready --timeout -1",
            "5 --until ready --timeout 1 --timeout 2",
            "5 --until ready extra",
        ] {
            assert!(parse(line).is_none(), "{line}");
        }
    }
}
