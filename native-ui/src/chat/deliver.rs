//! Messages from the command line. The checks and the only write are those of
//! Send in Chat. The conversation does not have to be visible, and an agent
//! without a pane gets a connection of its own.
use super::*;
use crate::{
    feed::{Log, Review},
    overview::State,
    platform::transcript::Session,
    wire::{self, Access, Agents, View},
};
use async_io::Timer;
use futures_lite::future;
use gladterm_control::commands::{Code, Failure};
use gpui::{AsyncApp, WeakEntity};
use std::{cell::RefCell, path::PathBuf};

/// How long to look for the report of a message that was written.
const REPORT: Duration = Duration::from_secs(5);
/// A program repaints between the check and the write.
const AGAIN: Duration = Duration::from_millis(60);
/// An agent without an event log is only seen on its screen.
const LOOK: Duration = Duration::from_millis(500);
/// How often to ask whether an agent with an event log still runs.
const ALIVE: Duration = Duration::from_secs(2);
/// How long to look for the start of a turn that no event log reports.
const QUIET: Duration = Duration::from_secs(10);

thread_local! {
    /// Sessions that get a message right now.
    static SENDING: RefCell<Vec<(String, u64)>> = const { RefCell::new(vec![]) };
}

/// Two messages at once could both find the same empty prompt.
struct Turn(String, u64);

impl Turn {
    fn take(instance: &str, id: u64) -> Result<Self, Failure> {
        SENDING.with_borrow_mut(|all| {
            if all.iter().any(|(i, n)| i == instance && *n == id) {
                return Err(Failure::denied(
                    "Another command sends a message to this agent now. Nothing was sent.",
                ));
            }
            all.push((instance.to_owned(), id));
            Ok(Self(instance.to_owned(), id))
        })
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        SENDING.with_borrow_mut(|all| all.retain(|(i, n)| *i != self.0 || *n != self.1));
    }
}

/// Who may write to the terminal.
enum Link {
    Page(WeakEntity<Client>),
    Own(
        View,
        #[allow(dead_code)] async_channel::Receiver<Result<Frame, String>>,
    ),
}

/// An agent in a session of the local service.
pub(crate) struct Recipient {
    socket: String,
    instance: String,
    id: u64,
    link: Link,
    service: Agents,
    log: Option<Log>,
    /// The event log and its reader, as the last look at the agent found them.
    events: Option<(PathBuf, String)>,
}

/// A message that arrived.
pub(crate) struct Delivered {
    /// The agent itself reported the message.
    pub confirmed: bool,
    /// Commands open a picker or act at once. They start no turn.
    turn: bool,
    /// The conversation that got it.
    session: Option<SessionKey>,
    /// How many prompts and which view there were before.
    prompts: usize,
    view: usize,
    notice: Option<(u64, State)>,
}

enum Attempt {
    Done(Delivered),
    /// A hook accepted the text. It can take longer than the prompt may.
    Checked,
    /// Nothing was written. The reason can pass in a moment.
    Later(Failure),
}

fn later(reason: impl Into<String>) -> Result<Attempt, Failure> {
    Ok(Attempt::Later(Failure::denied(reason)))
}

/// What the helper did with a command. Only a certain refusal may say so,
/// because a script can repeat it.
fn accepted(reply: std::io::Result<acp::Reply>) -> Result<(), Failure> {
    match reply {
        Ok(acp::Reply::Accepted) => Ok(()),
        Ok(acp::Reply::Rejected(reason) | acp::Reply::Busy(reason)) => Err(Failure::denied(reason)),
        Ok(acp::Reply::Unknown) => Err(unknown("no answer in time")),
        Ok(_) => Err(unknown("unexpected reply")),
        Err(e) => Err(unknown(&e.to_string())),
    }
}

