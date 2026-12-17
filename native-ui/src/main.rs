//! A window shares one renderer. Each tab owns its session and local draft.
#![deny(unsafe_code)]
mod chat;
mod context_menu;
#[path = "../../shared/desktop_shell.rs"]
mod desktop_shell;
mod dock_plugin;
mod feed;
mod grid;
mod i18n;
mod icons;
use i18n::{msg, tr};
#[path = "../../shared/event_log.rs"]
mod event_log;
#[path = "../../shared/overview.rs"]
mod overview;
#[cfg(target_os = "linux")]
mod platform;
#[path = "../../shared/plugin_paths.rs"]
mod plugin_paths;
mod plugins;
mod reader;
mod rules;
mod tabs;
#[path = "../../shared/terminal.rs"]
mod terminal;
mod theme;
mod views;
mod wire;
mod worker;

use anyhow::{Context as _, Result, bail};
use gpui::{
    App, Bounds, Context, FocusHandle, KeyDownEvent, Task, Window, WindowBounds, WindowOptions,
    div, prelude::*, px, rgb, size,
};
use grid::Grid;
use platform::input::{InputMethod, Switch};
use reader::Reader;
use std::rc::Rc;
use tabs::{Action, Settings, Tabs};
use wire::{Access, Foreground, Frame, View};
use worker::{Reply, Worker};

const SKY: u32 = 0x38bdf8;
const BAR: f32 = 52.;
const FOOTER: f32 = 30.;
// GPUI's Linux backend resolves literal family names. The CSS alias
// "sans-serif" falls back to one face and loses weight and italic variants.
const UI_FONT: &str = "Noto Sans";
const MONO: &str = "DejaVu Sans Mono";
const HELP: &str = "F6  Reader      Ctrl+Shift+F  Find      Ctrl+Shift+P  Commands";
const COMPOSING: &str = "Finish composing or press Escape first.";

// Frame updates coalesce while the plugin is busy. Draft results must still
// match the local text, and a paste requires the exact reviewed daemon frame.
enum Pending {
    Screen(u64),
    Draft(String),
    Action {
        seq: u64,
        before: String,
        fields: gladterm_plugin::FormValues,
    },
}

enum Projection {
    Resolving {
        _task: Task<()>,
    },
    Screen(Extension),
    Events {
        _task: Task<()>,
        target: Option<Foreground>,
        review: Option<feed::Revision>,
        channel: Option<worker::ChatChannel>,
        checking: Option<Task<()>>,
        composer: Option<gladterm_plugin::Composer>,
        input: Option<Box<worker::AdapterInput>>,
    },
}

struct Extension {
    target: Option<Foreground>,
    worker: Worker,
    _replies: Task<()>,
    pending: Option<Pending>,
    rendered: Option<u64>,
}

// XIM may keep a candidate private. While a switch is pending the draft
// can accept that candidate and PTY input stays suspended.
#[derive(Clone, Copy)]
enum Handoff {
    Reader,
    EventDraft,
    Terminal,
    Review,
    Tab(Action),
}

enum Mode {
    Terminal,
    Sleeping,
    // Unexpected fallback must never turn draft typing into shell input.
    Paused,
    // A replacement daemon may reuse both the socket path and session ID.
    Disconnected,
    Reader(Projection),
    Review {
        target: Option<Foreground>,
        log_revision: Option<feed::Revision>,
        draft: bool,
        seq: u64,
        preview: String,
        data: Vec<u8>,
    },
    // Queueing a paste is not acceptance by the daemon. A following Enter
    // must not reach a changed prompt while the sequence check is pending.
    Sending {
        _reply: Task<()>,
    },
}

