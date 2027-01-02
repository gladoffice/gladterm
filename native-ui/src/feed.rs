//! A feed is bound to a local file or a managed host session. The reader task
//! owns the watcher and the worker. Neither depends on PTY repaint cadence.
use crate::platform::transcript::{Agy, Calls, Claude, Phase, Queue, Reader, Session};
use crate::{
    Client, Foreground, Frame, Mode, Projection,
    chat::Harness,
    history::{Agent, Shown},
    worker::{Conversation, Request, SessionKey, Update, Worker, acp, profile::acp_name},
};
use anyhow::{Context as _, Result};
use gpui::{AppContext, Context, Window};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Review {
    Log(Revision),
    Transcript(Arc<Session>),
    Viewport(u64),
    /// Of a plain Codex. Its screen names no conversation, but its files do.
    Thread(SessionKey),
}

/// The conversation of a plain Codex, if its files tell it. It has none before
/// the first message. This reads files.
pub(super) fn codex_key(group: u32) -> Option<SessionKey> {
    crate::platform::conversation::codex_thread(group)?.map(|id| SessionKey::new(&id))
}

#[derive(Clone)]
pub enum Location {
    Direct(u32),
    Local(PathBuf),
    Remote {
        socket: String,
        instance: String,
        id: u64,
    },
}

#[derive(Clone, PartialEq)]
pub(crate) enum CommandSource {
    Direct(Option<String>),
    Managed {
        socket: String,
        instance: String,
        id: u64,
    },
}

impl CommandSource {
    pub(crate) async fn load(self, program: &'static str) -> Vec<(String, String)> {
        match self {
            Self::Direct(folder) => {
                crate::chat_commands::discover(program, folder.as_deref().map(Path::new))
            }
            Self::Managed {
                socket,
                instance,
                id,
            } => {
                let Ok(mut log) = crate::wire::RemoteLog::open(&socket, &instance, id).await else {
                    return Vec::new();
                };
                log.commands().await.unwrap_or_default()
            }
        }
    }
}

#[derive(Clone)]
pub struct Source {
    pub location: Location,
    pub plugin: String,
    pub draft: bool,
}

pub(super) use crate::platform::log::Revision;

type Document = (
    Update,
    Option<Review>,
    Option<crate::worker::ChatChannel>,
    Option<Ask>,
);

/// What an agent waits for, as its running helper describes it.
#[derive(Clone)]
pub(super) enum Ask {
    Review(acp::Review),
    Question(acp::Question),
}

impl Ask {
    fn key(&self) -> u64 {
        match self {
            Self::Review(review) => review.key,
            Self::Question(question) => question.key,
        }
    }
}

/// Why there is no Chat of Antigravity.
pub(crate) fn no_conversation(elsewhere: bool) -> &'static str {
    if elsewhere {
        ALREADY_RUNNING
    } else {
        NO_CONVERSATION
    }
}

pub(crate) fn is_no_conversation(notice: &str) -> bool {
    [false, true].map(no_conversation).contains(&notice)
}

/// Antigravity holds no conversation before the first message, and none that
/// another terminal has open.
pub(crate) const NO_CONVERSATION: &str =
    "No conversation to show here yet. Send a message in Terminal first.";

pub(crate) const ALREADY_RUNNING: &str = "This conversation is already running. Look for it in another tab, in Sessions or in another terminal.";

const NO_SESSION: &str = "No usable Claude Code session file. Check Terminal.";

pub(crate) const RETRYING: &str = "Cannot read Claude Code files. Retrying…";

fn retry_read(since: &mut Option<Instant>, now: Instant) -> bool {
    now.duration_since(*since.get_or_insert(now)) < Duration::from_secs(3)
}

impl Review {
    fn saved(&self) -> Option<Shown> {
        let Self::Transcript(session) = self else {
            return None;
        };
        Some(match &**session {
            Session::Claude(claude) => Shown {
                agent: Agent::Claude,
                id: claude.id().to_owned(),
                home: claude.home().map(Into::into),
            },
            Session::Agy(agy) => Shown {
                agent: Agent::Antigravity,
                id: agy.id()?.to_owned(),
                home: None,
            },
        })
    }

    fn claude(&self) -> Option<&Claude> {
        if let Self::Transcript(t) = self
            && let Session::Claude(c) = &**t
        {
            Some(c)
        } else {
            None
        }
    }

    /// Whether the program still shows the conversation that was reviewed.
    pub fn holds(&self, group: u32, frame: &Frame) -> bool {
        match self {
            Self::Transcript(session) => match &**session {
                Session::Agy(agy) => agy.shown_by(group, crate::chat::agy_phase(frame)),
                Session::Claude(claude) => claude.shown_by(group),
            },
            // One that cannot be known must not block Chat.
            Self::Thread(key) => codex_key(group).is_none_or(|now| now == *key),
            Self::Log(_) | Self::Viewport(_) => true,
        }
    }
}

pub(super) fn exact_prompt(prompt: &str, frame: &Frame) -> bool {
    let Some((x, row)) = frame.cursor else {
        return false;
    };
    if x != prompt.len()
        || x >= frame.cols
        || frame.wraps.binary_search(&row).is_ok()
        || (row > 0 && frame.wraps.binary_search(&(row - 1)).is_ok())
    {
        return false;
    }
    let Some(line) = frame.lines.get(row) else {
        return false;
    };
    let mut rest = prompt;
    for run in line.iter() {
        if run.0 != x - rest.len() || run.5 != run.1.len() {
            return false;
        }
        let Some(tail) = rest.strip_prefix(run.1.as_str()) else {
            return false;
        };
        rest = tail;
    }
    rest.trim_end_matches(' ').is_empty()
}

/// The transcript does not tell whether the program runs.
fn note_agy(state: &mut Conversation, agy: &Agy) {
    match agy.phase() {
        Phase::Failed => state.status = "Failed",
        Phase::Unknown => state.status = "",
        _ => {}
    }
}

impl Client {
    /// Whether Chat here reads this event log.
    pub(crate) fn follows(&self, events: Option<&(PathBuf, String)>) -> bool {
        (self.feed.as_ref().zip(events)).is_some_and(|(feed, events)| feed.reads(events))
    }

    pub(super) fn direct_group(&self) -> Option<u32> {
        match self.feed.as_ref()?.location {
            Location::Direct(group) => Some(group),
            _ => None,
        }
    }

