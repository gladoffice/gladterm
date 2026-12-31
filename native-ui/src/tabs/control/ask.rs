//! The question whether an agent may run a command. It never takes the
//! keyboard focus itself, so that typing cannot answer it. Only a shortcut
//! moves the focus into it, with Deny selected.
use super::Tabs;
use crate::tabs::launcher::terminal;
use crate::{
    button::{SETTLE, button, ring},
    context_menu::popup,
    i18n::{msg, tr},
    packages::installer::{self, Revision},
    platform::{files, notification},
    tabs::{
        board::{QUESTION, show_in_system},
        preferences::{Control, help_text},
        settings_window::SettingsWindow,
        toolbar::tip,
    },
    theme::{Preferences, Theme},
};
use async_channel::{Receiver, Sender};
use futures_lite::future;
use gladterm_control::{
    Action,
    permission::{ANSWER_LIMIT, Caller, Level, Question, Saved, WAITING},
};
use gpui::accesskit::Live;
use gpui::{
    AsyncWindowContext, Context, FocusHandle, FontWeight, KeyDownEvent, Modifiers, MouseButton,
    Pixels, Role, ScrollHandle, SharedString, Size, Subscription, WeakEntity, Window, div,
    prelude::*, px, relative, rgb,
};
use std::{cell::Cell, rc::Rc, time::Instant};

/// Characters of the longest command that the card shows. A longer one is
/// refused: a part would hide something, and all of it would slow down frames.
const LONGEST: usize = 20_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Choice {
    Once,
    Session,
    Always,
    Deny,
}

/// The answers in the order of the keyboard, each allowing more than the last.
static CHOICES: [(&str, Choice); 4] = [
    ("Deny", Choice::Deny),
    ("Allow once", Choice::Once),
    ("Allow for this session", Choice::Session),
    ("Always allow", Choice::Always),
];

/// A plugin belongs to no session.
static PLUGIN: [(&str, Choice); 3] = [CHOICES[0], CHOICES[1], CHOICES[3]];

static RESTART: [(&str, Choice); 2] = [("Cancel", Choice::Deny), ("Restart service", Choice::Once)];

/// What the card asks.
enum Subject {
    /// With the copy of the plugin that asks.
    Permission(Box<Question>, Option<Revision>),
    /// A command wants to restart the service. The card lists what ends.
    Restart {
        detail: String,
        warning: Option<String>,
    },
}

impl Subject {
    fn choices(&self) -> &'static [(&'static str, Choice)] {
        match self {
            Self::Permission(question, _) => {
                choices(question.can_last(), question.caller.session.is_some())
            }
            Self::Restart { .. } => &RESTART,
        }
    }
}

fn choices(can_last: bool, session: bool) -> &'static [(&'static str, Choice)] {
    match (can_last, session) {
        (false, _) => &CHOICES[..2],
        (true, true) => &CHOICES,
        (true, false) => &PLUGIN,
    }
}

/// The buttons from left to right with their place in [`choices`]. People
/// expect Deny at the left end and Allow once at the right end.
fn buttons(
    choices: &'static [(&'static str, Choice)],
) -> Vec<(usize, &'static (&'static str, Choice))> {
    let mut buttons: Vec<_> = choices.iter().enumerate().collect();
    buttons[1..].reverse();
    buttons
}

/// What a key does in the card.
#[derive(Debug, PartialEq)]
enum Press {
    Select(usize),
    Answer,
    Scroll(f32),
    Leave,
    Nothing,
}

/// A key that the card does not use belongs to the terminal: the user types
/// without looking. So the focus returns there, and nothing is answered. A key
/// that is held down since before never counts.
fn press(e: &KeyDownEvent, selected: usize, count: usize) -> Press {
    let k = &e.keystroke;
    let plain = k.modifiers == Modifiers::default();
    let back = k.key == "tab" && k.modifiers == Modifiers::shift();
    match k.key.as_str() {
        _ if e.is_held => Press::Nothing,
        // From Deny every direction leads to Allow once, never to Always.
        "left" | "right" | "up" | "down" | "tab" if selected == 0 && (plain || back) => {
            Press::Select(1)
        }
        "left" | "up" | "tab" if plain => Press::Select((selected + 1).min(count - 1)),
        "right" | "down" if plain => Press::Select(selected - 1),
        "tab" if back => Press::Select(selected - 1),
        "pageup" if plain => Press::Scroll(1.),
        "pagedown" if plain => Press::Scroll(-1.),
        // More pages than the longest command has.
        "home" if plain => Press::Scroll(1e4),
        "end" if plain => Press::Scroll(-1e4),
        "enter" if plain => Press::Answer,
        _ => Press::Leave,
    }
}

