//! `gladterm agent`
use super::{Answer, Order, split};
use crate::{
    Client,
    chat::{Harness, deliver::Recipient},
    feed::Log,
    grid,
    history::{Entry, Reader, Role, Transcript, saved},
    overview::State,
    tabs::{
        Placement, Settings, Tabs,
        launcher::{self, acp},
        layout::{Axis, Group},
        resume::{Check, Sleeping},
    },
    wire,
};
use anyhow::Result;
use gladterm_control::{
    Direction,
    commands::{
        Code, Failure,
        agent::{
            AgentInfo, AgentList, AgentState, ChatMessage, ChatText, InWindow, InstalledAgent,
            InstalledList, Program, SavedConversation, SavedList, Sent, Started, certain,
        },
    },
};
use gpui::{App, AppContext, Context, Entity, Window};
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

/// Text of one answer. The caller continues with --from.
const TEXT: usize = 512 * 1024;
/// A burst of repaints of the agent delays a message by no more than this.
const PATIENCE: f64 = 3.;
const START: f64 = 30.;

/// Never canceled: the end of the caller drops the task between two files.
static RUNNING: AtomicBool = AtomicBool::new(false);

fn name(state: State) -> String {
    serde_json::to_value(state)
        .ok()
        .and_then(|state| state.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn seconds(limit: Option<f64>) -> Result<Option<Duration>, Failure> {
    limit
        .map(|limit| {
            Duration::try_from_secs_f64(limit)
                .ok()
                .filter(|limit| Instant::now().checked_add(*limit).is_some())
                .ok_or_else(|| Failure::usage("Use a time limit of zero or more seconds."))
        })
        .transpose()
}

fn harness(program: Program) -> Harness {
    match program {
        Program::Claude => Harness::Claude,
        Program::Codex => Harness::Codex,
    }
}

/// The conversation of an agent. This reads files.
fn conversation(agent: &wire::Agent, socket: &str) -> Option<gladterm_control::Conversation> {
    let check = match agent.log(socket) {
        Some((log, reader)) => Check::Note(log.parent()?.to_owned(), reader),
        None => {
            let name = agent.agent.clone()?;
            Harness::lookup(&name)?;
            Check::Process(agent.target()?.group, name)
        }
    };
    check.read().flatten()
}

/// Which messages of a conversation to print.
#[derive(Default)]
struct Choice {
    from: usize,
    to: Option<usize>,
    last: Option<usize>,
    find: Option<String>,
    /// Only the last message of the agent.
    reply: bool,
}

impl Choice {
    fn new(
        message: Option<usize>,
        from: Option<usize>,
        to: Option<usize>,
        last: Option<usize>,
        find: Option<String>,
    ) -> Result<Self, Failure> {
        let ranges = [message.is_some(), from.or(to).is_some(), last.is_some()];
        if ranges.into_iter().filter(|set| *set).count() > 1 {
            return Err(Failure::usage(
                "Choose one of --message, --last and a range with --from and --to.",
            ));
        }
        if [message, from, to].contains(&Some(0)) {
            return Err(Failure::usage("Messages count from 1."));
        }
        Ok(Self {
            from: message.or(from).unwrap_or(1),
            to: message.or(to),
            last,
            find: find.map(|text| text.to_lowercase()),
            reply: false,
        })
    }

    /// Read a conversation from its start and keep only what was asked for.
    fn read(
        &self,
        transcript: Transcript,
        agent: String,
        conversation: Option<String>,
    ) -> Result<ChatText> {
        let held = matches!(transcript, Transcript::Held(_));
        let reader = Reader::whole(transcript);
        let mut kept = Kept::default();
        let mut at = Some(0);
        while let Some(offset) = at {
            let page = reader.newer(offset, &RUNNING)?;
            for entry in page.entries {
                self.take(entry, &mut kept);
            }
            // Messages in memory come all at once.
            at = page.next.filter(|_| !held);
        }
        Ok(ChatText {
            agent,
            conversation,
            total: kept.total,
            messages: kept.messages.into(),
            next: kept.next,
        })
    }

    fn take(&self, entry: Entry, kept: &mut Kept) {
        kept.total += 1;
        let number = kept.total;
        let wanted = number >= self.from
            && self.to.is_none_or(|to| number <= to)
            && kept.next.is_none()
            && (!self.reply || entry.role == Role::Assistant)
            && self
                .find
                .as_ref()
                .is_none_or(|text| entry.text.to_lowercase().contains(text));
        if !wanted {
            return;
        }
        let limit = if self.reply { Some(1) } else { self.last };
        kept.bytes += entry.text.len();
        let message = ChatMessage {
            number,
            speaker: speaker(entry.role).into(),
            time: Some(entry.time).filter(|time| !time.is_empty()),
            text: Some(entry.text.to_string()).filter(|text| !text.is_empty()),
        };
        kept.messages.push_back(message);
        let size = |message: Option<ChatMessage>| {
            message.and_then(|m| m.text).map_or(0, |text| text.len())
        };
        if let Some(limit) = limit {
            // The newest ones matter. Drop the oldest that do not fit.
            while kept.messages.len() > limit || kept.bytes > TEXT && kept.messages.len() > 1 {
                kept.bytes -= size(kept.messages.pop_front());
            }
        } else if kept.bytes > TEXT && kept.messages.len() > 1 {
            kept.bytes -= size(kept.messages.pop_back());
            kept.next = Some(number);
        }
    }
}

#[derive(Default)]
struct Kept {
    messages: VecDeque<ChatMessage>,
    total: usize,
    bytes: usize,
    next: Option<usize>,
}

fn speaker(role: Role) -> &'static str {
    match role {
        Role::User => "user",
        Role::Assistant => "assistant",
    }
}

fn state_of(session: u64, agent: &wire::Agent) -> AgentState {
    AgentState {
        session,
        state: name(agent.state),
        source: agent.source.clone(),
        certain: certain(&agent.source),
    }
}

/// Where a new pane goes. Checked before anything starts.
#[derive(Clone, Copy)]
enum Spot {
    Tab,
    Split(u64, Axis, bool),
    Detached,
}

impl Tabs {
    /// The local service that the commands work on.
    fn service(&self) -> Result<(String, String)> {
        let instance = self
            .primary_instance
            .clone()
            .filter(|_| self.primary.host().is_none())
            .ok_or_else(|| {
                Failure::missing("This window has no local terminal yet. Open one first.")
            })?;
        Ok((self.command_service()?, instance))
    }

    /// The pane that shows a session, in any window of this program. One that
    /// controls the terminal comes first.
    fn session_page(&self, session: u64, cx: &App) -> Option<Entity<Client>> {
        let mut found: Vec<_> = Some(self)
            .into_iter()
            .chain(self.other_windows(cx))
            .flat_map(|tabs| tabs.pages.iter().map(|(_, page)| page))
            .filter(|page| {
                let page = page.read(cx);
                page.route.host().is_none() && page.view.id == session
            })
            .collect();
        found.sort_by_key(|page| page.read(cx).view.watching());
        found.first().map(|page| (*page).clone())
    }

    fn spot(
        &self,
        order: &Order,
        side: Option<Direction>,
        beside: Option<u64>,
        detached: bool,
        w: &Window,
    ) -> Result<Spot, Failure> {
        if detached && (side.is_some() || beside.is_some() || order.focus) {
            return Err(Failure::usage(
                "--detached opens no pane. Leave out --split, --beside and --focus.",
            ));
        }
        let Some(side) = side else {
            if beside.is_some() {
                return Err(Failure::usage("Choose the side of --beside with --split."));
            }
            return Ok(if detached { Spot::Detached } else { Spot::Tab });
        };
        let Placement::Split(axis, before) = split(side) else {
            unreachable!()
        };
        let selected = || self.groups.get(self.group).map(|group| group.selected);
        let pane = beside
            .or(order.caller)
            .or_else(selected)
            .ok_or_else(|| Failure::missing("There is no pane to split. Leave out --split."))?;
        let tab = self
            .tab_with(pane)
            .ok_or_else(|| Failure::missing(format!("No pane {pane} in a tab. See pane list.")))?;
        // Only the visible tab has a size.
        if tab == self.group && !self.room_for_split(pane, axis, w) {
            return Err(Failure::denied(
                "The pane is too small to split. Enlarge it or leave out --split.",
            ));
        }
        Ok(Spot::Split(pane, axis, before))
    }

    /// Put a new pane into the layout. The pane to split may be gone by now.
    fn reserve(&mut self, spot: Spot) -> Option<u64> {
        if matches!(spot, Spot::Detached) {
            return None;
        }
        self.next_key += 1;
        let key = self.next_key;
        match spot {
            Spot::Split(pane, axis, before) if let Some(tab) = self.tab_with(pane) => {
                self.groups[tab].tree.split(pane, key, axis, before);
            }
            _ => self.groups.push(Group::new(key)),
        }
        Some(key)
    }

    fn finish_place(&mut self, key: u64, focus: bool, w: &mut Window, cx: &mut Context<Self>) {
        // The first tab of a window has nothing to keep visible.
        if focus || self.groups.len() == 1 && self.groups[0].selected == key {
            self.select_view(key, w, cx);
        } else {
            self.refresh_layout(w, cx);
        }
        cx.notify();
    }

    pub(super) fn agent_command(
        &mut self,
        request: InWindow,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        match request {
            InWindow::List {} => self.list_agents(order, cx),
            InWindow::Installed {} => Answer::background(async { Ok(installed()) }, cx),
            InWindow::Start {
                name,
                message,
                cwd,
                split,
                beside,
                detached,
                model,
                timeout,
            } => {
                let spot = self.spot(order, split, beside, detached, w)?;
                let patience = seconds(timeout)?.unwrap_or(Duration::from_secs_f64(START));
                let start = Start {
                    name,
                    model,
                    cwd: cwd.map(|dir| dir.0),
                };
                self.start_agent(start, message, patience, spot, order, w, cx)
            }
            InWindow::Message {
                text,
                wait,
                timeout,
            } => {
                if timeout.is_some() && !wait {
                    return Err(Failure::usage("--timeout belongs to --wait.").into());
                }
                let limit = seconds(timeout)?;
                self.message_agent(order.session()?, text, wait, limit, w, cx)
            }
            InWindow::Read {
                message,
                from,
                to,
                last,
                find,
                all,
            } => {
                let plain = message.or(from).or(to).or(last).is_none() && find.is_none();
                if all && !plain {
                    return Err(Failure::usage("--all needs no other choice.").into());
                }
                let choice = Choice {
                    reply: plain && !all,
                    ..Choice::new(message, from, to, last, find)?
                };
                self.read_agent(order.session()?, choice, cx)
            }
            InWindow::Interrupt {} => {
                let id = order.session()?;
                let page = self.session_page(id, cx).map(|page| page.downgrade());
                let (socket, instance) = self.service()?;
                let work = cx.spawn(async move |_, cx| {
                    let mut agent = Recipient::open(page, socket, instance, id, cx).await?;
                    Ok(state_of(id, &agent.interrupt(cx).await?))
                });
                Answer::later(work, cx)
            }
            InWindow::Resume {
                conversation,
                split,
                beside,
                detached,
                closed_elsewhere,
            } => {
                let spot = self.spot(order, split, beside, detached, w)?;
                self.resume_saved(conversation, closed_elsewhere, spot, order, w, cx)
            }
            InWindow::Conversations {
                agent,
                directory,
                limit,
            } => Answer::background(
                async move {
                    let root = directory.map(|dir| PathBuf::from(dir.0));
                    let limit = limit.unwrap_or(20);
                    let mut list = saved::list(agent.map(harness), root.as_deref(), &RUNNING);
                    let conversations = list
                        .by_ref()
                        .take(limit)
                        .map(|saved| {
                            let info = saved.info(&RUNNING);
                            SavedConversation {
                                conversation: saved.conversation.id,
                                agent: saved.conversation.agent,
                                title: info.title,
                                directory: Some(saved.conversation.directory.display().to_string()),
                                started: info.started,
                                updated: info.updated,
                            }
                        })
                        .collect();
                    Ok(SavedList {
                        conversations,
                        more: list.next().is_some(),
                    })
                },
                cx,
            ),
            InWindow::Show {
                conversation,
                message,
                from,
                to,
                last,
                find,
            } => {
                let choice = Choice::new(message, from, to, last, find)?;
                Answer::background(
                    async move {
                        let saved = find_saved(&conversation)?;
                        choice.read(
                            saved.transcript,
                            saved.conversation.agent,
                            Some(conversation),
                        )
                    },
                    cx,
                )
            }
        }
    }

    fn list_agents(&self, order: &Order, cx: &mut Context<Self>) -> Result<Answer> {
        let (socket, instance) = self.service()?;
        let window = order.window;
        let panes: HashMap<_, _> = self
            .pages
            .iter()
            .filter(|(_, page)| page.read(cx).route.host().is_none())
            .map(|(key, page)| (page.read(cx).view.id, *key))
            .collect();
        Answer::background(
            async move {
                let overview = wire::overview(&socket, &instance).await?;
                let mut service = wire::Agents::open(&socket).await?;
                let mut found = Vec::new();
                for session in overview.sessions {
                    if session.agent.is_none() || session.state == State::Exited {
                        continue;
                    }
                    // It can end in between.
                    if let Ok(agent) = service.get(session.id).await
                        && agent.agent.is_some()
                    {
                        let conversation = conversation(&agent, &socket);
                        found.push((session.id, agent, conversation));
                    }
                }
                let ids: Vec<_> = found
                    .iter()
                    .filter_map(|(.., conversation)| Some(conversation.as_ref()?.id.as_str()))
                    .filter(|id| !id.is_empty())
                    .collect();
                let mut titles: HashMap<_, _> = saved::find(&ids, &RUNNING)
                    .into_iter()
                    .map(|saved| {
                        let title = saved.info(&RUNNING).title;
                        (saved.conversation.id, title)
                    })
                    .collect();
                let agents = found
                    .into_iter()
                    .map(|(session, agent, conversation)| {
                        let AgentState {
                            state,
                            source,
                            certain,
                            ..
                        } = state_of(session, &agent);
                        let directory = conversation
                            .as_ref()
                            .map(|c| c.directory.display().to_string())
                            .or(agent.directory);
                        let id = conversation.map(|c| c.id).filter(|id| !id.is_empty());
                        AgentInfo {
                            session,
                            pane: panes.get(&session).copied(),
                            agent: agent.agent.unwrap_or_default(),
                            state,
                            source,
                            certain,
                            directory,
                            title: id.as_ref().and_then(|id| titles.remove(id)).flatten(),
                            conversation: id,
                        }
                    })
                    .collect();
                Ok(AgentList { window, agents })
            },
            cx,
        )
    }

    fn message_agent(
        &self,
        id: u64,
        text: String,
        wait: bool,
        limit: Option<Duration>,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let page = self.session_page(id, cx).map(|page| page.downgrade());
        let (socket, instance) = self.service()?;
        let work = cx.spawn_in(w, async move |_, cx| {
            let mut agent = Recipient::open(page, socket.clone(), instance, id, cx).await?;
            let before = agent.look().await?;
            if wait && before.state == State::Working {
                return Err(Failure::denied(
                    "The agent is working, so the reply could belong to another message. Nothing was sent. Wait first with agent wait, or leave out --wait.",
                )
                .into());
            }
            let sent = agent
                .send(&text, Duration::from_secs_f64(PATIENCE), cx)
                .await?;
            let mut reply = None;
            if wait {
                let until = limit.map(|limit| Instant::now() + limit);
                reply = agent.finish(&sent, until).await?;
            }
            let now = agent.look().await?;
            if wait && reply.is_none() && !sent.confirmed {
                let now = now.clone();
                reply = cx
                    .background_spawn(async move { last_reply(&now, &socket) })
                    .await;
            }
            let AgentState {
                state,
                source,
                certain,
                ..
            } = state_of(id, &now);
            Ok(Sent {
                session: id,
                delivery: delivery(sent.confirmed).into(),
                state,
                source,
                certain,
                reply,
            })
        });
        Answer::later(work, cx)
    }

    fn read_agent(&self, id: u64, choice: Choice, cx: &mut Context<Self>) -> Result<Answer> {
        let page = self.session_page(id, cx);
        let (socket, _) = self.service()?;
        let work = cx.spawn(async move |_, cx| {
            let agent = wire::Agents::open(&socket).await?.get(id).await?;
            let Some(name) = agent.agent.clone() else {
                return Err(Failure::missing(format!(
                    "No agent runs in session {id}. Use terminal read for other programs."
                ))
                .into());
            };
            let log = agent.log(&socket);
            let known = {
                let agent = agent.clone();
                let find = async move {
                    let id = conversation(&agent, &socket)?.id;
                    let saved = saved::find(&[&id], &RUNNING).pop();
                    Some((id, saved))
                };
                cx.background_spawn(find).await
            };
            let (conversation, saved) = known.unzip();
            let transcript = if let Some(saved) = saved.flatten() {
                saved.transcript
            } else if let Some((path, reader)) = log {
                let log = Log::open(path, reader, cx.background_executor()).await?;
                let mut held = log.held().await?;
                if let Some(page) = page {
                    page.read_with(cx, |page, _| {
                        if let Some(chat) = &page.chat {
                            chat.name_prompts(&mut held);
                        }
                    });
                }
                Transcript::Held(held.into())
            } else {
                return Err(Failure::denied(format!(
                    "GladTerm cannot find the conversation of {name}. Use terminal read."
                ))
                .into());
            };
            let conversation = conversation.filter(|id| !id.is_empty());
            cx.background_spawn(async move { choice.read(transcript, name, conversation) })
                .await
        });
        Answer::later(work, cx)
    }

    #[allow(clippy::too_many_arguments)]
    fn start_agent(
        &mut self,
        start: Start,
        message: Option<String>,
        patience: Duration,
        spot: Spot,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let (socket, instance) = self.service()?;
        let launchers = self.launchers.clone();
        let focus = order.focus;
        // The folder of the caller, else of the active local terminal.
        let parent = order
            .caller
            .or_else(|| self.current.map(|i| self.pages[i].0))
            .and_then(|pane| self.terminal_in(pane))
            .map(|page| page.read(cx))
            .filter(|page| page.route.host().is_none())
            .map(|page| page.view.id);
        let metrics = grid::Metrics::configured(cx, None);
        let dims = metrics.dimensions(w.viewport_size(), cx);
        let work = cx.spawn_in(w, async move |tabs, cx| {
            let session = {
                let (socket, instance) = (socket.clone(), instance.clone());
                cx.background_spawn(async move {
                    let (argv, events) = start.command(launchers.as_deref())?;
                    let argv: Vec<_> = argv.iter().map(String::as_str).collect();
                    let cwd = start.cwd.as_deref();
                    let session = wire::Session::spawn(
                        &socket,
                        dims,
                        Some(&instance),
                        parent,
                        &argv,
                        Some(&events),
                        cwd,
                    );
                    anyhow::Ok(session.await?)
                })
                .await?
            };
            let id = session.id;
            let place = tabs.update_in(cx, |tabs, w, cx| {
                let key = tabs.reserve(spot)?;
                let settings = Settings {
                    metrics,
                    ..Settings::default()
                };
                tabs.push(key, tabs.primary.clone(), session, settings, w, cx);
                tabs.finish_place(key, focus, w, cx);
                let page = tabs.pages.last()?.1.downgrade();
                Some((key, page))
            })?;
            let (pane, page) = place.unzip();
            let mut started = Started {
                session: id,
                pane,
                delivery: None,
            };
            if let Some(text) = message {
                let deliver = async {
                    let mut agent = Recipient::open(page, socket, instance, id, cx).await?;
                    agent.send(&text, patience, cx).await
                };
                let sent = deliver.await.map_err(|e| {
                    let reason = e.message;
                    Failure::new(
                        e.code,
                        format!("The agent runs in session {id}, but its first message did not arrive. {reason}"),
                    )
                })?;
                started.delivery = Some(delivery(sent.confirmed).into());
            }
            Ok(started)
        });
        Answer::later(work, cx)
    }

    fn resume_saved(
        &mut self,
        id: String,
        confirmed: bool,
        spot: Spot,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let focus = order.focus;
        let work = cx.spawn_in(w, async move |tabs, cx| {
            let saved = cx.background_spawn(async move { find_saved(&id) }).await?;
            let conversation = saved.conversation;
            let start = tabs.update_in(cx, |tabs, w, cx| {
                tabs.continue_conversation(conversation.clone(), confirmed, w, cx)
            })??;
            let session = start.await?;
            let id = session.id;
            let pane = tabs.update_in(cx, |tabs, w, cx| {
                let key = tabs.reserve(spot)?;
                let font = grid::Metrics::configured(cx, None).font as u8;
                let saved = Sleeping::new(conversation, true, font);
                tabs.show_resumed(key, saved.into(), session, w, cx);
                tabs.finish_place(key, focus, w, cx);
                Some(key)
            })?;
            Ok(Started {
                session: id,
                pane,
                delivery: None,
            })
        });
        Answer::later(work, cx)
    }
}

fn delivery(confirmed: bool) -> &'static str {
    if confirmed { "confirmed" } else { "written" }
}

