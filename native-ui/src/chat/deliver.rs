//! Messages from the command line. The checks and the only write are those of
//! Send in Chat. The conversation does not have to be visible, and an agent
//! without a pane gets a connection of its own.
use super::*;
use crate::{
    feed::{Log, Review, codex_key},
    history::{Entry, Role},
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
    /// The event log and its reader, as the last look at the agent found them.
    events: Option<(PathBuf, String)>,
    log: Option<Log>,
    /// What the user meant with "Allow once".
    asked: Option<wire::Foreground>,
}

/// What a message is for. Each part stays as the first attempt found it, and
/// every later attempt and the reply have to find the same.
#[derive(Default)]
struct Goal {
    /// Our launcher that runs there, or that there is none.
    launch: Option<Option<(String, String)>>,
    /// The process in front of the terminal.
    group: Option<u32>,
    place: Option<Place>,
    /// The end of the turn before the one that a key stops.
    notice: Option<Option<(u64, State)>>,
    /// The number of that turn in the log.
    turn: Option<Option<(usize, usize)>>,
}

fn stays<T: PartialEq>(first: &mut Option<T>, now: T) -> Result<(), Failure> {
    match first {
        Some(first) if *first != now => Err(Failure::denied(CONVERSATION_CHANGED)),
        Some(_) => Ok(()),
        None => {
            *first = Some(now);
            Ok(())
        }
    }
}

impl Goal {
    fn stays_in(&mut self, state: &Conversation) -> Result<(), Failure> {
        if self.place.is_some_and(|place| state.moved(place)) {
            return Err(Failure::denied(CONVERSATION_CHANGED));
        }
        // OpenCode reports what it shows a moment after it started.
        if state.view != 0 || state.session.is_some() {
            self.place = Some(state.place());
        }
        Ok(())
    }

    /// Follow the conversation that the first message to OpenCode created, or
    /// say why that cannot be told. The user can open another one instead. Only
    /// a new one is at work and holds nothing else.
    fn begin(&mut self, log: Option<&Log>, prompts: usize) -> Option<&'static str> {
        let new = |log: &&Log| log.live.running && log.state.prompts == prompts + 1;
        let Some(log) = log.filter(new) else {
            return Some("GladTerm cannot tell which conversation got it");
        };
        self.place = Some(log.state.place());
        None
    }

    /// A key can miss its turn and must not stop the next one.
    fn stays_in_turn(
        &mut self,
        agent: &wire::Agent,
        group: u32,
        log: Option<&Conversation>,
    ) -> Result<(), Failure> {
        stays(&mut self.launch, agent.launch())?;
        stays(&mut self.group, group)?;
        stays(&mut self.notice, agent.notice)?;
        stays(&mut self.turn, log.map(Conversation::turn))?;
        log.map_or(Ok(()), |now| self.stays_in(now))
    }

    fn session(&self) -> Option<SessionKey> {
        self.place.and_then(|place| place.session)
    }

    /// Whether the program that got the message still runs there.
    fn runs(&self, agent: &wire::Agent) -> bool {
        self.launch.as_ref() == Some(&agent.launch())
    }

    /// Whether another program came to the front.
    fn covered(&self, agent: &wire::Agent) -> bool {
        agent
            .target()
            .is_some_and(|front| Some(front.group) != self.group)
    }
}

/// What a program without an event log shows, in the words of a log.
fn shows(session: SessionKey) -> Conversation {
    Conversation {
        session: Some(session),
        ..Default::default()
    }
}

/// A message that arrived.
pub(crate) struct Delivered {
    /// The agent itself reported the message.
    pub confirmed: bool,
    /// Commands open a picker or act at once. They start no turn.
    turn: bool,
    text: String,
    goal: Goal,
    /// How many prompts there were before.
    prompts: usize,
    notice: Option<(u64, State)>,
    /// Why no reply can be told to be the one to this message.
    untied: Option<&'static str>,
}

impl Delivered {
    /// Whether this log shows the message, or why it cannot tell any more.
    fn seen(&self, state: &Conversation) -> Result<bool, Failure> {
        self.same_place(state.session, state.view)?;
        if state.prompts > self.prompts + 1 {
            // Claude Code can answer both at once.
            return Err(unknown(FOLLOWED));
        }
        Ok(state.prompts > self.prompts)
    }