/// The last text of the agent between this prompt and the next one.
fn reply_to(prompt: usize, messages: Vec<crate::history::Message>) -> Option<String> {
    let earlier = |m: &crate::history::Message| m.prompt.is_some_and(|n| n <= prompt);
    let start = messages.iter().rposition(earlier).map_or(0, |i| i + 1);
    let reply = messages.into_iter().skip(start);
    reply
        .take_while(|m| m.prompt.is_none())
        .map(|m| m.text)
        .filter(|text| !text.trim().is_empty())
        .last()
}

fn unknown(reason: &str) -> Failure {
    Failure::new(
        Code::Unknown,
        format!(
            "The result is unknown ({reason}). Read the terminal before you continue. Do not send the message again."
        ),
    )
}

/// The service did not say how the agent is after `sent` arrived.
fn lost(e: std::io::Error, sent: &str) -> Failure {
    if Failure::before(e).code == Code::Missing {
        return Failure::missing(format!("{sent}, but the terminal was closed."));
    }
    Failure::new(
        Code::Unknown,
        format!(
            "{sent}, but the service does not answer. Do not send it again. Check it with agent read."
        ),
    )
}

/// An agent that just started runs even if its first message cannot be sent.
fn unsent(e: std::io::Error) -> Failure {
    Failure::without(e, "Nothing was sent.")
}

fn failed(error: impl std::fmt::Display) -> Failure {
    Failure::new(Code::Failed, error.to_string())
}

const APPROVAL: &str =
    "The agent waits for the user's approval. Only the user can answer it in the window.";
const BUSY_AGENT: &str =
    "The agent is working. Wait for it with agent wait or stop it with agent interrupt.";
pub(crate) const WATCHING: &str =
    "This window only watches the terminal. Take control in the window first.";
pub(crate) const MESSAGE_SENT: &str = "The message was sent";
pub(crate) const WRITING: &str = "The user is writing to this agent.";
const ENDED: &str = "The message was sent, but the agent ended.";
const CLOSED: &str = "The pane of this agent was closed.";

/// Why the log allows no message now. The service saw no request before, so
/// this one is new. Its dialog can open while the prompt still looks empty.
pub(crate) fn log_blocker(state: &Conversation, claude: bool) -> Option<&'static str> {
    if state.permission {
        Some(APPROVAL)
    } else if !state.idle && !claude {
        Some("The agent is not ready for a message yet.")
    } else {
        None
    }
}

/// Give up a wait. The message itself stays delivered.
async fn limited<T>(
    until: Option<Instant>,
    work: impl Future<Output = Result<T, Failure>>,
) -> Result<T, Failure> {
    let limit = async {
        match until {
            Some(until) => Timer::at(until).await,
            None => future::pending().await,
        };
        Err(Failure::new(
            Code::Timeout,
            "The message was sent, but the turn did not end within the time limit. Continue with agent wait and agent read.",
        ))
    };
    future::or(work, limit).await
}

impl Recipient {
    /// `page` is the pane that controls the session, if one of our windows has it.
    pub async fn open(
        page: Option<WeakEntity<Client>>,
        socket: String,
        instance: String,
        id: u64,
        cx: &AsyncApp,
    ) -> Result<Self, Failure> {
        let link = match page {
            Some(page) => Link::Page(page),
            None => {
                // Fails if another client controls the terminal.
                let session = wire::Session::connect(&socket, id, Access::Control, Some(&instance))
                    .await
                    .map_err(unsent)?;
                let (view, _, updates) = session.start(cx.background_executor());
                view.set_pacing(false, None);
                Link::Own(view, updates)
            }
        };
        Ok(Self {
            service: Agents::open(&socket, &instance).await.map_err(unsent)?,
            socket,
            instance,
            id,
            link,
            log: None,
            events: None,
        })
    }

    fn view<T>(&self, cx: &AsyncApp, work: impl FnOnce(&View) -> T) -> Result<T, Failure> {
        match &self.link {
            Link::Own(view, _) => Ok(work(view)),
            Link::Page(page) => page
                .read_with(cx, |page, _| work(&page.view))
                .map_err(|_| Failure::missing(CLOSED)),
        }
    }