/// The program to start and its options.
struct Start {
    name: String,
    model: Option<String>,
    cwd: Option<String>,
}

impl Start {
    fn command(&self, launchers: Option<&std::path::Path>) -> Result<(Vec<String>, String)> {
        let name = &self.name;
        let native = Harness::lookup(name);
        if native.is_none() && acp::resolve(name).is_none() {
            return Err(
                Failure::missing(format!("Unknown agent {name:?}. See agent installed.")).into(),
            );
        }
        if let Some(dir) = &self.cwd
            && !std::path::Path::new(dir).is_dir()
        {
            return Err(Failure::missing(format!("There is no folder {dir}.")).into());
        }
        let plugin = match native {
            Some(_) => name.clone(),
            None => format!("acp:{name}"),
        };
        let (mut argv, events) = launcher::chat_command(&plugin, launchers)?;
        if let Some(model) = &self.model {
            // The model is an argument of the original program.
            if model.is_empty() || model.starts_with('-') || model.contains(char::is_control) {
                return Err(Failure::usage("Use the name of a model.").into());
            }
            if native.is_none() {
                return Err(Failure::usage("Only claude and codex accept --model.").into());
            }
            argv.extend(["--model".into(), model.clone()]);
        }
        Ok((argv, events))
    }
}

fn installed() -> InstalledList {
    let found = acp::installed();
    let native = found.programs.iter().filter_map(|action| {
        let harness = Harness::from_action(*action)?;
        Some(InstalledAgent {
            name: harness.program().into(),
            title: harness.title().into(),
            command: vec![harness.program().into()],
            acp: false,
        })
    });
    let others = found.featured.into_iter().chain(found.agents);
    InstalledList {
        agents: native
            .chain(others.map(|agent| InstalledAgent {
                name: agent.id,
                title: agent.name,
                command: std::iter::once(agent.program).chain(agent.args).collect(),
                acp: true,
            }))
            .collect(),
        warning: found.error,
    }
}