    fn same_place(&self, session: Option<SessionKey>, view: usize) -> Result<(), Failure> {
        let Some(place) = self.goal.place.filter(|place| place.session.is_some()) else {
            return Ok(());
        };
        if place.session != session {
            return Err(unknown(LEFT));
        }
        if place.view != view {
            // All prompts have other numbers now.
            return Err(unknown("OpenCode loaded the conversation again"));
        }
        Ok(())
    }

    /// Whether a saved conversation is the one that got the message.
    pub fn went_to(&self, id: &str, before: Option<&str>) -> Result<(), Failure> {
        let session = self.goal.session();
        if before.is_none() && session.is_none() {
            return Err(unknown("GladTerm cannot tell which conversation got it"));
        }
        let new = session == Some(SessionKey::FIRST);
        if before.is_some_and(|before| before != id)
            || !new && session.is_some_and(|session| session != SessionKey::new(id))
        {
            return Err(unknown(LEFT));
        }
        Ok(())
    }

    /// The last text of the agent between this message and the next one.
    fn reply(&self, messages: Vec<crate::history::Message>) -> Result<Option<String>, Failure> {
        let earlier = |m: &crate::history::Message| m.prompt.is_some_and(|n| n <= self.prompts);
        let start = match messages.iter().rposition(earlier) {
            // A long turn can push its own message out of the log.
            None => 0,
            // Only OpenCode reports the text.
            Some(i)
                if messages[i].prompt == Some(self.prompts)
                    && (messages[i].text.is_empty()
                        || same_text(&messages[i].text, &self.text)) =>
            {
                i + 1
            }
            Some(_) => return Err(unknown("the agent reported another message")),
        };
        let reply = messages.into_iter().skip(start);
        Ok(reply
            .take_while(|m| m.prompt.is_none())
            .map(|m| m.text)
            .filter(|text| !text.trim().is_empty())
            .last())
    }
}

/// Whether a report is about this message. One that a log cut is not.
fn same_text(a: &str, b: &str) -> bool {
    a.trim() == b.trim()
}

/// The reply to a message in what was saved since it was sent.
#[derive(Clone, Default)]
pub(crate) struct SavedReply {
    found: bool,
    pub text: Option<String>,
}

impl SavedReply {
    pub fn take(&mut self, sent: &Delivered, entry: &Entry) -> Result<(), Failure> {
        match entry.role {
            Role::User if self.found => return Err(unknown(FOLLOWED)),
            Role::User if !same_text(&entry.text, &sent.text) => {
                return Err(unknown("the agent saved another message"));
            }
            Role::User => self.found = true,
            Role::Assistant if self.found && !entry.text.trim().is_empty() => {
                self.text = Some(entry.text.to_string());
            }
            Role::Assistant => {}
        }
        Ok(())
    }

    pub fn end(self) -> Result<Option<String>, Failure> {
        if !self.found {
            return Err(unknown("the agent did not save the message"));
        }
        Ok(self.text)
    }
}

/// Why nothing can be sent through this connection.
fn unusable(view: &View, disconnected: bool) -> Option<&'static str> {
    // The pane of a lost connection still says that it controls the terminal.
    if disconnected || view.closed() {
        Some("The pane lost its connection. Reconnect it in the window first.")
    } else {
        view.watching().then_some(WATCHING)
    }
}

/// How the helper stops this turn.
fn stop(opencode: bool, readonly: bool, state: &Conversation) -> Result<acp::Command, Failure> {
    if readonly {
        // An older helper would stop it.
        return Err(Failure::denied("Stop this turn in Terminal."));
    }
    Ok(if opencode {
        acp::Command::Stop { view: state.view }
    } else {
        acp::Command::Cancel {
            turn: state.prompts,
        }
    })
}