    fn direct_events(
        &self,
        group: u32,
        source: Source,
        sender: async_channel::Sender<Result<Document, String>>,
        mut pages: Pages,
        cx: &mut Context<Self>,
    ) -> gpui::Task<()> {
        cx.spawn(async move |this, cx| {
            let follow = async {
                let harness = Harness::in_terminal(&source.plugin).context("Unknown agent")?;
                let (mut worker, mut replies) = Worker::start(&source.plugin, None)?;
                let mut last: Option<Review> = None;
                let mut reader = Reader::default();
                let mut shown = pages.count;
                let mut missing = 0;
                let mut retry: Option<Instant> = None;
                let mut reading = None;
                let mut queue = Queue::default();
                let mut listed = Vec::new();
                loop {
                    if let Some(since) = retry {
                        this.update(cx, |page, cx| {
                            if let Mode::Chat(Projection::Events { review, .. }) = &mut page.mode
                                && let Some(chat) = &mut page.chat
                            {
                                *review = None;
                                // Claude Code writing a file is over sooner.
                                chat.retrying = since.elapsed() > Duration::from_millis(500);
                                cx.notify();
                            }
                        })?;
                        pages.or_after(300).await;
                    }
                    let phase = if harness == Harness::Agy {
                        // Its screen alone tells what waits for the turn to end.
                        this.update(cx, |page, cx| {
                            let now = crate::chat::agy_queue(&page.frame);
                            if now != listed {
                                listed.clone_from(&now);
                                page.receive_queue(now, cx);
                            }
                            crate::chat::agy_phase(&page.frame)
                        })?
                    } else {
                        Phase::Unknown
                    };
                    let previous = reading.as_ref().or(last.as_ref());
                    let home = previous
                        .and_then(Review::claude)
                        .and_then(|claude| claude.home().map(PathBuf::from));
                    // One look serves the messages and the queue.
                    let (found, waiting);
                    (found, queue, waiting) = cx
                        .background_spawn(async move {
                            let found =
                                Session::locate_again(harness, group, phase, home.as_deref());
                            let waiting = match &found {
                                Ok(Some(Session::Claude(claude))) => queue.update(Ok(Some(claude))),
                                Ok(Some(Session::Agy(_))) => None,
                                Ok(None) => queue.update(Ok(None)),
                                Err(_) => None,
                            };
                            (found, queue, waiting)
                        })
                        .await;
                    if queue.parked {
                        anyhow::bail!(crate::chat::CONVERSATION_CHANGED);
                    }
                    let named = queue.name.clone();
                    this.update(cx, |page, cx| page.note_name(named, cx))?;
                    if let Some(items) = waiting {
                        this.update(cx, |page, cx| page.receive_queue(items, cx))?;
                    }
                    let unavailable = match &found {
                        Err(_) => true,
                        Ok(None) => retry.is_some() || previous.and_then(Review::claude).is_some(),
                        Ok(Some(Session::Claude(now))) => previous
                            .and_then(Review::claude)
                            .is_some_and(|old| now.missing_transcript(old)),
                        Ok(Some(Session::Agy(_))) => false,
                    };
                    if unavailable {
                        if retry_read(&mut retry, Instant::now()) {
                            continue;
                        }
                        anyhow::bail!(NO_SESSION);
                    }
                    let snapshot = found?.map(Arc::new);
                    if harness == Harness::Agy && snapshot.is_none() {
                        let empty = matches!(&last, Some(Review::Transcript(old))
                            if matches!(&**old, Session::Agy(agy) if agy.id().is_none()));
                        let sending = this.read_with(cx, |page, _| {
                            page.chat.as_ref().is_some_and(|chat| chat.sending)
                        })?;
                        if empty && sending {
                            // The first message creates the conversation.
                            missing += 1;
                            anyhow::ensure!(missing < 40, crate::chat::UNCONFIRMED);
                        } else if !(empty
                            && cx.background_spawn(async move { Agy::starts(group) }).await)
                        {
                            // It can hold no lock for a moment between two of them.
                            missing += 1;
                            if last.is_none() || missing >= 4 {
                                let look = async move { Agy::elsewhere(group) };
                                anyhow::bail!(no_conversation(cx.background_spawn(look).await));
                            }
                        }
                        pages.or_after(300).await;
                        continue;
                    }
                    missing = 0;
                    let review = match (snapshot, previous) {
                        (Some(t), Some(Review::Transcript(old))) if !old.same_session(&t) => {
                            // After /clear or /resume the program itself names the new
                            // one, so follow it from the start, as after a /rewind.
                            (worker, replies) = Worker::start(&source.plugin, None)?;
                            reader = Reader::default();
                            last = None;
                            Review::Transcript(t)
                        }
                        (Some(t), _) => Review::Transcript(t),
                        (None, Some(Review::Transcript(_))) => {
                            anyhow::bail!("F6: check the foreground app, then reload with F5.")
                        }
                        (None, _) => {
                            Review::Viewport(this.read_with(cx, |page, _| page.frame.seq)?)
                        }
                    };
                    if last.as_ref() != Some(&review) || pages.count != shown || retry.is_some() {
                        shown = pages.count;
                        let batch = match &review {
                            Review::Transcript(t) => {
                                let t = t.clone();
                                let result;
                                (result, reader) = cx
                                    .background_spawn(
                                        async move { (t.events(&mut reader), reader) },
                                    )
                                    .await;
                                if harness == Harness::Claude
                                    && let Err(error) = &result
                                    && error.is::<std::io::Error>()
                                    && retry_read(&mut retry, Instant::now())
                                {
                                    // Even a failed first read belongs to this conversation.
                                    reading = Some(review);
                                    continue;
                                }
                                let (events, details, queued) = result?;
                                if last.is_some() && !queued.is_empty() {
                                    this.update(cx, |page, cx| page.confirm_queued(&queued, cx))?;
                                }
                                crate::worker::Direct::Transcript(events, details)
                            }
                            Review::Viewport(_) => {
                                crate::worker::Direct::Viewport(this.read_with(cx, |page, _| {
                                    crate::chat::viewport(&page.frame, harness)
                                })?)
                            }
                            Review::Log(_) | Review::Thread(_) => unreachable!(),
                        };
                        retry = None;
                        reading = None;
                        worker
                            .direct(batch, last.is_none(), shown)
                            .map_err(anyhow::Error::msg)?;
                        let mut update = replies.recv().await?.map_err(anyhow::Error::msg)?;
                        if let Review::Transcript(t) = &review
                            && t.can_queue(&reader)
                        {
                            update.reply.readonly = false;
                        }
                        if let Review::Transcript(t) = &review
                            && let Some(state) = &mut update.conversation
                        {
                            state.dialog = t.dialog();
                            state.permission |= state.dialog.is_some();
                            // As with a log, keys for the last dialog must not
                            // reach a new one.
                            state.asked |= t.asks_since(match &last {
                                Some(Review::Transcript(old)) => Some(old),
                                _ => None,
                            });
                            update.reply.readonly |= state.permission;
                            state.session = Some(t.key());
                            if let Session::Agy(agy) = &**t {
                                note_agy(state, agy);
                            }
                        }
                        if harness == Harness::Claude
                            && let Some(state) = &mut update.conversation
                        {
                            let id = review.claude().map(Claude::id);
                            state.elsewhere = this.read_with(cx, |page, cx| {
                                let (Some(id), Some(tabs)) = (id, page.tabs.upgrade()) else {
                                    return false;
                                };
                                tabs.read(cx).any_conversation(cx, |other, agent| {
                                    !std::ptr::eq(page, other)
                                        && agent.agent == "claude"
                                        && agent.id == id
                                })
                            })?;
                        }
                        // The screen of a program can come before its transcript.
                        let first = match &last {
                            None => true,
                            Some(Review::Viewport(_)) => matches!(review, Review::Transcript(_)),
                            Some(_) => false,
                        };
                        let channel =
                            first.then(|| worker.chat_channel(update.hooked, review.saved()));
                        last = Some(review);
                        if sender
                            .send(Ok((update, last.clone(), channel, None)))
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                    pages.or_after(300).await;
                }
                Ok::<_, anyhow::Error>(())
            };
            if let Err(e) = follow.await {
                let _ = sender.send(Err(format!("{e:#}"))).await;
            }
        })
    }

    pub(super) fn event_draft(&self) -> Option<bool> {
        if self.view.watching() || !matches!(self.mode, Mode::Chat(Projection::Events { .. })) {
            return None;
        }
        Some(self.feed.as_ref()?.draft && !self.original_active())
    }

    pub(super) fn toggle_event_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.original_active() {
            self.set_original(false, window, cx);
            return;
        }
        if let Some(open) = self.event_draft() {
            // An open composer may have lost the keys to the messages.
            if open && self.conversation.focus().is_focused(window) {
                self.conversation.focus_input(window, cx);
                window.invalidate_character_coordinates();
                return cx.notify();
            }
            self.feed.as_mut().unwrap().draft = !open;
            self.configure_draft(!open, window, cx);
            if window.last_input_was_keyboard() && self.conversation.focus().is_focused(window) {
                self.conversation.mark();
            }
            self.event_hint(cx);
        }
    }

