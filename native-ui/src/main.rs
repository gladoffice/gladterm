//! A window shares one renderer. Each tab owns its session and local draft.
#![deny(unsafe_code)]
// Windows would open a console next to the window.
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]
mod agents;
mod button;
mod capture;
mod chat;
#[path = "../../shared/chat_commands.rs"]
mod chat_commands;
mod context_menu;
#[path = "../../shared/desktop_shell.rs"]
mod desktop_shell;
mod dock_plugin;
mod feed;
mod file_index;
mod fonts;
mod grid;
mod history;
mod i18n;
mod icons;
mod request_preview;
use i18n::tr;
mod chat_view;
mod checksums;
#[path = "../../shared/event_log.rs"]
mod event_log;
#[path = "../../shared/input.rs"]
mod input;
#[allow(dead_code)]
#[path = "../../shared/opencode_config.rs"]
mod opencode_config;
#[path = "../../shared/overview.rs"]
mod overview;
mod packages;
mod platform;
#[path = "../../shared/plugin_paths.rs"]
mod plugin_paths;
mod plugins;
#[path = "../../shared/powershell.rs"]
mod powershell;
mod project_search;
mod rules;
mod spacing;
mod speech;
mod svg;

mod scrollbar;
#[path = "../../shared/sixel.rs"]
mod sixel;
mod sound;
mod specimen;
mod tabs;
#[path = "../../shared/terminal.rs"]
mod terminal;
mod theme;
mod update;
mod video;
mod views;
mod wire;
mod worker;

#[cfg(test)]
fn seeded(mut seed: u64) -> impl FnMut(usize) -> usize {
    move |limit| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as usize % limit
    }
}

use anyhow::{Context as _, Result, bail};
use chat_view::ChatView;
use gpui::{
    App, Context, FocusHandle, KeyDownEvent, Task, Window, WindowBounds, WindowOptions, div,
    prelude::*, px, rgb, size,
};
use grid::Grid;
use platform::{
    input::{InputMethod, Switch},
    shortcuts::{switches_chat, words},
};
use speech::Spoken;
use std::rc::Rc;
use tabs::{Action, Tabs};
use wire::{Access, Foreground, Frame, View};

const SKY: u32 = 0x38bdf8;
const BAR: f32 = 52.;
const COMPOSING: &str = "Finish composing or press Escape first.";
const CHAT_OFF: &str = "Chat mode is disabled in Settings.";
const ACP_HINT: &str =
    "Right-click the tab and choose New ACP conversation to chat with this agent.";

enum Projection {
    Resolving {
        _task: Task<()>,
    },

    Events {
        _task: Task<()>,
        target: Option<Foreground>,
        review: Option<feed::Review>,
        channel: Option<worker::ChatChannel>,
        checking: Option<Task<()>>,
        composer: Option<gladterm_plugin::Composer>,
    },
}

// XIM may keep a candidate private. While a switch is pending the draft
// can accept that candidate and PTY input stays suspended.
#[derive(Clone)]
enum Handoff {
    Chat,
    OriginalPrompt(bool),
    EventDraft,
    Terminal,

    Tab(Action),
}

enum Mode {
    Terminal,
    Sleeping,
    // Unexpected fallback must never turn draft typing into shell input.
    Paused,
    // A replacement daemon may reuse both the socket path and session ID.
    Disconnected,
    Chat(Projection),
    Review {
        target: Option<Foreground>,
        seq: u64,
        preview: String,
        data: Vec<u8>,
        /// Enter pastes. It cancels until the user selects Paste once.
        paste: bool,
    },
    // Queueing a paste is not acceptance by the daemon. A following Enter
    // must not reach a changed prompt while the sequence check is pending.
    Sending {
        _reply: Task<()>,
        /// The write of a command from Chat.
        message: Option<wire::Claim>,
    },
}

struct Client {
    tabs: gpui::WeakEntity<Tabs>,
    _window_observers: [gpui::Subscription; 3],
    owner_observers: Option<[gpui::Subscription; 2]>,
    updates: async_channel::Receiver<Result<wire::Frame, String>>,
    listener: Task<()>,
    active: bool,
    program_watch: Option<tabs::ProgramWatch>,
    area: Option<tabs::layout::Rect>,
    focus: FocusHandle,
    ime: InputMethod,
    handoff: Option<Handoff>,
    ime_check: Option<Task<()>>,
    // A key answered a paste review, chose from a menu or pressed a button. Its
    // repeats must not reach the draft or the program that got the keyboard.
    swallow_held: bool,
    question_seen: chat_view::unread::Seen,
    // The connection dropped before a prompt or paste was confirmed.
    unconfirmed: bool,
    route: tabs::Route,
    view: View,
    frame: Rc<Frame>,
    viewport: Option<(usize, usize)>,
    plugin_strip_height: f32,
    size_hint: Option<Task<()>>,
    cursor_timer: Option<Task<()>>,
    /// Waits for the next frame of a picture in the grid.
    picture_timer: Option<Task<()>>,

    feed: Option<feed::Source>,
    chat: Option<Box<chat::Chat>>,
    acp_offer: Option<(String, Option<String>)>,
    /// Another terminal has the conversation of this Antigravity open.
    elsewhere: bool,
    /// The entry of the New menu that started the program in this terminal.
    launched: Option<crate::agents::Launch>,
    /// The agent that the service sees in this terminal right now.
    recognized: Option<&'static str>,
    /// The name of the session, once a list of its service had it.
    named: Option<String>,
    /// Its current folder in that list, only to show it. A tab that opens again
    /// must not start in it: the host can have removed it since.
    place: Option<String>,
    menu: Option<Box<context_menu::Menu>>,
    mode: Mode,
    grid: Grid,
    conversation: ChatView,
    notice: String,
    /// Why the last command did nothing. It covers the notice for a while.
    refusal: Option<(&'static str, Task<()>)>,
    /// Waits until Chat can close, because the settings turned it off.
    leaving: Option<Task<()>>,
    agent: tabs::Memory,
    /// A command switches the view. The keyboard stays where it is.
    quiet: bool,
    /// Only while assistive technology is active.
    speech: Option<Box<speech::Speech>>,
}

// GPUI uses one XIM context for this window. A saved Fcitx configuration
// alone is not proof of inline preedit: changing it requires a restart.
struct InlinePreedit;
impl gpui::Global for InlinePreedit {}

fn observe_preedit(text: &str, cx: &mut App) {
    if !text.is_empty() && !cx.has_global::<InlinePreedit>() {
        cx.set_global(InlinePreedit);
    }
}

impl Client {
    /// What plugins may know about this pane.
    fn seen(&self, id: gpui::EntityId, cx: &App) -> packages::Seen {
        let owner = self.tabs.upgrade();
        let known = owner.and_then(|tabs| tabs.read(cx).seen(id, self));
        known.unwrap_or_default()
    }

