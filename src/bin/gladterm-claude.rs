//! Replace the PTY launcher with stock Claude Code. The same small binary is
//! invoked as a one-way command hook. It never writes to the hook's stdout.
#[path = "../../shared/journal.rs"]
mod journal;

use journal::{Journal, Kind};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    env,
    fs::File,
    io::{self, BufReader, Read},
    os::unix::{fs::OpenOptionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn settings(exe: &Path, log: &Path) -> Result<Value> {
    // Claude invokes a command hook through a shell. Only these two absolute
    // paths belong in the command. All event content arrives over stdin.
    let command = shlex::try_join([
        exe.to_str().ok_or("Use a UTF-8 install path.")?,
        "--hook",
        log.to_str().ok_or("Use a UTF-8 socket path.")?,
    ])?;
    let hook = json!([{"hooks":[{"type":"command","command":command,"timeout":2}]}]);
    let mut hooks = json!({});
    for name in [
        "SessionStart",
        "UserPromptSubmit",
        "MessageDisplay",
        "Interrupt",
        "Stop",
        "StopFailure",
        "PreToolUse",
        "PostToolUse",
        "PostToolUseFailure",
        "PermissionRequest",
        "PermissionDenied",
    ] {
        hooks[name] = hook.clone();
    }
    Ok(json!({"hooks":hooks}))
}

fn launch(project: &Path) -> Result<()> {
    let dir = PathBuf::from(
        env::var_os("GLADTERM_EVENT_DIR")
            .ok_or("Use gladterm claude with an up-to-date GladTerm daemon.")?,
    );
    env::set_current_dir(project).map_err(|e| format!("Check the project passed to --cd. {e}"))?;
    let path = dir.join("settings.json");
    let config = settings(&env::current_exe()?, &dir.join("events.jsonl"))?;
    let file = File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    serde_json::to_writer(file, &config)?;
    let error = Command::new("claude")
        .env_remove("GLADTERM_EVENT_DIR")
        .arg("--settings")
        .arg(path)
        .exec();
    Err(format!("Cannot start claude. Check the daemon's PATH. {error}").into())
}

// Skip unknown fields while parsing, including tool arguments, results,
// transcripts, approval details and the assistant response repeated by Stop.
#[derive(Deserialize)]
struct Hook {
    session_id: String,
    hook_event_name: String,
    agent_id: Option<String>,
    message_id: Option<String>,
    index: Option<u64>,
    delta: Option<String>,
    #[serde(rename = "final")]
    done: Option<bool>,
    tool_name: Option<String>,
}

fn project(input: impl Read) -> Result<Option<Value>> {
    let h: Hook = serde_json::from_reader(input)?;
    if h.agent_id.is_some() {
        return Ok(None);
    }
    let mut event = match h.hook_event_name.as_str() {
        // Keep prompts out of the replay log. The submitting window owns the text.
        "UserPromptSubmit" => json!({"event":"submitted"}),
        "SessionStart" => json!({"event":"ready"}),
        "MessageDisplay" => json!({
            "event":"message",
            "message_id":h.message_id.ok_or("Missing message ID")?,
            "index":h.index.ok_or("Missing batch index")?,
            "delta":h.delta.ok_or("Missing batch text")?,
            "final":h.done.ok_or("Missing final flag")?,
        }),
        "Interrupt" => json!({"event":"interrupt"}),
        name @ ("Stop" | "StopFailure") => json!({"event":"hook","name":name}),
        phase @ ("PreToolUse" | "PostToolUse" | "PostToolUseFailure" | "PermissionRequest"
        | "PermissionDenied") => {
            json!({"event":"tool","phase":phase,"name":h.tool_name.ok_or("Missing tool name")?})
        }
        _ => return Ok(None),
    };
    event["session_id"] = h.session_id.into();
    Ok(Some(event))
}

fn record(path: &Path, input: impl Read) -> Result<()> {
    let mut log = Journal::open(path)?;
    match project(input) {
        Ok(Some(event)) => {
            let kind = if event["event"] == "submitted" {
                Kind::Submit
            } else {
                Kind::Record
            };
            match log.append(&event, kind) {
                Ok(()) => return Ok(()),
                Err(e) => eprintln!("Cannot record a Claude event. {e} Use F6 for Terminal."),
            }
        }
        Ok(None) => return Ok(()),
        Err(_) => eprintln!("Invalid Claude hook event. Use F6 for Terminal."),
    }
    log.append(&json!({"event":"observer/error"}), Kind::Failure)?;
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let result = match args.as_slice() {
        [project] => launch(project.as_ref()),
        [flag, path] if flag == "--hook" => {
            record(path.as_ref(), BufReader::new(io::stdin().lock()))
        }
        _ => Err("Use gladterm claude [--cd DIR] [--detach].".into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("GladTerm: {e} Use gladterm open -- claude for the ordinary terminal.");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, thread};

    #[test]
    fn only_displayed_text_and_tool_labels_reach_the_reader() {
        let config = settings(Path::new("/opt/helper"), Path::new("/run/events")).unwrap();
        let hooks = config["hooks"].as_object().unwrap();
        for name in hooks.keys() {
            let input = json!({
                "session_id":"one", "hook_event_name":name, "tool_name":"Read",
                "tool_input":{"path":"private"}, "tool_response":"private", "cwd":"private",
                "last_assistant_message":"private", "prompt":"private", "reason":"private",
                "message_id":"m", "index":1, "delta":"", "final":true
            });
            let event = project(input.to_string().as_bytes()).unwrap().unwrap();
            assert!(!event.to_string().contains("private"));
            assert_eq!(event["session_id"], "one");
            match name.as_str() {
                "MessageDisplay" => {
                    assert_eq!(
                        event,
                        json!({"event":"message","message_id":"m","index":1,"delta":"","final":true,"session_id":"one"})
                    );
                }
                "SessionStart" | "UserPromptSubmit" | "Stop" | "StopFailure" | "Interrupt" => {}
                _ => assert_eq!(
                    event,
                    json!({"event":"tool","phase":name,"name":"Read","session_id":"one"})
                ),
            }
        }
        let subagent = br#"{"session_id":"one","agent_id":"child","hook_event_name":"PreToolUse","tool_name":"Read"}"#;
        assert!(project(&subagent[..]).unwrap().is_none());
    }

    #[test]
    fn parallel_tool_hooks_write_whole_records() {
        let log = tempfile::NamedTempFile::new().unwrap();
        thread::scope(|scope| {
            for i in 0..16 {
                let path = log.path();
                scope.spawn(move || {
                    let tool = json!({"session_id":"one","hook_event_name":"PostToolUse","tool_name":i.to_string()});
                    record(path,tool.to_string().as_bytes()).unwrap();
                });
            }
        });
        let lines = fs::read_to_string(log.path()).unwrap();
        let mut ids = lines
            .lines()
            .map(|line| {
                let e: Value = serde_json::from_str(line).unwrap();
                e["name"].as_str().unwrap().parse::<i32>().unwrap()
            })
            .collect::<Vec<_>>();
        ids.sort();
        assert_eq!(ids, (0..16).collect::<Vec<_>>());
    }

    #[test]
    fn malformed_or_oversized_hooks_end_the_feed_once() {
        let large = json!({"session_id":"one","hook_event_name":"MessageDisplay",
            "message_id":"message","index":0,"delta":"a".repeat(journal::LINE),"final":true});
        for input in ["{".to_owned(), large.to_string()] {
            let log = tempfile::NamedTempFile::new().unwrap();
            record(log.path(), input.as_bytes()).unwrap();
            let next = br#"{"session_id":"one","hook_event_name":"Stop"}"#;
            record(log.path(), &next[..]).unwrap();
            assert_eq!(fs::read(log.path()).unwrap(), journal::ERROR);
        }
    }

    #[test]
    fn rolling_waits_for_late_and_out_of_order_claude_batches() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let write = |event: Value| record(file.path(), event.to_string().as_bytes()).unwrap();
        let submit = || write(json!({"session_id":"one","hook_event_name":"UserPromptSubmit"}));
        let stop = || write(json!({"session_id":"one","hook_event_name":"Stop"}));
        let batch = |index: u64, text: &str| {
            write(
                json!({"session_id":"one","hook_event_name":"MessageDisplay",
              "message_id":"message","index":index,"delta":text,"final":index==4}),
            );
        };
        submit();
        for i in 0..3 {
            batch(i, &"a".repeat(750 * 1024));
        }
        stop();
        let original = fs::read(file.path()).unwrap();
        submit();
        assert!(fs::read(file.path()).unwrap().starts_with(&original));
        batch(4, "end");
        stop();
        submit();
        assert!(fs::read(file.path()).unwrap().starts_with(&original));
        batch(3, "middle");
        stop();
        submit();
        let data = fs::read_to_string(file.path()).unwrap();
        let mut lines = data
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap());
        let checkpoint = lines.next().unwrap();
        assert_eq!(checkpoint["event"], "checkpoint");
        assert_eq!(checkpoint["prompts"], 3);
        assert_eq!(lines.next().unwrap()["event"], "submitted");
        assert!(lines.next().is_none());
    }

    #[test]
    fn rolling_claude_hooks_preserves_the_new_session_check() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let write = |event: Value| record(file.path(), event.to_string().as_bytes()).unwrap();
        write(json!({"session_id":"one","hook_event_name":"SessionStart"}));
        write(json!({"session_id":"one","hook_event_name":"UserPromptSubmit"}));
        for i in 0..3 {
            write(
                json!({"session_id":"one","hook_event_name":"MessageDisplay",
                "message_id":"message","index":i,"delta":"a".repeat(750*1024),"final":i==2}),
            );
        }
        write(json!({"session_id":"one","hook_event_name":"Stop"}));
        write(json!({"session_id":"two","hook_event_name":"UserPromptSubmit"}));
        let bytes = fs::read(file.path()).unwrap();
        assert!(bytes.starts_with(br#"{"event":"ready","session_id":"one"}"#));
        assert!(bytes.ends_with(journal::ERROR));
    }
}
