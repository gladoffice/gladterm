//! `gladterm agent`
mod view;

use super::{
    Answer, Order,
    pane::{NEW, New},
};
use crate::{
    Client,
    agents::Kind,
    chat::{
        Harness,
        deliver::{Delivered, MESSAGE_SENT, Recipient, SavedReply, limited, unknown},
    },
    feed::Log,
    grid,
    history::{self, Entry, Reader, Role, Transcript, saved},
    overview::State,
    platform::transcript::{Agy, Phase},
    tabs::{
        Quiet, Tabs,
        launcher::{
            acp,
            terminal::{self, Tile},
        },
        layout::Group,
        resume::{Check, Sleeping},
    },
    wire,
};
use anyhow::Result;
use async_io::Timer;
use gladterm_control::{
    Direction,
    commands::{
        Code, Failure,
        agent::{
            AgentInfo, AgentList, AgentState, ChatMessage, ChatText, InWindow, InstalledAgent,
            InstalledList, Program, SavedConversation, SavedList, Sent, Started, certain,
        },
        settings::hide_secrets,
    },
};
use gpui::{App, AppContext, AsyncApp, Context, Entity, Window};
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
/// A program can save a reply a moment after its turn ended.
const SAVING: Duration = Duration::from_secs(2);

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

pub(super) fn saved_agent(program: Program) -> history::Agent {
    match program {
        Program::Claude => history::Agent::Claude,
        Program::Codex => history::Agent::Codex,
        Program::OpenCode => history::Agent::OpenCode,
        Program::Antigravity => history::Agent::Antigravity,
    }
}

/// The conversation of an agent. This reads files.
fn conversation(agent: &wire::Agent, socket: &str) -> Option<gladterm_control::Conversation> {
    let check = match agent.log(socket) {
        Some((log, reader)) => Check::Note(log.parent()?.to_owned(), reader),
        None => {
            let name = agent.agent.clone()?;
            let group = agent.target()?.group;
            if Harness::in_terminal(&name)? == Harness::Agy {
                let agy = Agy::locate(group, Phase::Unknown)?;
                return Some(gladterm_control::Conversation {
                    agent: name,
                    entry: String::new(),
                    unasked: false,
                    id: agy.id()?.into(),
                    argv: vec![],
                    directory: agy.folder().into(),
                    launcher: false,
                });
            }
            Check::Process(group, name)
        }
    };
    check.read().flatten()
}

/// The messages of a conversation in the files of its program. Chat over ACP
/// has the newest ones itself.
fn transcript(
    agent: &wire::Agent,
    conversation: &gladterm_control::Conversation,
) -> Option<Transcript> {
    if conversation.agent == Harness::Agy.program() {
        // The process names its file, wherever the user keeps it.
        let agy = Agy::locate(agent.target()?.group, Phase::Unknown)?;
        return (agy.id()? == conversation.id)
            .then(|| saved::antigravity(agy.log()))
            .flatten();
    }
    conversation.acp().is_none().then_some(())?;
    Some(saved::find(&[&conversation.id], &RUNNING).pop()?.transcript)
}