    /// The agent before anything was sent.
    pub async fn look(&mut self) -> Result<wire::Agent, Failure> {
        self.service.get(self.id).await.map_err(unsent)
    }

    /// The agent after `sent` arrived, such as the message. A connection that
    /// fails now must not look as if nothing happened.
    pub async fn look_after(&mut self, sent: &str) -> Result<wire::Agent, Failure> {
        self.service.get(self.id).await.map_err(|e| lost(e, sent))
    }

    /// The screen before anything was sent.
    async fn screen(&self) -> Result<Frame, Failure> {
        wire::screen(&self.socket, &self.instance, self.id)
            .await
            .map_err(unsent)
    }

    /// Whether the user is busy in this pane.
    fn check_page(&self, cx: &AsyncApp) -> Result<(), Failure> {
        let Link::Page(page) = &self.link else {
            return Ok(());
        };
        page.read_with(cx, |page, cx| {
            Err(Failure::denied(if page.view.watching() {
                WATCHING
            } else if matches!(page.mode, Mode::Disconnected) {
                "The pane lost its connection. Reconnect it in the window first."
            } else if page.conversation.has_draft(cx) {
                "The user has an unsent draft for this agent in Chat."
            } else if page.busy(cx) || page.chat.as_ref().is_some_and(|chat| chat.sending) {
                WRITING
            } else {
                return Ok(());
            }))
        })
        .map_err(|_| Failure::missing(CLOSED))?
    }

    /// The state of the agent, or why it takes no message at all.
    async fn check_agent(&mut self) -> Result<wire::Agent, Failure> {
        let agent = self.look().await?;
        match agent.state {
            State::Exited => Err(Failure::missing("The program in this session ended.")),
            State::Approval | State::Blocked => Err(Failure::denied(APPROVAL)),
            _ if agent.agent.is_none() => Err(Failure::denied(
                "No agent runs in this session. Use terminal send for other programs.",
            )),
            _ => Ok(agent),
        }
    }

    async fn read_log(&mut self, agent: &wire::Agent, cx: &AsyncApp) -> Result<bool, Failure> {
        if let Some(log) = &mut self.log {
            log.catch_up().map_err(failed)?;
        } else if let Some((path, reader)) = agent.log(&self.socket) {
            // The launcher creates it in its first moments.
            if !path.exists() {
                return Ok(false);
            }
            let log = Log::open(path.clone(), reader.clone(), cx.background_executor()).await;
            self.log = Some(log.map_err(failed)?);
            self.events = Some((path, reader));
        }
        Ok(true)
    }

    fn profile(&self, agent: &wire::Agent) -> Option<Profile> {
        let reader = agent.log(&self.socket).map(|(_, reader)| reader);
        let loaded = self.log.as_ref().and_then(|log| log.profile.as_ref());
        if let Some(p) = loaded {
            return Some(Profile {
                title: p.title.clone(),
                program: p.program.clone(),
                detector: p.detector.clone(),
            });
        }
        match reader {
            Some(reader) => Chat::new(&reader, None).map(|chat| chat.harness),
            None => Harness::in_terminal(agent.agent.as_deref()?).map(Profile::native),
        }
    }

    /// Send a message once. Until `patience` ends, look again for an empty
    /// prompt, but never after a byte could have been written.
    pub async fn send(
        &mut self,
        text: &str,
        patience: Duration,
        cx: &mut AsyncApp,
    ) -> Result<Delivered, Failure> {
        let _turn = Turn::take(&self.instance, self.id)?;
        let mut until = Instant::now() + patience;
        let mut checked = false;
        let mut place = None;
        loop {
            match self.attempt(text, &mut checked, &mut place, cx).await? {
                Attempt::Done(delivered) => return Ok(delivered),
                Attempt::Checked => until = Instant::now() + patience,
                Attempt::Later(reason) if Instant::now() >= until => return Err(reason),
                Attempt::Later(_) => {
                    Timer::after(AGAIN).await;
                }
            }
        }
    }

