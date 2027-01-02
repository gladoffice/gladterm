//! Run stock Claude Code in the PTY. The same small binary is
//! invoked as a one-way command hook. It never writes to the hook's stdout.
#[allow(dead_code)]
#[path = "../../shared/activity.rs"]
mod activity;
#[cfg(unix)]
#[path = "../bound_child.rs"]
mod bound_child;
#[cfg(unix)]
#[path = "../ending.rs"]
mod ending;
#[path = "../../shared/journal.rs"]
mod journal;
#[allow(dead_code)]
#[path = "../../shared/claude_notice.rs"]
mod notice;
#[cfg(test)]
#[path = "../../shared/replay.rs"]
mod replay;
#[path = "../../shared/claude_summary.rs"]
mod summary;

use gladterm_control::{Note, file::private, json::parse};
use journal::{Journal, Kind, claude_session::switches};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    env,
    ffi::OsString,
    fs::{self, File},
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    time::UNIX_EPOCH,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn settings(exe: &Path, log: &Path, windows: bool) -> Result<Value> {
    // Only these two absolute paths belong in the command. All event content
    // arrives over stdin.
    let exe = exe.to_str().ok_or("Use a UTF-8 install path.")?;
    let log = log.to_str().ok_or("Use a UTF-8 socket path.")?;
    let mut hook = json!({"type":"command","timeout":2});
    if windows {
        // A shell would be Git Bash or, without Git, PowerShell, which quote
        // paths differently. With `args` Claude Code 2.1.139 and later starts
        // the program itself. Chat needs 2.1.152 anyway.
        hook["command"] = exe.into();
        hook["args"] = json!(["--hook", log]);
    } else {
        hook["command"] = shlex::try_join([exe, "--hook", log])?.into();
    }
    let hook = json!([{"hooks":[hook]}]);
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
        "PostToolBatch",
        "PermissionRequest",
        "PermissionDenied",
        "SubagentStop",
    ] {
        hooks[name] = hook.clone();
    }
    Ok(json!({"hooks":hooks}))
}

/// Claude Code shows pictures only in terminals that it knows by name. These
/// documented variables say that this one draws them, unless the user has set
/// them. The first alone is not enough in 2.1.358.
const PICTURES: [&str; 2] = [
    "CLAUDE_CODE_IMAGE_THUMBNAILS",
    "CLAUDE_CODE_FORCE_TERMINAL_IMAGES",
];

/// Inside tmux or screen, Claude Code would show empty boxes instead of text.
/// On Windows nobody has checked what the console passes on.
fn pictures(set: impl Fn(&str) -> bool) -> impl Iterator<Item = &'static str> {
    let drawn = cfg!(unix) && !set("TMUX") && !set("STY");
    PICTURES.into_iter().filter(move |name| drawn && !set(name))
}

/// Stay the parent of Claude Code. Alone in its session, it would wait for a shell
/// to continue it after Ctrl+Z.
#[cfg(unix)]
fn run(claude: std::process::Command) -> io::Result<ExitCode> {
    use std::{os::unix::process::ExitStatusExt, time::Duration};

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let mut hangup = ending::hangup()?;
        let mut claude = claude.into();
        bound_child::in_group(&mut claude, true);
        let mut claude = bound_child::spawn(&mut claude)?;
        let status = tokio::select! {
            status = bound_child::wait(&mut claude) => status?,
            _ = hangup.recv() => {
                // The terminal tells only this process. Let Claude Code save its
                // state, but do not wait for one that stays.
                if let Some(pid) = claude.id() {
                    bound_child::hang_up(pid);
                }
                match tokio::time::timeout(Duration::from_secs(5), claude.wait()).await {
                    Ok(status) => status?,
                    Err(_) => return Ok(ExitCode::FAILURE),
                }
            }
        };
        if let Some(signal) = status.signal() {
            end_by(signal);
        }
        Ok(ExitCode::from(status.code().unwrap_or(1) as u8))
    })
}

/// End like Claude Code did. An exit code would say that it failed by itself, and
/// the desktop would offer a conversation again that somebody just ended.
#[cfg(unix)]
fn end_by(signal: i32) {
    // Claude Code has left its core dump, if any.
    let none = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: nothing else runs here that needs a handler, and `none` is valid.
    unsafe {
        libc::setrlimit(libc::RLIMIT_CORE, &none);
        libc::signal(signal, libc::SIG_DFL);
        libc::raise(signal);
    }
}

/// Nothing stops a program on Windows like Ctrl+Z.
#[cfg(windows)]
fn run(mut claude: std::process::Command) -> io::Result<ExitCode> {
    Err(gladterm_control::exec(&mut claude))
}

fn launch(project: &Path, program: &Path, args: &[OsString]) -> Result<ExitCode> {
    // The desktop names the conversation first, before the user's own options.
    let resume = match args {
        [flag, id, ..] if flag == "--resume" => {
            Some(id.to_str().ok_or("Use a plain conversation ID.")?)
        }
        _ => None,
    }
    .filter(|id| !id.starts_with('-'));
    let dir = PathBuf::from(
        env::var_os("GLADTERM_EVENT_DIR")
            .ok_or("Use gladterm claude with an up-to-date GladTerm daemon.")?,
    );
    env::set_current_dir(project).map_err(|e| format!("Check the project passed to --cd. {e}"))?;
    let path = dir.join("settings.json");
    let config = settings(
        &gladterm_control::executable()?,
        &dir.join("events.jsonl"),
        cfg!(windows),
    )?;
    let file = private(File::options().write(true).create_new(true)).open(&path)?;
    serde_json::to_writer(file, &config)?;
    let note = Note {
        id: resume.map(str::to_owned),
        directory: env::current_dir()?,
        // A shell can have chosen another one than the desktop has.
        home: gladterm_control::claude_home().map(|home| home.to_string_lossy().into_owned()),
    };
    note.write(&dir)?;
    let mut claude = gladterm_control::agent_command(program);
    claude
        .env_remove("GLADTERM_EVENT_DIR")
        .env_remove("GLADTERM_EVENT_READER")
        .arg("--settings")
        .arg(path)
        .args(args)
        .envs(pictures(|name| env::var_os(name).is_some()).map(|name| (name, "1")));
    run(claude).map_err(|e| format!("Cannot start claude. Check the daemon's PATH. {e}").into())
}

