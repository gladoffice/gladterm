//! One event processor per open Chat.
#[path = "../../shared/acp.rs"]
pub mod acp;
#[path = "agent.rs"]
mod agent;
#[path = "../../shared/opencode.rs"]
mod opencode;
pub(crate) use agent::{
    ANSWERS, MAX_TEXT, PLAN, Pictures, Wanted, calls, is_placeholder, not_sent, notice,
    prompt_text, summary, tasks, told,
};
#[path = "worker/hooks.rs"]
mod hooks;
#[path = "lua.rs"]
pub(crate) mod lua;
#[path = "worker/profile.rs"]
pub mod profile;
#[path = "worker/rich/mod.rs"]
pub mod rich;

use crate::{history::Held, rules};
pub use agent::{Conversation, Live, Place, SessionKey};
use async_channel::Receiver;
pub use gladterm_plugin::{Block, Screen};
pub struct Request {
    pub initial: bool,
    pub records: Vec<serde_json::Value>,
    /// What the calls in these or other records do, by call ID.
    pub details: Vec<(String, calls::Detail)>,
    /// What the hooks of Claude Code did not report.
    pub told: told::Told,
    /// How many pages of the conversation Chat shows. See Conversation.
    pub pages: usize,
}

use std::{
    io,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};
const LIMIT: usize = 1024 * 1024;
/// The rows of one page. Chat shows one, and more while someone reads above.
pub(crate) const MAX_BLOCKS: usize = 200;
pub(crate) const MAX_PAGES: usize = 10;
/// Blank lines have no part in the limit, unless they are the most of a text.
#[derive(Clone, Copy, Default)]
struct Height {
    filled: usize,
    lines: usize,
}

impl Height {
    fn add(&mut self, line: &str) {
        self.lines += 1;
        self.filled += usize::from(!line.trim().is_empty());
    }

    fn of(text: &str) -> usize {
        let mut height = Self::default();
        text.lines().for_each(|line| height.add(line));
        height.rows()
    }

    fn rows(self) -> usize {
        self.filled.max(self.lines.div_ceil(2))
    }
}
const MAX_LINKS: usize = 64;
pub(crate) const BUSY: &str = "Chat busy. Check the latest message and try again.";

use gladterm_plugin::Link;
mod links;
pub(crate) use links::{
    FILE, Side, address_at, after_drive, archive, chat_file, file_address, location_suffix,
};

pub(crate) fn limit_links(screen: &mut Screen, pages: usize) {
    // Keep the most recent links actionable and leave older items readable.
    let mut remaining = MAX_LINKS * pages.max(1);
    for block in screen.blocks.iter_mut().rev() {
        block.links.truncate(remaining);
        remaining -= block.links.len();
    }
}

fn paragraph(text: String, style: &str) -> Block {
    let links = links::detect(&text, Side::Local);
    Block {
        style: style.into(),
        text,
        links,
    }
}

/// Parts of a page and views have IDs of the same form as plugins.
pub(crate) use gladterm_control::permission::is_plugin_id as valid_id;

pub(crate) fn caption(text: &str, max: usize) -> bool {
    !text.trim().is_empty()
        && text.chars().count() <= max
        && !text.chars().any(|c| {
            c.is_control() || matches!(c,'\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

fn validate_layout(screen: &Screen) -> Result<(), String> {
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
        end = section.start + section.count;
    }
    Ok(())
}

fn validate(document: &Screen, pages: usize) -> Result<(), String> {
    let blocks = &document.blocks;
    validate_layout(document)?;
    let within = |id: &str| {
        let mut found = vec![false; blocks.len()];
        for section in document.sections.iter().filter(|s| s.id.starts_with(id)) {
            found[section.start..section.start + section.count].fill(true);
        }
        found
    };
    // Listed calls have their own limit. See EventLog::trim.
    let calls = within(calls::ID);
    // A prompt counts as one row, so that a pasted log takes no replies away.
    let prompts = within("user-");
    let mut height = Height::default();
    for ((block, call), prompt) in blocks.iter().zip(&calls).zip(prompts) {
        if !call && !prompt {
            height.add(&block.text);
        }
    }
    let listed = calls.iter().filter(|call| **call).count();
    if height.rows() > MAX_BLOCKS * pages || listed > agent::MAX_ENTRIES {
        return Err("Plugin returned more than 200 paragraphs".into());
    }
    let mut size = 0;
    let mut buttons = 0;
    for (block, call) in blocks.iter().zip(calls) {
        let n = block.text.chars().count();
        if !call {
            size += n;
        }
        if size > 65536 * pages
            || call && n > calls::LINE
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
            buttons += 1;
            if start < pos
                || start >= end
                || end > n
                || buttons > MAX_LINKS * pages
                || split(start)
                || split(end)
            {
                return Err(
                    "Use up to 64 ordered, non-overlapping inline ranges on grapheme boundaries"
                        .into(),
                );
            }
            pos = end;
        }
    }
    Ok(())
}

pub enum Direct {
    Transcript(
        Vec<gladterm_plugin::harness::Event>,
        Vec<(String, calls::Detail)>,
    ),
    Viewport(String),
}

enum Job {
    Direct(Direct, bool, usize),
    Project(Request),
    History {
        records: Vec<serde_json::Value>,
        checkpoint: bool,
        done: async_channel::Sender<Result<(), String>>,
    },
    Prompt(String, async_channel::Sender<Result<String, String>>),
    Held(async_channel::Sender<Held>),
    Whole(Wanted, async_channel::Sender<Option<String>>),
}

#[derive(Clone, Debug)]
pub struct ChatChannel {
    send: async_channel::Sender<Job>,
    pub hooked: bool,
    /// The saved conversation that a plain program shows. Another one gets a
    /// worker of its own, so this always belongs to the messages held here.
    pub saved: Option<Box<crate::history::Shown>>,
}

impl ChatChannel {
    /// The messages in memory, for search.
    pub fn held(&self) -> Result<Receiver<Held>, &'static str> {
        let (reply, result) = async_channel::bounded(1);
        self.send.try_send(Job::Held(reply)).map_err(|_| BUSY)?;
        Ok(result)
    }

    /// The whole text of a message.
    pub fn whole(&self, wanted: Wanted) -> Result<Receiver<Option<String>>, &'static str> {
        let (reply, result) = async_channel::bounded(1);
        self.send
            .try_send(Job::Whole(wanted, reply))
            .map_err(|_| BUSY)?;
        Ok(result)
    }

    pub fn check(&self, text: String) -> Result<Receiver<Result<String, String>>, &'static str> {
        let (reply, result) = async_channel::bounded(1);
        self.send
            .try_send(Job::Prompt(text, reply))
            .map_err(|_| BUSY)?;
        Ok(result)
    }
}