struct Client {
    tabs: gpui::WeakEntity<Tabs>,
    _window_observers: [gpui::Subscription; 3],
    active: bool,
    area: Option<tabs::layout::Rect>,
    focus: FocusHandle,
    ime: InputMethod,
    handoff: Option<Handoff>,
    ime_check: Option<Task<()>>,
    // The connection dropped before a prompt or paste was confirmed.
    unconfirmed: bool,
    route: tabs::Route,
    view: View,
    frame: Rc<Frame>,
    viewport: Option<(usize, usize)>,
    plugins: Option<plugins::Selection>,
    observe: bool,
    feed: Option<feed::Source>,
    chat: Option<Box<chat::Chat>>,
    menu: Option<Box<context_menu::Menu>>,
    mode: Mode,
    grid: Grid,
    reader: Reader,
    notice: String,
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

impl Foreground {
    fn can_paste(&self, frame: &Frame) -> bool {
        if !frame.mode("bracketed") || frame.offset != 0 || frame.exit.is_some() {
            return false;
        }
        match self.program.as_str() {
            "claude" => false,
            "codex" => {
                // A narrow hint for the tested English idle screen. It can
                // only offer a review, never authorize a paste or an Enter.
                let Some((2, row)) = frame.cursor else {
                    return false;
                };
                frame.mode("alt")
                    && frame.lines.get(row).is_some_and(|line| {
                        let text: String = line.iter().map(|run| run.1.as_str()).collect();
                        text.trim_end() == "› Ask Codex to do anything"
                    })
            }
            _ => !frame.mode("alt") && !frame.reports_mouse(),
        }
    }
}

impl Client {
    fn status(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        self.notice = message.into();
        cx.notify();
    }

    fn composing(&self, cx: &App) -> bool {
        !self.grid.mark.is_empty() || self.reader.composing(cx)
    }

    fn can_focus_input(&self, window: &Window, cx: &App) -> bool {
        // Inline jobs can start or exit while a dock owns keyboard focus.
        self.active && (self.frame.inline.is_none() || self.focus.contains_focused(window, cx))
    }

    fn switch(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        // A right click can arrive after the host sees a paste but before
        // its reply gets here. Keep a newly opened menu in charge of the keys.
        if !matches!(self.mode, Mode::Sending { .. }) {
            self.menu = None;
        }
        self.handoff = None;
        self.ime_check = None;
        if (matches!(mode, Mode::Terminal | Mode::Disconnected) || self.view.watching())
            && let Some(chat) = &mut self.chat
        {
            chat.leave_pty_chat();
        }
        if matches!(mode, Mode::Terminal) {
            self.unconfirmed = false;
        }
        self.mode = mode;
        self.reader.reset(cx);
        self.grid.reset();
        if self.can_focus_input(window, cx) {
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
        self.switch(Mode::Terminal, window, cx);
        self.status(self.terminal_help(), cx);
        self.resize(window, cx);
    }

    fn terminal_help(&self) -> &'static str {
        if self.view.watching() {
            "Watching only   ·   Select to copy   ·   Take control to type"
        } else if self.chat.as_ref().is_some_and(|c| c.harness.is_acp())
            && self.plugins.as_ref().is_some_and(|p| p.plugin == "events")
        {
            "ACP diagnostics   ·   Read only   ·   F6   Return to Chat"
        } else if self.plugins.is_none() {
            "Plugins off   ·   F6 goes to the application   ·   Ctrl Shift X   Plugins"
        } else if self.plugins.as_ref().is_some_and(|p| p.plugin == "events") {
            "F6   Local events and drafts   ·   Ctrl Shift X   Plugins   ·   Ctrl Shift T   New tab"
        } else {
            HELP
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
                        && let Some(pending) = this.handoff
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
            Handoff::Reader => self.enable(window, cx),
            Handoff::EventDraft => self.toggle_event_draft(window, cx),
            Handoff::Terminal => self.terminal(window, cx),
            Handoff::Review => self.review(window, cx),
            Handoff::Tab(action) => cx.emit(action),
        }
        cx.notify();
    }

