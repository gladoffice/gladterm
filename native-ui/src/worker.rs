//! One thread per enabled Reader. Only external plugins use IPC.
#[path = "../../shared/acp.rs"]
pub mod acp;
#[path = "agent.rs"]
mod agent;
#[path = "worker/hooks.rs"]
mod hooks;
#[path = "lens.rs"]
mod lens;
#[path = "lua.rs"]
pub(crate) mod lua;
#[path = "worker/profile.rs"]
pub mod profile;
#[path = "worker/rich/mod.rs"]
pub mod rich;

use crate::rules;
pub use agent::{Conversation, Live};
use async_channel::Receiver;
pub use gladterm_plugin::{Block, DraftAction, Reply, Request, Screen};
use gladterm_plugin::{Control, Field, SectionKind};
pub use lua::{AdapterInput, Prompt, SlashCommand, Template};
use std::{
    io::{self, Read, Write},
    net::Shutdown,
    os::{
        fd::{AsRawFd, OwnedFd},
        unix::{net::UnixStream, process::CommandExt},
    },
    path::Path,
    process::{self, Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
const LIMIT: usize = 1024 * 1024;
const MAX_ACTIONS: usize = 3;
const MAX_FACTS: usize = 6;
const MAX_BLOCKS: usize = 200;
const MAX_FIELDS: usize = 6;
const MAX_CHOICES: usize = 6;

fn decode(bytes: &[u8]) -> Response {
    let (error, result): (Option<String>, Option<Reply>) =
        serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if let Some(error) = error {
        return Err(error);
    }
    result.ok_or_else(|| "Empty plugin result".to_owned())
}

pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

pub(crate) fn caption(text: &str, max: usize) -> bool {
    !text.trim().is_empty()
        && text.chars().count() <= max
        && !text.chars().any(|c| {
            c.is_control() || matches!(c,'\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

fn valid_action(action: &DraftAction) -> bool {
    valid_id(&action.id) && valid_label(&action.label)
}

fn valid_label(label: &str) -> bool {
    !label.is_empty()
        && label.trim() == label
        && label.chars().count() <= 18
        && label
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
}

fn validate_fields(fields: &[Field]) -> Result<(), String> {
    if fields.len() > MAX_FIELDS {
        return Err("Use at most six fields per action".into());
    }
    for (i, field) in fields.iter().enumerate() {
        if !valid_id(&field.id)
            || !caption(&field.label, 24)
            || fields[..i]
                .iter()
                .any(|f| f.id == field.id || f.label == field.label)
        {
            return Err("Give form fields distinct IDs and short, distinct labels".into());
        }
        match &field.control {
            Control::Choice { options }
                if !(2..=MAX_CHOICES).contains(&options.len())
                    || options
                        .iter()
                        .enumerate()
                        .any(|(i, s)| !caption(s, 24) || options[..i].contains(s)) =>
            {
                return Err("Use two to six different short choices".into());
            }
            Control::Text { placeholder }
                if !placeholder.is_empty() && !caption(placeholder, 100) =>
            {
                return Err("Use a single-line text hint of at most 100 characters".into());
            }
            _ => {}
        }
    }
    Ok(())
}

fn validate_layout(screen: &Screen) -> Result<(), String> {
    if let Some(editor) = &screen.composer
        && (!(1..=8).contains(&editor.rows)
            || !caption(&editor.label, 32)
            || !caption(&editor.placeholder, 120))
    {
        return Err("Use 1–8 editor rows, a short label and a single-line placeholder".into());
    }
    if screen.sections.is_empty() {
        return Ok(());
    }
    let mut end = 0;
    let mut ids = std::collections::HashSet::new();
    for section in &screen.sections {
        if section.start < end
            || section.count == 0
            || section.count > screen.blocks.len().saturating_sub(section.start)
        {
            return Err("Use ordered, non-overlapping sections inside the document".into());
        }
        if !valid_id(&section.id) || !ids.insert(&section.id) || !caption(&section.title, 120) {
            return Err("Give every section a unique ID and a short title".into());
        }
        if matches!(
            section.kind,
            SectionKind::Activity {
                progress: Some(101..),
                ..
            }
        ) {
            return Err("Set progress to an integer from 0 to 100 or omit it".into());
        }
        if section.facts.len() > MAX_FACTS {
            return Err("Use at most six facts on a card".into());
        }
        for (i, fact) in section.facts.iter().enumerate() {
            if !caption(&fact.label, 24)
                || !caption(&fact.value, 160)
                || section.facts[..i].iter().any(|f| f.label == fact.label)
            {
                return Err("Use distinct fact labels up to 24 characters and single-line values up to 160 characters".into());
            }
        }
        if section.actions.len() > MAX_ACTIONS {
            return Err("Use at most three actions on a card".into());
        }
        for (i, action) in section.actions.iter().enumerate() {
            validate_fields(&action.fields)?;
            let action = &action.button;
            if section.actions[..i]
                .iter()
                .any(|a| a.button.id == action.id || a.button.label == action.label)
            {
                return Err("Use distinct action IDs and button names on each card".into());
            }
            let reserved: &[&str] = match section.kind {
                SectionKind::Code => &["Copy", "Quote"],
                SectionKind::Card | SectionKind::Activity { .. } => {
                    &["Copy", "Quote", "Source", "Preview"]
                }
                SectionKind::Diff => &["Copy", "Quote", "Changes only", "Show context"],
            };
            if !valid_action(action)
                || reserved
                    .iter()
                    .any(|label| action.label.eq_ignore_ascii_case(label))
            {
                return Err(format!(
                    "Use a short action name distinct from these controls: {}",
                    reserved.join(", ")
                ));
            }
        }
        end = section.start + section.count;
    }
    Ok(())
}

fn validate(screen: bool, result: &Reply) -> Result<(), String> {
    match (screen, result) {
        (true, Reply::Screen(document)) => {
            let Screen {
                blocks, actions, ..
            } = document;
            if blocks.len() > MAX_BLOCKS {
                return Err("Plugin returned more than 200 paragraphs".into());
            }
            validate_layout(document)?;
            if actions.len() > MAX_ACTIONS {
                return Err("Return at most three local draft actions".into());
            }
            for (i, action) in actions.iter().enumerate() {
                if !valid_action(action)
                    || actions[..i]
                        .iter()
                        .any(|a| a.id == action.id || a.label == action.label)
                {
                    return Err("Use unique action IDs and short, distinct button names".into());
                }
            }
            let mut size = document
                .sections
                .iter()
                .flat_map(|s| &s.facts)
                .map(|f| f.label.chars().count() + f.value.chars().count())
                .sum::<usize>();
            let mut buttons = 0;
            for block in blocks {
                let n = block.text.chars().count();
                size += n;
                if size > 65536
                    || block.text.contains(['\0', '\r', '\n', '\u{2029}'])
                    || !rules::valid_style(&block.style)
                {
                    return Err("Invalid plugin paragraph, style or document size".into());
                }
                if block.links.is_empty() {
                    continue;
                }
                let edges = rules::boundaries(&block.text);
                let split = |i| edges.binary_search_by_key(&i, |p| p.1).is_err();
                let mut pos = 0;
                for link in &block.links {
                    let (start, end) = link.bounds();
                    if let Some(action) = link.action() {
                        validate_fields(&action.fields)?;
                        if !valid_action(&action.button)
                            || action.button.label.eq_ignore_ascii_case("copy")
                        {
                            return Err("Give the inline action a valid ID and a short label other than Copy".into());
                        }
                    }
                    buttons += 1;
                    if start < pos
                        || start >= end
                        || end > n
                        || buttons > 64
                        || split(start)
                        || split(end)
                    {
                        return Err("Use up to 64 ordered, non-overlapping inline ranges on grapheme boundaries".into());
                    }
                    pos = end;
                }
            }
        }
        (false, Reply::Draft { text }) if !text.contains('\0') && text.len() <= 65536 => {}
        _ => return Err("Invalid plugin result for this request".into()),
    }
    Ok(())
}

struct ChildGroup(Child);
impl Drop for ChildGroup {
    fn drop(&mut self) {
        // SAFETY: process_group(0) below creates a private group. The leader
        // has not been reaped, so its PID cannot have been reused.
        unsafe {
            libc::kill(-(self.0.id() as i32), libc::SIGKILL);
        }
        let _ = self.0.wait();
    }
}

fn python(plugin: &str, peer: UnixStream) -> io::Result<ChildGroup> {
    let fd = peer.as_raw_fd();
    let installed = std::env::current_exe()?
        .with_file_name("ui")
        .join("worker.py");
    let script = if installed.is_file() {
        installed
    } else {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/worker.py")
    };
    let mut cmd = Command::new("/usr/bin/python3");
    cmd.args(["-I", "-B"])
        .arg(script)
        .arg(plugin)
        .arg(fd.to_string())
        .arg(process::id().to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    // SAFETY: fcntl is async-signal-safe. Inherit just the worker socket,
    // in this child only, without exposing it to concurrent spawns.
    unsafe {
        cmd.pre_exec(move || {
            if libc::fcntl(fd, libc::F_SETFD, 0) == -1 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Ok(ChildGroup(cmd.spawn()?))
}

// A trusted standalone program reads requests from stdin and writes replies
// to stdout. Use the same cancellation, validation and timeout as Python.
fn executable(path: &str, peer: UnixStream) -> io::Result<ChildGroup> {
    let mut cmd = Command::new(path);
    cmd.stdin(OwnedFd::from(peer.try_clone()?))
        .stdout(OwnedFd::from(peer))
        .stderr(Stdio::null())
        .process_group(0);
    #[cfg(target_os = "linux")]
    {
        let parent = process::id();
        // SAFETY: the child performs only the Linux prctl and getppid syscalls
        // before exec. Detect a parent exit that raced installation.
        unsafe {
            cmd.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) < 0 {
                    return Err(io::Error::last_os_error());
                }
                if libc::getppid() as u32 != parent {
                    return Err(io::Error::from_raw_os_error(libc::ESRCH));
                }
                Ok(())
            });
        }
    }
    Ok(ChildGroup(cmd.spawn()?))
}

enum Job {
    Project(Request),
    Prompt(String, async_channel::Sender<Result<String, String>>),
}

#[derive(Clone, Debug)]
pub struct PromptFilter(mpsc::SyncSender<Job>);

impl PromptFilter {
    pub fn check(&self, text: String) -> Result<Receiver<Result<String, String>>, &'static str> {
        let (reply, result) = async_channel::bounded(1);
        self.0
            .try_send(Job::Prompt(text, reply))
            .map_err(|_| "Chat busy. Check the latest message and try again.")?;
        Ok(result)
    }
}

pub struct Worker {
    send: mpsc::SyncSender<Job>,
    socket: Option<UnixStream>,
    stopped: Arc<AtomicBool>,
}

type Response = Result<Reply, String>;

// Private to the native client. Plugin replies cannot supply input bindings.
#[derive(Debug)]
pub struct Update {
    pub profile: Option<profile::Profile>,
    pub conversation: Option<Conversation>,
    pub live: Option<Live>,
    pub hooked: bool,
    pub reply: Reply,
    pub input: Option<Box<AdapterInput>>,
    pub lines: Vec<rich::Line>,
}

type Updates = Receiver<Result<Update, String>>;

impl Worker {
    pub fn start(plugin: &str, paths: Vec<String>) -> io::Result<(Self, Updates)> {
        let native = profile::Harness::lookup(plugin);
        let live = profile::acp_name(plugin).is_some();
        let builtin = plugin == "builtin" || native.is_some() || live;
        let external = match plugin {
            _ if builtin => None,
            p if p.ends_with(".lua") => None,
            p if p.ends_with(".py") || Path::new(p).is_absolute() => Some(UnixStream::pair()?),
            _ => {
                return Err(io::Error::other(
                    "Choose a Lua or Python script, or an absolute executable path",
                ));
            }
        };
        let socket = external
            .as_ref()
            .map(|(channel, _)| channel.try_clone())
            .transpose()?;
        let stopped = Arc::new(AtomicBool::new(false));
        let cancelled = stopped.clone();
        let plugin = plugin.to_owned();
        // One projection and one explicit prompt can be queued. Do not retain a
        // sender in the worker itself: closing a tab must end the request loop.
        let (send, requests) = mpsc::sync_channel(2);
        let (results, rx) = async_channel::bounded(1);
        thread::Builder::new()
            .name("gladterm-plugin".into())
            .spawn(move || {
                let run = || -> Result<(), String> {
                    // Start parsing only after the first queued request. A
                    // syntax error must reach the caller as the actual error,
                    // not as a race with a disconnected request channel.
                    let mut requests = requests.into_iter().peekable();
                    if requests.peek().is_none() {
                        return Ok(());
                    }
                    let rules = rules::load(&paths)?;
                    // Spawn on this thread only. Opening the picker or entering
                    // an invalid ruleset must never execute a program.
                    if cancelled.load(Ordering::Relaxed) {
                        return Ok(());
                    }
                    let mut external = if let Some((channel, peer)) = external {
                        let child = if plugin.ends_with(".py") {
                            python(&plugin, peer)
                        } else {
                            executable(&plugin, peer)
                        }
                        .map_err(|e| {
                            format!(
                                "Check {plugin} or choose another plugin with Ctrl Shift P. {e}"
                            )
                        })?;
                        Some((channel, child))
                    } else {
                        None
                    };
                    let mut adapter = if plugin.ends_with(".chat.lua") {
                        Some(
                            lua::ChatAdapter::load(&plugin, cancelled.clone())
                                .map_err(|e| e.to_string())?,
                        )
                    } else {
                        None
                    };
                    let (script, mut input) = if adapter.is_none() && plugin.ends_with(".lua") {
                        let (script, input) = lua::Plugin::load(&plugin, cancelled.clone())
                            .map_err(|e| e.to_string())?;
                        (Some(script), input)
                    } else {
                        (None, None)
                    };
                    let mut agent = agent::Reader::default();
                    let mut painter = rich::Painter::default();
                    if live { agent.live = Some(Live::default()); }
                    if let Some(h) = native {
                        agent.expect(h.into());
                    }
                    for (index, job) in requests.enumerate() {
                        if cancelled.load(Ordering::Relaxed) {
                            break;
                        }
                        let request = match job {
                            Job::Prompt(text, reply) => {
                                let result = agent.hooks.as_ref().unwrap().apply(
                                    text,
                                    "before_prompt_send",
                                    true,
                                    false,
                                );
                                let _ = reply.try_send(result);
                                continue;
                            }
                            Job::Project(request) => request,
                        };
                        let screen = !matches!(&request, Request::Draft { .. });
                        agent.chat = matches!(&request, Request::Events { .. })
                            && (live || native.is_some() || adapter.is_some());
                        if agent.chat && index == 0 {
                            let name = Path::new(&plugin)
                                .file_name()
                                .and_then(|n| n.to_str())
                                .and_then(|s| s.strip_suffix(".chat.lua"))
                                .unwrap_or_else(|| profile::acp_name(&plugin).unwrap_or(&plugin));
                            if adapter.is_some() && profile::Harness::lookup(name).is_some() {
                                return Err(format!("The hook name {name} is reserved. Rename this .chat.lua adapter."));
                            }
                            agent.hooks = hooks::Chain::load(name, cancelled.clone())
                                .map_err(|e| format!("{e:#}"))?;
                        }
                        agent.initial = matches!(&request, Request::Events { initial: true, .. });
                        let mut reply = if let Some((channel, _)) = &mut external {
                            exchange(channel, &request, if index == 0 { 1000 } else { 350 })?
                        } else if let Some(adapter) = &mut adapter {
                            adapter.project(request, &mut agent)?
                        } else if let Some(script) = &script {
                            script.project(request).map_err(|e| e.to_string())?
                        } else {
                            lens::project(request, &mut agent)?
                        };
                        if let Reply::Screen(ref mut doc) = reply
                            && !agent.chat
                            && native.is_some()
                        {
                            lens::prompt(&plugin, doc);
                        }
                        validate(screen, &reply)?;
                        let lines = if let Reply::Screen(doc) = &mut reply {
                            rules::apply(&rules, &mut doc.blocks, &mut doc.readonly)?;
                            if agent.chat {
                                painter.chat(doc)
                            } else {
                                painter.render(doc, builtin)
                            }
                        } else {
                            Vec::new()
                        };
                        let update = Update {
                            profile: adapter.as_mut().and_then(|a| a.profile.take()),
                            conversation: agent.chat.then_some(agent.conversation),
                            live: agent.live.clone(),
                            hooked: agent.hooks.is_some(),
                            reply,
                            input: input.take(),
                            lines,
                        };
                        if results.send_blocking(Ok(update)).is_err() {
                            break;
                        }
                    }
                    Ok(())
                };
                if let Err(message) = run() {
                    let _ = results.send_blocking(Err(message));
                }
            })?;
        Ok((
            Self {
                send,
                socket,
                stopped,
            },
            rx,
        ))
    }
    pub fn prompt_filter(&self) -> PromptFilter {
        PromptFilter(self.send.clone())
    }
    pub fn enqueue(&self, request: Request) -> Result<(), String> {
        self.send
            .try_send(Job::Project(request))
            .map_err(|_| "Plugin busy or stopped. Reload with F5.".into())
    }
    pub fn screen(&self, lines: Vec<String>) -> Result<(), String> {
        self.enqueue(Request::Screen { lines })
    }
    pub fn draft(&self, text: String, action: Option<String>) -> Result<(), String> {
        self.enqueue(Request::Draft {
            text,
            action,
            fields: Default::default(),
        })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Wake a blocked read immediately on F5/F6, including a hung handle().
        self.stopped.store(true, Ordering::Relaxed);
        if let Some(socket) = &self.socket {
            let _ = socket.shutdown(Shutdown::Both);
        }
    }
}

fn exchange(stream: &mut UnixStream, request: &Request, ms: u64) -> Response {
    let end = Instant::now() + Duration::from_millis(ms);
    let remaining = || {
        end.checked_duration_since(Instant::now())
            .filter(|t| !t.is_zero())
            .ok_or(io::ErrorKind::TimedOut)
    };
    let mut run = || -> io::Result<Vec<u8>> {
        let mut message = serde_json::to_vec(request)?;
        message.push(b'\n');
        if message.len() > LIMIT {
            return Err(io::Error::other("Plugin request exceeds 1 MiB"));
        }
        let mut data = &message[..];
        while !data.is_empty() {
            stream.set_write_timeout(Some(remaining()?))?;
            let n = stream.write(data)?;
            if n == 0 {
                return Err(io::Error::other("Plugin disconnected"));
            }
            data = &data[n..];
        }
        message.clear();
        let mut buf = [0; 16384];
        while message.len() < LIMIT {
            stream.set_read_timeout(Some(remaining()?))?;
            let n = stream.read(&mut buf)?;
            if n == 0 {
                return Err(io::Error::other("Plugin exited without replying"));
            }
            message.extend_from_slice(&buf[..n]);
            if message.ends_with(b"\n") && message.len() <= LIMIT {
                return Ok(message);
            }
        }
        Err(io::Error::other("Plugin reply exceeds 1 MiB"))
    };
    let bytes = run().map_err(|e| match e.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => {
            format!("Plugin timed out after {ms} ms")
        }
        _ => e.to_string(),
    })?;
    decode(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};
    const PYTHON: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../plugins/lens.py");

    #[test]
    fn reject_invalid_ranges_duplicate_ids_and_misleading_captions() {
        use gladterm_plugin::{Section, SectionKind};
        let group = |id: &str, start, count| Section {
            id: id.into(),
            title: "Output".into(),
            kind: SectionKind::Code,
            facts: vec![],
            actions: vec![],
            start,
            count,
        };
        let mut doc = Screen {
            blocks: vec![
                Block {
                    text: "ok".into(),
                    style: "body".into(),
                    links: vec![]
                };
                2
            ],
            sections: vec![group("a", 0, 1), group("b", 1, 1)],
            ..Screen::default()
        };
        assert!(validate_layout(&doc).is_ok());
        for invalid in [
            group("a", 1, 1),
            group("b", 0, 1),
            group("b", 1, 0),
            group("b", usize::MAX, 1),
            group("b", 1, usize::MAX),
        ] {
            doc.sections[1] = invalid;
            assert!(validate_layout(&doc).is_err());
        }
        doc.sections[1] = group("b", 1, 1);
        for (kind, label) in [
            (SectionKind::Card, "source"),
            (SectionKind::Card, "PREVIEW"),
            (SectionKind::Diff, "Changes only"),
            (SectionKind::Diff, "Show context"),
        ] {
            doc.sections[1].kind = kind;
            doc.sections[1].actions = vec![gladterm_plugin::SectionAction {
                button: DraftAction {
                    id: "local".into(),
                    label: label.into(),
                },
                fields: vec![],
            }];
            assert!(validate_layout(&doc).is_err());
        }
        for (label, valid) in [
            ("Copy", false),
            ("quote", false),
            ("Read\n", false),
            ("提取网址", true),
        ] {
            doc.sections[1].actions = vec![gladterm_plugin::SectionAction {
                button: DraftAction {
                    id: "urls".into(),
                    label: label.into(),
                },
                fields: vec![],
            }];
            assert_eq!(validate_layout(&doc).is_ok(), valid);
        }
        doc.sections[1].title = "bold\u{202e}abc".into();
        assert!(validate_layout(&doc).is_err());
    }

    #[test]
    fn editor_height_and_caption_are_checked_without_sections() {
        let mut doc = Screen::default();
        for (rows, label, valid) in [
            (0, "Edit", false),
            (1, "编写", true),
            (8, "Edit", true),
            (9, "Edit", false),
            (4, "A\nB", false),
        ] {
            doc.composer = Some(gladterm_plugin::Composer {
                label: label.into(),
                placeholder: "Type".into(),
                rows,
                monospace: false,
                side: true,
            });
            assert_eq!(validate_layout(&doc).is_ok(), valid);
        }
    }

    #[test]
    fn only_distinct_named_actions_reach_the_draft() {
        let screen = |items: &[(&str, &str)]| {
            Reply::Screen(Screen {
                actions: items
                    .iter()
                    .map(|(id, label)| DraftAction {
                        id: id.to_string(),
                        label: label.to_string(),
                    })
                    .collect(),
                ..Screen::default()
            })
        };
        let review = ("review", "审查");
        assert!(validate(true, &screen(&[review, ("fix", "Suggest fixes")])).is_ok());
        for invalid in [
            ("review", "Other"),
            ("other", "审查"),
            ("", "Read"),
            ("bad name", "Read"),
            ("other", "Read\n"),
            ("other", "\u{202e}Read"),
        ] {
            assert!(validate(true, &screen(&[review, invalid])).is_err());
        }
        assert!(validate(true, &screen(&[review, ("a", "A"), ("b", "B"), ("c", "C")])).is_err());
    }

    #[test]
    fn copy_ranges_count_scalars_and_cannot_overlap() {
        for (pairs, accepted) in [
            ("[[1,3]]", true),
            ("[[0,4]]", false),
            ("[[0,2],[1,3]]", false),
        ] {
            let json = format!(
                r#"[null,{{"blocks":[{{"style":"body","text":"中👍e","links":{pairs}}}],"readonly":false}}]"#
            );
            assert_eq!(
                validate(true, &decode(json.as_bytes()).unwrap()).is_ok(),
                accepted
            );
        }
    }

    #[test]
    fn inline_actions_share_grapheme_and_field_validation_with_the_host() {
        use serde_json::json;
        let action = json!({"start":1,"stop":4,"id":"ask","label":"Ask","copy":true});
        let check = |links| {
            let frame = json!([null,{"readonly":false,"blocks":[{"style":"body","text":"前👩‍💻X","links":links}]}]);
            validate(true, &decode(&serde_json::to_vec(&frame).unwrap()).unwrap()).is_ok()
        };
        assert!(check(json!([action, [4, 5]])));
        assert!(!check(json!([action, [1, 4]])));
        for (key, value) in [
            ("stop", json!(2)),
            ("label", json!("Copy")),
            (
                "fields",
                json!([{"id":"q","label":"Question","kind":"choice","options":[]}]),
            ),
        ] {
            let mut invalid = action.clone();
            invalid[key] = value;
            assert!(!check(json!([invalid])));
        }
    }

    #[test]
    fn copy_does_not_split_a_grapheme_after_the_renderer() {
        let json =
            r#"[null,{"blocks":[{"style":"body","text":"é","links":[[0,1]]}],"readonly":false}]"#;
        assert!(validate(true, &decode(json.as_bytes()).unwrap()).is_err());
    }

    #[test]
    fn lens_reads_the_screen_and_transforms_the_local_draft() {
        for plugin in [
            "builtin",
            concat!(env!("CARGO_MANIFEST_DIR"), "/../plugins/lens.lua"),
            PYTHON,
        ] {
            let (worker, rx) = Worker::start(plugin, vec![]).unwrap();
            worker
                .screen(vec!["中 https://example.org".into()])
                .unwrap();
            let Reply::Screen(Screen { blocks, .. }) = rx.recv_blocking().unwrap().unwrap().reply
            else {
                panic!()
            };
            assert_eq!(blocks[0].links, [gladterm_plugin::Link::Copy(2, 21)]);
            worker.draft("/upper coding".into(), None).unwrap();
            assert_eq!(
                rx.recv_blocking().unwrap().unwrap().reply,
                Reply::Draft {
                    text: "CODING".into()
                }
            );
        }
    }

    #[test]
    fn native_projection_matches_python_for_links_theme_and_text() {
        let project = |name| {
            let (worker, rx) = Worker::start(name, vec![]).unwrap();
            let mut replies = vec![];
            for lines in [
                vec![
                    " # title",
                    "## label",
                    "# 🙂 https://a.b/中. http://x.y! 'https://x.y'",
                    "http protocol http://x foohttps://example.org.,<https://另一个> https://",
                    "$ input",
                    "- old",
                    "+ new",
                    ">>> code",
                    " ",
                    "body",
                ],
                vec![
                    "Welcome to Claude Code",
                    "Choose the text style",
                    "❯ Dark mode",
                    "Light mode",
                    "1 + code",
                    "2 - removed",
                ],
                vec![
                    "Welcome to Claude Code",
                    "Choose the text style",
                    "still plain",
                ],
            ] {
                worker
                    .screen(lines.into_iter().map(str::to_owned).collect())
                    .unwrap();
                replies.push(rx.recv_blocking().unwrap().unwrap().reply);
            }
            worker.draft("/upper straße 你好".into(), None).unwrap();
            replies.push(rx.recv_blocking().unwrap().unwrap().reply);
            replies
        };
        assert_eq!(project("builtin"), project(PYTHON));
    }

    fn filename(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("target/{name}-{}.lua", process::id()))
    }

    #[test]
    fn lua_form_uses_typed_values_only_on_submission_and_returns_a_local_edit() {
        use gladterm_plugin::FieldValue;
        let file = tempfile::Builder::new().suffix(".lua").tempfile().unwrap();
        fs::write(
            file.path(),
            r#"
          function handle(e)
            if e.kind == "screen" then
              assert(e.fields==nil and e.text==nil)
              return { readonly=false,blocks={{text=e.lines[1],style="code"}},
                sections={{id="one",title="Review",start=0,count=1,kind="card",
                  facts={{label="Result",value="通过",wide=true}},
                  actions={{id="quote_plain",label="Plain"},{id="ask",label="Ask",fields={
                    {id="mode",label="Mode",kind="choice",options={"Long","Short"}},
                    {id="tests",label="Tests",kind="toggle",checked=true},
                    {id="notes",label="Notes",kind="text"}
                  }}}}}}
            end
            assert(e.kind=="draft" and e.action=="ask" and e.fields.tests==false)
            return {text=e.fields.mode.." "..e.fields.notes.." "..e.text}
          end
        "#,
        )
        .unwrap();
        let (worker, rx) = Worker::start(file.path().to_str().unwrap(), vec![]).unwrap();
        worker.screen(vec!["source".into()]).unwrap();
        let first = rx.recv_blocking().unwrap().unwrap().reply;
        let json = serde_json::to_value(&first).unwrap();
        assert_eq!(
            json["sections"][0]["actions"][1]["fields"][0]["options"][1],
            "Short"
        );
        assert_eq!(json["sections"][0]["facts"][0]["value"], "通过");
        assert_eq!(json["sections"][0]["facts"][0]["wide"], true);
        assert_eq!(serde_json::from_value::<Reply>(json).unwrap(), first);
        worker
            .enqueue(Request::Draft {
                text: "source".into(),
                action: Some("ask".into()),
                fields: [
                    ("mode".into(), FieldValue::Text("Short".into())),
                    ("tests".into(), FieldValue::Checked(false)),
                    ("notes".into(), FieldValue::Text("中文".into())),
                ]
                .into(),
            })
            .unwrap();
        assert_eq!(
            rx.recv_blocking().unwrap().unwrap().reply,
            Reply::Draft {
                text: "Short 中文 source".into()
            }
        );
    }

    #[test]
    fn card_rejects_duplicate_buttons_and_invalid_summary_values() {
        let decode_card = |facts: serde_json::Value, actions: serde_json::Value| {
            let reply = serde_json::from_value(serde_json::json!({
                "readonly":false, "blocks":[{"style":"body","text":"output"}],
                "sections":[{"id":"a","kind":"card","title":"Run","start":0,"count":1,
                    "facts":facts,"actions":actions}]
            }))
            .unwrap();
            validate(true, &reply)
        };
        use serde_json::json;
        let a = json!({"id":"first", "label":"Ask"});
        let b = json!({"id":"second","label":"Test"});
        let fact = json!({"label":"Status", "value":"成功"});
        assert!(decode_card(json!([fact]), json!([a, b])).is_ok());
        for other in [
            json!({"id":"second","label":"Ask"}),
            json!({"id":"first","label":"Test"}),
        ] {
            assert!(
                decode_card(json!([]), json!([a, other]))
                    .unwrap_err()
                    .contains("distinct")
            );
        }
        for facts in [
            json!([fact, fact]),
            json!([{"label":"Result","value":"x\ny"}]),
            json!([{"label":"Name","value":"界".repeat(161)}]),
            json!(vec![&fact; MAX_FACTS + 1]),
        ] {
            assert!(decode_card(facts, json!([])).unwrap_err().contains("fact"));
        }
        assert!(
            decode_card(json!([]), json!(vec![&a; MAX_ACTIONS + 1]))
                .unwrap_err()
                .contains("three")
        );
    }

    #[test]
    fn section_forms_reject_ambiguous_names_empty_choices_and_oversized_declarations() {
        let option = |options: &[&str]| Field {
            id: "mode".into(),
            label: "Mode".into(),
            control: Control::Choice {
                options: options.iter().map(|s| s.to_string()).collect(),
            },
        };
        let field = option(&["Long", "Short"]);
        assert!(validate_fields(std::slice::from_ref(&field)).is_ok());
        for choices in [
            &[][..],
            &["Only"],
            &["X", "X"],
            &["X", " "],
            &["X", "\u{202e}trick"],
        ] {
            assert!(validate_fields(&[option(choices)]).is_err());
        }
        let mut other = field.clone();
        other.label = "Other".into();
        assert!(validate_fields(&[field.clone(), other.clone()]).is_err());
        other.id = "notes".into();
        other.control = Control::Text {
            placeholder: "a".repeat(101),
        };
        assert!(validate_fields(&[other]).is_err());
        assert!(validate_fields(&vec![field; MAX_FIELDS + 1]).is_err());
    }

    #[test]
    fn activity_state_and_progress_match_between_lua_and_the_rust_sdk() {
        let file = tempfile::Builder::new().suffix(".lua").tempfile().unwrap();
        fs::write(
            file.path(),
            r#"
            function handle(e)
                return {readonly=true,blocks={{style="body", text="Compiling"}},
                    sections={{kind="activity",id="b",title="Build",state="running",
                    progress=e.records[1].percent,start=0,count=1}}}
            end
        "#,
        )
        .unwrap();
        let render = |percent: serde_json::Value| {
            let (worker, rx) = Worker::start(file.path().to_str().unwrap(), vec![]).unwrap();
            worker
                .enqueue(Request::Events {
                    initial: true,
                    records: vec![serde_json::json!({"percent":percent})],
                })
                .unwrap();
            rx.recv_blocking().unwrap().map(|u| u.reply)
        };
        let reply = render(60.into()).unwrap();
        let mut json = serde_json::to_value(&reply).unwrap();
        assert_eq!(
            json["sections"][0],
            serde_json::json!({
                "kind":"activity","id":"b","state":"running","progress":60,"title":"Build","start":0,"count":1
            })
        );
        assert_eq!(
            serde_json::from_value::<Reply>(json.clone()).unwrap(),
            reply
        );
        for value in [
            serde_json::json!(-1),
            serde_json::json!(33.5),
            serde_json::json!(101),
        ] {
            assert!(render(value).unwrap_err().contains("progress"));
        }
        json["sections"][0]["progress"] = 101.into();
        let invalid = serde_json::from_value::<Reply>(json.clone()).unwrap();
        assert!(validate(true, &invalid).unwrap_err().contains("progress"));
        json["sections"][0]["state"] = "invented".into();
        assert!(serde_json::from_value::<Reply>(json).is_err());
    }

    #[test]
    fn adapter_snapshots_bindings_before_reading_any_records() {
        let file = tempfile::Builder::new()
            .suffix(".adapter.lua")
            .tempfile()
            .unwrap();
        fs::write(
            file.path(),
            r#"
            input = {templates = {{label="Explain", text="why ${selection}"}},
                     follow_up = {{label="Explain", text="Why did this happen?"},
                                  {label="Next", text="What next?"}},
                     commands = {{name="pwd", text="pwd"}},
                     review = {program="bash", prompt="status$ "}}
            function handle(e)
                input.templates[1].text = e.records[1]
                input.follow_up[1].text = e.records[1]
                input.commands[1].text = e.records[1]
                input.review.prompt = "Allow? "
                return {readonly=false, blocks={}, input=input}
            end
        "#,
        )
        .unwrap();
        let (worker, rx) = Worker::start(file.path().to_str().unwrap(), vec![]).unwrap();
        for initial in [true, false] {
            worker
                .enqueue(Request::Events {
                    initial,
                    records: vec![serde_json::json!("from a log")],
                })
                .unwrap();
            let update = rx.recv_blocking().unwrap().unwrap();
            if initial {
                let config = update.input.unwrap();
                assert_eq!(&*config.templates[0].text, "why ${selection}");
                assert_eq!(&*config.follow_up[0].text, "Why did this happen?");
                assert_eq!(&*config.commands[0].text, "pwd");
                assert_eq!(config.review.unwrap().prompt, "status$ ");
            } else {
                assert!(update.input.is_none());
            }
        }
    }

    #[test]
    fn invalid_input_declarations_stop_the_adapter_with_a_diagnostic() {
        let file = tempfile::Builder::new()
            .suffix(".adapter.lua")
            .tempfile()
            .unwrap();
        for (fields, message) in [
            (
                "templates={{label='A',text='x'},{label='A',text='y'}}",
                "distinct",
            ),
            ("templates={{label='A',text='x\\27'}}", "printable"),
            (
                "templates={{label='A',text='${selection}${selection}'}}",
                "at most one",
            ),
            (
                "templates={{label='A',text=string.rep('x',8193)}}",
                "Shorten text",
            ),
            ("review={program='bash',prompt='  '}", "ASCII prompt"),
            ("review={program='codex',prompt='> '}", "dedicated"),
            ("review={program='claude',prompt='> '}", "dedicated"),
            ("commands={{name='/bad',text='x'}}", "without the slash"),
            (
                "commands={{name='a',text='x'},{name='a',text='y'}}",
                "unique names",
            ),
            ("commands={{name='a',text='x\\27'}}", "printable"),
            ("follow_up={{label='A',text='why'}}", "two to six"),
            (
                "follow_up={{label='A',text='1'},{label='A',text='2'}}",
                "distinct",
            ),
            (
                "follow_up={{label='A',text='why'},{label='B',text='${selection}'}}",
                "one-line question",
            ),
        ] {
            fs::write(
                file.path(),
                format!("input={{{fields}}}\nfunction handle() end"),
            )
            .unwrap();
            let result = lua::Plugin::load(file.path().to_str().unwrap(), Default::default());
            let error = result.err().unwrap().to_string();
            assert!(error.contains(message), "{error}");
        }
    }

    #[test]
    fn lua_stops_at_instruction_and_memory_limits_and_can_reload() {
        let path = filename("limits");
        for (src, error) in [
            ("this is not Lua", "syntax error"),
            ("while true do end", "execution limit"),
            ("function handle() while true do end end", "execution limit"),
            (
                "function handle() error('script failure') end",
                "script failure",
            ),
            (
                "function handle() return {text=string.rep('x', 16000000)} end",
                "memory",
            ),
            ("function handle() return {text='ok'} end", ""),
        ] {
            fs::write(&path, src).unwrap();
            let (worker, rx) = Worker::start(path.to_str().unwrap(), vec![]).unwrap();
            worker.draft("before".to_owned(), None).unwrap();
            let response = rx.recv_blocking().unwrap();
            if error.is_empty() {
                assert_eq!(
                    response.unwrap().reply,
                    Reply::Draft {
                        text: "ok".to_owned()
                    }
                );
            } else {
                let reason = response.unwrap_err();
                assert!(reason.contains(error), "{reason}");
                assert!(rx.recv_blocking().is_err());
            }
        }
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn lua_persistent_state_close_and_reopen_use_separate_vms() {
        let path = filename("reload");
        fs::write(&path, r#"
            assert(not (pcall or xpcall or coroutine or io or require or load or dofile or os or debug or setmetatable))
            local n = 0
            function handle(event)
                n = n + 1
                if event.text == "loop" then while true do end end
                return {text = tostring(n) .. event.text}
            end
        "#).unwrap();
        for _ in 0..2 {
            let (worker, rx) = Worker::start(path.to_str().unwrap(), vec![]).unwrap();
            for i in [1, 2] {
                worker.draft("字".to_owned(), None).unwrap();
                assert_eq!(
                    rx.recv_blocking().unwrap().unwrap().reply,
                    Reply::Draft {
                        text: format!("{i}字")
                    }
                );
            }
            worker.draft("loop".to_owned(), None).unwrap();
            drop(worker);
            while let Ok(response) = rx.recv_blocking() {
                assert!(response.is_err());
            }
        }
        fs::remove_file(path).unwrap();
    }
}