    pub(crate) fn configure_draft(
        &mut self,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = self.can_focus_input(window, cx).then_some(window);
        self.show_draft(open, focus, cx);
    }

    /// As configure_draft, but the keyboard goes there only with a window.
    pub(crate) fn show_draft(
        &mut self,
        open: bool,
        focus: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if let Mode::Chat(Projection::Events { composer, .. }) = &self.mode {
            if open {
                // A command can write a draft while it updates the window, which
                // `local_terminal` has to read.
                let this = cx.weak_entity();
                cx.defer(move |cx| {
                    let _ = this.update(cx, Self::offer_commands);
                });
            }
            self.conversation
                .local_draft(open, composer.clone(), focus, cx);
        }
    }

    /// Tell the draft where the commands and skills for its list are.
    fn offer_commands(&mut self, cx: &mut Context<Self>) {
        if !self.in_chat() {
            return;
        }
        let Some(chat) = &self.chat else { return };
        let crate::worker::profile::Detector::Native(h @ (Harness::Claude | Harness::Codex)) =
            chat.harness.detector
        else {
            return;
        };
        let source = if self.local_terminal(cx) && self.direct_group().is_some() {
            CommandSource::Direct(chat.directory.clone())
        } else {
            CommandSource::Managed {
                socket: self.route.path().to_owned(),
                instance: self.view.instance.clone(),
                id: self.view.id,
            }
        };
        self.conversation
            .editor
            .update(cx, |draft, cx| draft.set_commands(Some((h, source)), cx));
    }

    pub(super) fn event_hint(&mut self, cx: &mut Context<Self>) {
        if self.in_chat() && self.is_acp_chat() {
            return self.status(
                "ACP   ·   F6   Connection log   ·   Ctrl+Shift+E   Composer",
                cx,
            );
        }
        if self.in_chat() {
            self.status("F6   Original terminal   ·   Ctrl+Shift+E   Composer", cx);
        }
    }