    /// A pane that only watches or shows Chat has no plugin strip.
    fn offers_strip(&self) -> bool {
        !self.view.watching() && !matches!(self.mode, Mode::Chat(_))
    }

    fn status(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        self.notice = message.into();
        self.refusal = None;
        cx.notify();
    }

    fn refuse(&mut self, reason: &'static str, cx: &mut Context<Self>) {
        // A held key repeats its refusal.
        let shown = self.refusal.as_ref().is_some_and(|(old, _)| *old == reason);
        if let Some(speech) = self.speech.as_mut().filter(|_| !shown) {
            speech.say(tr(reason).to_owned());
        }
        let expiry = cx.spawn(async |this, cx| {
            async_io::Timer::after(std::time::Duration::from_secs(10)).await;
            let _ = this.update(cx, |page, cx| {
                page.refusal = None;
                cx.notify();
            });
        });
        self.refusal = Some((reason, expiry));
        cx.notify();
    }

    fn composing(&self, cx: &App) -> bool {
        !self.grid.mark.is_empty() || self.conversation.composing(cx) || self.form_composing(cx)
    }

    fn can_focus_input(&self, window: &Window, cx: &App) -> bool {
        // Inline jobs can start or exit while a dock owns keyboard focus.
        self.active
            && (self.frame.inline.is_none() && !self.quiet
                || self.focus.contains_focused(window, cx))
    }

    fn switch(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        // A right click can arrive after the host sees a paste but before
        // its reply gets here. Keep a newly opened menu in charge of the keys.
        let replying = matches!(self.mode, Mode::Sending { .. });
        if !replying {
            self.menu = None;
        }
        self.handoff = None;
        self.ime_check = None;
        let off = self.chat_off(cx);
        if (matches!(mode, Mode::Terminal | Mode::Disconnected) || self.view.watching())
            && let Some(chat) = &mut self.chat
        {
            // Nobody confirmed the text, so it stays until the user looks.
            let sent = chat.leave_pty_chat();
            if sent && (off || !matches!(mode, Mode::Disconnected)) || off && chat.abandon() {
                self.notice = chat::UNCONFIRMED.into();
            }
        }
        if matches!(mode, Mode::Terminal) {
            self.unconfirmed = false;
        }
        self.mode = mode;
        self.program_activity();
        if let Some(chat) = &mut self.chat {
            chat.reset_original();
        }
        let lost = self.stop_form(cx);
        self.unconfirmed |= lost && matches!(self.mode, Mode::Disconnected);
        self.conversation.reset(cx);
        self.grid.reset();
        // A dock can take the keyboard while a paste or folder change is pending.
        if (!replying || self.focus.contains_focused(window, cx))
            && self.can_focus_input(window, cx)
        {
            window.focus(&self.focus, cx);
        }
        if self.ime.update_caret() && matches!(self.mode, Mode::Terminal) {
            window.invalidate_character_coordinates();
        }
        cx.notify();
    }