/// Run the prompt hooks for a program whose Chat nobody opened. None if there
/// are no hooks. Scripts can take a moment.
pub fn check_prompt(program: &str, text: String) -> Result<Option<String>, String> {
    match hooks::Chain::load(program, Arc::default()) {
        Ok(Some(hooks)) => (hooks.apply(text, "before_prompt_send", true, false)).map(Some),
        Ok(None) => Ok(None),
        Err(e) => Err(format!("{e:#}")),
    }
}

pub struct Worker {
    send: async_channel::Sender<Job>,

    stopped: Arc<AtomicBool>,
}

// Private to the native client. Plugin replies cannot supply input bindings.
#[derive(Debug)]
pub struct Update {
    pub edits: std::collections::HashMap<usize, String>,
    pub pictures: agent::Pictures,
    pub session: Option<String>,
    pub(crate) tasks: tasks::Tasks,
    pub profile: Option<profile::Profile>,
    pub conversation: Option<Conversation>,
    pub live: Option<Live>,
    pub hooked: bool,
    pub reply: Screen,

    pub lines: Vec<rich::Line>,
}

type Updates = Receiver<Result<Update, String>>;

impl Worker {
    /// `group` is a Claude Code on this computer that writes the journal.
    pub fn start(plugin: &str, group: Option<u32>) -> io::Result<(Self, Updates)> {
        let native = profile::Harness::find(plugin);
        let live =
            native == Some(profile::Harness::OpenCode) || profile::acp_name(plugin).is_some();
        let stopped = Arc::new(AtomicBool::new(false));
        let cancelled = stopped.clone();
        let plugin = plugin.to_owned();
        // One projection and one explicit prompt can be queued. Do not retain a
        // sender in the worker itself: closing a tab must end the request loop.
        let (send, requests) = async_channel::bounded(2);
        let (results, rx) = async_channel::bounded(1);
        thread::Builder::new()
            .name("gladterm-plugin".into())
            .spawn(move || {
                let run = || -> Result<(), String> {
                    let failed = |error: &dyn std::fmt::Display| {
                        let file = Path::new(&plugin).file_name().unwrap_or_default();
                        format!("{}: {}", file.display(), lua::script::diagnostic(error))
                    };
                    // Start parsing only after the first queued request. A
                    // syntax error must reach the caller as the actual error,
                    // not as a race with a disconnected request channel.
                    let mut requests = std::iter::from_fn(|| requests.recv_blocking().ok()).peekable();
                    if requests.peek().is_none() {
                        return Ok(());
                    }
                    let mut adapter = if plugin.ends_with(".chat.lua") {
                        Some(
                            lua::ChatAdapter::load(&plugin, cancelled.clone())
                                .map_err(|e| failed(&e))?,
                        )
                    } else {
                        None
                    };
                    let mut agent = agent::EventLog::default();
                    agent.group = group;
                    let mut first_projection = true;
                    let mut painter = rich::Painter::default();
                    if live { agent.live = Some(Live::default()); }
                    if let Some(h) = native {
                        agent.expect(h.into());
                    }
                    for job in requests {
                        if cancelled.load(Ordering::Relaxed) {
                            break;
                        }
                        let mut direct = None;
                        let request = match job {
                            Job::Direct(batch,initial,pages) => {
                                direct=Some(batch);
                                Request {initial,records:Vec::new(),details:Vec::new(),told:Default::default(),pages}
                            }
                            Job::History { mut records, checkpoint, done } => {
                                // Do not render or inspect an intermediate permission.
                                let result = if checkpoint {
                                    agent.resume(&records.remove(0))
                                } else {
                                    Ok(())
                                };
                                let _ = done.try_send(result.and_then(|_| agent.consume(records)));
                                continue;
                            }
                            Job::Held(reply) => {
                                let _ = reply.try_send(agent.held());
                                continue;
                            }
                            Job::Whole(wanted, reply) => {
                                let _ = reply.try_send(agent.whole(&wanted));
                                continue;
                            }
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
                        if first_projection {
                            first_projection = false;
                            let name = Path::new(&plugin)
                                .file_name()
                                .and_then(|n| n.to_str())
                                .and_then(|s| s.strip_suffix(".chat.lua"))
                                .unwrap_or_else(|| profile::acp_name(&plugin).unwrap_or(&plugin));
                            if adapter.is_some() && profile::Harness::followed(name).is_some() {
                                return Err(format!("The hook name {name} is reserved. Rename this .chat.lua adapter."));
                            }
                            agent.hooks = hooks::Chain::load(name, cancelled.clone())
                                .map_err(|e| format!("{e:#}"))?;
                        }
                        agent.initial=request.initial;
                        agent.pages = request.pages;
                        let reply = if let Some(batch) = direct {
                            agent.direct(batch)?
                        } else if let Some(adapter) = &mut adapter {
                            adapter.project(request, &mut agent).map_err(|e| failed(&e))?
                        } else {
                            // A session switch clears the old checklist. The transcript
                            // details already belong to the newly selected session.
                            agent.consume(request.records)?;
                            agent.describe(request.details);
                            agent.tell(request.told);
                            agent.render()?
                        };
                        validate(&reply, agent.conversation.pages)?;
                        let lines=painter.chat(&reply);
                        let update = Update {
                            edits: std::mem::take(&mut agent.edits),
                            pictures: std::mem::take(&mut agent.shown),
                            session: agent.session.clone(),
                            profile: adapter.as_mut().and_then(|a| a.profile.take()),
                            tasks: agent.tasks.clone(),
                            conversation: Some(agent.conversation),
                            live: agent.live.clone(),
                            hooked: agent.hooks.is_some(),
                            reply,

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
        Ok((Self { send, stopped }, rx))
    }
    pub async fn history(
        &self,
        records: Vec<serde_json::Value>,
        checkpoint: bool,
    ) -> anyhow::Result<()> {
        let (done, reply) = async_channel::bounded(1);
        self.send
            .try_send(Job::History {
                records,
                checkpoint,
                done,
            })
            .map_err(|_| anyhow::anyhow!("Plugin busy or stopped. Reload with F5."))?;
        reply.recv().await?.map_err(anyhow::Error::msg)
    }

    pub fn chat_channel(&self, hooked: bool, saved: Option<crate::history::Shown>) -> ChatChannel {
        ChatChannel {
            send: self.send.clone(),
            hooked,
            saved: saved.map(Box::new),
        }
    }
    pub fn direct(&self, batch: Direct, initial: bool, pages: usize) -> Result<(), String> {
        self.send
            .try_send(Job::Direct(batch, initial, pages))
            .map_err(|_| "Plugin busy or stopped. Reload with F5.".into())
    }

    pub fn enqueue(&self, request: Request) -> Result<(), String> {
        self.send
            .try_send(Job::Project(request))
            .map_err(|_| "Plugin busy or stopped. Reload with F5.".into())
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
        // Search and prompt checks may still hold a ChatChannel.
        self.send.close();
    }
}

#[cfg(test)]
#[test]
fn a_closed_chat_ends_its_worker_while_search_still_holds_a_channel() {
    let (worker, updates) = Worker::start("claude", None).unwrap();
    let search = worker.chat_channel(false, None);
    drop(worker);
    let ended = async { updates.recv().await.is_err() };
    let late = async {
        async_io::Timer::after(std::time::Duration::from_secs(5)).await;
        false
    };
    assert!(async_io::block_on(futures_lite::future::or(ended, late)));
    assert!(search.held().is_err());
}

#[cfg(test)]
#[test]
fn a_failed_adapter_is_named_in_a_short_line() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.chat.lua");
    let start = "chat = {title = 'Sample', program = 'sample'} function launch() end";
    for script in [
        "function (".to_owned(),
        format!("{start} function handle() error(('x'):rep(500000)) end"),
    ] {
        std::fs::write(&path, script).unwrap();
        let (worker, updates) = Worker::start(path.to_str().unwrap(), None).unwrap();
        let request = Request {
            initial: true,
            records: vec![serde_json::json!({})],
            details: vec![],
            told: Default::default(),
            pages: 1,
        };
        worker.enqueue(request).unwrap();
        let error = updates.recv_blocking().unwrap().unwrap_err();
        assert!(error.starts_with("sample.chat.lua: "), "{error}");
        assert!(error.len() < 600 && !error.contains('\n'), "{error}");
    }
}