// Skip unknown fields while parsing, including tool arguments, results and
// approval details.
#[derive(Deserialize)]
struct Hook {
    session_id: String,
    hook_event_name: String,
    agent_id: Option<String>,
    source: Option<String>,
    message_id: Option<String>,
    index: Option<u64>,
    delta: Option<String>,
    #[serde(rename = "final")]
    done: Option<bool>,
    tool_name: Option<String>,
    tool_use_id: Option<String>,
    transcript_path: Option<PathBuf>,
    #[serde(default)]
    prompt: Value,
    #[serde(default)]
    last_assistant_message: Value,
    /// A copy in the background reports this.
    #[serde(skip)]
    copy: bool,
}

fn project(h: Hook) -> Result<Option<Value>> {
    // Chat puts what no hook reports, such as `!` commands, in its place by this.
    // There is no transcript before the first message.
    let at = (h.transcript_path.as_ref())
        .map(|path| fs::metadata(path).map_or(0, |transcript| transcript.len()));
    let agent = h.agent_id.filter(|id| !id.is_empty());
    // Only approvals leave a subagent. Its messages and tools are not part of
    // the parent conversation.
    if agent.is_some()
        && !matches!(
            h.hook_event_name.as_str(),
            "PermissionRequest" | "PostToolBatch" | "SubagentStop"
        )
    {
        return Ok(None);
    }
    let mut event = match h.hook_event_name.as_str() {
        // Keep prompts out of the replay log. Chat can find the text of one by
        // this check in the transcript.
        "UserPromptSubmit" => {
            let mut event = json!({"event":"submitted"});
            // Claude submits the result of a background task the same way.
            // Nobody wrote it, so record the line that Claude shows for it.
            if let Some(text) = h.prompt.as_str().filter(|text| notice::submitted(text)) {
                event["notice"] = notice::title(text).unwrap_or_default().into();
                // For a subagent this is its ID.
                if let Some(task) = notice::inside(text, "task-id") {
                    event["task"] = task.into();
                }
            } else if let Some(text) = h.prompt.as_str() {
                event["check"] = notice::check(&h.session_id, text).into();
            }
            event
        }
        // Claude also names a hook after compaction, but then /compact prints the
        // command of that hook. Automatic compaction can restart the session in the
        // middle of a turn. Older desktops read this as an ordinary message.
        "SessionStart" if h.source.as_deref() == Some("compact") => json!({
            "event":"message",
            "message_id":format!("{}{}", notice::EVENT, UNIX_EPOCH.elapsed()?.as_nanos()),
            "index":0,
            "delta":"Context compacted",
            "final":true,
        }),
        "SessionStart" => {
            let mut event = json!({"event":"ready"});
            // Only these replace the conversation on screen. See claude_session.rs.
            if let Some(source) = h.source.filter(|source| switches(source)) {
                event["source"] = source.into();
            }
            if h.copy {
                event["copy"] = true.into();
            }
            event
        }
        "MessageDisplay" => json!({
            "event":"message",
            "message_id":h.message_id.ok_or("Missing message ID")?,
            "index":h.index.ok_or("Missing batch index")?,
            "delta":h.delta.ok_or("Missing batch text")?,
            "final":h.done.ok_or("Missing final flag")?,
        }),
        "Interrupt" => json!({"event":"interrupt"}),
        "SubagentStop" if agent.is_none() => return Ok(None),
        name @ ("Stop" | "StopFailure" | "PostToolBatch" | "SubagentStop") => {
            let mut event = json!({"event":"hook","name":name});
            // Only here is this the error that Claude shows, not its reply.
            if name == "StopFailure"
                && let Some(text) = h.last_assistant_message.as_str()
            {
                event["text"] = activity::clip(text, 320).into();
            }
            event
        }
        phase @ ("PreToolUse" | "PostToolUse" | "PostToolUseFailure" | "PermissionRequest"
        | "PermissionDenied") => {
            let mut event = json!({"event":"tool","phase":phase,"name":h.tool_name.ok_or("Missing tool name")?});
            // Chat finds what the call does in the transcript by this ID.
            if let Some(id) = h.tool_use_id {
                event["id"] = id.into();
            }
            event
        }
        _ => return Ok(None),
    };
    event["session_id"] = h.session_id.into();
    if let Some(at) = at {
        event["at"] = at.into();
    }
    if let Some(agent) = agent {
        event["agent"] = agent.into();
    }
    Ok(Some(event))
}

// Keep subagent batches out of the parent log unless they settle a request.
// An empty file next to the log marks a subagent waiting for approval.
fn marker(log: &Path, agent: &str) -> PathBuf {
    let mut hash = DefaultHasher::new();
    agent.hash(&mut hash);
    log.with_file_name(format!("agent-{:016x}", hash.finish()))
}

fn mark(path: &Path) -> io::Result<()> {
    private(File::options().append(true).create(true))
        .open(path)
        .map(drop)
}