    pub(super) fn follow_events(
        &mut self,
        target: Option<Foreground>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(source) = self.feed.clone() else {
            return;
        };
        let (sender, receiver) = async_channel::bounded(1);
        let (wanted, wants) = async_channel::unbounded();
        let count = self.conversation.kept_pages();
        let pages = Pages { count, wants };
        let helper = target
            .as_ref()
            .and_then(|t| self.chat.as_ref()?.harness.helper(t));
        let guarded = source.guarded();
        let local = source.local_path().is_some();
        let logged_claude = source.logged_claude();
        self.conversation.set_queue(Vec::new(), false);
        if let Some(chat) = &mut self.chat {
            chat.other_dialog = false;
        }
        let group = target.as_ref().map(|t| t.group);
        let queue = group.filter(|_| guarded).map(|group| {
            cx.spawn_in(window, async move |this, cx| {
                let mut queue = Queue::default();
                loop {
                    let change;
                    (queue, change) = cx
                        .background_spawn(async move {
                            let change = queue.poll(group);
                            (queue, change)
                        })
                        .await;
                    if queue.parked {
                        let _ = this.update_in(cx, |page, window, cx| {
                            page.pause(crate::chat::CONVERSATION_CHANGED, window, cx);
                        });
                        break;
                    }
                    // Beside a copy every write needs the file. Say so instead of
                    // refusing each message.
                    if queue.lost(Instant::now()) {
                        let stopped = this.update_in(cx, |page, window, cx| {
                            let stop = page.frame.exit.is_none()
                                && page.chat.as_ref().is_some_and(|chat| chat.state.copied);
                            if stop {
                                page.pause(crate::chat::ANOTHER_CLAUDE, window, cx);
                            }
                            stop
                        });
                        if stopped.unwrap_or(true) {
                            break;
                        }
                    }
                    let (dialog, named) = (queue.dialog, queue.name.clone());
                    let _ = this.update(cx, |page, cx| {
                        page.note_name(named, cx);
                        if let Some(chat) = &mut page.chat
                            && std::mem::replace(&mut chat.other_dialog, dialog) != dialog
                        {
                            cx.notify();
                        }
                    });
                    if let Some(items) = change
                        && this
                            .update(cx, |page, cx| page.receive_queue(items, cx))
                            .is_err()
                    {
                        break;
                    }
                    async_io::Timer::after(std::time::Duration::from_millis(300)).await;
                }
            })
        });
        let work = if let Location::Direct(group) = source.location {
            if target
                .as_ref()
                .is_none_or(|t| t.group != group || t.program != source.plugin)
            {
                return self.pause(
                    "F6: check the foreground app, then reload with F5.",
                    window,
                    cx,
                );
            }
            self.direct_events(group, source, sender, pages, cx)
        } else {
            cx.background_spawn(async move {
                let calls = group.and_then(|group| source.calls(group));
                if let Err(e) = source.follow(helper, group, calls, pages, &sender).await {
                    let _ = sender.send(Err(format!("{e:#}"))).await;
                }
            })
        };
        let task = cx.spawn_in(window, async move |this, cx| {
            let (_work, _queue) = (work, queue);
            let mut initial = true;
            while let Ok(update) = receiver.recv().await {
                let queue = if guarded
                    && let Ok((next, ..)) = &update
                    && let Some(state) = next.conversation
                    && let Ok(Some(scan)) = this.read_with(cx, |page, _| {
                        page.chat.as_ref()?.queue_scan(state, initial)
                    })
                {
                    Some(cx.background_spawn(async move { scan.check() }).await)
                } else {
                    None
                };
                let result = this.update_in(cx, |this, window, cx| match update {
                    Ok((update, revision, chat_channel, approval)) => {
                        let Update { reply, mut lines, mut edits, conversation, profile, live, .. } = update;
                        let mut doc=reply;
                        let Mode::Chat(Projection::Events {
                            review,
                            channel,
                            composer,

                            ..
                        }) = &mut this.mode
                        else {
                            return;
                        };
                        let edit_source = if local {
                            update.session
                        } else {
                            revision.as_ref().and_then(Review::saved).map(|shown| shown.id)
                        };
                        let open = conversation.map_or(!doc.readonly, |state| {
                            state.reviewable(doc.readonly, logged_claude)
                        });
                        *review = revision.filter(|_| open);
                        // Another conversation has a worker of its own.
                        if chat_channel.is_some() {
                            *channel = chat_channel;
                        }
                        if let Some(profile) = profile && let Some(chat) = &mut this.chat {
                            chat.harness = profile;
                            *composer = Some(chat.open());
                        }
                        if let Some(state) = conversation && this.in_chat() {
                            // A fresh approval must never inherit terminal keystrokes.
                            // The user explicitly focuses the preview to answer it.
                            let asked =
                                !initial && live.is_none() && state.asked && state.permission;
                            let chat = this.chat.as_mut().unwrap();
                            if asked {
                                chat.asked_at = Some(this.frame.seq);
                            } else if initial {
                                chat.asked_at = None;
                            }
                            this.conversation.arrivals(&chat.state, &state, &doc.sections, initial);
                            chat.retrying = false;
                            chat.live = live;
                            chat.tasks = update.tasks;
                            if crate::worker::tasks::progress(&chat.tasks).is_none()
                                || chat.state.session != state.session
                            {
                                chat.tasks_open = false;
                            }
                            (chat.review, chat.question) = match approval {
                                Some(Ask::Review(review)) => (Some(review), None),
                                Some(Ask::Question(question)) => (None, Some(question)),
                                None => (None, None),
                            };
                            if let Some(apply) = queue {
                                apply(chat);
                            }
                            // Confirm a delivered prompt before leaving Chat.
                            let sent = (&mut doc, &mut lines, &mut edits);
                            this.receive_chat(state, sent, cx);
                            this.settle_permission(window, cx);
                            this.look_again();
                            this.sync_form(window, cx);
                            if asked && this.native_target().is_some() && !this.composing(cx) {
                                if matches!(this.handoff, Some(crate::Handoff::OriginalPrompt(true))) {
                                    this.handoff = None;
                                    this.ime_check = None;
                                }
                                if this.original_active() {
                                    this.leave_original(window, cx);
                                }
                            } else if asked {
                                this.pause(
                                    "Permission requested. Click the terminal to review. Draft kept in this tab.",
                                    window, cx,
                                );
                                return;
                            }
                        }
                        let hidden = conversation.map_or(0, |state| state.hidden);
                        this.conversation.set_pictures(update.pictures);
                        this.conversation.document(
                            doc.blocks, doc.sections, lines, hidden, edit_source, edits,
                        );
                        this.resume_jump(window, cx);
                        if initial && this.in_chat() {
                            this.conversation.return_to_place();
                        }
                        if initial {
                            // Never move the editor under the user's caret on a live update.
                            if this.in_chat() && this.event_draft() == Some(true) {
                                this.configure_draft(true, window, cx);
                            }
                            this.event_hint(cx);
                            initial = false;
                        }
                        cx.notify();
                    }
                    Err(e) => this.pause(&e, window, cx),
                });
                if result.is_err() {
                    break;
                }
            }
        });
        let composer = self.chat.as_mut().map(|c| c.open());
        self.switch(
            Mode::Chat(Projection::Events {
                _task: task,
                target,
                review: None,
                channel: None,
                checking: None,
                composer,
            }),
            window,
            cx,
        );
        self.conversation.follow_pages(wanted, count);
        if self.event_draft() == Some(true) {
            self.configure_draft(true, window, cx);
        }
        self.status(
            if self.route.host().is_some() {
                "SSH · Chat"
            } else {
                "Opening local event log…"
            },
            cx,
        );
    }
}

/// How many pages Chat wants to show.
struct Pages {
    count: usize,
    wants: async_channel::Receiver<usize>,
}