/// The title in the history of the same agent. Another one can use the same ID.
fn title_of(
    titles: &[(gladterm_control::Conversation, Option<String>)],
    shown: &gladterm_control::Conversation,
) -> Option<String> {
    // The history of OpenCode has the sessions of its terminal and of ACP.
    let program = |c: &gladterm_control::Conversation| c.acp().unwrap_or(&c.agent).to_owned();
    let (_, title) = titles.iter().find(|(saved, _)| {
        saved.id == shown.id && (saved.unique() || program(saved) == program(shown))
    })?;
    title.clone()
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
    Split(New),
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
        // An older service can have had the same number.
        let (_, instance) = self.service().ok()?;
        let mut found: Vec<_> = Some(self)
            .into_iter()
            .chain(self.other_windows(cx))
            .flat_map(|tabs| tabs.pages.iter().map(|(_, page)| page))
            .filter(|page| {
                let page = page.read(cx);
                page.route.host().is_none()
                    && page.view.id == session
                    && page.view.instance == instance
            })
            .collect();
        found.sort_by_key(|page| {
            let page = page.read(cx);
            // A lost connection controls nothing any more.
            page.view.watching() || page.view.closed()
        });
        found.first().map(|page| (*page).clone())
    }

    fn spot(
        &self,
        order: &Order,
        side: Option<Direction>,
        beside: Option<u64>,
        detached: bool,
        w: &Window,
        cx: &App,
    ) -> Result<Spot> {
        if detached && (side.is_some() || beside.is_some() || order.focus) {
            return Err(Failure::usage(
                "--detached opens no pane. Leave out --split, --beside and --focus.",
            )
            .into());
        }
        let Some(side) = side else {
            if beside.is_some() {
                return Err(Failure::usage("Choose the side of --beside with --split.").into());
            }
            return Ok(if detached { Spot::Detached } else { Spot::Tab });
        };
        let selected = || self.groups.get(self.group).map(|group| group.selected);
        let new = New {
            beside: beside
                .or(order.caller)
                .or_else(selected)
                .ok_or_else(|| Failure::missing("There is no pane to split. Leave out --split."))?,
            side,
            size: None,
            whole: false,
            focus: order.focus,
        };
        self.divide_for(new, NEW, w, cx)?;
        Ok(Spot::Split(new))
    }

    /// Show a started agent. A pane to split that is gone by now stops it.
    fn show_agent(
        &mut self,
        spot: Spot,
        focus: bool,
        session: wire::Session,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<u64>> {
        let route = self.primary.clone();
        Ok(match spot {
            Spot::Detached => None,
            Spot::Tab => {
                let key = self.insert_quietly(route, session, w, cx);
                self.add_tab_quietly(Group::new(key), None, focus, w, cx);
                Some(key)
            }
            Spot::Split(new) => Some(self.insert_beside(new, route, session, true, w, cx)?),
        })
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
                if message.is_some() && terminal::only(&name) {
                    return Err(Failure::usage(format!(
                        "{name} runs in a terminal without Chat. Leave out --message and use terminal send."
                    ))
                    .into());
                }
                let spot = self.spot(order, split, beside, detached, w, cx)?;
                let patience = seconds(timeout)?.unwrap_or(Duration::from_secs_f64(START));
                let quiet = self.new_agent(name, model, cwd.map(|dir| dir.0), order, cx)?;
                self.start_agent(quiet, message, patience, spot, order.focus, w, cx)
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
                self.message_agent(order, text, wait, limit, w, cx)
            }
            InWindow::Draft { text, replace } => self.draft_command(&text, replace, order, w, cx),
            InWindow::View { view } => self.view_command(view, order, w, cx),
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
                let asked = order.receiver.clone();
                let page = self.session_page(id, cx).map(|page| page.downgrade());
                let (socket, instance) = self.service()?;
                let work = cx.spawn(async move |_, cx| {
                    let mut agent = Recipient::open(page, socket, instance, id, cx).await?;
                    agent.only(asked);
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
                let spot = self.spot(order, split, beside, detached, w, cx)?;
                self.resume_saved(conversation, closed_elsewhere, spot, order.focus, w, cx)
            }
            InWindow::Conversations {
                agent,
                directory,
                limit,
            } => Answer::background(
                async move {
                    let root = directory.map(|dir| PathBuf::from(dir.0));
                    let limit = limit.unwrap_or(20);
                    let agent = agent.map(saved_agent);
                    let (mut list, problem) = saved::list(agent, root.as_deref(), &RUNNING);
                    let conversations = list
                        .by_ref()
                        .take(limit)
                        .map(|saved| {
                            let info = saved.info(&RUNNING);
                            SavedConversation {
                                conversation: saved.conversation.id,
                                agent: saved.agent.program().into(),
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
                        warning: problem.map(|problem| problem.to_string()),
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
                            saved.agent.program().into(),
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
            .filter(|(_, page)| {
                let page = page.read(cx);
                page.route.host().is_none() && page.view.instance == instance
            })
            .map(|(key, page)| (page.read(cx).view.id, *key))
            .collect();
        Answer::background(
            async move {
                let overview = wire::overview(&socket, &instance).await?;
                let mut service = wire::Agents::open(&socket, &instance).await?;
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
                let titles: Vec<_> = saved::find(&ids, &RUNNING)
                    .into_iter()
                    .map(|saved| {
                        let title = saved.info(&RUNNING).title;
                        (saved.conversation, title)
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
                        let title = conversation.as_ref().and_then(|c| title_of(&titles, c));
                        let id = conversation.map(|c| c.id).filter(|id| !id.is_empty());
                        AgentInfo {
                            session,
                            pane: panes.get(&session).copied(),
                            agent: agent.agent.unwrap_or_default(),
                            state,
                            source,
                            certain,
                            directory,
                            title,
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
        order: &Order,
        text: String,
        wait: bool,
        limit: Option<Duration>,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let id = order.session()?;
        let asked = order.receiver.clone();
        let page = self.session_page(id, cx).map(|page| page.downgrade());
        let (socket, instance) = self.service()?;
        let work = cx.spawn_in(w, async move |_, cx| {
            let mut agent = Recipient::open(page, socket.clone(), instance, id, cx).await?;
            agent.only(asked);
            let before = agent.look().await?;
            if wait && before.state == State::Working {
                return Err(Failure::denied(
                    "The agent is working, so the reply could belong to another message. Nothing was sent. Wait first with agent wait, or leave out --wait.",
                )
                .into());
            }
            let mark = if wait {
                let (before, socket) = (before.clone(), socket.clone());
                cx.background_spawn(async move { Mark::set(&before, &socket) })
                    .await
            } else {
                None
            };
            let sent = agent
                .send(&text, Duration::from_secs_f64(PATIENCE), cx)
                .await?;
            let until = limit.map(|limit| Instant::now() + limit);
            let mut reply = None;
            if wait {
                reply = agent.finish(&sent, until).await?;
            }
            let now = agent.look_after(MESSAGE_SENT).await?;
            if wait && reply.is_none() && !sent.confirmed {
                let late = late_reply(now.clone(), socket, mark, &sent, cx);
                reply = limited(until, late).await?;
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
        let (socket, instance) = self.service()?;
        let work = cx.spawn(async move |_, cx| {
            let agent = wire::Agents::open(&socket, &instance)
                .await?
                .get(id)
                .await?;
            let Some(name) = agent.agent.clone() else {
                return Err(Failure::missing(format!(
                    "No agent runs in session {id}. Use terminal read for other programs."
                ))
                .into());
            };
            let find = async move {
                let known = conversation(&agent, &socket).map(|conversation| {
                    let saved = transcript(&agent, &conversation);
                    (conversation.id, saved)
                });
                (agent.log(&socket), known)
            };
            let (log, known) = cx.background_spawn(find).await;
            let (conversation, saved) = known.unzip();
            let transcript = if let Some(saved) = saved.flatten() {
                saved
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
        quiet: Quiet,
        message: Option<String>,
        patience: Duration,
        spot: Spot,
        focus: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let (socket, instance) = self.service()?;
        let name = quiet.agent.clone().unwrap_or_default();
        let show = cx.spawn_in(w, async move |tabs, cx| {
            // The message is for the program that this name stands for now.
            let entry = cx.background_spawn(async move { acp::pick(&name) }).await?;
            let quiet = Quiet {
                entry: Some(entry),
                ..quiet
            };
            if let Some(dir) = quiet.cwd.clone() {
                // A network folder can take long to answer.
                let path = PathBuf::from(&dir);
                if !cx.background_spawn(async move { path.is_dir() }).await {
                    return Err(Failure::missing(format!("There is no folder {dir}.")).into());
                }
            }
            let start = tabs.update_in(cx, |tabs, w, cx| tabs.start_quietly(quiet, w, cx))?;
            let (_, session) = start.await?;
            let id = session.id;
            tabs.update_in(cx, |tabs, w, cx| {
                let pane = tabs.show_agent(spot, focus, session, w, cx)?;
                let page = pane.and_then(|pane| Some(tabs.terminal_in(pane)?.downgrade()));
                anyhow::Ok((id, pane, page))
            })?
        });
        let show = Self::settle(show, cx);
        let work = cx.spawn(async move |_, cx| {
            let (id, pane, page) = show.await?;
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
                let sent = deliver.await.map_err(|e| unsent(id, e))?;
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
        focus: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let work = cx.spawn_in(w, async move |tabs, cx| {
            let saved = cx.background_spawn(async move { find_saved(&id) }).await?;
            let conversation = saved.conversation;
            let start = tabs.update_in(cx, |tabs, w, cx| {
                tabs.continue_conversation(conversation.clone(), confirmed, w, cx)
            })??;
            let session = start.await?;
            let id = session.id;
            let pane = tabs.update_in(cx, |tabs, w, cx| {
                let pane = tabs.show_agent(spot, focus, session, w, cx)?;
                if let Some(pane) = pane {
                    let font = grid::Metrics::configured(cx, None).font as u8;
                    let saved = Sleeping::new(conversation, true, font);
                    tabs.watch_resumed(pane, saved.into(), w, cx);
                }
                anyhow::Ok(pane)
            })??;
            Ok(Started {
                session: id,
                pane,
                delivery: None,
            })
        });
        Answer::later(Self::settle(work, cx), cx)
    }

    /// What starts an agent in the folder of the caller, else of the active
    /// local terminal.
    fn new_agent(
        &self,
        name: String,
        model: Option<String>,
        cwd: Option<String>,
        order: &Order,
        cx: &App,
    ) -> Result<Quiet> {
        if let Some(model) = &model {
            // An ACP agent of this name would start instead of the program.
            let agent = Kind::Tui.resolve(&name);
            let agent = agent.filter(|_| !Kind::Acp.known(&name));
            let program = agent.and_then(|agent| terminal::family(&agent.program));
            if program.and_then(Harness::followed).is_none() {
                return Err(Failure::usage("Only claude and codex accept --model.").into());
            }
            // It becomes an argument of the original program.
            if model.is_empty() || model.starts_with('-') || model.contains(char::is_control) {
                return Err(Failure::usage("Use the name of a model.").into());
            }
        }
        let origin = order
            .caller
            .and_then(|pane| self.origin_of(pane, cx))
            .unwrap_or_else(|| self.launch_origin(cx));
        if origin.route.host().is_some() {
            return Err(Failure::denied(
                "The active terminal belongs to another host. Use gladterm there.",
            )
            .into());
        }
        Ok(Quiet {
            origin: Some(origin),
            agent: Some(name),
            argv: model
                .map(|model| vec!["--model".into(), model])
                .unwrap_or_default(),
            cwd,
            ..Default::default()
        })
    }
}

/// The agent runs even if its first message did not arrive for certain.
fn unsent(session: u64, e: Failure) -> Failure {
    let what = match e.code {
        Code::Unknown => "it is unknown whether its first message arrived",
        _ => "its first message did not arrive",
    };
    let text = format!(
        "The agent runs in session {session}, but {what}. {}",
        e.message
    );
    Failure::new(e.code, text)
}

fn delivery(confirmed: bool) -> &'static str {
    if confirmed { "confirmed" } else { "written" }
}

fn installed() -> InstalledList {
    let found = acp::installed();
    InstalledList {
        agents: found
            .tiles()
            .flat_map(Tile::commands)
            .map(|agent| InstalledAgent {
                command: hide_secrets(&agent.command),
                ..agent
            })
            .collect(),
        warning: found.error,
    }
}

fn find_saved(id: &str) -> Result<saved::Saved, Failure> {
    saved::find(&[id], &RUNNING).pop().ok_or_else(|| {
        Failure::missing(format!(
            "No saved conversation {id:?} of Claude Code, Codex, OpenCode or Antigravity. See agent conversations."
        ))
    })
}

/// The end of the saved conversation before a message was sent.
struct Mark {
    conversation: String,
    end: u64,
}

fn saved_messages(agent: &wire::Agent, socket: &str) -> Option<(String, Option<Transcript>)> {
    let conversation = conversation(agent, socket)?;
    let saved = transcript(agent, &conversation);
    Some((conversation.id, saved))
}

impl Mark {
    fn set(agent: &wire::Agent, socket: &str) -> Option<Self> {
        let (conversation, saved) = saved_messages(agent, socket)?;
        let end = saved.map_or(Some(0), |saved| Reader::whole(saved).end().ok())?;
        Some(Self { conversation, end })
    }
}

/// The reply in the file of the conversation, if no event log has it. Without a
/// mark the message started the conversation.
async fn late_reply(
    agent: wire::Agent,
    socket: String,
    mark: Option<Mark>,
    sent: &Delivered,
    cx: &AsyncApp,
) -> Result<Option<String>, Failure> {
    let find = async move { saved_messages(&agent, &socket) };
    let Some((conversation, Some(transcript))) = cx.background_spawn(find).await else {
        return Err(unknown("GladTerm cannot read the replies of this agent"));
    };
    let before = mark.as_ref().map(|mark| mark.conversation.as_str());
    sent.went_to(&conversation, before)?;
    let mut at = mark.map_or(0, |mark| mark.end);
    let mut saved = SavedReply::default();
    let mut last = None;
    let until = Instant::now() + SAVING;
    loop {
        let from = transcript.clone();
        let read = async move { Reader::whole(from).newer(at, &RUNNING) };
        let page = cx.background_spawn(read).await;
        let page = page.map_err(|e| unknown(&e.to_string()))?;
        let mut now = saved.clone();
        for entry in &page.entries {
            now.take(sent, entry)?;
        }
        if let Some(next) = page.next {
            (at, saved) = (next, now);
            continue;
        }
        // The program can still write the last part. Only this page is read again.
        if now.text.is_some() && now.text == last || Instant::now() >= until {
            return now.end();
        }
        last = now.text;
        Timer::after(Duration::from_millis(200)).await;
    }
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
    fn an_unknown_first_message_is_not_reported_as_lost() {
        let text = |code| unsent(3, Failure::new(code, "Why.")).message;
        let (unknown, denied) = (text(Code::Unknown), text(Code::Denied));
        assert!(unknown.contains("unknown whether") && !unknown.contains("did not arrive"));
        assert!(denied.contains("did not arrive") && denied.contains("session 3"));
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
    #[test]
    fn a_title_belongs_to_the_agent_that_saved_it() {
        let shown = |agent: &str, id: &str| -> gladterm_control::Conversation {
            let value = serde_json::json!({
                "agent": agent, "id": id, "directory": "/work", "launcher": true,
            });
            serde_json::from_value(value).unwrap()
        };
        let uuid = "0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f01";
        let titles = [
            (shown("acp:opencode", "ses_1"), Some("One".to_owned())),
            (shown("claude", uuid), Some("Two".to_owned())),
        ];
        let title = |agent, id| title_of(&titles, &shown(agent, id));
        assert_eq!(title("acp:goose", "ses_1"), None);
        // Several sessions can show it.
        for agent in ["opencode", "acp:opencode", "opencode"] {
            assert_eq!(title(agent, "ses_1").as_deref(), Some("One"));
        }
        for agent in ["claude", "acp:claude"] {
            assert_eq!(title(agent, uuid).as_deref(), Some("Two"));
        }
    }
}