    fn show_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.mode, Mode::Reader(_)) {
            self.request(Handoff::Terminal, window, cx);
        } else if self.ime.needs_resume_key() && !matches!(self.mode, Mode::Terminal) {
            self.pause("Terminal input paused.", window, cx);
        } else {
            self.terminal(window, cx);
        }
    }

    fn enable(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.mode, Mode::Sending { .. }) {
            return;
        }
        if self.composing(cx) {
            return self.status(COMPOSING, cx);
        }
        let Some(selection) = &self.plugins else {
            return self.request(Handoff::Tab(Action::Plugins), window, cx);
        };
        let events = selection.plugin == "events";
        let chat = self.chat.is_some();
        let installed = self.feed.as_ref().is_some_and(|s| s.installed_adapter);
        let live = !self.view.watching() && !self.observe && self.frame.exit.is_none();
        if events {
            if !live
                || self
                    .feed
                    .as_ref()
                    .is_none_or(|s| s.plugin != "builtin" && !s.installed_adapter && !chat)
            {
                return self.follow_events(None, window, cx);
            }
        } else if selection.plugin != "auto" {
            return self.open_reader(selection.plugin.clone(), None, window, cx);
        } else if !live {
            return self.open_reader("builtin".into(), None, window, cx);
        }
        let rx = match self.view.foreground() {
            Ok(rx) => rx,
            Err(e) => return self.pause(&e, window, cx),
        };
        // A tab switch, F5 or F6 drops the pending job with this projection.
        let resolve = cx.background_spawn(async move {
            let target = rx
                .recv()
                .await
                .map_err(|_| "Disconnected. Reopen this session.")??
                .target;
            if events {
                // Only the built-in reader can use the Codex completion
                // signal and its multiline paste policy.
                let target = target.filter(|f| {
                    if chat {
                        // The immutable profile checks its program in send_blocker.
                        true
                    } else if installed {
                        chat::Harness::lookup(&f.program).is_none()
                    } else {
                        f.program == "codex"
                    }
                });
                return Ok(("events".into(), target));
            }
            if let Some(target) = target
                && let Some(plugin) =
                    plugins::automatic(&target.program).map_err(|e| format!("{e:#}"))?
            {
                return Ok((plugin, Some(target)));
            }
            Ok::<_, String>(("builtin".into(), None))
        });
        let task = cx.spawn_in(window, async move |this, cx| {
            let result = resolve.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok((plugin, target)) if plugin == "events" => {
                    this.follow_events(target, window, cx)
                }
                Ok((plugin, target)) => this.open_reader(plugin, target, window, cx),
                Err(e) => this.pause(&e, window, cx),
            });
        });
        self.switch(
            Mode::Reader(Projection::Resolving { _task: task }),
            window,
            cx,
        );
        self.status("Checking the foreground application…", cx);
    }

    fn open_reader(
        &mut self,
        plugin: String,
        target: Option<Foreground>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rules = self.plugins.as_ref().unwrap().rules.clone();
        let (worker, rx) = match Worker::start(&plugin, rules) {
            Ok(worker) => worker,
            Err(e) => return self.pause(&msg("Cannot start plugin: {}", &[&e]), window, cx),
        };
        let replies = cx.spawn_in(window, async move |this, cx| {
            while let Ok(reply) = rx.recv().await {
                let update = this.update_in(cx, |this, window, cx| {
                    let result = reply.and_then(|r| this.reply(r, window, cx));
                    if let Err(e) = result {
                        this.pause(&e, window, cx);
                    }
                });
                if update.is_err() {
                    break;
                }
            }
        });
        self.switch(
            Mode::Reader(Projection::Screen(Extension {
                target,
                worker,
                _replies: replies,
                pending: None,
                rendered: None,
            })),
            window,
            cx,
        );
        self.status("Loading Reader…", cx);
        if let Err(e) = self.project() {
            self.pause(&e, window, cx);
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
        if self.frame.inline.is_some()
            && let Some(chat) = &self.chat
        {
            // The user may still be typing when the agent dies. Only Terminal
            // and an accepted exit hand the keyboard straight to the shell.
            let hold = !chat.exiting
                && !self.view.watching()
                && matches!(
                    self.mode,
                    Mode::Paused | Mode::Review { .. } | Mode::Sending { .. } | Mode::Reader(_)
                );
            if hold {
                let notice = if self.reader.has_draft(cx) {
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
            if let Some(selection) = &mut self.plugins
                && selection.plugin == "events"
            {
                selection.plugin = "auto".into();
            }
            if !hold {
                self.status(self.terminal_help(), cx);
            }
            self.resize(window, cx);
        }
        let Some(inline) = frame.inline.as_deref() else {
            return false;
        };
        self.bind_inline(inline);
        cx.notify();
        true
    }

    fn update(&mut self, frame: Frame, window: &mut Window, cx: &mut Context<Self>) {
        for (_, img) in &self.frame.pictures {
            if !frame
                .pictures
                .iter()
                .any(|(_, p)| std::sync::Arc::ptr_eq(img, p))
            {
                cx.drop_image(img.clone(), Some(window))
            }
        }
        if self.change_inline(&frame, window, cx)
            && matches!(self.mode, Mode::Sleeping)
            && self.area.is_some()
        {
            self.frame = Rc::new(frame);
            return self.enable(window, cx);
        }
        // Preserve the latest paste guard even when no paint is necessary.
        // Review must still invalidate and Reader must still see revisions.
        // Events only depend on the PTY meter and prompt eligibility.
        if self.auto_chat(&frame, cx) && self.focus.contains_focused(window, cx) {
            self.chat.as_mut().unwrap().open_when_ready = false;
            self.frame = Rc::new(frame);
            return self.enable(window, cx);
        }
        let previous = &self.frame;
        if matches!(self.mode, Mode::Terminal) && previous.same_grid(&frame)
            || matches!(self.mode, Mode::Reader(Projection::Events { .. }))
                && previous.terminal == frame.terminal
                && previous.exit == frame.exit
                && previous.cols == frame.cols
                && previous.rows == frame.rows
                && previous.offset == frame.offset
                && (frame.offset == 0 || previous.history == frame.history)
                && self.chat.as_ref().map_or_else(
                    || self.can_review(previous) == self.can_review(&frame),
                    |c| c.harness.same_surface(previous, &frame),
                )
        {
            self.frame = Rc::new(frame);
            return;
        }
        if self.active
            && self.ime.update_caret()
            && matches!(self.mode, Mode::Terminal)
            && window.is_window_active()
            && self.frame.cursor != frame.cursor
        {
            window.invalidate_character_coordinates();
        }
        self.grid.invalidate(&self.frame, &frame);
        self.frame = Rc::new(frame);
        if matches!(self.mode, Mode::Review { .. }) {
            self.pause("Screen changed. Review the new prompt.", window, cx);
        } else if let Err(e) = self.project() {
            self.pause(&e, window, cx);
        }
        cx.notify();
    }

    fn project(&mut self) -> Result<(), String> {
        let Mode::Reader(Projection::Screen(ext)) = &mut self.mode else {
            return Ok(());
        };
        let frame = &self.frame;
        if ext.target.is_none()
            && !self.view.watching()
            && !self.observe
            && (frame.mode("alt") || frame.reports_mouse())
        {
            return Err("Interactive screen. Use Terminal.".to_owned());
        }
        if ext.pending.is_none() && ext.rendered != Some(frame.seq) {
            ext.worker.screen(frame.logical_lines())?;
            ext.pending = Some(Pending::Screen(frame.seq));
        }
        Ok(())
    }

    fn reply(
        &mut self,
        update: worker::Update,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Mode::Reader(Projection::Screen(ext)) = &mut self.mode else {
            return Ok(());
        };
        match (ext.pending.take(), update.reply) {
            (Some(Pending::Screen(seq)), Reply::Screen(doc)) => {
                let frame = &self.frame;
                let locked = self.view.watching()
                    || self.observe
                    || doc.readonly
                    || frame.exit.is_some()
                    || frame.offset != 0
                    || (ext.target.is_none() && !frame.mode("bracketed"));
                ext.rendered = Some(seq);
                self.reader
                    .project(doc, update.lines, locked, self.active.then_some(window), cx);
                if let Some(target) = &ext.target
                    && !locked
                {
                    let hint = if target.can_paste(frame) {
                        "Review on the original screen   ·   No Enter added"
                    } else {
                        "Copy draft   ·   F6 to check the original prompt"
                    };
                    let status = msg("Auto   ·   {}   ·   {}", &[&target.program, &tr(hint)]);
                    self.status(status, cx);
                    return self.project();
                }
                let hint = if self.view.watching() {
                    "Watching   ·   F6 returns to the shared screen"
                } else if locked {
                    "Read only   ·   F6 to interact in Terminal"
                } else {
                    "F6   Terminal     ·     F5   Reload     ·     Draft stays local until pasted"
                };
                self.status(hint, cx);
            }
            (Some(Pending::Draft(before)), Reply::Draft { text }) => {
                if self.reader.transformed(&before, text, cx) {
                    self.status("Transformed locally. Review before pasting.", cx);
                } else {
                    self.status("Draft changed. Transform again to apply.", cx);
                }
            }
            (
                Some(Pending::Action {
                    seq,
                    before,
                    fields,
                }),
                Reply::Draft { text },
            ) => {
                if !self.active
                    || self.frame.seq != seq
                    || self.handoff.is_some()
                    || self.reader.editable_text(cx) != Ok(before.as_str())
                    || !self.reader.matches_form(&fields, cx)
                {
                    self.status(
                        "Screen, form or draft changed. Review the source and try again.",
                        cx,
                    );
                } else if text.is_empty() {
                    self.status(
                        "The plugin returned no text. Check the source or plugin.",
                        cx,
                    );
                } else {
                    self.reader.add_to_draft(&text, window, cx);
                    self.status("Added to the local draft. Review before pasting.", cx);
                }
            }
            _ => return Err("Unexpected plugin response. Check the plugin.".to_owned()),
        }
        self.project()
    }

    fn editor<'a>(&mut self, cx: &'a App) -> Result<(&mut Extension, u64, &'a str), &'static str> {
        if let Mode::Reader(Projection::Screen(ext)) = &mut self.mode
            && ext.pending.is_none()
            && ext.rendered == Some(self.frame.seq)
        {
            Ok((ext, self.frame.seq, self.reader.editable_text(cx)?))
        } else {
            Err("Wait for a stable screen and review it.")
        }
    }

    fn send_action(
        &mut self,
        id: String,
        body: String,
        fields: gladterm_plugin::FormValues,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.handoff.is_some() {
            return self.status("Finish switching views before using an action.", cx);
        }
        match self.editor(cx) {
            Ok((ext, seq, before)) => match ext.worker.enqueue(worker::Request::Draft {
                text: body,
                action: Some(id),
                fields: fields.clone(),
            }) {
                Ok(()) => {
                    ext.pending = Some(Pending::Action {
                        seq,
                        before: before.into(),
                        fields,
                    })
                }
                Err(e) => self.pause(&e, window, cx),
            },
            Err(e) => self.status(e, cx),
        }
    }

    fn transform(&mut self, action: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        match self.editor(cx) {
            Ok((_, _, "")) => self.status("Type a draft first.", cx),
            Ok((ext, _, text)) => match ext.worker.draft(text.to_owned(), action) {
                Ok(()) => ext.pending = Some(Pending::Draft(text.to_owned())),
                Err(e) => self.pause(&e, window, cx),
            },
            Err(e) => self.status(e, cx),
        }
    }

    fn target(&self) -> Option<&Foreground> {
        match &self.mode {
            Mode::Reader(Projection::Screen(ext)) => ext.target.as_ref(),
            Mode::Reader(Projection::Events { target, .. }) => target.as_ref(),
            _ => None,
        }
    }

    fn can_review(&self, frame: &Frame) -> bool {
        match &self.mode {
            Mode::Reader(Projection::Screen(ext)) => {
                ext.target.as_ref().is_none_or(|t| t.can_paste(frame))
            }
            Mode::Reader(Projection::Events {
                target: Some(target),
                review: Some(_),
                input,
                ..
            }) => {
                !self.in_chat()
                    && self.event_draft() == Some(true)
                    && target.can_paste(frame)
                    && (target.program == "codex"
                        || input
                            .as_ref()
                            .and_then(|i| i.review.as_ref())
                            .is_some_and(|rule| rule.matches(target, frame)))
            }
            _ => false,
        }
    }

    fn copy_draft(&mut self, cx: &mut Context<Self>) {
        match self.reader.editable_text(cx) {
            Ok("") => self.status("Type a draft first.", cx),
            Ok(text) => {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.to_owned()));
                let message = if self.reader.remember(cx).is_ok() {
                    "Copied and saved in this tab’s history. Check the prompt with F6 before pasting."
                } else {
                    "Copied. History keeps nonblank drafts up to 8 KiB."
                };
                self.status(message, cx);
            }
            Err(e) => self.status(e, cx),
        }
    }

    fn review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_review(&self.frame) {
            return self.status("Prompt changed. Check Terminal or copy the draft.", cx);
        }
        let codex = self
            .target()
            .is_some_and(|target| target.program == "codex");
        let draft = if matches!(self.mode, Mode::Reader(Projection::Events { .. })) {
            self.reader.editable_text(cx)
        } else {
            self.editor(cx).map(|(_, _, text)| text)
        };
        match draft {
            Ok("") => self.status("Type a draft first.", cx),
            Ok(draft) => {
                if let Err(e) = reader::check_paste(draft, codex) {
                    return self.status(e, cx);
                }
                let data = format!("\x1b[200~{draft}\x1b[201~").into_bytes();
                self.preview(self.frame.seq, draft.to_owned(), data, window, cx);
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
        let target = self.target().cloned();
        let draft = matches!(self.mode, Mode::Reader(_));
        let log_revision = match &self.mode {
            Mode::Reader(Projection::Events { review, .. }) => *review,
            _ => None,
        };
        self.switch(
            Mode::Review {
                draft,
                log_revision,
                seq,
                preview,
                data,
                target,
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
            seq,
            data,
            log_revision,
            ..
        } = &mut self.mode
        else {
            return;
        };
        if let Some(revision) = log_revision
            && self
                .feed
                .as_ref()
                .and_then(feed::Source::local_path)
                .is_none_or(|path| !revision.matches(path))
        {
            return self.pause(
                "Events changed. Press F6 to review your draft again.",
                window,
                cx,
            );
        }
        let (seq, data) = (*seq, std::mem::take(data));
        self.guarded_paste(data, seq, None, window, cx);
    }

    fn guarded_paste(
        &mut self,
        data: Vec<u8>,
        seq: u64,
        completion: Option<async_channel::Sender<Result<(), String>>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (target, draft) = match &self.mode {
            Mode::Review { target, draft, .. } => (target.clone(), *draft),
            _ => (None, false),
        };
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
                if draft && result.is_ok() {
                    // The draft is frozen throughout Review and Sending.
                    let _ = this.reader.remember(cx);
                }
                match result {
                    Ok(_) if this.ime.review_paste() || (draft && this.ime.needs_resume_key()) => {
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
        self.switch(Mode::Sending { _reply: reply }, window, cx);
        self.status("Waiting for the terminal to accept the paste…", cx);
    }

    fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.is_some() {
            return self.menu_key(e, window, cx);
        }
        // Later input supersedes a pending automatic handoff.
        if self.ime_check.take().is_some() {
            cx.notify();
        }
        let k = &e.keystroke;
        if !self.active || !window.is_window_active() || matches!(self.mode, Mode::Sending { .. }) {
            cx.stop_propagation();
            return;
        }
        if k.key == "enter"
            && !e.prefer_character_input
            && k.modifiers == gpui::Modifiers::default()
            && self.enter_submits(window, cx)
        {
            if !e.is_held {
                self.send_message(window, cx);
            }
            cx.stop_propagation();
            return;
        }
        let escape = k.key == "escape" && k.modifiers == gpui::Modifiers::default();
        if escape && let Some(next) = self.handoff {
            if !self.composing(cx) {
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
                self.status(reason, cx);
            } else if !e.is_held || action.repeats() {
                self.keyboard_switch(Handoff::Tab(action), window, cx);
            }
            cx.stop_propagation();
            return;
        }
        if self.handoff.is_none() && self.reader.form_open() && escape {
            self.cancel_form(window, cx);
            cx.stop_propagation();
            return;
        }
        if self.handoff.is_none()
            && !self.reader.form_open()
            && self.reader.visible()
            && !e.prefer_character_input
            && k.modifiers == gpui::Modifiers::secondary_key(cx)
            && matches!(k.key.as_str(), "r" | "s")
        {
            if !e.is_held {
                if k.key == "r" {
                    self.toggle_history(window, cx);
                } else {
                    let message = match self.reader.remember(cx) {
                        Ok(()) => "Saved in this tab’s history. Press Ctrl R to search.",
                        Err(error) => error,
                    };
                    self.status(message, cx);
                }
            }
            cx.stop_propagation();
            return;
        }
        if self.handoff.is_none()
            && matches!(self.mode, Mode::Reader(_))
            && !self.reader.form_open()
            && let Some(action) = self.reader.shortcut(e)
        {
            if !e.is_held {
                self.draft_action(action, window, cx);
            }
            cx.stop_propagation();
            return;
        }
        match k.key.as_str() {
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
                self.terminal(window, cx)
            }
            "f6" if matches!(self.mode, Mode::Reader(_)) => {
                self.keyboard_switch(Handoff::Terminal, window, cx)
            }
            "f6" if matches!(self.mode, Mode::Review { .. }) => self.show_grid(window, cx),
            "f6" if self.plugins.is_none() && matches!(self.mode, Mode::Terminal) => {
                return self.terminal_key(e, window, cx);
            }
            "f6" if k.modifiers.shift && matches!(self.mode, Mode::Terminal) => {
                self.raw(b"\x1b[17~".to_vec(), window, cx)
            }
            "f6" => self.keyboard_switch(Handoff::Reader, window, cx),
            "f5" if matches!(self.mode, Mode::Reader(_)) => self.enable(window, cx),
            "escape" if matches!(self.mode, Mode::Review { .. }) => self.show_grid(window, cx),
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
        let dims = self
            .grid
            .metrics
            .dimensions(size(px(area.w), px(area.h + BAR)));
        if matches!(self.mode, Mode::Review { .. })
            && (self.frame.cols > dims.0 || self.frame.rows > dims.1)
        {
            return self.pause(
                "The full prompt must fit. Enlarge the window and review again.",
                window,
                cx,
            );
        }
        if self.viewport == Some(dims) || !matches!(self.mode, Mode::Terminal) {
            return;
        }
        match self.view.resize(dims.0, dims.1) {
            Ok(()) => self.viewport = Some(dims),
            Err(e) => self.status(e, cx),
        }
    }
}

impl Render for Client {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
            .when(
                self.in_chat() || !matches!(self.mode, Mode::Terminal),
                |el| el.bg(rgb(theme.background.0)),
            )
            .text_color(rgb(0xd9e2ef))
            .font_family(prefs.ui_family.clone())
            .text_size(px(f32::from(prefs.ui_size)))
            .line_height(px(22.));
        let root = if self.in_chat() {
            root.when_some(self.attachments(cx), |root, items| root.child(items))
                .child(self.render_chat(cx))
        } else if matches!(self.mode, Mode::Reader(_)) {
            let copy_only = !self.can_review(&self.frame);
            let pane = self.area.unwrap();
            root.when_some(self.reader_chat_offer(cx), |root, offer| root.child(offer))
                .child(
                    self.reader
                        .render(copy_only, size(px(pane.w), px(pane.h + BAR)), cx),
                )
        } else {
            root.child(self.grid(cx))
        };
        let prefs = cx.global::<theme::Preferences>();
        let status_size = f32::from(prefs.status_size);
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
                None if compact => (String::new(), false),
                None => (tr("Live").to_owned(), false),
            };
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap_1()
                .text_size(px(status_size - 1.))
                .when(!compact || state.is_empty(), |s| {
                    s.child(div().mr_1().child(format!("{} × {}", f.cols, f.rows)))
                })
                .when(scrolling, |s| {
                    s.child(crate::icon!("arrow-up", status_size))
                })
                .child(state)
        };
        let notice = match self.handoff {
            _ if self.ime_check.is_some() => "Checking input method…",
            Some(Handoff::Reader) => {
                "Typing paused. Cancel IME first. Esc opens Reader · F6 stays here."
            }
            Some(Handoff::Terminal) => "Finish or cancel IME. Esc opens Terminal · F6 stays here.",
            Some(Handoff::EventDraft) => {
                "Finish or cancel IME. Esc toggles the draft · F6 stays here."
            }
            Some(Handoff::Review) => "Finish or cancel IME. Esc reviews the draft · F6 stays here.",
            Some(Handoff::Tab(_)) => {
                "Finish or cancel IME. Esc confirms tab change · F6 stays here."
            }
            None if self.notice == HELP && width < 360. => "",
            None if self.notice == HELP && compact => "F6  Reader",
            None => &self.notice,
        };
        root.when_some(self.menu.as_deref(), |root, menu| {
            root.child(menu.render(cx))
        })
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(if compact { 8. } else { 14. }))
                .h(px(FOOTER))
                .px(px(if compact { 12. } else { 20. }))
                .border_t_1()
                .border_color(rgb(0x273546))
                .bg(rgb(theme.status.0))
                .font_family(prefs.status_family.clone())
                .text_size(px(status_size))
                .line_height(px(status_size + 5.))
                .text_color(rgb(theme.status.ink(0x9eb3ce)))
                .when(self.handoff.is_none(), |s| {
                    s.child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap_2()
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
                        .child(tr(notice).to_owned()),
                )
                .when_some(self.report_hint(width, cx), |footer, hint| {
                    footer.child(hint)
                })
                .when(
                    self.handoff.is_none() && width >= 225. * status_size / 13.,
                    |s| s.child(meter),
                ),
        )
    }
}