impl Pages {
    /// Wait for something else, or until Chat wants another count.
    async fn or(&mut self, other: impl Future<Output = Result<()>>) -> Result<()> {
        // A busy log must not keep the reader waiting.
        let wanted = async {
            match self.wants.recv().await {
                Ok(count) => self.count = count,
                // Nobody scrolls here.
                Err(_) => std::future::pending().await,
            }
            Ok(())
        };
        futures_lite::future::or(wanted, other).await
    }

    async fn or_after(&mut self, millis: u64) {
        let _ = self
            .or(async {
                async_io::Timer::after(std::time::Duration::from_millis(millis)).await;
                Ok(())
            })
            .await;
    }
}

impl Source {
    fn reads(&self, (path, reader): &(PathBuf, String)) -> bool {
        self.local_path() == Some(path) && self.plugin == *reader
    }

    /// Claude tells of an answered request late, in its log here and over SSH
    /// and in the status of a program that was started without our launcher.
    pub fn logged_claude(&self) -> bool {
        self.plugin == "claude"
    }

    /// Whether Claude Code runs on this computer, so that its session file can
    /// be read. `Queue::parked` and `Claude::strays` learn from it that Terminal
    /// shows another conversation. Else Chat stops at any copy.
    pub(crate) fn guarded(&self) -> bool {
        self.plugin == "claude" && self.local_path().is_some()
    }

    /// What the transcript of an agent on this computer adds to its event log.
    fn calls(&self, group: u32) -> Option<Calls> {
        let events = self.local_path()?.parent()?;
        match self.plugin.as_str() {
            "claude" => Some(Calls::claude(group)),
            "codex" => Some(Calls::codex(events)),
            _ => None,
        }
    }

    pub fn local_path(&self) -> Option<&Path> {
        match &self.location {
            Location::Local(path) => Some(path),
            Location::Direct(_) | Location::Remote { .. } => None,
        }
    }