// Read progress updates added since the previous hook. The lock keeps parallel
// hooks from recording one twice. Skip history from before this launch.
fn summaries(log: &Path, transcript: &Path) -> Result<Vec<Value>> {
    let mut state = File::options();
    state.read(true).write(true).create(true).truncate(false);
    let mut state = private(&mut state).open(log.with_file_name("summaries"))?;
    state.lock()?;
    let mut saved = String::new();
    state.read_to_string(&mut saved)?;
    let mut file = match File::open(transcript) {
        Ok(file) => Some(file),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    let len = file
        .as_ref()
        .map_or(Ok(0), |f| f.metadata().map(|m| m.len()))?;
    // The history of a conversation that was just opened is not news. Older
    // versions saved no path.
    let path = transcript.to_string_lossy();
    let (offset, known) = saved.split_once('\n').unwrap_or((saved.as_str(), &*path));
    let mut offset = offset
        .parse()
        .ok()
        .filter(|_| known == path)
        .unwrap_or(len)
        .min(len);
    let mut found = Vec::new();
    // A long gap has nothing current to show. Hooks must stay quick.
    if len - offset > 4 * 1024 * 1024 {
        offset = len;
    } else if let Some(file) = &mut file {
        file.seek(SeekFrom::Start(offset))?;
        let mut reader = BufReader::new(file.take(len - offset));
        let mut line = Vec::new();
        while reader.read_until(b'\n', &mut line)? != 0 && line.ends_with(b"\n") {
            offset += line.len() as u64;
            if let Ok(row) = parse::<Value>(&line)
                && let Some(text) = summary::text(&row)
                && let Some(id) = row["uuid"].as_str()
            {
                // Older desktops read this as an ordinary complete message.
                found.push(
                    json!({"event":"message", "message_id":format!("{}{id}", summary::ID),
                    "index":0, "delta":text, "final":true, "session_id":row["sessionId"]}),
                );
            }
            line.clear();
        }
    }
    state.set_len(0)?;
    state.rewind()?;
    write!(state, "{offset}\n{path}")?;
    Ok(found)
}

/// Which Claude Code a hook comes from.
enum Sender {
    /// The one in this terminal.
    Own,
    /// The same, but late. Terminal shows another conversation by now.
    Late,
    /// A copy in the background.
    Copy,
    /// Chat may not follow it. If Chat knows another conversation, it stops.
    Unknown,
}

/// `process` keeps the process and the conversation on screen. Either can be
/// unknown. Hooks run at the same time, so whoever reads or changes it, the note
/// or the progress updates, which both depend on it, holds this lock.
fn on_screen(log: &Path) -> io::Result<(File, String)> {
    let mut file = File::options();
    file.read(true).write(true).create(true).truncate(false);
    let mut file = private(&mut file).open(log.with_file_name("process"))?;
    file.lock()?;
    let mut known = String::new();
    file.read_to_string(&mut known)?;
    Ok((file, known))
}

/// `/branch`, `/clear` and `/resume` go on in the process on screen. `/tui` and
/// `/restart` can go on with that conversation in another one. `/fork` and
/// `/background` start a copy that has neither and reports here too.
///
/// Only a start sets the conversation on screen, or the first prompt while it is
/// unknown. A compaction and any other hook never do. An older Claude Code does
/// not name its process, and an older launcher kept nothing.
fn sender(
    log: &Path,
    pid: Option<&str>,
    screen: Option<&mut (File, String)>,
    hook: &Hook,
) -> Sender {
    let pid = pid.unwrap_or_default();
    let id = &*hook.session_id;
    let known = screen.as_ref().map_or("", |(_, known)| known);
    let first = known.is_empty() && fs::metadata(log).is_ok_and(|log| log.len() == 0);
    let (process, now) = known.split_once('\n').unwrap_or_default();
    let same = !pid.is_empty() && process == pid;
    let another = !pid.is_empty() && !process.is_empty() && !same;
    let child = hook.agent_id.as_deref().is_some_and(|id| !id.is_empty());
    let (now, sender) = match (&*hook.hook_event_name, hook.source.as_deref()) {
        // A relaunch after a rewind to the start can have a new conversation.
        ("SessionStart", Some("startup" | "resume" | "clear")) if another && now != id => {
            return Sender::Unknown;
        }
        _ if another && now != id => return Sender::Copy,
        ("SessionStart", Some("fork")) if same => (id, Sender::Own),
        // A launch with --fork-session replaces nothing.
        ("SessionStart", Some("fork")) if first && !pid.is_empty() => (id, Sender::Unknown),
        // This can be `/branch` or a copy.
        ("SessionStart", Some("fork")) => ("", Sender::Unknown),
        ("SessionStart", source) if source != Some("compact") => (id, Sender::Own),
        ("UserPromptSubmit", _) if now.is_empty() && !child => (id, Sender::Own),
        _ if now.is_empty() || now == id => return Sender::Own,
        _ => return Sender::Late,
    };
    if let Some((file, _)) = screen {
        let process = if now.is_empty() { "" } else { pid };
        let _ = file
            .set_len(0)
            .and_then(|()| file.rewind())
            .and_then(|()| write!(file, "{process}\n{now}"));
    }
    sender
}

// The conversation a restored window continues. A new one has nothing to
// continue before its first prompt.
fn remember(log: &Path, hook: &Hook) {
    let id = match (hook.hook_event_name.as_str(), hook.source.as_deref()) {
        ("SessionStart", Some("compact")) => return,
        ("SessionStart", Some("resume" | "fork")) | ("UserPromptSubmit", _) => {
            Some(hook.session_id.clone())
        }
        ("SessionStart", _) => None,
        _ => return,
    };
    let Some(dir) = log.parent() else { return };
    if let Some(mut note) = Note::read(dir)
        && note.id != id
    {
        note.id = id;
        // Losing the note only means that this pane cannot be continued.
        let _ = note.write(dir);
    }
}

fn record(path: &Path, pid: Option<&str>, mut input: impl Read) -> Result<()> {
    let mut log = Journal::open(path)?;
    let mut json = Vec::new();
    input.read_to_end(&mut json)?;
    let mut hook = parse::<Hook>(&json);
    // Held to the end, so that a late hook cannot change what comes after it.
    let mut screen = on_screen(path).ok();
    if let Ok(hook) = &mut hook {
        match sender(path, pid, screen.as_mut(), hook) {
            // The start of a copy is all that Chat has to know. This program
            // cannot tell `/fork` from `/background`, which leaves Terminal
            // with something else, nor whether Chat runs on this computer.
            Sender::Copy if hook.source.as_deref() == Some("fork") => {
                hook.copy = true;
                hook.source = None;
                hook.transcript_path = None;
            }
            Sender::Copy => return Ok(()),
            // Without a source, Chat follows no other conversation.
            Sender::Unknown => hook.source = None,
            Sender::Own if hook.agent_id.as_deref().is_none_or(str::is_empty) => {
                remember(path, hook);
            }
            // The readers of the journal know that a row is late. The progress
            // updates are read from the transcript on screen only.
            Sender::Late => hook.transcript_path = None,
            Sender::Own => {}
        }
    }
    // Later batches of one message cannot follow a new progress update.
    let transcript = hook.as_ref().ok().and_then(|h| {
        let parent = h.agent_id.as_deref().is_none_or(str::is_empty);
        (parent && h.index.unwrap_or(0) == 0)
            .then(|| h.transcript_path.clone())
            .flatten()
    });
    match hook.map_err(Into::into).and_then(project) {
        Ok(Some(event)) => {
            // A failed update must not cost the event. If the journal is
            // full, the event below reports it.
            for update in transcript
                .and_then(|file| summaries(path, &file).ok())
                .unwrap_or_default()
            {
                if update["session_id"] == event["session_id"] {
                    let _ = log.append(&update, Kind::Record);
                }
            }
            let asks = event["phase"] == "PermissionRequest";
            let marker = event["agent"].as_str().map(|id| marker(path, id));
            if !asks && marker.as_ref().is_some_and(|file| !file.exists()) {
                return Ok(());
            }
            let kind = if event["event"] == "submitted" {
                Kind::Submit
            } else {
                Kind::Record
            };
            // Mark first, so a result cannot miss the request before it.
            let marked = match &marker {
                Some(file) if asks => mark(file),
                _ => Ok(()),
            };
            match marked.and_then(|()| log.append(&event, kind)) {
                Ok(()) => {
                    if event["event"] == "hook"
                        && let Some(file) = marker
                    {
                        fs::remove_file(file)?;
                    }
                    return Ok(());
                }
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
    #[cfg(unix)]
    if bound_child::guarded() {
        return ExitCode::SUCCESS;
    }
    let args: Vec<_> = env::args_os().skip(1).collect();
    let result = match args.as_slice() {
        [project] => launch(project.as_ref(), Path::new("claude"), &[]),
        [project, program, args @ ..]
            if Path::new(program).is_absolute() && project != "--hook" =>
        {
            launch(project.as_ref(), program.as_ref(), args)
        }
        [flag, path] if flag == "--hook" => {
            let pid = env::var("CLAUDE_PID").ok();
            let input = BufReader::new(io::stdin().lock());
            record(path.as_ref(), pid.as_deref(), input).map(|()| ExitCode::SUCCESS)
        }
        _ => Err("Use gladterm claude [--cd DIR] [--detach].".into()),
    };
    match result {
        Ok(code) => code,
        Err(e) => {
            eprintln!("GladTerm: {e} Use gladterm open -- claude for the ordinary terminal.");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::BufRead, thread};

    fn record(path: &Path, input: impl Read) -> Result<()> {
        super::record(path, None, input)
    }

    #[cfg(unix)]
    #[test]
    fn pictures_are_on_unless_the_user_or_tmux_decides() {
        let with = |set: &[&str]| pictures(|name| set.contains(&name)).collect::<Vec<_>>();
        assert_eq!(with(&[]), PICTURES);
        assert_eq!(with(&[PICTURES[0]]), [PICTURES[1]]);
        for inside in ["TMUX", "STY"] {
            assert!(with(&[inside]).is_empty());
        }
    }

    #[test]
    fn hooks_need_no_shell_on_windows() {
        let hook = |exe: &str, log: &str, windows| {
            let settings = settings(exe.as_ref(), log.as_ref(), windows).unwrap();
            let hooks = settings["hooks"].as_object().unwrap();
            let first = hooks["SessionStart"][0]["hooks"][0].clone();
            assert!(hooks.values().all(|hook| hook[0]["hooks"][0] == first));
            first
        };
        for folder in [r"C:\Users\John Smith", r"C:\Users\陈", r"C:\it's $HOME"] {
            let exe = format!(r"{folder}\gladterm-claude.exe");
            let log = format!(r"{folder}\events.jsonl");
            assert_eq!(
                hook(&exe, &log, true),
                json!({"type":"command","timeout":2,"command":exe,"args":["--hook",log]})
            );
        }
        assert_eq!(
            hook("/opt/a b/gladterm-claude", "/run/events.jsonl", false),
            json!({"type":"command","timeout":2,
                "command":"'/opt/a b/gladterm-claude' --hook /run/events.jsonl"})
        );
    }

    #[test]
    fn every_hook_records_the_replayed_journal() {
        replay::check("claude", |log, hook| {
            let mut hook = hook.clone();
            if hook["session_id"].is_null() {
                hook["session_id"] = "s".into();
            }
            record(log, hook.to_string().as_bytes()).unwrap();
        });
    }

    #[test]
    fn only_the_summary_of_a_background_task_is_recorded() {
        let submit = |prompt: Value| {
            let hook =
                json!({"session_id":"one","hook_event_name":"UserPromptSubmit","prompt":prompt});
            project(serde_json::from_value(hook).unwrap())
                .unwrap()
                .unwrap()
        };
        let own = |text: &str| {
            let check = notice::check("one", text);
            json!({"event":"submitted","session_id":"one","check":check})
        };
        for text in [
            "private",
            "What does <task-notification> mean?",
            "<bash-stdout>hi</bash-stdout>",
        ] {
            assert_eq!(submit(text.into()), own(text));
        }
        // Chat must not show one of these for the other.
        for (one, other) in [
            ("private", "other"),
            ("Explain \"a b\"", "Explain \"ab\""),
            ("if x:\n    y()\nz()", "if x:\n    y()\n    z()"),
            ("/greet a b", "/greet a  b"),
        ] {
            assert_ne!(own(one), own(other));
        }
        // The transcript has the name and the arguments of a command apart.
        assert_eq!(own("/greet  Ann "), own("/greet Ann"));
        // Never end the feed because of a field that Chat hardly needs.
        let unnamed = json!({"event":"submitted","session_id":"one"});
        assert_eq!(submit(json!([{"type":"text"}])), unnamed);
        let task = "<task-notification>\n<task-id>k1</task-id><summary>Build\n done</summary>\
            <result>private</result></task-notification>\n";
        assert_eq!(submit(task.into())["notice"], "Build done");
        assert_eq!(submit(task.into())["task"], "k1");
        let mail = "<agent-message from=\"a\">private</agent-message>";
        assert_eq!(submit(mail.into())["notice"], "");
        // The user can paste a log that only begins like one.
        let question = format!("{task}\nWhy did this fail?");
        assert_eq!(submit(question.clone().into()), own(&question));
    }

    #[test]
    fn background_tasks_roll_the_journal_without_counting_as_prompts() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let write = |mut hook: Value| {
            hook["session_id"] = "one".into();
            record(file.path(), hook.to_string().as_bytes()).unwrap();
        };
        write(json!({"hook_event_name":"UserPromptSubmit"}));
        // Esc can end a reply without its final batch.
        write(
            json!({"hook_event_name":"MessageDisplay","message_id":"lost","index":0,
            "delta":"a","final":false}),
        );
        for n in 0..40 {
            let task = "<task-notification><summary>Done</summary></task-notification>";
            write(json!({"hook_event_name":"UserPromptSubmit","prompt":task}));
            write(
                json!({"hook_event_name":"MessageDisplay","message_id":n.to_string(),
                "index":0,"delta":"a".repeat(256 * 1024),"final":true}),
            );
            write(json!({"hook_event_name":"Stop"}));
            assert!(file.as_file().metadata().unwrap().len() < 3 * 1024 * 1024);
            // Rolling keeps the latest replies.
            let text = fs::read_to_string(file.path()).unwrap();
            assert!(text.matches(r#""name":"Stop""#).count() >= 3.min(n + 1));
        }
        write(json!({"hook_event_name":"UserPromptSubmit"}));
        let text = fs::read_to_string(file.path()).unwrap();
        let header: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
        assert_eq!(header["event"], "checkpoint");
        let kept = text
            .lines()
            .filter(|line| *line == r#"{"event":"submitted","session_id":"one"}"#);
        assert_eq!(header["prompts"].as_u64().unwrap() + kept.count() as u64, 2);
    }

    #[test]
    fn a_background_task_never_rolls_away_a_waiting_request() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let write = |mut hook: Value| {
            hook["session_id"] = "one".into();
            record(file.path(), hook.to_string().as_bytes()).unwrap();
        };
        let report = |id: &str| {
            let task = format!("<task-notification><task-id>{id}</task-id></task-notification>");
            write(json!({"hook_event_name":"UserPromptSubmit","prompt":task}));
        };
        let waits = || {
            let text = fs::read_to_string(file.path()).unwrap();
            text.contains("PermissionRequest")
        };
        write(json!({"hook_event_name":"UserPromptSubmit"}));
        write(json!({"hook_event_name":"PermissionRequest","tool_name":"Write","agent_id":"kid"}));
        for n in 0..12 {
            report("build");
            write(
                json!({"hook_event_name":"MessageDisplay","message_id":n.to_string(),
                "index":0,"delta":"a".repeat(256 * 1024),"final":true}),
            );
            assert!(waits(), "{n}");
        }
        // The report about the subagent itself ends its request.
        report("kid");
        assert!(!waits());
    }

    #[test]
    fn only_displayed_text_and_tool_labels_reach_the_reader() {
        let config = settings(Path::new("/opt/helper"), Path::new("/run/events"), false).unwrap();
        let hooks = config["hooks"].as_object().unwrap();
        for name in hooks.keys() {
            let input = json!({
                "session_id":"one", "hook_event_name":name, "tool_name":"Read",
                "tool_use_id":"call", "tool_input":{"path":"private"}, "tool_response":"private", "cwd":"private",
                "last_assistant_message":if name == "StopFailure" { "API Error" } else { "private" }, "prompt":"private", "reason":"private",
                "tool_calls":[{"tool_input":"private","tool_response":"private"}],
                "message_id":"m", "index":1, "delta":"", "final":true
            });
            let event = project(serde_json::from_value(input).unwrap()).unwrap();
            if name == "SubagentStop" {
                assert!(event.is_none());
                continue;
            }
            let event = event.unwrap();
            assert!(!event.to_string().contains("private"));
            assert_eq!(event["session_id"], "one");
            match name.as_str() {
                "MessageDisplay" => {
                    assert_eq!(
                        event,
                        json!({"event":"message","message_id":"m","index":1,"delta":"","final":true,"session_id":"one"})
                    );
                }
                "StopFailure" => assert_eq!(event["text"], "API Error"),
                "SessionStart" | "UserPromptSubmit" | "Stop" | "Interrupt" | "PostToolBatch" => {}
                _ => assert_eq!(
                    event,
                    json!({"event":"tool","phase":name,"name":"Read","id":"call","session_id":"one"})
                ),
            }
        }
        for name in hooks.keys() {
            let input = json!({
                "session_id":"one", "agent_id":"child", "hook_event_name":name,
                "tool_name":"Read", "tool_input":"private", "message_id":"m", "index":0,
                "delta":"private", "final":true
            });
            let expected = match name.as_str() {
                "PermissionRequest" => Some(json!({"event":"tool","phase":name,"name":"Read",
                        "session_id":"one","agent":"child"})),
                "SubagentStop" | "PostToolBatch" => {
                    Some(json!({"event":"hook","name":name,"session_id":"one","agent":"child"}))
                }
                _ => None,
            };
            assert_eq!(
                project(serde_json::from_value(input).unwrap()).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn only_subagents_that_asked_for_approval_log_their_batch_end() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("events.jsonl");
        File::create(&log).unwrap();
        let hook = |agent: &str, phase: &str| {
            let event = json!({"session_id":"one","agent_id":agent,
                "hook_event_name":phase,"tool_name":"Bash"});
            record(&log, event.to_string().as_bytes()).unwrap();
            fs::read_to_string(&log).unwrap().lines().count()
        };
        // An ID never becomes part of a path.
        let a = "../a/\0";
        assert_eq!(hook(a, "PostToolUse"), 0);
        assert_eq!(hook(a, "SubagentStop"), 0);
        assert_eq!(hook(a, "PermissionRequest"), 1);
        assert_eq!(hook(a, "PermissionRequest"), 2);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(marker(&log, a)).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // The log, the conversation on screen and the mark.
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);
        assert_eq!(hook("b", "PostToolUse"), 2);
        assert_eq!(hook(a, "PreToolUse"), 2);
        assert_eq!(hook(a, "PostToolUse"), 2);
        assert_eq!(hook("b", "PostToolBatch"), 2);
        assert_eq!(hook(a, "PostToolBatch"), 3);
        assert_eq!(hook(a, "SubagentStop"), 3);
        assert_eq!(hook(a, "PermissionRequest"), 4);
        assert_eq!(hook(a, "SubagentStop"), 5);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn the_note_follows_the_conversation_on_screen() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("events.jsonl");
        File::create(&log).unwrap();
        let start = Note {
            id: None,
            directory: "/work".into(),
            home: None,
        };
        start.write(dir.path()).unwrap();
        let hook = |id: &str, name: &str, source: Option<&str>, agent: &str| {
            let event = json!({"session_id":id,"hook_event_name":name,"source":source,
                "agent_id":agent,"prompt":"private"});
            record(&log, event.to_string().as_bytes()).unwrap();
            let note = Note::read(dir.path()).unwrap();
            assert_eq!(note.directory, Path::new("/work"));
            note.id
        };
        assert_eq!(hook("one", "SessionStart", Some("startup"), ""), None);
        let one = Some("one".to_owned());
        assert_eq!(hook("one", "UserPromptSubmit", None, ""), one);
        assert_eq!(hook("one", "SessionStart", Some("compact"), ""), one);
        assert_eq!(hook("child", "UserPromptSubmit", None, "child"), one);
        assert_eq!(hook("two", "SessionStart", Some("clear"), ""), None);
        assert_eq!(hook("one", "SessionStart", Some("resume"), ""), one);
    }

    #[test]
    fn only_the_program_on_screen_replaces_the_conversation() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("events.jsonl");
        let start = |pid: Option<&str>, id: &str, source: &str| {
            let event = json!({"session_id":id,"hook_event_name":"SessionStart","source":source});
            super::record(&log, pid, event.to_string().as_bytes()).unwrap();
        };
        let prompt = |pid: Option<&str>, id: &str| {
            let event = json!({"session_id":id,"hook_event_name":"UserPromptSubmit"});
            super::record(&log, pid, event.to_string().as_bytes()).unwrap();
        };
        let last = || {
            let text = fs::read_to_string(&log).unwrap();
            serde_json::from_str::<Value>(text.lines().last().unwrap()).unwrap()
        };
        let ready =
            |id: &str, source: &str| json!({"event":"ready","session_id":id,"source":source});
        let files = || {
            ["events.jsonl", "conversation.json", "process"]
                .map(|name| fs::read_to_string(dir.path().join(name)).unwrap())
        };
        let begin = || {
            File::create(&log).unwrap();
            let note = Note {
                id: None,
                directory: "/work".into(),
                home: None,
            };
            note.write(dir.path()).unwrap();
        };
        let noted = || Note::read(dir.path()).unwrap().id;

        begin();
        start(Some("10"), "one", "startup");
        prompt(Some("10"), "one");
        // `/tui` and `/restart` go on in another process.
        start(Some("11"), "one", "resume");
        // A late hook of the earlier process changes nothing.
        prompt(Some("10"), "one");
        start(Some("11"), "two", "clear");
        assert_eq!(last(), ready("two", "clear"));
        prompt(Some("11"), "two");
        assert_eq!(noted().as_deref(), Some("two"));
        // `/fork` starts a copy in the background.
        let [text, note, process] = files();
        start(Some("12"), "three", "fork");
        prompt(Some("12"), "three");
        start(Some("12"), "three", "compact");
        let copy = json!({"event":"ready","copy":true,"session_id":"three"});
        assert_eq!(files(), [format!("{text}{copy}\n"), note, process]);
        // `/branch` stays in the process.
        start(Some("11"), "four", "fork");
        assert_eq!(last(), ready("four", "fork"));
        assert_eq!(noted().as_deref(), Some("four"));
        // A late hook of the same process does not bring the last one back.
        prompt(Some("11"), "two");
        assert_eq!(last(), json!({"event":"submitted","session_id":"two"}));
        assert_eq!(noted().as_deref(), Some("four"));
        // This can be a relaunch with an empty conversation. Chat stops.
        start(Some("13"), "five", "startup");
        assert_eq!(last(), json!({"event":"ready","session_id":"five"}));
        assert_eq!(noted().as_deref(), Some("four"));

        // An older Claude Code does not name its process.
        let forget = || fs::write(dir.path().join("process"), "").unwrap();
        begin();
        forget();
        start(None, "one", "startup");
        prompt(None, "one");
        start(None, "two", "resume");
        assert_eq!(last(), ready("two", "resume"));
        // A late hook does not bring the last one back here either.
        prompt(None, "one");
        assert_eq!(last(), json!({"event":"submitted","session_id":"one"}));
        assert_eq!(noted().as_deref(), Some("two"));
        // This can be `/branch` or a copy. The first prompt tells.
        start(None, "three", "fork");
        assert_eq!(last(), json!({"event":"ready","session_id":"three"}));
        assert_eq!(noted().as_deref(), Some("two"));
        prompt(None, "three");
        prompt(None, "two");
        assert_eq!(noted().as_deref(), Some("three"));
        // A late compaction is no start.
        start(None, "four", "clear");
        start(None, "three", "compact");
        prompt(None, "four");
        assert_eq!(noted().as_deref(), Some("four"));
        // It can name its process from some time on, or stop.
        for (pid, id) in [(Some("10"), "five"), (None, "six"), (Some("10"), "seven")] {
            let old = noted().unwrap();
            start(pid, id, "resume");
            assert_eq!(last(), ready(id, "resume"));
            prompt(pid, &old);
            assert_eq!(noted().as_deref(), Some(id));
        }

        // A session of an older launcher goes on after an update.
        begin();
        fs::remove_file(dir.path().join("process")).unwrap();
        let row = json!({"event":"submitted","session_id":"one"});
        fs::write(&log, format!("{row}\n")).unwrap();
        prompt(Some("10"), "one");
        assert_eq!(noted().as_deref(), Some("one"));
        start(Some("10"), "two", "resume");
        prompt(Some("10"), "one");
        assert_eq!(noted().as_deref(), Some("two"));

        begin();
        forget();
        start(Some("10"), "one", "fork");
        assert_eq!(last(), json!({"event":"ready","session_id":"one"}));
        assert_eq!(noted(), None);
        start(Some("10"), "two", "fork");
        assert_eq!(last(), ready("two", "fork"));
    }

    #[test]
    fn progress_updates_are_recorded_once_and_reasoning_never_is() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("events.jsonl");
        File::create(&log).unwrap();
        let transcript = dir.path().join("transcript");
        let row = |id: &str, display: &str, text: &str| {
            let block = json!({"type":"thinking","thinking":text,"signature":"private"});
            format!(
                "{}\n",
                json!({"type":"assistant","sessionId":"one","uuid":id,
                    "thinkingDisplay":display,"message":{"content":[block]}})
            )
        };
        fs::write(&transcript, row("old", "updates", "Earlier run")).unwrap();
        let hook = |name: &str| {
            let event = json!({"session_id":"one","hook_event_name":name,
                "tool_name":"Bash","transcript_path":transcript});
            record(&log, event.to_string().as_bytes()).unwrap();
        };
        hook("SessionStart");
        let mut file = File::options().append(true).open(&transcript).unwrap();
        write!(
            file,
            "{}{}{}",
            row("a", "updates", "Reading files"),
            row("b", "updates", ""),
            row("c", "full", "private")
        )
        .unwrap();
        hook("PreToolUse");
        hook("PostToolUse");
        hook("Stop");
        let text = fs::read_to_string(&log).unwrap();
        assert!(!text.contains("private") && !text.contains("Earlier run"));
        let events: Vec<Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(events.len(), 5);
        assert_eq!(
            events[1],
            json!({"event":"message","message_id":"summary-a","index":0,
                "delta":"Reading files","final":true,"session_id":"one"})
        );
    }

    #[test]
    fn a_late_hook_leaves_the_progress_of_the_conversation_on_screen() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("events.jsonl");
        File::create(&log).unwrap();
        let transcript = |id: &str| dir.path().join(id);
        let hook = |id: &str, name: &str| {
            let event = json!({"session_id":id,"hook_event_name":name,"source":"resume",
                "tool_name":"Bash","transcript_path":transcript(id)});
            record(&log, event.to_string().as_bytes()).unwrap();
        };
        for id in ["one", "two"] {
            File::create(transcript(id)).unwrap();
            hook(id, "SessionStart");
        }
        let update = json!({"type":"assistant","sessionId":"two","uuid":"a",
            "thinkingDisplay":"updates",
            "message":{"content":[{"type":"thinking","thinking":"Reading"}]}});
        fs::write(transcript("two"), format!("{update}\n")).unwrap();
        hook("one", "PostToolUse");
        hook("two", "PreToolUse");
        let text = fs::read_to_string(&log).unwrap();
        assert!(text.contains("Reading"), "{text}");
    }

    #[test]
    fn a_progress_update_that_does_not_fit_never_hides_the_event_after_it() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("events.jsonl");
        let transcript = dir.path().join("transcript");
        File::create(&transcript).unwrap();
        // One line fills the journal up to the reserve for a failure.
        let mut full = vec![b' '; journal::LIMIT - journal::RESERVE];
        *full.last_mut().unwrap() = b'\n';
        fs::write(&log, full).unwrap();
        let hook = |name: &str| {
            let event = json!({"session_id":"one","hook_event_name":name,
                "tool_name":"Bash","transcript_path":transcript});
            record(&log, event.to_string().as_bytes())
        };
        let update = json!({"type":"assistant","sessionId":"one","uuid":"a",
            "thinkingDisplay":"updates",
            "message":{"content":[{"type":"thinking","thinking":"Reading"}]}});
        // Start from the beginning of the transcript, as after an earlier hook.
        summaries(&log, &transcript).unwrap();
        fs::write(&transcript, format!("{update}\n")).unwrap();
        hook("PermissionRequest").unwrap();
        assert!(fs::read(&log).unwrap().ends_with(journal::ERROR));
    }

    #[test]
    fn compaction_does_not_restart_the_turn() {
        let event = |name: &str, source: &str| {
            let input = json!({"session_id":"one","hook_event_name":name,"source":source});
            project(serde_json::from_value(input).unwrap()).unwrap()
        };
        for source in ["startup", "resume"] {
            assert_eq!(event("SessionStart", source).unwrap()["event"], "ready");
        }
        let compacted = event("SessionStart", "compact").unwrap();
        assert_eq!(compacted["event"], "message");
        assert_eq!(compacted["delta"], "Context compacted");
        // A session from before an update still has this hook.
        assert_eq!(event("PostCompact", ""), None);
        // /compact would print our command.
        let config = settings(Path::new("/opt/helper"), Path::new("/run/events"), false).unwrap();
        assert!(config["hooks"]["PostCompact"].is_null());
    }

    #[test]
    fn lost_claude_batches_and_stale_approvals_do_not_stop_rolling() {
        // Lose a middle batch or the final one, then leave an approval open.
        for last in [2, 0] {
            let file = tempfile::NamedTempFile::new().unwrap();
            // Rust 1.94 and 1.95 miscompile this loop if it fills an empty object.
            let hook = |name: &str, mut fields: Value| {
                fields["hook_event_name"] = name.into();
                record(file.path(), fields.to_string().as_bytes()).unwrap();
            };
            let batch = |id: &str, index: u64, text: &str, done: bool| {
                hook(
                    "MessageDisplay",
                    json!({"session_id":"one","message_id":id,"index":index,"delta":text,"final":done}),
                );
            };
            hook("UserPromptSubmit", json!({"session_id":"one"}));
            batch("lost", 0, "start", false);
            if last == 2 {
                batch("lost", 2, "end", true);
            }
            hook(
                "PermissionRequest",
                json!({"session_id":"one","tool_name":"Bash"}),
            );
            let mut checkpoints = std::collections::HashSet::new();
            for n in 0..60 {
                hook("UserPromptSubmit", json!({"session_id":"one"}));
                hook("PreToolUse", json!({"session_id":"one","tool_name":"Read"}));
                batch(&n.to_string(), 0, &"a".repeat(128 * 1024), true);
                hook(
                    "PostToolUse",
                    json!({"session_id":"one","tool_name":"Read"}),
                );
                hook("Stop", json!({"session_id":"one"}));
                if n > 1 {
                    // A closed message neither fails nor blocks the journal.
                    batch("lost", 1, "late", false);
                }
                assert!(file.as_file().metadata().unwrap().len() < 3 * 1024 * 1024);
                let mut first = String::new();
                let mut log = BufReader::new(File::open(file.path()).unwrap());
                log.read_line(&mut first).unwrap();
                let first: Value = serde_json::from_str(&first).unwrap();
                if first["event"] == "checkpoint" {
                    assert_eq!(first["closed"], json!(["lost"]));
                    checkpoints.insert(first["base"].to_string());
                }
            }
            assert!(checkpoints.len() > 2);
        }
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
    fn half_a_character_does_not_end_the_feed() {
        let log = tempfile::NamedTempFile::new().unwrap();
        let text = r"\ud83d a \ude00 \ud83d\ude00 \\ud83d \ud83d\ud83d\ude00 \ud83d";
        let hook = format!(
            r#"{{"session_id":"one","hook_event_name":"MessageDisplay","message_id":"m",
            "index":0,"delta":"{text}","final":true,"last_assistant_message":"\udc00"}}"#
        );
        record(log.path(), hook.as_bytes()).unwrap();
        let row: Value = serde_json::from_slice(&fs::read(log.path()).unwrap()).unwrap();
        assert_eq!(
            row["delta"],
            "\u{fffd} a \u{fffd} 😀 \\ud83d \u{fffd}😀 \u{fffd}"
        );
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
        batch(3, "middle");
        stop();
        submit();
        let data = fs::read_to_string(file.path()).unwrap();
        let mut lines = data
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap());
        let checkpoint = lines.next().unwrap();
        assert_eq!(checkpoint["event"], "checkpoint");
        assert_eq!(checkpoint["prompts"], 2);
        assert!(checkpoint["closed"].is_null());
        assert_eq!(lines.next().unwrap()["event"], "submitted");
        assert!(lines.next().is_none());
    }

    #[test]
    fn a_journal_rolls_after_the_conversation_changed() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let write = |id: &str, name: &str, mut hook: Value| {
            hook["session_id"] = id.into();
            hook["hook_event_name"] = name.into();
            record(file.path(), hook.to_string().as_bytes()).unwrap();
        };
        let read = || fs::read_to_string(file.path()).unwrap();
        let reply = |id: &str, message: &str| {
            let text = "a".repeat(256 * 1024);
            let hook = json!({"message_id":message,"index":0,"delta":text,"final":true});
            write(id, "MessageDisplay", hook);
        };
        write("one", "SessionStart", json!({"source":"startup"}));
        for n in 0..5 {
            write("one", "UserPromptSubmit", json!({}));
            reply("one", &format!("one{n}"));
        }
        let open = json!({"message_id":"open","index":0,"delta":"","final":false});
        write("one", "MessageDisplay", open);
        write("two", "SessionStart", json!({"source":"resume"}));
        let copy = json!({"event":"ready","session_id":"copy","copy":true});
        let mut log = Journal::open(file.path()).unwrap();
        log.append(&copy, Kind::Record).unwrap();
        for n in 0..40 {
            write("two", "UserPromptSubmit", json!({}));
            reply("two", &format!("two{n}"));
            // Hooks of the conversation before can still finish.
            reply("one", &format!("late{n}"));
            write("one", "UserPromptSubmit", json!({}));
            assert!(read().len() < 4 * 1024 * 1024, "{n}");
        }
        let text = read();
        let mut lines = text.lines();
        let header: Value = serde_json::from_str(lines.next().unwrap()).unwrap();
        assert_eq!(header["event"], "checkpoint");
        assert_eq!(header["left"], json!(["one"]));
        assert_eq!(header["closed"], json!(["open"]));
        // A Chat that opens now must still learn of the copy.
        assert_eq!(
            serde_json::from_str::<Value>(lines.next().unwrap()).unwrap(),
            copy
        );
        assert_eq!(text.matches(r#""copy":true"#).count(), 1);
        let first: Value = serde_json::from_str(lines.next().unwrap()).unwrap();
        assert_eq!(first, json!({"event":"submitted","session_id":"two"}));
        let first = first.to_string();
        let kept = lines.filter(|line| *line == first).count() + 1;
        assert_eq!(header["prompts"].as_u64().unwrap() as usize + kept, 45);
        // A second program does not follow from this conversation.
        write("three", "SessionStart", json!({"source":"startup"}));
        for n in 40..50 {
            reply("two", &format!("two{n}"));
        }
        write("two", "UserPromptSubmit", json!({}));
        assert!(read().as_bytes().ends_with(journal::ERROR));
    }

    #[test]
    fn progress_updates_from_before_a_change_stay_out() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("events.jsonl");
        File::create(&log).unwrap();
        let row = |id: &str| {
            let block = json!({"type":"thinking","thinking":id});
            json!({"type":"assistant","sessionId":"two","uuid":id,
                "thinkingDisplay":"updates","message":{"content":[block]}})
        };
        let hook = |id: &str, name: &str, source: &str| {
            let event = json!({"session_id":id,"hook_event_name":name,"source":source,
                "tool_name":"Bash","transcript_path":dir.path().join(id)});
            record(&log, event.to_string().as_bytes()).unwrap();
        };
        File::create(dir.path().join("one")).unwrap();
        fs::write(dir.path().join("two"), format!("{}\n", row("earlier"))).unwrap();
        hook("one", "SessionStart", "startup");
        hook("two", "SessionStart", "resume");
        let mut file = File::options()
            .append(true)
            .open(dir.path().join("two"))
            .unwrap();
        writeln!(file, "{}", row("later")).unwrap();
        hook("two", "PreToolUse", "");
        let text = fs::read_to_string(&log).unwrap();
        assert!(text.contains("summary-later") && !text.contains("earlier"));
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