    async fn attempt(
        &mut self,
        text: &str,
        checked: &mut bool,
        place: &mut Option<Place>,
        cx: &mut AsyncApp,
    ) -> Result<Attempt, Failure> {
        self.check_page(cx)?;
        // Look at the screen first. A later change makes the service refuse.
        let frame = self.screen().await?;
        let agent = self.check_agent().await?;
        if !self.read_log(&agent, cx).await? {
            return later("The agent is still starting.");
        }
        // The program can open another conversation between two attempts.
        if let Some(log) = &self.log {
            if place.is_some_and(|place| log.state.moved(place)) {
                return Err(Failure::denied(CONVERSATION_CHANGED));
            }
            // OpenCode reports what it shows a moment after it started.
            if log.view != 0 || log.state.session.is_some() {
                *place = Some(log.state.place());
            }
        }
        let session = place.and_then(|place| place.session);
        let Some(profile) = self.profile(&agent).filter(|p| !p.draft_only()) else {
            return Err(Failure::denied(
                "GladTerm cannot check the prompt of this program. Read it with terminal read and use terminal send.",
            ));
        };
        let native = match profile.detector {
            Detector::Native(harness) => Some(harness),
            _ => None,
        };
        let text = profile.message(text).map_err(Failure::usage)?;
        let command = profile.is_command(&text);

        if agent.state == State::Working && native != Some(Harness::Claude) {
            return Err(Failure::denied(BUSY_AGENT));
        }
        let (mut index, mut notices) = (0, 0);
        if let Some(log) = &self.log {
            index = log.state.prompts;
            notices = log.state.notices;
            if log.running && !log.state.permission {
                return Err(Failure::denied(BUSY_AGENT));
            }
            if let Some(reason) = log_blocker(&log.state, native == Some(Harness::Claude)) {
                return later(reason);
            }
        }
        if !*checked {
            let reply = match &self.log {
                Some(log) => log
                    .channel
                    .as_ref()
                    .filter(|channel| channel.hooked)
                    .map(|channel| channel.check(text.clone()))
                    .transpose()
                    .map_err(failed)?,
                // No Chat of this program has to be open.
                None => Some(crate::worker::check_prompt(&profile.program, text.clone())),
            };
            *checked = true;
            if let Some(reply) = reply {
                match reply.recv().await {
                    Ok(Ok(new)) if new == text => return Ok(Attempt::Checked),
                    Ok(Ok(new)) => {
                        return Err(Failure::denied(format!(
                            "A hook changes this message, so nothing was sent. Review its text and send that: {new}"
                        )));
                    }
                    Ok(Err(reason)) => {
                        return Err(Failure::denied(format!(
                            "A hook refused this message. {reason}"
                        )));
                    }
                    Err(_) => return Err(failed("The hook stopped. Nothing was sent.")),
                }
            }
        }
        let Some(target) = agent.target().cloned() else {
            return later("The agent is still starting.");
        };
        let view = self.log.as_ref().map(|log| log.view);
        let direct = match view.filter(|_| profile.is_opencode() && session.is_some()) {
            Some(view) => Some(acp::Command::Send {
                view,
                text: text.clone(),
            }),
            None => profile.is_acp().then(|| acp::Command::Prompt {
                after: index,
                text: text.clone(),
            }),
        };
        if let Some(command) = direct {
            let Some(helper) = profile.helper(&target) else {
                return later("The agent is still starting.");
            };
            return self
                .send_direct(&agent, helper, command, index, text, cx)
                .await;
        }
        if target.program != profile.program {
            return later("Another program runs in front of the agent.");
        }
        match profile.prompt_blocker(&frame) {
            None => {}
            Some(Blocker::OriginalDraft(_)) => {
                return Err(Failure::denied(
                    "The terminal of the agent has an unsent draft. Nothing was typed.",
                ));
            }
            Some(Blocker::Paused(_)) => {
                return later(
                    "The agent shows no empty prompt. It can have a draft or an open dialog. Nothing was typed. Read the terminal.",
                );
            }
        }
        if native == Some(Harness::Codex) && index == 0 {
            // Codex can show a valid prompt while it still draws its welcome.
            Timer::after(Duration::from_millis(180)).await;
            let now = self.screen().await?;
            if now.seq != frame.seq {
                return later("The agent is still starting.");
            }
        }
        if native == Some(Harness::Claude) {
            let group = target.group;
            let strays = cx.background_spawn(async move { Claude::strays(group) });
            if strays.await {
                return later(CONVERSATION_CHANGED);
            }
        }
        let review = match (&self.log, native) {
            (Some(log), _) => log.revision.clone(),
            (None, Some(harness @ (Harness::Claude | Harness::Agy))) => {
                let group = target.group;
                let phase = match harness {
                    Harness::Agy => super::agy_phase(&frame),
                    _ => Phase::Unknown,
                };
                let session = cx
                    .background_spawn(async move { Session::locate(harness, group, phase) })
                    .await
                    .unwrap_or_default();
                // The dialog can open while the prompt still looks empty.
                if session.as_ref().is_some_and(|s| s.dialog().is_some()) {
                    return later(APPROVAL);
                }
                session.map(|session| Review::Transcript(session.into()))
            }
            (None, _) => Some(Review::Viewport(frame.seq)),
        };
        let Some(review) = review else {
            return later("The agent is not ready for a message yet.");
        };
        // The service compares the log only for the native programs.
        if let (None, Review::Log(revision), Some((path, _))) =
            (native, &review, agent.log(&self.socket))
            && !revision.matches(&path)
        {
            return later("The agent is not ready for a message yet.");
        }
        let data = format!("\x1b[200~{text}\x1b[201~\r").into_bytes();
        self.check_page(cx)?;
        let write = self.view(cx, |view| match native {
            Some(harness) => view.prompt(data, target, harness, &frame, review, false, true),
            None => view.guarded(data, frame.seq, Some(target)),
        })?;
        let reply = write.map_err(|e| failed(format!("Nothing was sent. {e}")))?;
        match reply.recv().await {
            Ok(Ok(_)) => {}
            Ok(Err(reason)) if refused_before_writing(&reason).is_some() => {
                return later(
                    "The screen of the agent keeps changing, so nothing was sent. Try again later.",
                );
            }
            Ok(Err(reason)) if reason == RELEASED => return Err(Failure::denied(WATCHING)),
            Ok(Err(reason)) if reason.starts_with("Foreground application changed") => {
                return later("Another program runs in front of the agent.");
            }
            Ok(Err(reason)) => return Err(unknown(&reason)),
            Err(_) => {
                if let Link::Page(page) = &self.link {
                    let _ = page.update(cx, |page, _| page.unconfirmed = true);
                }
                return Err(unknown("the connection was lost"));
            }
        }
        let confirmed = !command && self.reported(&text, index, notices).await;
        if confirmed
            && self
                .log
                .as_ref()
                .is_some_and(|l| l.state.prompts > index && !l.state.left(session))
        {
            self.show_in_chat(index, text, cx);
        } else {
            // Until the program repaints, its prompt still looks empty.
            self.repainted(frame.seq).await;
        }
        Ok(Attempt::Done(Delivered {
            confirmed,
            turn: !command,
            session,
            prompts: index,
            view: view.unwrap_or_default(),
            notice: agent.notice,
        }))
    }

