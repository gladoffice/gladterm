//! One event processor per open Chat.
#[path = "../../shared/acp.rs"]
pub mod acp;
#[path = "agent.rs"]
mod agent;
#[path = "worker/hooks.rs"]
mod hooks;
#[path = "lua.rs"]
pub(crate) mod lua;
#[path = "worker/profile.rs"]
pub mod profile;
#[path = "worker/rich/mod.rs"]
pub mod rich;

use crate::rules;
pub use agent::{Conversation, Live};
use async_channel::Receiver;
pub use gladterm_plugin::{Block, Screen};
pub struct Request {
    pub initial: bool,
    pub records: Vec<serde_json::Value>,
}

use gladterm_plugin::SectionKind;
pub use lua::SlashCommand;
use std::{
    io,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
};
const LIMIT: usize = 1024 * 1024;
const MAX_FACTS: usize = 6;
const MAX_BLOCKS: usize = 200;
const MAX_LINKS: usize = 64;

use gladterm_plugin::Link;
fn paragraph(text: String, style: &str) -> Block {
    let mut links = Vec::new();
    let mut tail = text.as_str();
    let mut scalar = 0;
    while let Some(at) = tail.find("http") {
        scalar += tail[..at].chars().count();
        tail = &tail[at..];
        if !tail.starts_with("https://") && !tail.starts_with("http://") {
            tail = &tail[4..];
            scalar += 4;
            continue;
        }
        // A Markdown destination can itself contain balanced parentheses.
        // Keep its exact spelling, including final punctuation, in both views.
        let markdown = text[..text.len() - tail.len()].ends_with("](");
        let mut depth = 0;
        let end = tail
            .find(|c: char| match c {
                '(' if markdown => {
                    depth += 1;
                    false
                }
                ')' if markdown && depth > 0 => {
                    depth -= 1;
                    false
                }
                ')' if markdown => true,
                '"' | '\'' if !markdown => true,
                _ => c.is_whitespace() || matches!(c, '<' | '>'),
            })
            .unwrap_or(tail.len());
        let url = if markdown && tail[end..].starts_with(')') {
            &tail[..end]
        } else {
            tail[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', ')'])
        };
        let count = url.chars().count();
        if count > "https://".len() {
            links.push(Link::Copy(scalar, scalar + count));
        }
        // Only ASCII punctuation was trimmed, so each discarded byte is one scalar.
        scalar += count + end - url.len();
        tail = &tail[end..];
    }
    Block {
        style: style.into(),
        text,
        links,
    }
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
        end = section.start + section.count;
    }
    Ok(())
}

fn validate(document: &Screen) -> Result<(), String> {
    let blocks = &document.blocks;
    if blocks.len() > MAX_BLOCKS {
        return Err("Plugin returned more than 200 paragraphs".into());
    }
    validate_layout(document)?;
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
            buttons += 1;
            if start < pos
                || start >= end
                || end > n
                || buttons > MAX_LINKS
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
    Transcript(Vec<gladterm_plugin::harness::Event>),
    Viewport(String),
}

enum Job {
    Direct(Direct, bool),
    Project(Request),
    History {
        records: Vec<serde_json::Value>,
        checkpoint: bool,
        done: async_channel::Sender<Result<(), String>>,
    },
    Prompt(String, async_channel::Sender<Result<String, String>>),
    Replies(async_channel::Sender<Vec<String>>),
}

#[derive(Clone, Debug)]
pub struct ChatChannel {
    send: mpsc::SyncSender<Job>,
    pub hooked: bool,
}

impl ChatChannel {
    pub fn replies(&self) -> Result<Receiver<Vec<String>>, &'static str> {
        let (reply, result) = async_channel::bounded(1);
        self.send
            .try_send(Job::Replies(reply))
            .map_err(|_| "Chat busy. Check the latest message and try again.")?;
        Ok(result)
    }

    pub fn check(&self, text: String) -> Result<Receiver<Result<String, String>>, &'static str> {
        let (reply, result) = async_channel::bounded(1);
        self.send
            .try_send(Job::Prompt(text, reply))
            .map_err(|_| "Chat busy. Check the latest message and try again.")?;
        Ok(result)
    }
}

pub struct Worker {
    send: mpsc::SyncSender<Job>,

    stopped: Arc<AtomicBool>,
}

// Private to the native client. Plugin replies cannot supply input bindings.
#[derive(Debug)]
pub struct Update {
    pub profile: Option<profile::Profile>,
    pub conversation: Option<Conversation>,
    pub live: Option<Live>,
    pub hooked: bool,
    pub reply: Screen,

    pub lines: Vec<rich::Line>,
}

type Updates = Receiver<Result<Update, String>>;

impl Worker {
    pub fn start(plugin: &str) -> io::Result<(Self, Updates)> {
        let native = profile::Harness::lookup(plugin);
        let live = profile::acp_name(plugin).is_some();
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
                    let mut adapter = if plugin.ends_with(".chat.lua") {
                        Some(
                            lua::ChatAdapter::load(&plugin, cancelled.clone())
                                .map_err(|e| e.to_string())?,
                        )
                    } else {
                        None
                    };
                    let mut agent = agent::EventLog::default();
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
                            Job::Direct(batch,initial) => {
                                direct=Some(batch);
                                Request {initial,records:Vec::new()}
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
                            Job::Replies(reply) => {
                                let _ = reply.try_send(agent.recent_replies());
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
                            if adapter.is_some() && profile::Harness::lookup(name).is_some() {
                                return Err(format!("The hook name {name} is reserved. Rename this .chat.lua adapter."));
                            }
                            agent.hooks = hooks::Chain::load(name, cancelled.clone())
                                .map_err(|e| format!("{e:#}"))?;
                        }
                        agent.initial=request.initial;
                        let reply = if let Some(batch) = direct {
                            agent.direct(batch)?
                        } else if let Some(adapter) = &mut adapter {
                            adapter.project(request, &mut agent)?
                        } else {
                            agent.update(request.records)?
                        };
                        validate(&reply)?;
                        let lines=painter.chat(&reply);
                        let update = Update {
                            profile: adapter.as_mut().and_then(|a| a.profile.take()),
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

    pub fn chat_channel(&self, hooked: bool) -> ChatChannel {
        ChatChannel {
            send: self.send.clone(),
            hooked,
        }
    }
    pub fn direct(&self, batch: Direct, initial: bool) -> Result<(), String> {
        self.send
            .try_send(Job::Direct(batch, initial))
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
    }
}