    async fn follow(
        self,
        helper: Option<u32>,
        group: Option<u32>,
        mut calls: Option<Calls>,
        mut pages: Pages,
        sender: &async_channel::Sender<Result<Document, String>>,
    ) -> Result<()> {
        enum Stream<'a> {
            Local(log::Tail<'a>),
            Managed(crate::platform::log::LogFile<'a>),
            Remote(crate::wire::RemoteLog<'a>),
        }
        // One of our launchers writes this log. Others come from a plugin.
        let managed = Harness::lookup(&self.plugin).is_some() || acp_name(&self.plugin).is_some();
        let mut stream = match &self.location {
            Location::Direct(_) => unreachable!(),
            Location::Local(path) if managed => {
                Stream::Managed(crate::platform::log::LogFile::open(path)?)
            }
            Location::Local(path) => Stream::Local(log::Tail::open(path)?),
            Location::Remote {
                socket,
                instance,
                id,
            } => Stream::Remote(crate::wire::RemoteLog::open(socket, instance, *id).await?),
        };
        let mut line = 0;
        let group = group.filter(|_| self.guarded());
        let (worker, replies) = Worker::start(&self.plugin, group)?;
        let mut initial = true;
        let mut approval: Option<Ask> = None;
        let mut after = 0;
        let mut buffered = false;
        let mut replay = true;
        // An agent can write to its transcript after the event was recorded. Look a
        // few more times after each event, then wait for the next one.
        let mut looks: u8 = 5;
        // Commands of Claude Code run no hook, so nothing else tells of them.
        let watched = self.plugin == "claude";
        let mut shown = pages.count;
        loop {
            let (records, revision) = match &mut stream {
                Stream::Local(tail) => tail.read()?,
                source => {
                    let batch = match source {
                        Stream::Managed(file) => file.managed(after)?,
                        Stream::Remote(remote) => remote.read(after).await?,
                        Stream::Local(_) => unreachable!(),
                    };
                    let checkpoint = batch.offset == 0 && batch.base != 0;
                    let end = batch.offset + batch.text.len() as u64;
                    after = batch.base + end;
                    let mut records = log::decode(batch.text.as_bytes(), &mut line)?;
                    if checkpoint {
                        if let Some(calls) = &mut calls {
                            calls.again();
                        }
                        anyhow::ensure!(
                            records.first().is_some_and(|r| r["event"] == "checkpoint"),
                            "Invalid Chat checkpoint."
                        );
                        replay = true;
                    }
                    // A resolved permission can span two batches. Only project
                    // the final state, after the entire available prefix is folded.
                    if batch.more || checkpoint {
                        worker.history(records, checkpoint).await?;
                        buffered = true;
                        if batch.more {
                            continue;
                        }
                        records = Vec::new();
                    }
                    (
                        records,
                        (end == batch.revision.bytes).then_some(batch.revision),
                    )
                }
            };
            if buffered || !records.is_empty() {
                looks = 5;
            }
            let (details, told) = calls
                .as_mut()
                .filter(|_| looks > 0 || watched)
                .and_then(|calls| calls.read().ok())
                .unwrap_or_default();
            if initial
                || buffered
                || !records.is_empty()
                || !details.is_empty()
                || !told.session.is_empty()
                || pages.count != shown
            {
                shown = pages.count;
                worker
                    .enqueue(Request {
                        initial: replay,
                        records,
                        details,
                        told,
                        pages: shown,
                    })
                    .map_err(anyhow::Error::msg)?;
                let mut update = replies.recv().await?.map_err(anyhow::Error::msg)?;
                if let Some(live) = &mut update.live
                    && live.review != approval.as_ref().map(Ask::key)
                {
                    approval = None;
                    if let (Some(key), Some(pid)) = (live.review, helper) {
                        // Only the active helper can supply a review. Replaying a
                        // transcript must never recreate a past approval action.
                        let path = self.local_path().context("ACP needs a local session")?;
                        let command = acp::Command::Inspect { key };
                        match inspect(|| crate::wire::acp(path, pid, &command)).await {
                            Ok(acp::Reply::Review(p)) if p.key == key => {
                                approval = Some(Ask::Review(p))
                            }
                            Ok(acp::Reply::Question(q)) if q.key == key => {
                                approval = Some(Ask::Question(q))
                            }
                            _ => live.issue = Some(
                                crate::i18n::tr(
                                    "Cannot verify this request. Reload with F5 or stop the turn.",
                                )
                                .into(),
                            ),
                        }
                    }
                }
                // Whoever opens or reloads Chat wants it to connect now. The log
                // brings the result.
                if initial
                    && self.plugin == "opencode"
                    && update
                        .live
                        .as_ref()
                        .is_some_and(|live| live.issue.is_some())
                    && let (Some(path), Some(pid)) = (self.local_path(), helper)
                {
                    let _ = crate::wire::acp(path, pid, &acp::Command::Refresh).await;
                }
                let channel = (initial && update.conversation.is_some())
                    .then(|| worker.chat_channel(update.hooked, None));
                if sender
                    .send(Ok((
                        update,
                        revision.map(Review::Log),
                        channel,
                        approval.clone(),
                    )))
                    .await
                    .is_err()
                {
                    return Ok(());
                }
                initial = false;
                buffered = false;
                replay = false;
            }
            match &mut stream {
                Stream::Local(tail) => pages.or(tail.changed()).await?,
                Stream::Managed(file) if calls.is_some() && (looks > 0 || watched) => {
                    let wait = if looks > 0 { 300 } else { 1000 };
                    looks = looks.saturating_sub(1);
                    let timer = async_io::Timer::after(std::time::Duration::from_millis(wait));
                    let event = futures_lite::future::or(file.changed(), async {
                        timer.await;
                        Ok(())
                    });
                    pages.or(event).await?
                }
                Stream::Managed(file) => pages.or(file.changed()).await?,
                Stream::Remote(_) => pages.or_after(350).await,
            }
        }
    }
}

/// Read a request from the helper. This changes nothing, so a busy helper gets
/// two more chances: a waiting agent may never write the event that would make
/// Chat look again.
async fn inspect<F: Future<Output = std::io::Result<acp::Reply>>>(
    ask: impl Fn() -> F,
) -> std::io::Result<acp::Reply> {
    for _ in 0..2 {
        let reply = ask().await;
        if !matches!(reply, Ok(acp::Reply::Busy(_))) {
            return reply;
        }
    }
    ask().await
}

mod log {
    use super::*;
    use crate::platform::log::LogFile;
    use anyhow::ensure;

    pub(super) fn decode(bytes: &[u8], line: &mut usize) -> Result<Vec<serde_json::Value>> {
        bytes
            .split_inclusive(|b| *b == b'\n')
            .map(|record| {
                *line += 1;
                let row: serde_json::Value = gladterm_control::json::parse(record)
                    .with_context(|| format!("Check event log line {line}"))?;
                ensure!(
                    row.is_object(),
                    "Use a JSON object at event log line {line}."
                );
                Ok(row)
            })
            .collect()
    }

    pub struct Tail<'a> {
        file: LogFile<'a>,
        partial: Vec<u8>,
        line: usize,
    }

    impl<'a> Tail<'a> {
        pub fn open(path: &'a Path) -> Result<Self> {
            Ok(Self {
                file: LogFile::open(path)?,
                partial: vec![],
                line: 0,
            })
        }

        pub fn read(&mut self) -> Result<(Vec<serde_json::Value>, Option<Revision>)> {
            let start = self.partial.len();
            let revision = self.file.append_to(&mut self.partial)?;
            let mut rows = Vec::new();
            if let Some(last) = self.partial[start..].iter().rposition(|b| *b == b'\n') {
                let end = start + last;
                rows = decode(&self.partial[..=end], &mut self.line)?;
                self.partial.drain(..=end);
            }
            Ok((rows, self.partial.is_empty().then_some(revision)))
        }

        pub async fn changed(&mut self) -> Result<()> {
            self.file.changed().await
        }
    }
}

/// The event log of an agent as Chat reads it, without a Chat.
pub(crate) struct Log {
    documents: async_channel::Receiver<Result<Document, String>>,
    pub state: crate::worker::Conversation,
    pub live: crate::worker::Live,
    /// Missing while the end of the log is not a complete record.
    pub revision: Option<Review>,
    pub channel: Option<crate::worker::ChatChannel>,
    pub profile: Option<crate::chat::Profile>,
    pages: usize,
    wants: async_channel::Sender<usize>,
    _task: gpui::Task<()>,
}

impl Log {
    /// Read the log up to its end. `group` is the program in front.
    pub async fn open(
        path: PathBuf,
        plugin: String,
        group: Option<u32>,
        executor: &gpui::BackgroundExecutor,
    ) -> Result<Self> {
        let (sender, documents) = async_channel::bounded(1);
        let (wants, wanted) = async_channel::bounded(1);
        let source = Source {
            location: Location::Local(path),
            plugin,
            draft: false,
        };
        let task = executor.spawn(async move {
            let pages = Pages {
                count: 1,
                wants: wanted,
            };
            if let Err(e) = source.follow(None, group, None, pages, &sender).await {
                let _ = sender.send(Err(format!("{e:#}"))).await;
            }
        });
        let mut log = Self {
            documents,
            state: Default::default(),
            live: Default::default(),
            revision: None,
            channel: None,
            profile: None,
            pages: 1,
            wants,
            _task: task,
        };
        log.next().await?;
        Ok(log)
    }

    /// Wait for the next change.
    pub async fn next(&mut self) -> Result<()> {
        let document = self.documents.recv().await?;
        self.take(document)
    }

    /// Read what the file has now. A watcher can tell it later or, once the
    /// writer ended, never.
    pub async fn read_again(&mut self) -> Result<()> {
        // Another number of pages always brings a document.
        self.pages += 1;
        self.wants.send(self.pages).await?;
        self.next().await
    }

    /// Take the changes that are already here.
    pub fn catch_up(&mut self) -> Result<()> {
        while let Ok(document) = self.documents.try_recv() {
            self.take(document)?;
        }
        Ok(())
    }

    fn take(&mut self, document: Result<Document, String>) -> Result<()> {
        let (update, revision, channel, _) = document.map_err(anyhow::Error::msg)?;
        self.state = update.conversation.context("Select a Chat adapter")?;
        self.live = update.live.unwrap_or_default();
        self.revision = revision;
        self.channel = self.channel.take().or(channel);
        self.profile = self.profile.take().or(update.profile);
        Ok(())
    }