    async fn send_direct(
        &mut self,
        agent: &wire::Agent,
        helper: u32,
        command: acp::Command,
        after: usize,
        text: String,
        cx: &mut AsyncApp,
    ) -> Result<Attempt, Failure> {
        let Some((path, _)) = agent.log(&self.socket) else {
            return later("The agent is still starting.");
        };
        // The user can have taken or lost the terminal in the meantime.
        self.check_page(cx)?;
        let view = self.log.as_ref().map_or(0, |log| log.view);
        accepted(wire::acp(&path, helper, &command).await)?;
        self.reported(&text, after, 0).await;
        self.show_in_chat(after, text, cx);
        Ok(Attempt::Done(Delivered {
            confirmed: true,
            turn: true,
            session: self.log.as_ref().and_then(|log| log.state.session),
            prompts: after,
            view,
            notice: agent.notice,
        }))
    }

    /// Whether the log shows a new prompt soon.
    async fn reported(&mut self, text: &str, index: usize, notices: usize) -> bool {
        let Some(log) = &mut self.log else {
            return false;
        };
        let report = async {
            while !log.state.took(text, index, notices) {
                if log.next().await.is_err() {
                    return false;
                }
            }
            true
        };
        future::or(report, async {
            Timer::after(REPORT).await;
            false
        })
        .await
    }