/// Antigravity reports a plan to review as a request, but its prompt takes the
/// answer.
fn reviews_plan(agent: &wire::Agent, frame: &Frame) -> bool {
    let report = frame.terminal.report.as_ref();
    agent.agent.as_deref().and_then(Harness::in_terminal) == Some(Harness::Agy)
        && report.is_some_and(|report| report.state == State::Approval)
        && super::agy_phase(frame) == Phase::Free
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

pub(crate) fn unknown(reason: &str) -> Failure {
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

pub(crate) const LEFT: &str = "the agent opened another conversation";
const FOLLOWED: &str = "another message followed before the turn ended";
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

/// Why a working agent takes no message. Claude queues it, but then nobody can
/// tell which reply belongs to it.
fn busy(state: State, claude: bool, waits: bool) -> Option<&'static str> {
    match state {
        State::Working if waits => Some(
            "The agent is working, so the reply could belong to another message. Nothing was sent. Wait first with agent wait, or leave out --wait.",
        ),
        State::Working if !claude => Some(BUSY_AGENT),
        _ => None,
    }
}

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
pub(crate) async fn limited<T>(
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
            events: None,
            log: None,
            asked: None,
        })
    }

    /// Write only to this program, if the user allowed it once.
    pub fn only(&mut self, asked: Option<wire::Foreground>) {
        self.asked = asked;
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
        self.check_link(cx)?;
        let Link::Page(page) = &self.link else {
            return Ok(());
        };
        page.read_with(cx, |page, cx| {
            Err(Failure::denied(if page.conversation.has_draft(cx) {
                "The user has an unsent draft for this agent in Chat."
            } else if page.busy(cx) || page.chat.as_ref().is_some_and(|chat| chat.sending) {
                WRITING
            } else {
                return Ok(());
            }))
        })
        .map_err(|_| Failure::missing(CLOSED))?
    }

    fn check_link(&self, cx: &AsyncApp) -> Result<(), Failure> {
        let reason = match &self.link {
            Link::Own(view, _) => unusable(view, false),
            Link::Page(page) => page
                .read_with(cx, |page, _| {
                    unusable(&page.view, matches!(page.mode, Mode::Disconnected))
                })
                .map_err(|_| Failure::missing(CLOSED))?,
        };
        reason.map_or(Ok(()), |reason| Err(Failure::denied(reason)))
    }

    /// The state of the agent, or why it takes no message at all.
    async fn check_agent(&mut self, frame: &Frame) -> Result<wire::Agent, Failure> {
        let agent = self.look().await?;
        // Each write names the program of this look.
        if self.asked.is_some() && self.asked.as_ref() != agent.target() {
            return Err(Failure::denied(
                "This terminal does not run the same as when the user was asked. Nothing was sent.",
            ));
        }
        match agent.state {
            State::Exited => Err(Failure::missing("The program in this session ended.")),
            State::Approval if reviews_plan(&agent, frame) => Ok(agent),
            State::Approval | State::Blocked => Err(Failure::denied(APPROVAL)),
            _ if agent.agent.is_none() => Err(Failure::denied(
                "No agent runs in this session. Use terminal send for other programs.",
            )),
            _ => Ok(agent),
        }
    }

    async fn read_log(&mut self, agent: &wire::Agent, cx: &AsyncApp) -> Result<bool, Failure> {
        // The disk can be slow, and all windows share this thread.
        let (agent, socket) = (agent.clone(), self.socket.clone());
        let find = async move {
            let (path, reader) = agent.log(&socket)?;
            Some((path.exists(), (path, reader)))
        };
        let (exists, events) = cx.background_spawn(find).await.unzip();
        if self.events != events {
            // Another program runs there now.
            (self.events, self.log) = (events, None);
        }
        if let Some(log) = &mut self.log {
            log.catch_up().map_err(failed)?;
        } else if let Some((path, reader)) = self.events.clone() {
            // The launcher creates it in its first moments.
            if exists == Some(false) {
                return Ok(false);
            }
            let log = Log::open(path, reader, cx.background_executor()).await;
            self.log = Some(log.map_err(failed)?);
        }
        Ok(true)
    }

    fn profile(&self, agent: &wire::Agent) -> Option<Profile> {
        let loaded = self.log.as_ref().and_then(|log| log.profile.as_ref());
        if let Some(p) = loaded {
            return Some(Profile {
                title: p.title.clone(),
                program: p.program.clone(),
                detector: p.detector.clone(),
            });
        }
        match &self.events {
            Some((_, reader)) => Chat::new(reader, None).map(|chat| chat.harness),
            None => Harness::in_terminal(agent.agent.as_deref()?).map(Profile::native),
        }
    }

    /// Send a message once. Until `patience` ends, look again for an empty
    /// prompt, but never after a byte could have been written. Whoever `waits`
    /// for the reply needs a turn that starts with this message.
    pub async fn send(
        &mut self,
        text: &str,
        patience: Duration,
        waits: bool,
        cx: &mut AsyncApp,
    ) -> Result<Delivered, Failure> {
        let _turn = Turn::take(&self.instance, self.id)?;
        let mut until = Instant::now() + patience;
        let mut checked = false;
        let mut goal = Goal::default();
        loop {
            match self
                .attempt(text, waits, &mut checked, &mut goal, cx)
                .await?
            {
                Attempt::Done(sent) => return Ok(Delivered { goal, ..sent }),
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
        waits: bool,
        checked: &mut bool,
        goal: &mut Goal,
        cx: &mut AsyncApp,
    ) -> Result<Attempt, Failure> {
        self.check_page(cx)?;
        // Look at the screen first. A later change makes the service refuse.
        let frame = self.screen().await?;
        let agent = self.check_agent(&frame).await?;
        stays(&mut goal.launch, agent.launch())?;
        if !self.read_log(&agent, cx).await? {
            return later("The agent is still starting.");
        }
        if let Some(log) = &self.log {
            goal.stays_in(&log.state)?;
        }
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

        // A turn that starts after this look changes the log, which the write checks.
        let state = if waits {
            self.look().await?.state
        } else {
            agent.state
        };
        if let Some(reason) = busy(state, native == Some(Harness::Claude), waits) {
            return Err(Failure::denied(reason));
        }
        let (mut index, mut notices) = (0, 0);
        if let Some(log) = &self.log {
            index = log.state.prompts;
            notices = log.state.notices;
            if log.live.running && !log.state.permission {
                return Err(Failure::denied(BUSY_AGENT));
            }
            if let Some(reason) = log_blocker(&log.state, native == Some(Harness::Claude)) {
                return later(reason);
            }
        }
        let Some(target) = agent.target().cloned() else {
            return later("The agent is still starting.");
        };
        let view = self.log.as_ref().map(|log| log.state.view);
        let direct = match view.filter(|_| profile.is_opencode() && goal.session().is_some()) {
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
            stays(&mut goal.group, target.group)?;
            if self.check_hooks(&profile, &text, checked, cx).await? {
                return Ok(Attempt::Checked);
            }
            return self
                .send_direct(&agent, helper, command, index, text, cx)
                .await;
        }
        if target.program != profile.program {
            return later("Another program runs in front of the agent.");
        }
        stays(&mut goal.group, target.group)?;
        // Know the conversation before anything asks for another attempt.
        let review = match (&self.log, native) {
            (Some(log), _) => log.revision.clone(),
            (None, Some(harness @ (Harness::Claude | Harness::Agy))) => {
                let group = target.group;
                let phase = match harness {
                    Harness::Agy => super::agy_phase(&frame),
                    _ => Phase::Unknown,
                };
                let shown = cx
                    .background_spawn(async move { Session::locate(harness, group, phase) })
                    .await;
                // Without a file about this Claude its screen has to do, as in Chat,
                // unless an earlier attempt knew the conversation. An error means
                // that it writes the file right now.
                let nameless = harness == Harness::Claude
                    && matches!(shown, Ok(None))
                    && goal.session().is_none();
                let shown = shown.unwrap_or_default();
                if let Some(shown) = &shown {
                    goal.stays_in(&shows(match shown {
                        Session::Claude(claude) => SessionKey::new(claude.id()),
                        Session::Agy(agy) => agy.id().map_or(SessionKey::FIRST, SessionKey::new),
                    }))?;
                }
                // The dialog can open while the prompt still looks empty.
                if shown.as_ref().is_some_and(|s| s.dialog().is_some()) {
                    return later(APPROVAL);
                }
                shown
                    .map(|session| Review::Transcript(session.into()))
                    .or(nameless.then_some(Review::Viewport(frame.seq)))
            }
            (None, Some(Harness::Codex)) => {
                let group = target.group;
                let thread = cx.background_spawn(async move { codex_key(group) }).await;
                if let Some(thread) = thread {
                    goal.stays_in(&shows(thread))?;
                }
                let nameless = goal.session().is_none();
                thread
                    .map(Review::Thread)
                    .or(nameless.then_some(Review::Viewport(frame.seq)))
            }
            (None, _) => Some(Review::Viewport(frame.seq)),
        };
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
        // The hooks can take longer than the prompt stays empty.
        if self.check_hooks(&profile, &text, checked, cx).await? {
            return Ok(Attempt::Checked);
        }
        let Some(review) = review else {
            return later("The agent is not ready for a message yet.");
        };
        // The service compares the log only for the native programs.
        if let (None, Review::Log(revision), Some((path, _))) = (native, &review, &self.events) {
            let (revision, path) = (*revision, path.clone());
            let current = cx.background_spawn(async move { revision.matches(&path) });
            if !current.await {
                return later("The agent is not ready for a message yet.");
            }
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
        let confirmed = !command
            && self.reported(&text, index, notices).await
            && (self.log.as_ref()).is_some_and(|l| !l.state.left(goal.session()));
        let mut untied = None;
        let prompted = confirmed && self.log.as_ref().is_some_and(|l| l.state.prompts > index);
        if prompted {
            if native != Some(Harness::OpenCode) {
                self.show_in_chat(index, text.clone(), cx);
            } else if goal.session().is_none() {
                untied = goal.begin(self.log.as_ref(), index);
            }
        } else {
            untied = confirmed.then_some("the agent took it as a notice");
            // Until the program repaints, its prompt still looks empty.
            self.repainted(frame.seq).await;
        }
        Ok(Attempt::Done(Delivered {
            confirmed,
            turn: !command,
            text,
            goal: Goal::default(),
            prompts: index,
            notice: agent.notice,
            untied,
        }))
    }

    /// Let the prompt hooks check the text once. Says whether there were any.
    async fn check_hooks(
        &self,
        profile: &Profile,
        text: &str,
        checked: &mut bool,
        cx: &AsyncApp,
    ) -> Result<bool, Failure> {
        if std::mem::replace(checked, true) {
            return Ok(false);
        }
        let result = match &self.log {
            Some(log) => {
                let Some(channel) = log.channel.as_ref().filter(|channel| channel.hooked) else {
                    return Ok(false);
                };
                let reply = channel.check(text.to_owned()).map_err(failed)?;
                let reply = reply.recv().await;
                reply.map_err(|_| failed("The hook stopped. Nothing was sent."))?
            }
            // No Chat of this program has to be open.
            None => {
                let (program, text) = (profile.program.clone(), text.to_owned());
                let check = async move { crate::worker::check_prompt(&program, text) };
                match cx.background_spawn(check).await.transpose() {
                    Some(result) => result,
                    None => return Ok(false),
                }
            }
        };
        match result {
            Ok(new) if new == text => Ok(true),
            Ok(new) => Err(Failure::denied(format!(
                "A hook changes this message, so nothing was sent. Review its text and send that: {new}"
            ))),
            Err(reason) => Err(Failure::denied(format!(
                "A hook refused this message. {reason}"
            ))),
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn send_direct(
        &mut self,
        agent: &wire::Agent,
        helper: u32,
        command: acp::Command,
        after: usize,
        text: String,
        cx: &mut AsyncApp,
    ) -> Result<Attempt, Failure> {
        let Some((path, _)) = self.events.clone() else {
            return later("The agent is still starting.");
        };
        // The user can have taken or lost the terminal in the meantime.
        self.check_page(cx)?;
        accepted(wire::acp(&path, helper, &command).await)?;
        // OpenCode reports the text itself, maybe later or behind another one.
        if self.reported(&text, after, 0).await && matches!(command, acp::Command::Prompt { .. }) {
            self.show_in_chat(after, text.clone(), cx);
        }
        Ok(Attempt::Done(Delivered {
            confirmed: true,
            turn: true,
            text,
            goal: Goal::default(),
            prompts: after,
            notice: agent.notice,
            untied: None,
        }))
    }

    /// Whether the log shows a new prompt soon.
    async fn reported(&mut self, text: &str, index: usize, notices: usize) -> bool {
        let Some(log) = &mut self.log else {
            return false;
        };
        let report = async {
            // OpenCode loads the messages of a view before it says how it is.
            while !log.state.took(text, index, notices) || log.state.view != 0 && !log.live.ready {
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

    /// This log never holds the text of a prompt. Tell the Chat of this pane.
    fn show_in_chat(&self, index: usize, text: String, cx: &mut AsyncApp) {
        if let Link::Page(page) = &self.link {
            let _ = page.update(cx, |page, _| {
                // The pane can show another agent by now.
                if page.follows(self.events.as_ref())
                    && let Some(chat) = &mut page.chat
                {
                    chat.remember(index, text);
                    chat.trim_sent();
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
        if !sent.turn {
            // Wrong arguments would invite the caller to send it again.
            return Err(Failure::new(
                Code::Unknown,
                "The command was sent. It starts no turn to wait for. Do not send it again. Read the terminal.",
            ));
        }
        if let Some(reason) = sent.untied {
            return Err(unknown(reason));
        }
        // Only to write. The user can take the terminal while the agent works.
        if matches!(self.link, Link::Own(..)) {
            self.link = Link::Page(WeakEntity::new_invalid());
        }
        if sent.confirmed
            && let Some(log) = &mut self.log
        {
            let quiet = Instant::now() + QUIET;
            let (service, id) = (&mut self.service, self.id);
            let mut last_reads = None;
            return limited(until, async {
                loop {
                    if !sent.seen(&log.state)? {
                        // The last answer is not the one to this message.
                        let next = async { log.next().await.map_err(|e| unknown(&e.to_string())) };
                        let late = async {
                            Timer::at(quiet).await;
                            Err(unknown("the agent did not report the message"))
                        };
                        future::or(next, late).await?;
                        continue;
                    }
                    match log.state.activity() {
                        State::Approval => return Err(Failure::denied(ASKED)),
                        State::Ready | State::Failed | State::Interrupted => break,
                        State::Unavailable => {
                            return Err(unknown("the agent reports no events any more"));
                        }
                        // The program ended, but the file can hold more than
                        // was read. One change can be on its way already.
                        _ if let Some(left) = last_reads => {
                            if left == 0 {
                                return Err(Failure::missing(ENDED));
                            }
                            last_reads = Some(left - 1);
                            let late = async {
                                Timer::after(REPORT).await;
                                anyhow::bail!(ENDED)
                            };
                            let read = future::or(log.read_again(), late).await;
                            read.map_err(|_| Failure::missing(ENDED))?;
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
                            if agent.state == State::Exited || !sent.goal.runs(&agent) {
                                last_reads = Some(2);
                            }
                        }
                    }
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
                sent.same_place(Some(SessionKey::new(&held.session)), held.view)?;
                sent.reply(held.messages)
            })
            .await;
        }
        let mut worked = false;
        let mut seen = Instant::now();
        limited(until, async {
            loop {
                let agent = self.look_after(MESSAGE_SENT).await?;
                if agent.state == State::Exited {
                    return Err(Failure::missing(ENDED));
                }
                if agent.agent.is_none() || !sent.goal.runs(&agent) || sent.goal.covered(&agent) {
                    return Err(unknown(
                        "the agent no longer runs in front of this terminal",
                    ));
                }
                if let Some(log) = &mut self.log {
                    // The service still knows the state if the log fails.
                    let _ = log.catch_up();
                    if log.state.left(sent.goal.session()) {
                        return Err(unknown(LEFT));
                    }
                }
                let new = worked || agent.notice != sent.notice;
                match agent.state {
                    State::Approval | State::Blocked if new => return Err(Failure::denied(ASKED)),
                    State::Ready | State::Completed | State::Failed | State::Interrupted if new => {
                        return Ok(None);
                    }
                    State::Working => (worked, seen) = (true, Instant::now()),
                    _ if seen.elapsed() >= QUIET => {
                        return Err(unknown("GladTerm does not see the agent work"));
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
        let mut goal = Goal::default();
        let before = loop {
            let frame = self.screen().await?;
            let agent = self.check_agent(&frame).await?;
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
            let log = self.log.as_ref().map(|log| &log.state);
            goal.stays_in_turn(&agent, target.group, log)?;
            self.check_link(cx)?;
            let sent = match (&profile.detector, &self.log) {
                (_, Some(log)) if profile.has_helper() => {
                    let ((path, _), helper) =
                        (self.events.as_ref())
                            .zip(profile.helper(&target))
                            .ok_or_else(|| failed("The connection to the agent is missing."))?;
                    let command = stop(profile.is_opencode(), log.live.readonly, &log.state)?;
                    accepted(wire::acp(path, helper, &command).await)?;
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
fn sent(prompts: usize, session: Option<&str>) -> Delivered {
    Delivered {
        confirmed: true,
        turn: true,
        text: "Hello you\n".into(),
        goal: Goal {
            place: session.map(|session| {
                Conversation {
                    view: 1,
                    ..shows(SessionKey::new(session))
                }
                .place()
            }),
            ..Goal::default()
        },
        prompts,
        notice: None,
        untied: None,
    }
}

#[cfg(test)]
fn code<T>(result: Result<T, Failure>) -> Option<Code> {
    result.err().map(|failure| failure.code)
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
            message(Some(4), "Hello you"),
            message(None, "Looking"),
            message(None, "Done"),
            message(None, " "),
            message(Some(5), ""),
            message(None, "Other"),
        ]
    };
    let reply = |prompt, held| sent(prompt, None).reply(held);
    assert_eq!(reply(4, held()).ok().flatten().as_deref(), Some("Done"));
    assert_eq!(reply(5, held()).ok().flatten().as_deref(), Some("Other"));
    // The log shows another message in this place, or not yet this one.
    assert_eq!(code(reply(3, held())), Some(Code::Unknown));
    assert_eq!(code(reply(6, held())), Some(Code::Unknown));
    let mut started = held();
    started.truncate(7);
    assert_eq!(reply(4, started).ok().flatten().as_deref(), Some("Done"));
    // A long turn can push its own message out of the log.
    let rest = held().split_off(4);
    assert_eq!(reply(4, rest).ok().flatten().as_deref(), Some("Done"));
}

#[cfg(test)]
#[test]
fn only_the_log_that_got_the_message_can_report_it() {
    let state = |session, prompts, view| Conversation {
        session: Some(SessionKey::new(session)),
        prompts,
        view,
        ..Default::default()
    };
    let a = sent(2, Some("a"));
    assert_eq!(a.seen(&state("a", 2, 1)).ok(), Some(false));
    assert_eq!(a.seen(&state("a", 3, 1)).ok(), Some(true));
    // The messages of another conversation count on from there, and so do
    // those of the same one after OpenCode loaded it again.
    for state in [state("b", 3, 2), state("a", 3, 2), state("a", 4, 1)] {
        assert_eq!(code(a.seen(&state)), Some(Code::Unknown));
    }
    // The first message creates the conversation and a view for it.
    assert_eq!(sent(0, None).seen(&state("a", 1, 2)).ok(), Some(true));
}

#[cfg(test)]
#[test]
fn a_saved_reply_belongs_to_the_message() {
    let entry = |role, text: &str| Entry {
        role,
        text: text.into(),
        time: String::new(),
        matches: vec![],
    };
    let own = || {
        vec![
            entry(Role::Assistant, "Old"),
            entry(Role::User, "Hello you"),
            entry(Role::Assistant, "Done"),
        ]
    };
    let read = |entries: &[Entry]| {
        let sent = sent(0, None);
        let mut saved = SavedReply::default();
        entries.iter().try_for_each(|e| saved.take(&sent, e))?;
        saved.end()
    };
    assert_eq!(read(&own()).ok().flatten().as_deref(), Some("Done"));
    assert_eq!(read(&own()[..2]).ok(), Some(None));
    let mut next = own();
    next.extend([entry(Role::User, "More"), entry(Role::Assistant, "Other")]);
    for entries in [&next[..], &next[3..], &next[..1]] {
        assert_eq!(code(read(entries)), Some(Code::Unknown));
    }
}

#[cfg(test)]
#[test]
fn only_the_same_text_is_the_same_message() {
    assert!(same_text("run a b\n", "run a b"));
    assert!(!same_text("run a b", "run ab"));
    let long = "word ".repeat(1000);
    assert!(!same_text(&format!("{long}a"), &format!("{long}b")));
    assert!(!same_text(&format!("{long}a"), &format!("{long}\n…")));
}

#[cfg(test)]
fn agent(state: &str, group: u32, events: Option<&str>) -> wire::Agent {
    let place = serde_json::json!({
        "target": {"group": group, "program": "agy"},
        "events": events,
        "reader": events.map(|_| "acp:agy"),
    });
    let agent = serde_json::json!({
        "rule": null, "agent": "agy", "state": state, "source": "program",
        "notice": null, "directory": null, "place": place,
    });
    serde_json::from_value(agent).unwrap()
}

#[cfg(test)]
#[test]
fn a_message_stays_with_the_program_and_the_conversation_it_was_for() {
    let shown = |id: &str| shows(SessionKey::new(id));
    let mut goal = Goal::default();
    let first = agent("ready", 7, Some("events-a"));
    assert!(!goal.runs(&first));
    stays(&mut goal.launch, first.launch()).ok().unwrap();
    stays(&mut goal.group, 7).ok().unwrap();
    // A log can name its conversation late, but then only that one counts.
    goal.stays_in(&Conversation::default()).ok().unwrap();
    goal.stays_in(&shown("a")).ok().unwrap();
    goal.stays_in(&shown("a")).ok().unwrap();
    assert_eq!(code(goal.stays_in(&shown("b"))), Some(Code::Denied));
    assert_eq!(goal.session(), Some(SessionKey::new("a")));
    assert_eq!(code(stays(&mut goal.group, 8)), Some(Code::Denied));
    assert!(goal.runs(&first) && !goal.covered(&first));
    let mut other = agent("ready", 8, Some("events-b"));
    assert!(!goal.runs(&other) && goal.covered(&other));
    assert_eq!(
        code(stays(&mut goal.launch, other.launch())),
        Some(Code::Denied)
    );
    // The launcher ended and its shell or another program came back.
    other = agent("ready", 7, None);
    assert!(!goal.runs(&other));
}

#[cfg(test)]
#[test]
fn a_repeated_key_stops_only_the_turn_it_was_for() {
    let turn = |notice| {
        let mut agent = agent("working", 7, None);
        agent.notice = notice;
        agent
    };
    let log = |prompts| Conversation {
        prompts,
        ..Default::default()
    };
    let mut goal = Goal::default();
    let first = turn(Some((5, State::Completed)));
    for _ in 0..2 {
        assert!(goal.stays_in_turn(&first, 7, Some(&log(1))).is_ok());
    }
    let next = turn(Some((9, State::Completed)));
    for (agent, group, prompts) in [(&next, 7, 1), (&first, 8, 1), (&first, 7, 2)] {
        let now = goal.stays_in_turn(agent, group, Some(&log(prompts)));
        assert_eq!(code(now), Some(Code::Denied));
    }
}

#[cfg(test)]
#[test]
fn only_a_message_without_a_wait_joins_the_queue_of_claude() {
    assert_eq!(busy(State::Working, true, false), None);
    for (claude, waits) in [(true, true), (false, true), (false, false)] {
        assert!(busy(State::Working, claude, waits).is_some());
        assert_eq!(busy(State::Ready, claude, waits), None);
    }
}

#[cfg(test)]
#[test]
fn a_saved_conversation_has_to_be_the_one_that_got_the_message() {
    let went = |session, id: &str, before| code(sent(0, session).went_to(id, before));
    assert_eq!(went(Some("a"), "a", Some("a")), None);
    assert_eq!(went(Some("a"), "a", None), None);
    assert_eq!(went(None, "a", Some("a")), None);
    for (session, id, before) in [
        (Some("a"), "b", Some("a")),
        (Some("a"), "b", None),
        (Some("a"), "b", Some("b")),
        (None, "b", Some("a")),
        (None, "a", None),
    ] {
        assert_eq!(
            went(session, id, before),
            Some(Code::Unknown),
            "{session:?} {id}"
        );
    }
    let mut new = sent(0, None);
    new.goal.place = Some(shows(SessionKey::FIRST).place());
    assert!(new.went_to("a", None).is_ok());
}

#[cfg(test)]
#[test]
fn a_plan_of_antigravity_takes_a_message_and_a_command_does_not() {
    use crate::overview::State::{Approval, Ready};
    let reviews = |state, label: &str| {
        let frame = crate::chat::tests::agy_reports(state, label);
        reviews_plan(&agent("approval", 7, None), &frame)
    };
    assert!(reviews(Approval, "Approve plan"));
    assert!(!reviews(Approval, "Run a command"));
    // The screen is older than the request.
    assert!(!reviews(Ready, ""));
}

#[cfg(test)]
#[test]
fn a_lost_connection_or_a_watching_window_sends_nothing() {
    let (view, writer) = View::unconnected(Access::Control);
    assert_eq!(unusable(&view, false), None);
    assert!(unusable(&view, true).is_some_and(|reason| reason.contains("connection")));
    drop(writer);
    assert!(unusable(&view, false).is_some_and(|reason| reason.contains("connection")));
    let (view, _writer) = View::unconnected(Access::Watch);
    assert_eq!(unusable(&view, false), Some(WATCHING));
}

#[cfg(test)]
#[test]
fn the_turn_of_a_subagent_is_not_stopped() {
    let state = Conversation {
        view: 3,
        prompts: 2,
        ..Default::default()
    };
    let command = |opencode| stop(opencode, false, &state);
    assert!(matches!(command(true), Ok(acp::Command::Stop { view: 3 })));
    assert!(matches!(
        command(false),
        Ok(acp::Command::Cancel { turn: 2 })
    ));
    assert_eq!(code(stop(true, true, &state)), Some(Code::Denied));
}