    /// The messages in the log. It has no text for prompts.
    pub async fn held(&self) -> Result<crate::history::Held> {
        let channel = self.channel.as_ref().context(crate::worker::BUSY)?;
        Ok(channel.held().map_err(anyhow::Error::msg)?.recv().await?)
    }
}

/// Exercise the same parser, event reducer, filters and layout as F5. No PTY,
/// launcher, GPUI application or delivery target is created during a replay.
pub(crate) fn replay(adapter: &str, path: &Path) -> Result<()> {
    let (records, revision) = log::Tail::open(path)?.read()?;
    anyhow::ensure!(
        revision.is_some(),
        "End the last JSONL record with a newline."
    );
    let (worker, rx) = Worker::start(adapter, None)?;
    worker
        .enqueue(Request {
            initial: true,
            records,
            details: Vec::new(),
            told: Default::default(),
            pages: 1,
        })
        .map_err(anyhow::Error::msg)?;
    let update = rx.recv_blocking()?.map_err(anyhow::Error::msg)?;
    let state = update.conversation.context("Select a Chat adapter")?;
    let doc = update.reply;
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "status": state.status, "prompts": state.prompts, "permission": state.permission,
            "idle": state.idle, "blocks": doc.blocks, "sections": doc.sections
        }))?
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Frame, log::Tail};
    use crate::platform::files::symlink;
    use crate::wire::Run;
    use std::{fs, io::Write};

    #[cfg(target_os = "linux")]
    #[test]
    fn a_message_for_codex_stays_in_the_thread_that_the_user_saw() {
        use super::{Review, SessionKey, codex_key};
        struct Codex(std::process::Child);
        impl Drop for Codex {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let folder = tempfile::tempdir().unwrap();
        // A program that has the file of this thread open.
        let start = |id: Option<&str>| {
            let mut command = std::process::Command::new("sleep");
            command.arg("60").stdin(std::process::Stdio::null());
            if let Some(id) = id {
                let name = format!("rollout-2026-12-23T10-00-00-{id}.jsonl");
                let path = folder.path().join(name);
                let head = serde_json::json!({"type": "session_meta", "payload": {"id": id}});
                fs::write(&path, format!("{head}\n")).unwrap();
                command.stdin(fs::File::open(path).unwrap());
            }
            Codex(command.spawn().unwrap())
        };
        let id = |n| format!("0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f0{n}");
        let (a, b, new) = (start(Some(&id(1))), start(Some(&id(2))), start(None));
        let key = SessionKey::new(&id(1));
        assert_eq!(codex_key(a.0.id()), Some(key));
        let frame = crate::grid::tests::frame();
        let holds = |codex: &Codex| Review::Thread(key).holds(codex.0.id(), &frame);
        assert!(holds(&a) && !holds(&b));
        // Codex can hide its files. That is no reason to refuse.
        assert!(holds(&new));
    }

    #[test]
    fn an_answered_claude_takes_messages_here_and_over_ssh() {
        use super::{Location, Source};
        let source = |plugin: &str, location| Source {
            plugin: plugin.into(),
            location,
            draft: false,
        };
        let remote = || Location::Remote {
            socket: "s".into(),
            instance: "i".into(),
            id: 1,
        };
        assert!(source("claude", remote()).logged_claude());
        assert!(source("claude", Location::Local("log".into())).logged_claude());
        assert!(source("claude", Location::Direct(1)).logged_claude());
        assert!(!source("codex", remote()).logged_claude());
        // Only on this computer can Chat go on beside a copy in the background.
        assert!(!source("claude", remote()).guarded());
        assert!(source("claude", Location::Local("/log".into())).guarded());
    }

    #[test]
    fn managed_commands_only_come_from_the_session_socket() {
        use std::io::{BufRead, BufReader};
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("control");
        let listener = gladterm_control::UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let mut peer = listener.accept().unwrap().0;
            let mut line = String::new();
            BufReader::new(&mut peer).read_line(&mut line).unwrap();
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&line).unwrap(),
                serde_json::json!({"op":"chat_commands","instance":"host","id":9})
            );
            writeln!(peer, r#"[["/remote","Remote task"]]"#).unwrap();
        });
        let source = super::CommandSource::Managed {
            socket: path.to_str().unwrap().into(),
            instance: "host".into(),
            id: 9,
        };
        let items = async_io::block_on(source.clone().load("claude"));
        server.join().unwrap();
        assert_eq!(items, vec![("/remote".into(), "Remote task".into())]);
        assert!(async_io::block_on(source.load("claude")).is_empty());
    }

    /// `agent send` and `agent stop` read the log this way, without `Calls`.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_copy_does_not_end_the_log_of_a_program_that_can_be_watched() {
        use super::SessionKey;
        use crate::platform::transcript::Claude;
        struct Ended(std::process::Child);
        impl Drop for Ended {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        // The worker has a thread of its own and finds the folder in the
        // variables of the program.
        let home = tempfile::tempdir().unwrap();
        let mut command = std::process::Command::new("sleep");
        command.arg("60").env("CLAUDE_CONFIG_DIR", home.path());
        let program = Ended(command.spawn().unwrap());
        let group = program.0.id();
        let stat = fs::read_to_string(format!("/proc/{group}/stat")).unwrap();
        let start = stat.rsplit_once(')').unwrap().1.split_whitespace().nth(19);
        let info = serde_json::json!({"pid":group,"procStart":start,"sessionId":"a",
            "cwd":"/work","status":"idle"});
        fs::create_dir(home.path().join("sessions")).unwrap();
        let file = home.path().join(format!("sessions/{group}.json"));
        fs::write(file, info.to_string()).unwrap();
        let until = super::Instant::now() + super::Duration::from_secs(20);
        while !Claude::known(group) {
            assert!(super::Instant::now() < until, "no variables");
            std::thread::sleep(super::Duration::from_millis(5));
        }
        let mut log = tempfile::NamedTempFile::new().unwrap();
        writeln!(log, r#"{{"event":"ready","session_id":"a"}}"#).unwrap();
        writeln!(log, r#"{{"event":"ready","session_id":"b","copy":true}}"#).unwrap();
        for (group, goes_on) in [(Some(group), true), (None, false)] {
            let (sender, documents) = async_channel::bounded::<Result<super::Document, String>>(1);
            let (_wants, wants) = async_channel::bounded(1);
            let source = super::Source {
                location: super::Location::Local(log.path().into()),
                plugin: "claude".into(),
                draft: false,
            };
            let pages = super::Pages { count: 1, wants };
            let read = async {
                let (update, ..) = documents.recv().await.unwrap().unwrap();
                let state = update.conversation.unwrap();
                assert_eq!(state.named(), Some(SessionKey::new("a")));
                Ok(())
            };
            let follow = source.follow(None, group, None, pages, &sender);
            let result = async_io::block_on(futures_lite::future::or(read, follow));
            assert_eq!(result.is_ok(), goes_on);
        }
    }

    /// `Log::read_again` relies on it for a program that ended.
    #[test]
    fn another_number_of_pages_reads_a_file_that_nobody_touched() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        writeln!(file, r#"{{"event":"ready","session_id":"a"}}"#).unwrap();
        let (sender, documents) = async_channel::bounded::<Result<super::Document, String>>(1);
        let (wants, wanted) = async_channel::bounded(1);
        let source = super::Source {
            location: super::Location::Local(file.path().into()),
            plugin: "claude".into(),
            draft: false,
        };
        let pages = super::Pages {
            count: 1,
            wants: wanted,
        };
        let read = async {
            documents.recv().await.unwrap().unwrap();
            wants.send(2).await.unwrap();
            let late = async {
                async_io::Timer::after(super::Duration::from_secs(20)).await;
                panic!("the file was not read again");
            };
            let next = futures_lite::future::or(documents.recv(), late);
            next.await.unwrap().unwrap();
            Ok(())
        };
        let follow = source.follow(None, None, None, pages, &sender);
        async_io::block_on(futures_lite::future::or(read, follow)).unwrap();
    }

    #[test]
    fn a_chat_shares_its_texts_only_with_its_own_log() {
        let source = |path: &str| super::Source {
            location: super::Location::Local(path.into()),
            plugin: "claude".into(),
            draft: false,
        };
        let events = ("/run/events-a/events.jsonl".into(), "claude".into());
        assert!(source("/run/events-a/events.jsonl").reads(&events));
        assert!(!source("/run/events-b/events.jsonl").reads(&events));
        let other = (events.0, "codex".into());
        assert!(!source("/run/events-a/events.jsonl").reads(&other));
    }

    #[test]
    fn repeated_read_failures_do_not_extend_the_deadline() {
        let start = super::Instant::now();
        let mut retry = None;
        for ms in [0, 300, 2900, 3000, 3100] {
            let now = start + super::Duration::from_millis(ms);
            assert_eq!(super::retry_read(&mut retry, now), ms < 3000);
        }
    }

    #[test]
    fn review_requires_the_whole_unwrapped_prompt_and_its_cursor() {
        let mut frame = Frame {
            terminal: Default::default(),
            pictures: Vec::new(),
            inline: None,
            seq: 1,
            cols: 20,
            rows: 2,
            offset: 0,
            history: 0,
            evicted: 0,
            cursor: Some((8, 1)),
            modes: vec!["bracketed".into()],
            wraps: vec![],
            exit: None,
            resumed: false,
            lines: vec![
                vec![].into(),
                vec![
                    Run(0, "status".into(), 0, 0, 0, 6, [None; 2]),
                    Run(6, "$".into(), 0, 0, 1, 1, [None; 2]),
                ]
                .into(),
            ],
        };
        assert!(super::exact_prompt("status$ ", &frame));
        for col in [7, 9] {
            frame.cursor = Some((col, 1));
            assert!(!super::exact_prompt("status$ ", &frame));
        }
        frame.cursor = Some((8, 1));
        for row in [0, 1] {
            frame.wraps = vec![row];
            assert!(!super::exact_prompt("status$ ", &frame));
        }
        frame.wraps.clear();
        frame.lines[1] = vec![Run(0, "status$ yes".into(), 0, 0, 0, 11, [None; 2])].into();
        assert!(!super::exact_prompt("status$ ", &frame));
    }

    #[test]
    fn initial_read_then_only_new_complete_records() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(b"{\"a\":1}\n{\"b\":").unwrap();
        let path = file.path().to_owned();
        let mut tail = Tail::open(&path).unwrap();
        let (records, revision) = tail.read().unwrap();
        assert_eq!(records, [serde_json::json!({"a":1})]);
        assert!(revision.is_none());
        file.write_all(b"2}").unwrap();
        assert!(tail.read().unwrap().0.is_empty());
        file.write_all(b"\n[]\n").unwrap();
        assert!(tail.read().unwrap_err().to_string().contains("line 3"));
    }

    #[test]
    fn paste_requires_the_same_complete_event_log() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(b"{}\n").unwrap();
        let path = file.path().to_owned();
        let mut tail = Tail::open(&path).unwrap();
        let reviewed = tail.read().unwrap().1.unwrap();
        assert!(reviewed.matches(&path));
        file.write_all(b"{").unwrap();
        assert!(!reviewed.matches(&path));
        file.write_all(b"}\n").unwrap();
        let updated = tail.read().unwrap().1.unwrap();
        assert!(updated.matches(&path));
        fs::remove_file(&path).unwrap();
        assert!(!updated.matches(&path));
        // Windows gives a new file the creation time of the old one with this
        // name, and its clock for files advances every 16 ms.
        #[cfg(windows)]
        std::thread::sleep(std::time::Duration::from_millis(50));
        fs::write(&path, b"{}\n{}\n").unwrap();
        assert!(!updated.matches(&path));
    }

    #[test]
    fn a_busy_helper_is_asked_for_a_request_again() {
        use crate::worker::acp::Reply;
        for (busy, asked) in [(0, 1), (2, 3), (9, 3)] {
            let count = std::cell::Cell::new(0);
            let reply = futures_lite::future::block_on(super::inspect(|| {
                count.set(count.get() + 1);
                std::future::ready(Ok(if count.get() <= busy {
                    Reply::Busy(String::new())
                } else {
                    Reply::Accepted
                }))
            }));
            assert_eq!(matches!(reply, Ok(Reply::Accepted)), busy < 3);
            assert_eq!(count.get(), asked);
        }
    }

    #[test]
    fn reject_oversized_and_indirect_sources() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("log");
        fs::File::create(&path)
            .unwrap()
            .set_len(1024 * 1024 + 1)
            .unwrap();
        assert!(
            Tail::open(&path)
                .unwrap()
                .read()
                .unwrap_err()
                .to_string()
                .contains("1 MiB")
        );
        let link = dir.path().join("link");
        symlink(&path, &link).unwrap();
        assert!(Tail::open(&link).is_err());
        assert!(Tail::open(dir.path()).is_err());
    }
}