    /// Wait a moment for output after a write.
    async fn repainted(&self, seq: u64) {
        let until = Instant::now() + Duration::from_secs(1);
        while Instant::now() < until
            && let Ok(now) = wire::screen(&self.socket, &self.instance, self.id).await
            && now.seq == seq
        {
            Timer::after(AGAIN).await;
        }
    }

    /// The log never holds the text of a prompt. Tell the Chat of this pane.
    fn show_in_chat(&self, index: usize, text: String, cx: &mut AsyncApp) {
        if let Link::Page(page) = &self.link {
            let _ = page.update(cx, |page, _| {
                if let Some(chat) = &mut page.chat {
                    chat.remember(index, text);
                    if chat.sent.len() > 32 {
                        chat.sent.pop_front();
                    }
                }
            });
        }
    }

    /// Wait for the end of the turn that a message started. Returns the reply
    /// if the event log has it.
    pub async fn finish(
        &mut self,
        sent: &Delivered,
        until: Option<Instant>,
    ) -> Result<Option<String>, Failure> {
        const ASKED: &str = "The message was sent. The agent now waits for the user's approval. Only the user can answer it in the window.";
        const LEFT: &str = "the agent opened another conversation";
        if !sent.turn {
            // Wrong arguments would invite the caller to send it again.
            return Err(Failure::new(
                Code::Unknown,
                "The command was sent. It starts no turn to wait for. Do not send it again. Read the terminal.",
            ));
        }
        // Only to write. The user can take the terminal while the agent works.
        if matches!(self.link, Link::Own(..)) {
            self.link = Link::Page(WeakEntity::new_invalid());
        }
        if sent.confirmed
            && let Some(log) = &mut self.log
        {
            let (service, id) = (&mut self.service, self.id);
            let (socket, events) = (&self.socket, &self.events);
            return limited(until, async {
                loop {
                    if log.state.left(sent.session) {
                        return Err(unknown(LEFT));
                    }
                    match log.state.activity() {
                        State::Approval => return Err(Failure::denied(ASKED)),
                        State::Ready | State::Failed | State::Interrupted => break,
                        State::Unavailable => {
                            return Err(unknown("the agent reports no events any more"));
                        }
                        _ => {
                            let news = async { Some(log.next().await) };
                            let look = async {
                                Timer::after(ALIVE).await;
                                None
                            };
                            if let Some(news) = future::or(news, look).await {
                                news.map_err(|e| unknown(&e.to_string()))?;
                                continue;
                            }
                            // A program that ended reports nothing more.
                            let agent = service.get(id).await;
                            let agent = agent.map_err(|e| lost(e, MESSAGE_SENT))?;
                            if agent.state == State::Exited || agent.log(socket) != *events {
                                // Its last events can still be on the way.
                                let last = async {
                                    Timer::after(LOOK).await;
                                    anyhow::bail!(ENDED)
                                };
                                let news = future::or(log.next(), last).await;
                                news.map_err(|_| Failure::missing(ENDED))?;
                            }
                        }
                    }
                }
                // OpenCode counts anew after it loaded a conversation again.
                let own = if log.view == sent.view {
                    sent.prompts
                } else {
                    log.state.prompts.saturating_sub(1)
                };
                if log.state.prompts > own + 1 {
                    // Claude Code can answer both at once.
                    return Err(unknown("another message followed before the turn ended"));
                }
                // The hook for the last text can finish after the one for the end.
                let quiet = async {
                    Timer::after(Duration::from_millis(300)).await;
                    Ok(())
                };
                let read = |e: anyhow::Error| unknown(&e.to_string());
                future::or(log.next(), quiet).await.map_err(read)?;
                let held = log.held().await.map_err(read)?;
                // The end of the turn and another conversation can arrive
                // together. The reply is no longer here then.
                if sent
                    .session
                    .is_some_and(|s| s != SessionKey::new(&held.session))
                {
                    return Err(unknown(LEFT));
                }
                Ok(reply_to(own, held.messages))
            })
            .await;
        }
        let mut worked = false;
        let quiet = Instant::now() + QUIET;
        limited(until, async {
            loop {
                let agent = self.look_after(MESSAGE_SENT).await?;
                if let Some(log) = &mut self.log {
                    // The service still knows the state if the log fails.
                    let _ = log.catch_up();
                    if log.state.left(sent.session) {
                        return Err(unknown(LEFT));
                    }
                }
                match agent.state {
                    State::Approval | State::Blocked => return Err(Failure::denied(ASKED)),
                    State::Exited => {
                        return Err(Failure::missing(ENDED));
                    }
                    _ if agent.agent.is_none() => {
                        return Err(unknown("no agent runs in this terminal any more"));
                    }
                    State::Working => worked = true,
                    State::Ready | State::Completed | State::Failed | State::Interrupted
                        if worked || agent.notice != sent.notice =>
                    {
                        return Ok(None);
                    }
                    _ if !worked && Instant::now() >= quiet => {
                        return Err(unknown("GladTerm did not see the agent work"));
                    }
                    _ => {}
                }
                Timer::after(LOOK).await;
            }
        })
        .await
    }