    fn terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.mode, Mode::Sending { .. }) {
            return;
        }
        if self.composing(cx) {
            return self.status(COMPOSING, cx);
        }
        let lost = self.stop_form(cx);
        self.switch(Mode::Terminal, window, cx);
        // A message can be unconfirmed, also since before.
        if !(lost || self.notice == chat::UNCONFIRMED) {
            self.status(self.terminal_help(), cx);
        }
        self.resize(window, cx);
    }

    /// Its terminal is only the log of the connection.
    fn is_acp_chat(&self) -> bool {
        self.chat.as_ref().is_some_and(|c| c.harness.is_acp())
    }

    /// The program in this terminal can also start a new conversation over ACP.
    fn offers_acp(&self) -> bool {
        self.acp_offer.is_some()
            && self.feed.is_none()
            && self.frame.exit.is_none()
            && !self.view.watching()
    }

    fn terminal_help(&self) -> &'static str {
        if self.view.watching() {
            "Watching only   ·   Select to copy   ·   Take control to type"
        } else if self.is_acp_chat() {
            "ACP connection log   ·   Read only   ·   F6   Return to Chat"
        } else {
            ""
        }
    }

    fn pause(&mut self, reason: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.switch(Mode::Paused, window, cx);
        let resume = if self.ime.needs_resume_key() {
            "Esc resumes typing · Cancel IME first"
        } else {
            "Click terminal to resume"
        };
        self.status(format!("{}   ·   {}", tr(resume), tr(reason)), cx);
    }

    fn keyboard_switch(&mut self, next: Handoff, window: &mut Window, cx: &mut Context<Self>) {
        let gate = self.ime.keyboard_switch(cx.has_global::<InlinePreedit>());
        self.begin_handoff(next, gate, window, cx);
    }

    fn request(&mut self, next: Handoff, window: &mut Window, cx: &mut Context<Self>) {
        self.begin_handoff(next, self.ime.pointer_switch(), window, cx);
    }

    fn begin_handoff(
        &mut self,
        next: Handoff,
        gate: Switch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ime_check = None;
        if self.composing(cx) {
            return self.status(COMPOSING, cx);
        }
        if gate == Switch::Immediate {
            return self.complete(next, window, cx);
        }
        self.handoff = Some(next);
        cx.notify();
        if let Switch::Check(probe) = gate {
            let state = cx.background_spawn(probe.ready());
            let deadline = cx
                .background_executor()
                .timer(std::time::Duration::from_millis(150));
            self.ime_check = Some(cx.spawn_in(window, async move |this, cx| {
                let ready = futures_lite::future::or(state, async {
                    deadline.await;
                    false
                })
                .await;
                let _ = this.update_in(cx, |this, window, cx| {
                    this.ime_check = None;
                    cx.notify();
                    if ready
                        && this.active
                        && window.is_window_active()
                        && let Some(pending) = this.handoff.clone()
                        && !this.composing(cx)
                    {
                        this.complete(pending, window, cx);
                    }
                });
            }));
        }
    }

    fn complete(&mut self, next: Handoff, window: &mut Window, cx: &mut Context<Self>) {
        self.handoff = None;
        match next {
            Handoff::Chat => self.enable(window, cx),
            Handoff::OriginalPrompt(open) => self.set_original(open, window, cx),
            Handoff::EventDraft => self.toggle_event_draft(window, cx),
            Handoff::Terminal => self.terminal(window, cx),
            Handoff::Tab(action) => cx.emit(action),
        }
        cx.notify();
    }

    fn show_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.mode, Mode::Chat(_)) {
            self.request(Handoff::Terminal, window, cx);
        } else if self.ime.needs_resume_key() && !matches!(self.mode, Mode::Terminal) {
            self.pause("Terminal input paused.", window, cx);
        } else {
            self.terminal(window, cx);
        }
    }

    /// Whether the settings keep this terminal out of Chat. A conversation over
    /// ACP has nothing else to show.
    fn chat_off(&self, cx: &App) -> bool {
        cx.global::<theme::Preferences>().chat_disabled && !self.is_acp_chat()
    }

    /// Where Chat writes to its program. Everything that Chat gives to it asks here
    /// right before, so nothing starts or continues once the settings turn Chat off.
    fn writer(&self, cx: &App) -> Result<&View, String> {
        if self.chat_off(cx) {
            Err(CHAT_OFF.into())
        } else {
            Ok(&self.view)
        }
    }

    /// Go back to the terminal once the settings turn Chat off. This waits for the
    /// report of a message and for the end of a composition.
    fn leave_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.leaves(window, cx) {
            self.leaving = None;
            return;
        }
        self.leaving = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                async_io::Timer::after(std::time::Duration::from_millis(250)).await;
                let again = this.update_in(cx, |this, w, cx| this.leaves(w, cx));
                if !matches!(again, Ok(true)) {
                    break;
                }
            }
        }));
    }

    /// Leave Chat if nothing holds it. Tells whether to try again later.
    fn leaves(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let in_chat = |mode: &Mode| matches!(mode, Mode::Chat(_) | Mode::Sleeping);
        if !self.chat_off(cx) {
            return false;
        }
        if let Mode::Sending {
            message: Some(write),
            ..
        } = &self.mode
            && write.take()
        {
            self.switch(Mode::Terminal, window, cx);
            self.status(self.terminal_help(), cx);
            self.resize(window, cx);
        }
        // Also while Chat is paused, because the writer can still send then.
        if let Some(chat) = &mut self.chat {
            chat.take_back();
        }
        if !in_chat(&self.mode) {
            return false;
        }
        let typing = window.is_window_active() && self.focus.contains_focused(window, cx);
        let gate = self.ime.outside_switch(typing);
        // The footer asks the user to confirm the end of a composition.
        let asked = self.handoff.is_some() && gate != Switch::Immediate;
        let unreported = self.chat.as_ref().is_some_and(|chat| chat.unreported());
        if !asked && !unreported && !self.composing(cx) {
            self.quiet = true;
            self.begin_handoff(Handoff::Terminal, gate, window, cx);
            self.quiet = false;
        }
        in_chat(&self.mode)
    }

    fn enable(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.mode, Mode::Sending { .. }) {
            return;
        }
        if self.chat_off(cx) {
            if matches!(self.mode, Mode::Chat(_) | Mode::Sleeping) {
                self.leave_chat(window, cx);
                if matches!(self.mode, Mode::Terminal) {
                    return;
                }
            }
            return self.refuse(CHAT_OFF, cx);
        }
        if self.composing(cx) {
            return self.status(COMPOSING, cx);
        }
        if self.feed.is_none() {
            return;
        }
        if self.view.watching() || self.frame.exit.is_some() {
            return self.follow_events(None, window, cx);
        }
        let rx = match self.view.foreground() {
            Ok(rx) => rx,
            Err(e) => return self.pause(&e, window, cx),
        };
        let acp = self.is_acp_chat();
        let task = cx.spawn_in(window, async move |this, cx| {
            let mut result = rx.recv().await;
            // `gladterm inline` names the agent shortly before it becomes its helper.
            for _ in 0..20 {
                let early = matches!(&result, Ok(Ok(reply))
                    if reply.target.as_ref().is_some_and(|t| !t.acp_helper()));
                if !acp || !early {
                    break;
                }
                async_io::Timer::after(std::time::Duration::from_millis(50)).await;
                let Ok(Ok(rx)) = this.read_with(cx, |this, _| this.view.foreground()) else {
                    break;
                };
                result = rx.recv().await;
            }
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(Ok(reply)) => this.follow_events(reply.target, window, cx),
                Ok(Err(e)) => this.pause(&e, window, cx),
                Err(_) => this.pause("Disconnected. Reopen this session.", window, cx),
            });
        });
        self.switch(
            Mode::Chat(Projection::Resolving { _task: task }),
            window,
            cx,
        );
        self.status("Checking the foreground application…", cx);
    }

    fn leave_agent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(chat) = &self.chat {
            // The user may still be typing when the agent dies. Only Terminal
            // and an accepted exit hand the keyboard straight to the shell.
            let hold = !chat.exiting
                && !self.view.watching()
                && matches!(
                    self.mode,
                    Mode::Paused | Mode::Review { .. } | Mode::Sending { .. } | Mode::Chat(_)
                );
            if hold {
                let notice = if self.conversation.has_draft(cx) {
                    "Agent exited. Draft kept in this tab."
                } else {
                    "Agent exited. Click the terminal to continue."
                };
                self.pause(notice, window, cx);
            } else {
                self.switch(Mode::Terminal, window, cx);
            }
            self.chat = None;
            self.feed = None;
            if !hold {
                self.status(self.terminal_help(), cx);
            }
            self.resize(window, cx);
        }
    }

    /// A shell can run several agents in sequence. Never carry the previous
    /// feed, approval, or pending send into the next foreground job. Call this
    /// before replacing the frame. Returns whether the new frame has an agent.
    fn change_inline(
        &mut self,
        frame: &Frame,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.frame.inline == frame.inline {
            return false;
        }
        if self.frame.inline.is_some() || self.direct_group().is_some() {
            self.leave_agent(window, cx);
        }
        let Some(inline) = frame.inline.as_deref() else {
            return false;
        };
        self.bind_inline(inline);
        cx.notify();
        true
    }

    /// Pictures that the new frame no longer shows leave the graphics card.
    fn replace_frame(&mut self, frame: Frame, window: &mut Window, cx: &mut App) {
        for image in grid::pictures::unused(&self.frame.pictures, &frame.pictures) {
            cx.drop_image(image, Some(window))
        }
        self.frame = Rc::new(frame);
    }

    fn update(&mut self, frame: Frame, window: &mut Window, cx: &mut Context<Self>) {
        self.program_activity();
        if self.active && frame.terminal.copies != self.frame.terminal.copies {
            self.grid.copied = None;
            // What the program copied before this tab was shown again is old.
            self.grid.copied_at = (!frame.resumed).then(grid::notice);
            self.accept_copy(window, cx);
        }
        if self.change_inline(&frame, window, cx)
            && matches!(self.mode, Mode::Sleeping)
            && self.area.is_some()
        {
            self.replace_frame(frame, window, cx);
            return self.enable(window, cx);
        }
        // Preserve the latest paste guard even when no paint is necessary.
        // Review must still invalidate.
        // Events only depend on the PTY meter and prompt eligibility.
        if self.auto_chat(&frame, cx) && self.focus.contains_focused(window, cx) {
            self.chat.as_mut().unwrap().open_when_ready = false;
            self.replace_frame(frame, window, cx);
            return self.enable(window, cx);
        }
        let previous = &self.frame;
        if matches!(self.mode, Mode::Terminal) && previous.same_grid(&frame)
            || matches!(self.mode, Mode::Chat(Projection::Events { .. }))
                && !self.original_visible()
                && previous.terminal == frame.terminal
                && previous.exit == frame.exit
                && previous.cols == frame.cols
                && previous.rows == frame.rows
                && previous.offset == frame.offset
                && (frame.offset == 0 || previous.history == frame.history)
                && self
                    .chat
                    .as_ref()
                    .is_some_and(|c| c.harness.same_surface(previous, &frame))
        {
            self.replace_frame(frame, window, cx);
            self.sync_form(window, cx);
            self.sync_codex_queue(cx);
            return;
        }
        if self.active
            && self.ime.update_caret()
            && (matches!(self.mode, Mode::Terminal) || self.original_active())
            && window.is_window_active()
            && self.frame.cursor != frame.cursor
        {
            window.invalidate_character_coordinates();
        }
        self.grid.invalidate(&self.frame, &frame);
        self.replace_frame(frame, window, cx);
        if matches!(self.mode, Mode::Review { .. }) {
            self.pause("Screen changed. Review the new prompt.", window, cx);
        }
        self.settle_permission(window, cx);
        self.sync_form(window, cx);
        self.sync_codex_queue(cx);
        cx.notify();
    }

    fn copy_draft(&mut self, cx: &mut Context<Self>) {
        match self.conversation.editable_text(cx) {
            Ok("") => self.status("Type a draft first.", cx),
            Ok(text) => {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.to_owned()));
                self.status("Copied local draft. Terminal input unchanged.", cx);
            }
            Err(e) => self.status(e, cx),
        }
    }

    fn preview(
        &mut self,
        seq: u64,
        preview: String,
        data: Vec<u8>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.switch(
            Mode::Review {
                target: self.native_target().cloned(),
                seq,
                preview,
                data,
                paste: false,
            },
            window,
            cx,
        );
        self.status(
            "Check the prompt. Paste only into a text editor. No Enter is added.",
            cx,
        );
        self.resize(window, cx);
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Mode::Review {
            seq, data, target, ..
        } = &mut self.mode
        else {
            return;
        };
        let (seq, data, target) = (*seq, std::mem::take(data), target.take());
        self.guarded_paste(data, seq, target, None, window, cx);
    }

    fn guarded_paste(
        &mut self,
        data: Vec<u8>,
        seq: u64,
        target: Option<Foreground>,
        completion: Option<async_channel::Sender<Result<(), String>>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rx = match self.view.guarded(data, seq, target) {
            Ok(rx) => rx,
            Err(error) => {
                if let Some(done) = completion {
                    let _ = done.try_send(Err(error.clone()));
                }
                return self.pause(&error, window, cx);
            }
        };
        let reply = cx.spawn_in(window, async move |this, cx| {
            let received = rx.recv().await;
            let lost = received.is_err();
            let result =
                received.unwrap_or_else(|_| Err("Paste result unknown. Check the prompt.".into()));
            if let Some(done) = completion {
                let _ = done.try_send(result.as_ref().map(|_| ()).map_err(Clone::clone));
            }
            let _ = this.update_in(cx, |this, window, cx| {
                this.unconfirmed |= lost;
                match result {
                    Ok(_) if this.ime.review_paste() => {
                        this.pause("Check terminal input before pressing Enter.", window, cx)
                    }
                    Ok(_) => {
                        this.switch(Mode::Terminal, window, cx);
                        this.status("Check terminal input before pressing Enter.", cx);
                        this.resize(window, cx);
                    }
                    Err(error) => this.pause(&error, window, cx),
                }
            });
        });
        let sending = Mode::Sending {
            _reply: reply,
            message: None,
        };
        self.switch(sending, window, cx);
        self.status("Waiting for the terminal to accept the paste…", cx);
    }

    fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.is_some() {
            return self.menu_key(e, window, cx);
        }
        if self.drops_key(window, cx) {
            return cx.stop_propagation();
        }
        // A button of this pane has the keyboard, not its terminal or draft.
        if button::walking(window, cx) {
            return;
        }
        // Later input supersedes a pending automatic handoff.
        if self.ime_check.take().is_some() {
            cx.notify();
        }
        let k = &e.keystroke;
        self.swallow_held &= e.is_held;
        if !self.active
            || !window.is_window_active()
            || self.swallow_held
            || matches!(self.mode, Mode::Sending { .. })
        {
            cx.stop_propagation();
            return;
        }
        if k.key == "enter"
            && !e.prefer_character_input
            && k.modifiers == gpui::Modifiers::default()
            && self.enter_submits(window, cx)
            && !self.conversation.editor.read(cx).choosing_command()
        {
            let quoted = self.conversation.quoted;
            if !e.is_held && quoted.is_none_or(|at| at.elapsed() > button::SETTLE) {
                self.send_message(window, cx);
            }
            cx.stop_propagation();
            return;
        }
        let escape = k.key == "escape" && k.modifiers == gpui::Modifiers::default();
        if !escape && let Some(chat) = &mut self.chat {
            chat.escaped = None;
        }
        if escape && let Some(next) = self.handoff.clone() {
            if !self.composing(cx) {
                // Another tab can have the keyboard now, so its repeats end there.
                let _ = self.tabs.update(cx, |tabs, _| tabs.swallow_held = true);
                self.complete(next, window, cx);
            }
            cx.stop_propagation();
            return;
        }
        if !matches!(self.mode, Mode::Review { .. })
            && let Some(action) = self.shortcut(e, window, cx)
        {
            if let tabs::Action::Run(cmd) = action
                && cmd.is_grid()
            {
                if self.handoff.is_none() && self.grid.mark.is_empty() {
                    self.terminal_command(cmd, window, cx);
                }
            } else if let Some(reason) = self.unavailable(&action, cx) {
                // Do not end a composition for a command that cannot run.
                self.refuse(reason, cx);
            } else if !e.is_held || action.repeats() {
                self.keyboard_switch(Handoff::Tab(action), window, cx);
            }
            cx.stop_propagation();
            return;
        }
        if let Mode::Review { paste, .. } = &mut self.mode {
            let plain = k.modifiers == gpui::Modifiers::default();
            let shift = k.modifiers == gpui::Modifiers::shift();
            match k.key.as_str() {
                "left" | "right" if plain => *paste = k.key == "right",
                "tab" if plain || shift => *paste = !*paste,
                "enter" if plain && !e.is_held => {
                    let paste = *paste;
                    self.swallow_held = true;
                    if paste {
                        self.confirm(window, cx);
                    } else {
                        self.show_grid(window, cx);
                    }
                }
                _ => {}
            }
            if matches!(k.key.as_str(), "left" | "right" | "tab" | "enter") {
                cx.notify();
                return cx.stop_propagation();
            }
        }
        let key = if switches_chat(k) { "f6" } else { &k.key };
        match key {
            "e" if k.modifiers
                == (gpui::Modifiers::secondary_key(cx) | gpui::Modifiers::shift())
                && self.event_draft().is_some() =>
            {
                if !e.is_held {
                    self.keyboard_switch(Handoff::EventDraft, window, cx);
                }
            }
            "f6" if self.handoff.is_some() => {
                self.handoff = None;
                cx.notify();
            }
            "f5" if matches!(self.mode, Mode::Disconnected) && !e.is_held => {
                self.keyboard_switch(Handoff::Tab(Action::Reconnect), window, cx)
            }
            _ if matches!(self.mode, Mode::Disconnected) => {}
            _ if escape && self.ime.needs_resume_key() && matches!(self.mode, Mode::Paused) => {
                self.swallow_held = true;
                self.terminal(window, cx)
            }
            "f6" if matches!(self.mode, Mode::Chat(_)) => {
                self.keyboard_switch(Handoff::Terminal, window, cx)
            }
            "f6" | "escape" if matches!(self.mode, Mode::Review { .. }) => {
                self.swallow_held = true;
                self.show_grid(window, cx)
            }
            "f6" if !k.modifiers.shift
                && self.chat_off(cx)
                && (self.feed.is_some() || self.offers_acp()) =>
            {
                self.refuse(CHAT_OFF, cx)
            }
            "f6" if self.offers_acp()
                && matches!(self.mode, Mode::Terminal)
                && !k.modifiers.shift =>
            {
                let agent = self.acp_offer.as_ref().map(|(reader, _)| reader.as_str());
                let agent = agent.and_then(worker::profile::acp_name);
                let later = agent.is_some_and(|name| chat::Harness::in_terminal(name).is_some());
                self.status(
                    if later {
                        feed::no_conversation(self.elsewhere)
                    } else {
                        ACP_HINT
                    },
                    cx,
                )
            }
            "f6" if self.feed.is_none() && matches!(self.mode, Mode::Terminal) => {
                return self.terminal_key(e, window, cx);
            }
            "f6" if k.modifiers.shift && matches!(self.mode, Mode::Terminal) => {
                self.raw(b"\x1b[17~".to_vec(), window, cx)
            }
            "f6" => self.keyboard_switch(Handoff::Chat, window, cx),
            "f5" if matches!(self.mode, Mode::Chat(_)) => self.enable(window, cx),
            _ if self.in_chat() && self.message_key(e, window, cx) => {}
            _ if self.original_active() => {
                if self.accepts_grid_input()
                    && self.grid.mark.is_empty()
                    && self.focus.is_focused(window)
                {
                    return self.terminal_key(e, window, cx);
                }
            }
            "escape"
                if k.modifiers == gpui::Modifiers::default()
                    && self.conversation.editing(window, cx)
                    && !self.conversation.editor.read(cx).canceling_composition()
                    && !self.conversation.editor.read(cx).choosing_command()
                    && (self.can_stop() || self.service_turn().is_some()) =>
            {
                // The first one still reaches the editor.
                if !e.is_held && !self.escape_twice(window, cx) {
                    return;
                }
            }
            "tab"
                if k.modifiers == gpui::Modifiers::shift()
                    && self.conversation.editing(window, cx)
                    && !self.composing(cx)
                    && self.takes_key().is_some() =>
            {
                if !e.is_held {
                    self.press_key(false, window, cx);
                }
            }
            // Tab goes from the composer to the form above it and back. The draft
            // stays. Slash commands use the key first.
            "tab"
                if k.modifiers == gpui::Modifiers::default()
                    && self.form_visible()
                    && self.conversation.editing(window, cx)
                    && !self.composing(cx)
                    && !self.conversation.editor.read(cx).choosing_command() =>
            {
                if !e.is_held {
                    self.enter_form(window, cx);
                }
            }
            _ if self.in_chat()
                && k.modifiers == gpui::Modifiers::default()
                && self.conversation.scroll_key(&k.key, window, cx) =>
            {
                cx.notify()
            }
            // Nothing takes this text while the user has hidden the composer, or
            // if it could be left over from a dialog that closed.
            _ if self.in_chat()
                && self.event_draft().is_some()
                && !self.conversation.editor.read(cx).lent()
                && self.conversation.focus().is_focused(window)
                && !(k.modifiers.control || k.modifiers.alt || k.modifiers.platform)
                && (k.key_char.as_ref())
                    .is_some_and(|text| !text.is_empty() && !text.contains(char::is_control)) =>
            {
                self.status(chat::OPEN_COMPOSER, cx)
            }
            _ if self.handoff.is_some() && matches!(self.mode, Mode::Terminal) => {}
            _ if matches!(self.mode, Mode::Terminal) && self.grid.mark.is_empty() => {
                return self.terminal_key(e, window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn resize(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(area) = self.area else { return };
        if self.view.watching() || self.frame.exit.is_some() {
            return;
        }
        let dims = self.grid.metrics.dimensions(
            size(px(area.w), px(area.h + BAR - self.plugin_strip_height)),
            cx,
        );
        if matches!(self.mode, Mode::Review { .. })
            && (self.frame.cols > dims.0 || self.frame.rows > dims.1)
        {
            return self.pause(
                "The full prompt must fit. Enlarge the window and review again.",
                window,
                cx,
            );
        }
        if self.viewport == Some(dims)
            || !(matches!(self.mode, Mode::Terminal) || self.original_active())
        {
            return;
        }
        match self.view.resize(dims.0, dims.1) {
            Ok(()) => {
                self.viewport = Some(dims);
                self.size_hint = Some(cx.spawn(async |this, cx| {
                    async_io::Timer::after(std::time::Duration::from_secs(1)).await;
                    let _ = this.update(cx, |page, cx| {
                        page.size_hint = None;
                        cx.notify();
                    });
                }));
            }
            Err(e) => self.status(e, cx),
        }
    }
}

impl Render for Client {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.update_blink(window, cx);
        self.update_speech(window, cx);
        self.watch_question(window, cx);
        if self.in_chat()
            && let Some(chat) = &self.chat
        {
            self.conversation.load_earlier(&chat.state, window);
            self.conversation.sync_buttons(window);
            let taken = self.form_visible() || chat.permission_blocks(&self.frame);
            // A shortcut can wait for the input method. The click still counts then.
            let open = self.event_draft() == Some(true) && self.handoff.is_none();
            self.conversation.lend_keys(open, taken, cx);
        }
        let prefs = cx.global::<theme::Preferences>();
        let theme = *prefs.colors();
        let root = div()
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::key))
            .capture_key_up(cx.listener(Self::release))
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .bg(prefs.pane_background(if self.in_chat() {
                theme.chat.0
            } else {
                prefs.terminal().background.0
            }))
            .text_color(rgb(0xd9e2ef))
            .font(crate::fonts::Face::Interface.font(prefs))
            .text_size(px(f32::from(prefs.ui_size)))
            .line_height(px(22.));
        // An open menu claims the focus in place of the element that has it.
        let draft = self.conversation.editor.read(cx);
        let menu_focus = window.focused(cx).filter(|focus| {
            self.menu.is_some()
                && [&self.focus, &draft.focus, self.conversation.focus()].contains(&focus)
        });
        draft.menu.set(menu_focus.as_ref() == Some(&draft.focus));
        let area = self.area.unwrap();
        let strip = if self.offers_strip() {
            let id = cx.entity_id();
            packages::strip(
                (area.w, area.h),
                cx.weak_entity().into(),
                |cx| !matches!(self.mode, Mode::Terminal) || self.waits(cx),
                |cx| self.seen(id, cx),
                cx,
            )
        } else {
            None
        };
        let height = strip.as_ref().map_or(0., |(height, _)| *height);
        if self.plugin_strip_height != height {
            self.plugin_strip_height = height;
            self.resize(window, cx);
        }
        if !self.in_chat() {
            self.conversation.close_pictures(cx);
        } else {
            self.conversation.redraw_pictures(cx);
            self.find_pictures(cx);
        }
        let root = if self.in_chat() {
            root.when_some(self.attachments(), |root, items| root.child(items))
                .child(self.render_chat(menu_focus.as_ref(), cx))
        } else if matches!(self.mode, Mode::Chat(_)) {
            root
        } else {
            root.child(self.grid(cx))
                .children(strip.map(|(_, row)| row))
        };
        let prefs = cx.global::<theme::Preferences>();
        let footer_size = f32::from(prefs.bar_size);
        let width = self.area.unwrap().w;
        let compact = width < 560.;
        let meter = {
            let f = &self.frame;
            let (state, scrolling) = match &f.exit {
                Some(status) => (status.clone(), false),
                None if matches!(self.mode, Mode::Disconnected) => {
                    (tr("OFFLINE").to_owned(), false)
                }
                None if self.view.watching() => (tr("WATCHING").to_owned(), false),
                None if f.offset > 0 => (format!("{} / {}", f.offset, f.history), true),
                None if self.size_hint.is_some() => (format!("{} × {}", f.cols, f.rows), false),
                None => (String::new(), false),
            };
            (!state.is_empty()).then(|| {
                div()
                    .id("meter")
                    .when(self.speech.is_some(), |s| s.spoken(state.clone()))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1()
                    .when(scrolling, |s| {
                        s.child(crate::icon!("arrow-up", footer_size))
                    })
                    .child(state)
            })
        };
        let notice = match self.handoff {
            _ if self.ime_check.is_some() => "Checking input method…",
            Some(Handoff::Chat | Handoff::OriginalPrompt(_)) => {
                "Finish composing or press Escape first."
            }
            Some(Handoff::Terminal) => "Finish or cancel IME. Esc opens Terminal · F6 stays here.",
            Some(Handoff::EventDraft) => {
                "Finish or cancel IME. Esc toggles the draft · F6 stays here."
            }
            Some(Handoff::Tab(_)) => {
                "Finish or cancel IME. Esc confirms tab change · F6 stays here."
            }
            None => self
                .refusal
                .as_ref()
                .map_or(self.notice.as_str(), |(reason, _)| reason),
        };
        let grip = self.footer_grip(cx);
        // A narrow bar has no room to spare.
        let height = prefs.bar_height() - 1.;
        let badge = (!compact).then(|| {
            let (owner, id) = (cx.weak_entity().into(), cx.entity_id());
            packages::badge(width * 0.25, height, owner, |cx| self.seen(id, cx), cx)
        });
        let badge = badge.flatten();
        let gap = px(if compact { 8. } else { 14. });
        let bar = cx.global::<theme::Preferences>().bar_height() - 4.;
        let content = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(gap)
            .when(self.handoff.is_none(), |s| {
                s.child(
                    div()
                        .flex_none()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .when(self.active, |s| s.text_color(rgb(theme.ui().link)))
                        .child(format!("PTY {}", self.view.id)),
                )
            })
            .when_some(self.route.host(), |footer, host| {
                footer.child(
                    div()
                        .max_w(px((width * 0.3).min(180.)))
                        .truncate()
                        .child(format!("SSH  {}", host.target)),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(self.handoff.is_some(), |s| {
                        s.text_color(rgb(theme.ui().warning))
                    })
                    .id("status")
                    .when(self.speech.is_some() && !notice.is_empty(), |s| {
                        s.spoken(words(tr(notice).to_owned()))
                    })
                    .child(tr(notice).to_owned()),
            );
        // A message and the host of a remote terminal have to stay visible.
        let quiet = notice.is_empty() && self.route.host().is_none() && !self.waits(cx);
        let content = if quiet && !compact {
            let id = cx.entity_id();
            packages::part(
                packages::Place::StatusContent,
                (width * 0.5, bar),
                cx.weak_entity().into(),
                |cx| self.seen(id, cx),
                content,
                cx,
            )
        } else {
            content.into_any_element()
        };
        let prefs = cx.global::<theme::Preferences>();
        let root = root.children(self.speech.as_ref().and_then(|s| s.announcement()));
        root.when_some(self.menu.as_deref(), |root, menu| {
            root.child(menu.render(menu_focus.as_ref(), cx))
        })
        .child(
            prefs
                .status_bar(div())
                .flex()
                .flex_none()
                .items_center()
                .gap(gap)
                .h(px(prefs.bar_height()))
                .px(px(if compact { 12. } else { 20. }))
                .when(grip.is_some(), |s| s.pl(px(3.)))
                .border_t_1()
                .border_color(rgb(0x273546))
                .bg(rgb(theme.status.0))
                .text_color(rgb(theme.status.ink(0x9eb3ce)))
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap_1()
                        .children(grip.filter(|_| self.handoff.is_none()))
                        .child(content),
                )
                .children(badge)
                .when_some(self.report_hint(width, cx), |footer, hint| {
                    footer.child(hint)
                })
                .when(
                    self.handoff.is_none() && width >= 225. * footer_size / 13.,
                    |s| s.children(meter),
                ),
        )
    }
}