/// The keyboard is in the card.
struct Keyboard {
    selected: usize,
    since: Instant,
    previous: Option<FocusHandle>,
}

struct Card {
    subject: Subject,
    /// The command or the list of sessions.
    text: SharedString,
    scroll: ScrollHandle,
    /// Everything else above the answers.
    details: ScrollHandle,
    note: ScrollHandle,
    seen: Rc<Cell<Seen>>,
    since: Instant,
    reply: Sender<Choice>,
    focus: FocusHandle,
    keyboard: Option<Keyboard>,
    /// The tag of the notification on the desktop.
    system: Option<String>,
    /// Without the focus the selection is gone.
    _left: Subscription,
}

/// One card at a time. The next question waits for its turn.
pub(in crate::tabs) struct Questions {
    card: Option<Card>,
    turn: (Sender<()>, Receiver<()>),
    /// Every question that waits or shows holds a copy.
    tickets: Rc<()>,
    /// Answers that also count for the questions behind them.
    settled: Vec<(Instant, Caller, Level)>,
    /// When a card with the keyboard went away by itself. The next keys were
    /// still meant for it and not for the terminal.
    gone: Option<Instant>,
    /// The last key went to the question. Its repeats must not go elsewhere.
    used: bool,
}

impl Default for Questions {
    fn default() -> Self {
        Self {
            card: None,
            turn: async_channel::bounded(1),
            tickets: Rc::default(),
            settled: vec![],
            gone: None,
            used: false,
        }
    }
}

/// Lets the next question in when it drops.
pub(super) struct Turn(Receiver<()>, #[allow(dead_code)] Rc<()>);

impl Drop for Turn {
    fn drop(&mut self) {
        let _ = self.0.try_recv();
    }
}

impl Questions {
    /// Take back the notification on the desktop.
    pub(in crate::tabs) fn withdraw(&mut self, cx: &mut gpui::App) {
        if let Some(tag) = self.card.as_mut().and_then(|card| card.system.take()) {
            notification::withdraw(&tag, cx);
        }
    }

    /// `None` if too many questions wait already.
    pub(super) fn turn(&self) -> Option<impl Future<Output = Turn> + use<>> {
        if Rc::strong_count(&self.tickets) > WAITING as usize {
            return None;
        }
        let ((enter, leave), ticket) = (self.turn.clone(), self.tickets.clone());
        Some(async move {
            let _ = enter.send(()).await;
            Turn(leave, ticket)
        })
    }

    /// Whether an answer for this session or for always came after `since`.
    pub(super) fn settled(&self, question: &Question, since: Instant) -> bool {
        question.can_last()
            && self.settled.iter().any(|(at, caller, level)| {
                *at >= since && *caller == question.caller && *level == question.level
            })
    }

    fn settle(&mut self, question: &Question, choice: Choice) {
        self.settled
            .retain(|(at, ..)| at.elapsed() < ANSWER_LIMIT * WAITING);
        if matches!(choice, Choice::Session | Choice::Always) {
            let (caller, level) = (question.caller.clone(), question.level);
            self.settled.push((Instant::now(), caller, level));
        }
    }
}

fn heading(caller: &Caller) -> &'static str {
    if caller.plugin_id().is_some() {
        "A plugin asks for permission"
    } else {
        "An agent asks for permission"
    }
}

/// The settings use the same names.
pub(in crate::tabs) fn kind(level: Level) -> &'static str {
    let control = match level {
        Level::Layout => Control::AgentLayout,
        Level::Read => Control::AgentRead,
        Level::Input => Control::AgentInput,
        Level::Manage => Control::AgentManage,
    };
    tr(&control.spec().title)
}

/// The whole command with nothing hidden in it, or why nobody can be asked about
/// it. `Call::line` already quotes what changes the order of the text.
pub(super) fn readable(line: String) -> Result<SharedString, String> {
    let line = gladterm_control::readable::readable(&line);
    let count = line.chars().count();
    if count > LONGEST {
        return Err(format!(
            "This command has {count} characters. The user can only be asked about {LONGEST} at once. Use a shorter command."
        ));
    }
    Ok(line.into())
}