    /// Stop the current turn with the key or the request that Chat's Stop and
    /// the original programs use.
    pub async fn interrupt(&mut self, cx: &mut AsyncApp) -> Result<wire::Agent, Failure> {
        let until = Instant::now() + PATIENCE;
        let before = loop {
            let frame = self.screen().await?;
            let agent = self.check_agent().await?;
            self.read_log(&agent, cx).await?;
            let profile = self.profile(&agent);
            let target = agent.target().cloned();
            let (Some(profile), Some(target)) = (profile, target) else {
                return Err(Failure::denied(
                    "GladTerm does not know how to stop this program. Use terminal key.",
                ));
            };
            if agent.state != State::Working {
                return Err(Failure::denied(
                    "The agent is not working. Nothing was sent.",
                ));
            }
            if self.view(cx, View::watching)? {
                return Err(Failure::denied(WATCHING));
            }
            let sent = match (&profile.detector, &self.log) {
                (_, Some(log)) if profile.has_helper() => {
                    let ((path, _), helper) = agent
                        .log(&self.socket)
                        .zip(profile.helper(&target))
                        .ok_or_else(|| failed("The connection to the agent is missing."))?;
                    let command = if profile.is_opencode() {
                        acp::Command::Stop { view: log.view }
                    } else {
                        acp::Command::Cancel {
                            turn: log.state.prompts,
                        }
                    };
                    accepted(wire::acp(&path, helper, &command).await)?;
                    true
                }
                (Detector::Native(harness), log) => {
                    if target.program != profile.program
                        // Escape would close a dialog or answer a question.
                        || prompt_row(&frame, *harness).is_none()
                    {
                        return Err(Failure::denied(
                            "The agent shows no prompt. It can have an open dialog. Nothing was typed. Read the terminal.",
                        ));
                    }
                    let revision = match log {
                        Some(log) => match &log.revision {
                            Some(Review::Log(revision)) if !log.state.permission => Some(*revision),
                            Some(_) => return Err(Failure::denied(APPROVAL)),
                            None => None,
                        },
                        None => None,
                    };
                    let group = target.group;
                    let strays = *harness == Harness::Claude
                        && cx
                            .background_spawn(async move { Claude::strays(group) })
                            .await;
                    if strays && Instant::now() >= until {
                        return Err(Failure::denied(CONVERSATION_CHANGED));
                    }
                    if strays || log.is_some() && revision.is_none() {
                        false
                    } else {
                        let reply = self
                            .view(cx, |view| match revision {
                                Some(revision) => {
                                    view.chat_input(frame.escape(), frame.seq, target, revision)
                                }
                                None => view.guarded(frame.escape(), frame.seq, Some(target)),
                            })?
                            .map_err(|e| failed(format!("Nothing was sent. {e}")))?;
                        match reply.recv().await {
                            Ok(Ok(_)) => true,
                            Ok(Err(reason)) if refused_before_writing(&reason).is_some() => false,
                            Ok(Err(reason)) => return Err(unknown(&reason)),
                            Err(_) => return Err(unknown("the connection was lost")),
                        }
                    }
                }
                _ => {
                    return Err(Failure::denied(
                        "GladTerm does not know how to stop this program. Use terminal key.",
                    ));
                }
            };
            if sent {
                break agent;
            }
            if Instant::now() >= until {
                return Err(Failure::denied(
                    "The screen of the agent keeps changing, so nothing was sent. Try again.",
                ));
            }
            // Busy programs repaint many times a second. Look for a gap.
            Timer::after(Duration::from_millis(7)).await;
        };
        // Say how it ended, but only what is known within a moment.
        let until = Instant::now() + REPORT;
        loop {
            let agent = self.look_after("The key or request was sent").await?;
            if agent.state != State::Working
                || agent.notice != before.notice
                || Instant::now() >= until
            {
                return Ok(agent);
            }
            Timer::after(Duration::from_millis(200)).await;
        }
    }
}