fn main() -> Result<()> {
    #[cfg(windows)]
    gladterm_control::keep_handles();
    #[cfg(windows)]
    let command = platform::process::use_console();
    #[cfg(windows)]
    if let Err(e) = gladterm_control::refuse_elevated() {
        if command {
            return Err(e.into());
        }
        // Without the settings, which every program of the user can change.
        i18n::set_language(i18n::Language::default());
        return platform::window::windows::report(Err(anyhow::anyhow!(
            i18n::tr(&e.to_string()).to_owned()
        )));
    }
    #[cfg(windows)]
    if !command {
        platform::process::keep_log();
        return platform::window::windows::report(match std::env::args_os().len() {
            // Started from Explorer. The service opens the window.
            1 => platform::process::start_service(),
            _ => run(),
        });
    }
    run()
}

fn run() -> Result<()> {
    platform::process::limit_heap();
    let usage = "Usage: gladterm-ui SOCKET [ID [--watch] [--instance ID]]";
    let mut args = std::env::args().skip(1).peekable();
    let path = args.next().context(usage)?;
    if path == "--plugins" {
        plugins::finish(plugins::command(&args.collect::<Vec<_>>()));
    }
    #[cfg(target_os = "linux")]
    if path == "--notify" {
        let message = args.next().context(usage)?;
        return Ok(async_io::block_on(platform::notification::notify(
            &message,
        ))?);
    }
    if path == views::CHECK_SVG {
        return views::check_svg();
    }
    if path == specimen::DRAW_FONT {
        specimen::helper(args.collect());
    }
    if path == "--install-plugin" {
        plugins::finish(plugins::install_piped(&args.collect::<Vec<_>>()));
    }
    let id = args
        .next_if(|arg| !arg.starts_with("--"))
        .map(|arg| arg.parse::<u64>())
        .transpose()
        .context(usage)?;
    // Query fonts while the session connects and the GPU starts.
    let (found, emoji) = async_channel::bounded::<()>(1);
    std::thread::spawn(move || {
        if platform::fonts::find_emoji() {
            let _ = found.send_blocking(());
        }
    });
    let mut project = None;
    let mut access = Access::Control;
    let mut temporary = false;
    let mut files = false;
    let mut no_plugins = std::env::var_os("GLADTERM_NO_STARTUP").is_some_and(|v| v == "1");
    let mut instance = None;
    let (mut restart, mut end) = (None, Vec::new());
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--project" => {
                project = Some(std::path::absolute(args.next().context(usage)?)?);
            }
            "--watch" => access = Access::Watch,
            "--temporary" => temporary = true,
            // `gladterm edit` sends them once the window is open.
            "--files" => files = true,
            "--no-plugins" => no_plugins = true,
            "--restart" => restart = Some(args.next().context(usage)?),
            "--end" => end.push(args.next().context(usage)?),
            "--instance" => instance = Some(args.next().context(usage)?),
            _ => bail!("{usage}"),
        }
    }
    let project = match project {
        None => std::env::current_dir()?,
        // The last window has resolved it. A server that is away must not keep
        // the new one from opening.
        Some(path) if restart.is_some() => path,
        // Previews and file operations never follow links below the root.
        Some(path) => platform::files::canonicalize(&path).unwrap_or(path),
    };
    let (mut preferences, error) = theme::Preferences::start();
    if let Some(error) = &error {
        eprintln!("{error}");
    }
    i18n::set_language(preferences.language);
    // Repeat the check in the user's language to explain any default colors.
    let theme_error = preferences.load_themes();
    let notices = [error, preferences.kept_notice(), theme_error];
    wire::set_colors(&preferences.terminal());
    wire::set_engine(preferences.terminal_engine);
    let session = id
        .map(|id| {
            async_io::block_on(wire::Session::connect(
                &path,
                id,
                access,
                instance.as_deref(),
            ))
        })
        .transpose()?;
    let restart = restart
        .map(|file| tabs::Handover::read(file.into(), end))
        .transpose()?;
    let saved = if restart.is_some() || files {
        Ok(None)
    } else if session.is_none() {
        saved_window(&preferences)
    } else {
        Ok(None)
    };
    let app_id = gladterm_control::app_id()?;
    #[cfg(target_os = "macos")]
    {
        platform::input::repeat_held_keys();
        platform::menu::ask_before_quit();
    }
    let (app, rasterizer) = platform::text::application();
    #[cfg(target_os = "macos")]
    let addresses = {
        let (send, receive) = async_channel::unbounded();
        app.on_open_urls(move |addresses| _ = send.try_send(addresses));
        receive
    };
    app.run(move |cx: &mut App| {
        // Files that start the application arrive before this.
        #[cfg(target_os = "macos")]
        let (files, saved) = if addresses.is_empty() {
            (files, saved)
        } else {
            (true, Ok(None))
        };
        cx.set_global(rasterizer);
        // Windows shows notifications only of applications it knows.
        #[cfg(windows)]
        cx.set_app_identity(app_id, "GladTerm");
        file_index::manager::start();
        cx.on_app_quit(|_| async { platform::office::clean() })
            .detach();
        cx.on_app_quit(|_| platform::files::state_settled())
            .detach();
        if let Err(e) = fonts::register(cx.text_system()) {
            eprintln!("Cannot load bundled fonts: {e}");
        }
        cx.set_global(preferences);
        cx.spawn(async move |cx| {
            if emoji.recv().await.is_ok() {
                cx.update(|cx| cx.refresh_windows());
            }
        })
        .detach();
        for message in notices.iter().flatten() {
            theme::LoadNotice::add(message, cx);
        }
        views::icons::Icons::install(cx);
        speech::install(cx);
        if !no_plugins {
            packages::install(cx);
        }
        #[cfg(target_os = "macos")]
        platform::menu::install(cx, Tabs::settings_from_menu, Tabs::quit, Tabs::may_quit);
        #[cfg(target_os = "macos")]
        platform::menu::on_reopen(cx, open_main);
        #[cfg(windows)]
        platform::session_end::install(cx, Tabs::stops_session, Tabs::save_at_session_end);
        #[cfg(target_os = "linux")]
        Tabs::hold_session(cx);
        update::start(cx);
        tabs::watch_settings(notices[0].clone(), cx);
        if files {
            cx.set_global(MainWindow {
                path: path.clone(),
                project: project.clone(),
            });
        }
        let placement = placement(&saved, cx).or_else(|| restart.as_ref()?.placement());
        let bounds = window_bounds(placement, cx);
        let opened = cx.open_window(desktop_options(app_id, bounds, cx), move |window, cx| {
            cx.on_window_closed(Tabs::desktop_closed).detach();
            if std::env::var_os("GLADTERM_GPU").is_some() {
                window.on_next_frame(|w, _| eprintln!("GPU {:?}", w.gpu_specs()));
            }
            cx.new(|cx| match restart {
                Some(restart) => Tabs::restarted(path, project, restart, temporary, window, cx),
                None if files => Tabs::for_files(path, project, window, cx),
                None => Tabs::new(path, project, session, saved, temporary, window, cx),
            })
        });
        #[cfg(target_os = "macos")]
        cx.spawn(async move |cx| {
            if let Err(error) = opened.await {
                platform::menu::no_window(&error);
            }
            while let Ok(addresses) = addresses.recv().await {
                cx.update(|cx| Tabs::open_addresses(addresses, cx));
            }
        })
        .detach();
        #[cfg(not(target_os = "macos"))]
        opened.detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}

/// What the usual window needs in a desktop that started only with some files.
/// macOS runs one application, so nothing else would open that window there.
struct MainWindow {
    path: String,
    project: std::path::PathBuf,
}

impl gpui::Global for MainWindow {}

/// Open the usual window with the saved layout. False if this desktop had it.
fn open_main(cx: &mut App) -> bool {
    if !cx.has_global::<MainWindow>() {
        return false;
    }
    let MainWindow { path, project } = cx.remove_global();
    let app_id = match gladterm_control::app_id() {
        Ok(id) => id,
        Err(e) => {
            eprintln!("{e}");
            return false;
        }
    };
    let saved = saved_window(cx.global());
    let bounds = window_bounds(placement(&saved, cx), cx);
    cx.open_window(desktop_options(app_id, bounds, cx), move |window, cx| {
        cx.new(|cx| Tabs::new(path, project, None, saved, false, window, cx))
    })
    .detach_and_log_err(cx);
    true
}

type Saved = std::io::Result<Option<tabs::SavedWindow>>;

fn saved_window(preferences: &theme::Preferences) -> Saved {
    if preferences.restore_layout || preferences.remember_window {
        tabs::SavedWindow::read()
    } else {
        Ok(None)
    }
}

fn placement(saved: &Saved, cx: &App) -> Option<platform::window::Placement> {
    let saved = saved.as_ref().ok()?.as_ref()?;
    let remember = cx.global::<theme::Preferences>().remember_window;
    remember.then(|| saved.placement()).flatten()
}

/// The place of a window with its screen, if that is known.
type Place = (WindowBounds, Option<gpui::DisplayId>);

fn window_bounds(placement: Option<platform::window::Placement>, cx: &App) -> Place {
    placement.map_or_else(
        || {
            let bounds = platform::window::first_bounds(grid::initial_size(), cx);
            (WindowBounds::Windowed(bounds), None)
        },
        |placement| placement.restore(cx),
    )
}

fn desktop_options(app_id: &'static str, (bounds, screen): Place, cx: &App) -> WindowOptions {
    platform::window::with_own_title_bar(WindowOptions {
        window_background: cx.global::<theme::Preferences>().window_background(),
        app_id: Some(app_id.into()),
        window_bounds: Some(bounds),
        display_id: screen,
        window_min_size: Some(platform::window::minimum_size()),
        ..Default::default()
    })
}