fn find_saved(id: &str) -> Result<saved::Saved, Failure> {
    saved::find(&[id], &RUNNING).pop().ok_or_else(|| {
        Failure::missing(format!(
            "No saved conversation {id:?} of Claude Code or Codex. See agent conversations."
        ))
    })
}

/// The answer to the last prompt in the file of the conversation.
fn last_reply(agent: &wire::Agent, socket: &str) -> Option<String> {
    let id = conversation(agent, socket)?.id;
    let saved = saved::find(&[&id], &RUNNING).pop()?;
    let page = Reader::whole(saved.transcript).older(None, &RUNNING).ok()?;
    page.entries
        .iter()
        .rev()
        .take_while(|entry| entry.role == Role::Assistant)
        .next()
        .map(|entry| entry.text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(role: Role, text: &str) -> Entry {
        Entry {
            role,
            text: text.into(),
            time: String::new(),
            matches: vec![],
        }
    }

    fn read(choice: Choice, texts: &[&str]) -> Kept {
        let mut kept = Kept::default();
        for (i, text) in texts.iter().enumerate() {
            let role = [Role::User, Role::Assistant][i % 2];
            choice.take(entry(role, text), &mut kept);
        }
        kept
    }

    fn numbers(kept: &Kept) -> Vec<usize> {
        kept.messages.iter().map(|m| m.number).collect()
    }

    #[test]
    fn choose_messages_by_number_text_and_speaker() {
        let texts = ["a", "b", "Cat", "d", "cat"];
        let choice = |message, from, to, last, find: Option<&str>| {
            Choice::new(message, from, to, last, find.map(str::to_owned)).unwrap()
        };
        let chosen = |choice| numbers(&read(choice, &texts));
        assert_eq!(chosen(choice(Some(2), None, None, None, None)), [2]);
        assert_eq!(chosen(choice(None, Some(2), Some(3), None, None)), [2, 3]);
        assert_eq!(chosen(choice(None, None, None, Some(2), None)), [4, 5]);
        assert_eq!(chosen(choice(None, None, None, None, Some("CAT"))), [3, 5]);
        let mut reply = choice(None, None, None, None, None);
        reply.reply = true;
        assert_eq!(chosen(reply), [4]);
        assert!(Choice::new(Some(1), Some(1), None, None, None).is_err());
        assert!(Choice::new(Some(0), None, None, None, None).is_err());
    }

    #[test]
    fn a_long_conversation_says_where_to_continue() {
        let long = "x".repeat(TEXT / 2 + 1);
        let texts = [long.as_str(); 4];
        let kept = read(Choice::new(None, None, None, None, None).unwrap(), &texts);
        assert_eq!(
            (numbers(&kept), kept.next, kept.total),
            (vec![1], Some(2), 4)
        );
        let kept = read(
            Choice::new(None, None, None, Some(3), None).unwrap(),
            &texts,
        );
        assert_eq!((numbers(&kept), kept.next), (vec![4], None));
        // One message is never cut.
        let huge = "x".repeat(TEXT * 2);
        let kept = read(Choice::new(None, None, None, None, None).unwrap(), &[&huge]);
        assert_eq!((numbers(&kept), kept.next), (vec![1], None));
    }
}