#[cfg(test)]
#[test]
fn only_a_certain_refusal_allows_a_script_to_repeat() {
    use acp::Reply;
    let code = |reply| accepted(reply).map_err(|failure| failure.code);
    assert!(code(Ok(Reply::Accepted)).is_ok());
    for reply in [Reply::Rejected("a".into()), Reply::Busy("b".into())] {
        assert_eq!(code(Ok(reply)), Err(Code::Denied));
    }
    assert_eq!(code(Ok(Reply::Unknown)), Err(Code::Unknown));
    let lost = std::io::ErrorKind::TimedOut.into();
    assert_eq!(code(Err(lost)), Err(Code::Unknown));
}

#[cfg(test)]
#[test]
fn a_reply_ends_at_the_next_message() {
    let message = |prompt, text: &str| crate::history::Message {
        prompt,
        text: text.into(),
        time: None,
    };
    let held = || {
        vec![
            message(Some(3), "Before"),
            message(None, "Old"),
            message(Some(4), ""),
            message(None, "Looking"),
            message(None, "Done"),
            message(None, " "),
            message(Some(5), "Next"),
            message(None, "Other"),
        ]
    };
    assert_eq!(reply_to(4, held()).as_deref(), Some("Done"));
    assert_eq!(reply_to(5, held()).as_deref(), Some("Other"));
    // A long next turn can push this one out of the log.
    assert_eq!(reply_to(2, held()), None);
    let mut started = held();
    started.truncate(7);
    assert_eq!(reply_to(4, started).as_deref(), Some("Done"));
}