fn main() -> Result<()> {
    let usage = "Usage: gladterm-ui SOCKET [ID [--watch] [--instance ID] [--plugin FILE] [--rich] [--observe] [--events FILE] [--rules FILE]...]";
    let mut args = std::env::args().skip(1);
    let path = args.next().context(usage)?;
    if path == "--plugins" {
        return plugins::command(&args.collect::<Vec<_>>());
    }
    let id = args
        .next()
        .map(|arg| arg.parse::<u64>())
        .transpose()
        .context(usage)?;
    let mut project = std::env::current_dir()?;
    let mut plugin = None;
    let mut rich = false;
    let mut observe = false;
    let mut events = None;
    let mut access = Access::Control;
    let mut instance = None;
    let mut rules = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--project" => {
                // Previews and file operations never follow links below the root.
                let path = std::path::absolute(args.next().context(usage)?)?;
                project = path.canonicalize().unwrap_or(path);
            }
            "--plugin" => plugin = Some(args.next().context(usage)?),
            "--rich" => rich = true,
            "--observe" => observe = true,
            "--events" => events = Some(std::path::absolute(args.next().context(usage)?)?),
            "--watch" => access = Access::Watch,
            "--instance" => instance = Some(args.next().context(usage)?),
            "--rules" => rules.push(args.next().context(usage)?),
            _ => bail!("{usage}"),
        }
    }
    let (plugin, feed) = if let Some(path) = events {
        (
            "events".into(),
            Some(feed::Source {
                location: feed::Location::Local(path),
                plugin: plugin.unwrap_or_else(|| "builtin".into()),
                installed_adapter: false,
                draft: false,
            }),
        )
    } else {
        (plugin.unwrap_or_else(|| "auto".into()), None)
    };
    let preferences = theme::Preferences::load()?;
    i18n::set_language(preferences.language);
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
    let app_id = gladterm_control::app_id()?;
    gpui_platform::application().run(move |cx: &mut App| {
        cx.set_global(preferences);
        let bounds = Bounds::centered(None, grid::initial_size(), cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.open_window(
            WindowOptions {
                window_background: cx.global::<theme::Preferences>().window_background(),
                app_id: Some(app_id.into()),
                window_decorations: Some(gpui::WindowDecorations::Client),
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(540.), px(360.))),
                ..Default::default()
            },
            move |window, cx| {
                if std::env::var_os("GLADTERM_GPU").is_some() {
                    window.on_next_frame(|w, _| eprintln!("GPU {:?}", w.gpu_specs()));
                }
                cx.new(|cx| {
                    Tabs::new(
                        path,
                        project,
                        session,
                        Settings {
                            plugins: plugins::Selection { plugin, rules },
                            rich,
                            observe,
                            feed,
                            metrics: grid::Metrics::configured(cx, None),
                        },
                        window,
                        cx,
                    )
                })
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}