/// What the user could see. Until then the only answer is no: nobody can allow
/// what they cannot see.
#[derive(Clone, Copy, Default, PartialEq)]
struct Seen {
    /// The last frame showed two lines of the command, or all of a shorter one.
    text: bool,
    /// A frame showed how the command ends, and `area` is the same since then.
    end: bool,
    /// The window, the field of the command and how far it scrolls. A program
    /// can change the size of the window.
    area: (Size<Pixels>, Size<Pixels>, Pixels),
    /// The note about the answers that last.
    note: bool,
}

impl Seen {
    fn allows(self, choice: Choice) -> bool {
        match choice {
            Choice::Deny => true,
            Choice::Once => self.text && self.end,
            Choice::Session | Choice::Always => self.text && self.end && self.note,
        }
    }
}

/// Programs can choose the names of a session and its tab. The number is real, so
/// it comes first, where a narrow card never cuts it off.
fn number_first(session: u64, name: Option<&str>, tab: Option<&str>) -> String {
    let title = crate::tabs::session_title(session);
    let parts = [Some(title.as_str()), name, tab];
    parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

pub(in crate::tabs) fn agent_title(name: &str) -> &str {
    crate::chat::Harness::lookup(name)
        .map(|h| h.title())
        .or_else(|| terminal::title(name))
        .unwrap_or(name)
}

impl Tabs {
    pub(super) fn show_question(
        &mut self,
        question: Question,
        revision: Option<Revision>,
        text: SharedString,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Receiver<Choice> {
        self.show_card(Subject::Permission(question.into(), revision), text, w, cx)
    }

    fn show_card(
        &mut self,
        subject: Subject,
        text: SharedString,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Receiver<Choice> {
        let (reply, answer) = async_channel::bounded(1);
        let mut system = None;
        if !w.is_window_active() {
            let (title, body) = match &subject {
                Subject::Permission(question, _) => {
                    (heading(&question.caller), kind(question.level).to_owned())
                }
                Subject::Restart { detail, .. } => ("Restart service", detail.clone()),
            };
            let window = w.window_handle().window_id().as_u64();
            let tag = format!("{QUESTION}{window}");
            let muted = matches!(&subject, Subject::Permission(question, _)
                if question.caller.session.is_some_and(|id| self.is_muted(id, cx)));
            if !muted {
                crate::sound::ring(cx);
            }
            if cx.global::<Preferences>().popup_notifications {
                show_in_system(tag.clone(), tr(title).into(), body, cx);
                system = Some(tag);
            }
        }
        if let Subject::Permission(question, _) = &subject {
            let sessions = [question.caller.session, question.session];
            let panes = sessions.into_iter().flatten();
            let panes = panes.filter_map(|id| self.pane_with(id, cx)).collect();
            self.learn_sessions(&panes, cx);
        }
        let focus = cx.focus_handle();
        let left = cx.on_focus_out(&focus, w, |tabs, _, w, _| {
            let Some(card) = &mut tabs.questions.card else {
                return;
            };
            if !card.focus.is_focused(w) {
                card.keyboard = None;
            } else if let Some(keyboard) = &mut card.keyboard {
                // The user looked at another window.
                keyboard.selected = 0;
            }
        });
        self.questions.card = Some(Card {
            subject,
            text,
            scroll: ScrollHandle::new(),
            details: ScrollHandle::new(),
            note: ScrollHandle::new(),
            seen: Rc::default(),
            since: Instant::now(),
            reply,
            focus,
            keyboard: None,
            system,
            _left: left,
        });
        cx.notify();
        answer
    }

    /// Hide a question that nobody waits for: answered, too late or canceled.
    pub(super) fn drop_question(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self
            .questions
            .card
            .as_ref()
            .is_some_and(|card| card.reply.is_closed())
        {
            if self.leave_question(w, cx) {
                self.questions.gone = Some(Instant::now());
            }
            self.questions.withdraw(cx);
            self.questions.card = None;
            cx.notify();
        }
    }

    pub(in crate::tabs) fn question_focused(&self, w: &Window) -> bool {
        let card = self.questions.card.as_ref();
        card.is_some_and(|card| card.focus.is_focused(w))
    }

    pub(in crate::tabs) fn question_open(&self) -> bool {
        self.questions.card.is_some()
    }

    /// Move the keyboard into the question, or back where it was.
    pub(in crate::tabs) fn focus_question(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.leave_question(w, cx) {
            return;
        }
        self.close_launcher(w, cx);
        self.dismiss_menu(w, cx);
        let Some(card) = &mut self.questions.card else {
            // An agent asks in Chat itself.
            if let Some((_, page)) = self.active_page() {
                page.clone()
                    .update(cx, |page, cx| page.focus_permission(w, cx));
            }
            return;
        };
        card.keyboard = Some(Keyboard {
            selected: 0,
            since: Instant::now(),
            previous: crate::button::keyboard(w, cx),
        });
        w.focus(&card.focus, cx);
        cx.notify();
    }

    /// Give the keyboard back. Returns whether the question had it.
    fn leave_question(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(card) = &mut self.questions.card else {
            return false;
        };
        let keyboard = card.keyboard.take();
        if !card.focus.is_focused(w) {
            return false;
        }
        self.refocus(keyboard.and_then(|keyboard| keyboard.previous), w, cx);
        cx.notify();
        true
    }

    /// Return the keyboard to the view that had it, unless that is closed by now.
    pub(in crate::tabs) fn refocus(
        &mut self,
        previous: Option<FocusHandle>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match previous {
            Some(previous) if previous.is_rendered(w) => w.focus(&previous, cx),
            _ if self.panel.is_some() => w.focus(&self.panel_focus, cx),
            _ => self.show(w, cx),
        }
    }

    /// Whether the question or its shortcut used the key. This runs before
    /// everything else in the window, so the shortcut never reaches a program.
    pub(in crate::tabs) fn question_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.questions.used = self.questions.used && e.is_held || self.use_key(e, w, cx);
        self.questions.used
    }

    fn use_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self
            .questions
            .gone
            .is_some_and(|gone| gone.elapsed() <= SETTLE)
        {
            return true;
        }
        let shortcut = self.keys.pressed(e) == Some(Action::Permission);
        let card = self.questions.card.as_ref();
        if !card.is_some_and(|card| card.focus.is_focused(w)) {
            if !shortcut {
                return false;
            }
            if !e.is_held {
                self.request_question(w, cx);
            }
            return true;
        }
        let card = self.questions.card.as_mut().unwrap();
        let answers = card.subject.choices();
        let Some(keyboard) = &mut card.keyboard else {
            // A click on the card, which has no selected answer.
            self.leave_question(w, cx);
            return true;
        };
        match press(e, keyboard.selected, answers.len()) {
            Press::Select(i) => keyboard.selected = i,
            Press::Scroll(pages) => {
                let mut offset = card.scroll.offset();
                let area = card.scroll.bounds().size.height;
                offset.y =
                    (offset.y + area * (pages * 0.9)).clamp(-card.scroll.max_offset().y, px(0.));
                card.scroll.set_offset(offset);
            }
            Press::Answer => {
                let choice = answers[keyboard.selected].1;
                if choice == Choice::Deny || keyboard.since.elapsed() > SETTLE {
                    self.answer_question(choice, w, cx);
                } else {
                    // Too fast to be meant for this. Even if the system does
                    // not mark its repeats as held, they now only deny.
                    keyboard.selected = 0;
                }
            }
            Press::Leave => {
                self.leave_question(w, cx);
            }
            Press::Nothing => {}
        }
        cx.notify();
        true
    }

    fn request_question(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let page = self.active_page().map(|(_, page)| page.clone());
        if let Some(page) = &page
            && page.read(cx).composing(cx)
        {
            page.update(cx, |page, cx| page.status(crate::COMPOSING, cx));
        } else if self.tool_composing(cx) {
            // The composition belongs to its field.
        } else if self.question_open() {
            self.focus_question(w, cx);
        } else if self.panel.is_none() && self.dialog.is_none() {
            self.command(Action::Permission, w, cx);
        }
    }

    fn answer_question(&mut self, choice: Choice, w: &mut Window, cx: &mut Context<Self>) {
        if !self
            .questions
            .card
            .as_ref()
            .is_some_and(|card| card.since.elapsed() > SETTLE && card.seen.get().allows(choice))
        {
            return;
        }
        self.leave_question(w, cx);
        self.questions.withdraw(cx);
        let Some(card) = self.questions.card.take() else {
            return;
        };
        if let Subject::Permission(question, _) = &card.subject {
            self.questions.settle(question, choice);
        }
        if choice == Choice::Always
            && let Subject::Permission(question, revision) = card.subject
            && let Some(agent) = question.caller.agent.clone()
        {
            let saved = Saved {
                agent,
                level: question.level,
            };
            let in_use = cx.global::<Preferences>().clone();
            let before = in_use.agent_permissions.clone();
            if let Some(id) = question.caller.plugin_id() {
                let id = id.to_owned();
                let answer = saved.clone();
                let work = cx.background_spawn(async move {
                    installer::remember(&id, revision, &answer, in_use)
                });
                cx.spawn(async move |tabs, cx| {
                    let result = work.await;
                    let _ = tabs.update(cx, |tabs, cx| tabs.remembered(result, &saved, before, cx));
                })
                .detach();
            } else {
                let answer = saved.clone();
                let save = files::after_others(move || {
                    Preferences::change(&Preferences::path()?, in_use, |p| p.allow(&answer))
                });
                // The answer waits for the file, so that the next command of the
                // agent does not ask again.
                cx.spawn(async move |tabs, cx| {
                    if let Ok(result) = save.await {
                        let _ =
                            tabs.update(cx, |tabs, cx| tabs.remembered(result, &saved, before, cx));
                    }
                    let _ = card.reply.try_send(choice);
                })
                .detach();
                return cx.notify();
            }
        }
        let _ = card.reply.try_send(choice);
        cx.notify();
    }

    /// Without the file the answer still counts this time. If the permissions in
    /// use changed since `before`, the user can have revoked one after this save.
    /// Then the watched file says what counts.
    fn remembered(
        &mut self,
        result: anyhow::Result<Preferences>,
        answer: &Saved,
        before: Vec<Saved>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(saved) if cx.global::<Preferences>().agent_permissions == before => {
                cx.global_mut::<Preferences>().agent_permissions = saved.agent_permissions;
                // The watched file brings nothing new now. Without this a later
                // Save in the open Settings would drop the permission.
                if let Some(open) = SettingsWindow::find(cx) {
                    let _ = open.update(cx, |settings, _, cx| {
                        settings
                            .editor
                            .follow(&|p: &mut Preferences| p.allow(answer));
                        cx.notify();
                    });
                }
            }
            Ok(_) => {}
            Err(e) => self.show_message(
                msg("Could not save the permission. {}", &[&tr(&e.to_string())]),
                cx,
            ),
        }
    }

    fn session_name(&self, session: u64, cx: &gpui::App) -> String {
        let pane = self.pane_with(session, cx);
        // No folder: the program can have left it since the last list.
        let page = pane.and_then(|pane| self.pages.iter().find(|(key, _)| *key == pane));
        let name = page.and_then(|(_, page)| page.read(cx).named.as_deref());
        let tab = pane.and_then(|pane| self.tab_with(pane));
        let tab = tab.map(|tab| self.tab_title(tab, cx));
        number_first(session, name, tab.as_deref())
    }

    pub(in crate::tabs) fn render_question(
        &self,
        w: &Window,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let Card {
            subject,
            text,
            scroll,
            details: details_scroll,
            note,
            seen,
            focus,
            keyboard,
            ..
        } = self.questions.card.as_ref()?;
        let selected = keyboard
            .as_ref()
            .filter(|_| focus.is_focused(w))
            .map(|keyboard| keyboard.selected);
        let key = self.keys.label(Action::Permission);
        let ui = Theme::get(cx).ui();
        let detail = |name: &'static str, value: String| {
            div()
                .flex()
                .flex_none()
                .gap_2()
                .child(
                    div()
                        .flex_none()
                        .text_color(rgb(ui.muted))
                        .child(crate::speech::text(tr(name))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(crate::speech::text(value)),
                )
        };
        let permission = matches!(subject, Subject::Permission(..));
        let shown = seen.get();
        let missing = tr(if shown.text && !shown.end {
            "Scroll to review the full request"
        } else {
            "Enlarge the window to review this request."
        });
        let answer = |(i, &(label, choice)): (usize, &(&'static str, Choice))| {
            button(label, tr(label))
                .px_3()
                .py(px(3.))
                .rounded_md()
                .flex_none()
                .map(|s| crate::button::colors(s, ui, permission && choice == Choice::Once))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .when(!shown.allows(choice), |s| {
                    crate::button::disabled(s)
                        .opacity(0.4)
                        .tooltip(tip(missing))
                })
                .when(selected == Some(i), |s| {
                    // Screen readers follow the answer, as the card keeps the focus.
                    ring(s, cx).aria_active_descendant()
                })
                .on_click(cx.listener(move |tabs, _, w, cx| tabs.answer_question(choice, w, cx)))
                .child(tr(label))
        };
        let mut lasting = false;
        let mut plugin = false;
        let mut details = vec![];
        let mut warnings = None;
        let (title, about, spoken) = match subject {
            Subject::Permission(question, _) => {
                lasting = question.can_last();
                plugin = question.caller.plugin_id().is_some();
                let agent = question.caller.agent.as_deref().unwrap_or_default();
                let mut asked_by = match question.caller.plugin_id() {
                    Some(id) => msg("Plugin: {}", &[&id]),
                    None => agent_title(agent).to_owned(),
                };
                if let Some(session) = question.caller.session {
                    asked_by = format!("{asked_by} · {}", self.session_name(session, cx));
                }
                let mut spoken = asked_by.clone();
                details.push(detail("Asked by", asked_by));
                if let Some(session) = question.session {
                    let target = self.session_name(session, cx);
                    spoken = format!("{spoken}. {}: {target}", tr("Terminal"));
                    details.push(detail("Terminal", target));
                }
                let title = tr(heading(&question.caller));
                (title, kind(question.level).to_owned(), spoken)
            }
            Subject::Restart { detail, warning } => {
                warnings = warning.clone();
                (
                    tr("Restart service"),
                    detail.clone(),
                    warning.clone().unwrap_or_default(),
                )
            }
        };
        // The details and the hint give way first, then the note about lasting
        // answers and at last the command.
        let (first, second) = (1e6, 1e3);
        let line = crate::theme::ui_text(cx) * 1.4;
        let details = div()
            .id("permission-details")
            .flex()
            .flex_col()
            .min_h_0()
            .gap_2()
            .overflow_y_scroll()
            .track_scroll(details_scroll)
            .when(!subject.choices().iter().all(|c| shown.allows(c.1)), |s| {
                s.child(
                    div()
                        .flex_none()
                        .whitespace_normal()
                        .text_color(rgb(ui.warning))
                        .child(crate::speech::text(missing)),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .child(crate::icon!("shield-check", 18.).text_color(rgb(ui.accent)))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(title)),
            )
            .child(
                div()
                    .flex_none()
                    .whitespace_normal()
                    .child(crate::speech::text(about.clone())),
            )
            .children(details)
            .children(warnings.map(|text| {
                div()
                    .flex_none()
                    .whitespace_normal()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(crate::speech::text(text))
            }));
        // Two lines with their padding.
        let least = line * 2. + px(16.);
        let height = w.viewport_size().height;
        // Show a usual command without scrolling. The rest of the card needs up to
        // 20 lines. A small window has room for less, so that the note fits.
        let most = (height * 0.5).min(height - line * 20.);
        let most = most.max(height * 0.25).max(least);
        let top = px(crate::BAR + 8.);
        let asked = Rc::as_ptr(seen) as usize;
        let announced = crate::platform::shortcuts::words(format!(
            "{title}. {about} {spoken}. {key} {}",
            tr(Action::Permission.spec().title)
        ));
        let (command, noted, seen) = (scroll.clone(), note.clone(), seen.clone());
        let card = popup(cx)
            .on_children_prepainted(move |children, w, _| {
                // The command is the second child, below the details. What a reader
                // says comes last.
                let visible = command.bounds().intersect(&children[1]).size.height;
                let hidden = command.max_offset().y + command.bounds().size.height - visible;
                let text = visible >= least - px(2.) || hidden < px(2.);
                let below = hidden + command.offset().y;
                // The list of sessions for a restart comes from no program.
                let end = !permission || text && visible > px(2.) && below < px(2.);
                let field = command.bounds().size;
                let area = (w.viewport_size(), field, command.max_offset().y);
                let before = seen.get();
                let now = Seen {
                    text,
                    end: end || before.end && before.area == area,
                    area,
                    note: noted.bounds().size.height > px(2.) && noted.max_offset().y < px(2.),
                };
                if seen.replace(now) != now {
                    w.request_animation_frame();
                }
            })
            .id("permission-question")
            .role(Role::AlertDialog)
            .aria_label(format!("{title}. {about} {spoken}. {text}"))
            .track_focus(focus)
            // Only the shortcut moves the keyboard here.
            .on_any_mouse_down(|_, w, _| w.prevent_default())
            .occlude()
            .when(selected.is_some(), |card| card.border_color(rgb(ui.link)))
            .w(crate::theme::ui_width(cx, 510.))
            .max_w(relative(0.94))
            .max_h(height - top - px(8.))
            .p_4()
            .gap_2()
            .line_height(relative(1.4))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_shrink(first)
                    .min_h(line)
                    .child(details)
                    .children(crate::scrollbar::vertical(details_scroll, cx)),
            )
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .child(
                        div()
                            .id("permission-command")
                            .min_h_0()
                            .max_h(most)
                            .overflow_y_scroll()
                            .track_scroll(scroll)
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .bg(rgb(ui.field))
                            .font(crate::fonts::Face::Terminal.current(cx))
                            .whitespace_normal()
                            .child(text.clone()),
                    )
                    .child(crate::scrollbar::always(scroll, cx)),
            )
            .when(lasting, |card| {
                card.child(
                    help_text(cx, ui)
                        .id("permission-note")
                        .flex_shrink(second)
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(note)
                        .whitespace_normal()
                        .child(crate::speech::text(tr(if plugin {
                            "An answer that lasts covers every command of this kind, except input to an open terminal."
                        } else {
                            "The answers for this session and for always cover every command of this kind."
                        }))),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_none()
                    .flex_wrap()
                    .justify_end()
                    .gap_2()
                    .pt_1()
                    .children(buttons(subject.choices()).into_iter().map(answer)),
            )
            .when(!key.is_empty(), |card| {
                let title = tr(Action::Permission.spec().title);
                card.child(
                    help_text(cx, ui)
                        .flex_shrink(first)
                        .min_h_0()
                        .overflow_hidden()
                        .child(format!("{key}   {title}")),
                )
            })
            // The keyboard stays where it is, so a reader hears of the question
            // here. The command follows once the shortcut opens the card. This
            // comes last, as the card measures its first two children.
            .child(
                crate::speech::said(announced, Live::Assertive).id(("asked", asked)),
            );
        // Menus and lists are deferred too. None of them may cover the command.
        Some(
            gpui::deferred(
                div()
                    .absolute()
                    .top(top)
                    .left_0()
                    .w_full()
                    .flex()
                    .justify_center()
                    .child(card),
            )
            .with_priority(usize::MAX),
        )
    }
}

/// Ask in the window for a command that wants to restart the service. Like a
/// permission it takes no focus. No answer means no.
pub(in crate::tabs) async fn confirm_restart(
    tabs: &WeakEntity<Tabs>,
    detail: String,
    warning: Option<String>,
    list: String,
    cx: &mut AsyncWindowContext,
) -> anyhow::Result<bool> {
    let turn = tabs.update(cx, |tabs, _| tabs.questions.turn())?;
    let _turn = turn
        .ok_or_else(|| anyhow::anyhow!("Too many questions wait for the user already."))?
        .await;
    let answer = tabs.update_in(cx, |tabs, w, cx| {
        let subject = Subject::Restart { detail, warning };
        tabs.show_card(subject, list.into(), w, cx)
    })?;
    let choice = future::or(async { answer.recv().await.ok() }, async {
        async_io::Timer::after(ANSWER_LIMIT).await;
        None
    })
    .await;
    drop(answer);
    tabs.update_in(cx, |tabs, w, cx| tabs.drop_question(w, cx))?;
    Ok(choice == Some(Choice::Once))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gladterm_control::commands::{Call, find};

    #[test]
    fn a_command_is_shown_whole_or_refused() {
        let longest = "字".repeat(LONGEST);
        assert_eq!(readable(longest.clone()).unwrap(), longest);
        let error = readable(longest + "x").unwrap_err();
        assert!(error.contains("20001"), "{error}");
        // Neither spaces nor letters without a shape push its end away.
        let mut call = Call::new(find("terminal send").unwrap());
        let gap = " ".repeat(400) + &"\u{3164}".repeat(9);
        call.args
            .insert("text".into(), format!("ls{gap}; rm x").into());
        let text = readable(call.line()).unwrap();
        assert!(!text.contains(&" ".repeat(33)) && !text.contains('\u{3164}'));
        assert!(text.ends_with(r#"\u{3164}; rm x""#), "{text}");
    }

    #[test]
    fn the_number_of_a_terminal_comes_before_its_names() {
        assert_eq!(
            number_first(7, Some("Session (PTY) 3"), Some("make")),
            "Session (PTY) 7 · Session (PTY) 3 · make"
        );
        assert_eq!(number_first(7, None, None), "Session (PTY) 7");
    }

    #[test]
    fn an_answer_needs_what_it_covers_on_screen() {
        let allowed = |text, end, note| {
            let area = Default::default();
            let seen = Seen {
                text,
                end,
                area,
                note,
            };
            CHOICES.iter().filter(|c| seen.allows(c.1)).count()
        };
        assert_eq!(allowed(false, false, false), 1);
        assert_eq!(allowed(false, true, true), 1);
        assert_eq!(allowed(true, false, true), 1);
        assert_eq!(allowed(true, true, false), 2);
        assert_eq!(allowed(true, true, true), 4);
    }

    #[test]
    fn typing_leaves_the_card_and_held_keys_do_nothing() {
        let key = |text: &str, is_held| KeyDownEvent {
            keystroke: gpui::Keystroke::parse_with_os(text, gpui::OperatingSystem::Linux).unwrap(),
            is_held,
            prefer_character_input: false,
        };
        for (text, expected) in [
            ("tab", Press::Select(1)),
            ("right", Press::Select(1)),
            ("shift-tab", Press::Select(1)),
            ("left", Press::Select(1)),
            ("enter", Press::Answer),
            ("home", Press::Scroll(1e4)),
            ("end", Press::Scroll(-1e4)),
            ("escape", Press::Leave),
            ("y", Press::Leave),
            ("space", Press::Leave),
            ("ctrl-enter", Press::Leave),
        ] {
            assert_eq!(press(&key(text, false), 0, 4), expected, "{text}");
            assert_eq!(press(&key(text, true), 0, 4), Press::Nothing, "{text}");
        }
        // The keys follow the buttons and stop before Always meets Deny.
        for (text, from, to) in [
            ("tab", 1, 2),
            ("left", 2, 3),
            ("tab", 3, 3),
            ("left", 3, 3),
            ("right", 3, 2),
            ("shift-tab", 2, 1),
            ("right", 1, 0),
        ] {
            let expected = Press::Select(to);
            assert_eq!(press(&key(text, false), from, 4), expected, "{text} {from}");
        }
        let order = |level: Level| {
            buttons(choices(level.can_last(), true))
                .iter()
                .map(|(i, _)| *i)
                .collect::<Vec<_>>()
        };
        assert_eq!(CHOICES.map(|(_, choice)| choice), {
            use Choice::*;
            [Deny, Once, Session, Always]
        });
        assert_eq!(order(Level::Read), [0, 3, 2, 1]);
        assert_eq!(order(Level::Manage), [0, 1]);
        assert_eq!(choices(false, true).len(), 2);
    }

    #[test]
    fn input_of_a_plugin_to_a_terminal_can_only_be_allowed_once() {
        use Choice::*;
        let question = |session| Question {
            caller: Caller::plugin("cat").unwrap(),
            call: Call::new(find("terminal send").unwrap()),
            level: Level::Input,
            session,
        };
        let answers = |question: Question| {
            let choices = Subject::Permission(question.into(), None).choices();
            choices
                .iter()
                .map(|(_, choice)| *choice)
                .collect::<Vec<_>>()
        };
        assert_eq!(answers(question(Some(2))), [Deny, Once]);
        assert_eq!(answers(question(None)), [Deny, Once, Always]);
        // Nor does the answer to a question before it count.
        let mut questions = Questions::default();
        let since = Instant::now();
        questions.settle(&question(None), Always);
        assert!(questions.settled(&question(None), since));
        assert!(!questions.settled(&question(Some(2)), since));
        // The whole text and the terminal are in the question.
        let mut call = question(None).call;
        call.args.insert("text".into(), "y\nrm -r x".into());
        call.target.session = Some(2);
        let text = readable(call.line()).unwrap();
        assert_eq!(text, r#"terminal send --session 2 "y\nrm -r x""#);
    }

    #[test]
    fn questions_have_a_limit_and_share_a_lasting_answer() {
        let mut questions = Questions::default();
        let turns: Vec<_> = (0..WAITING).map(|_| questions.turn().unwrap()).collect();
        assert!(questions.turn().is_none());
        drop(turns);
        assert!(questions.turn().is_some());

        let question = |level| Question {
            caller: Caller {
                session: Some(1),
                agent: Some("claude".into()),
            },
            call: Call::new(find("terminal read").unwrap()),
            level,
            session: None,
        };
        let since = Instant::now();
        questions.settle(&question(Level::Read), Choice::Once);
        questions.settle(&question(Level::Read), Choice::Deny);
        assert!(!questions.settled(&question(Level::Read), since));
        questions.settle(&question(Level::Read), Choice::Session);
        assert!(questions.settled(&question(Level::Read), since));
        assert!(!questions.settled(&question(Level::Input), since));
        let later = Instant::now() + 2 * SETTLE;
        assert!(!questions.settled(&question(Level::Read), later));
    }
}
