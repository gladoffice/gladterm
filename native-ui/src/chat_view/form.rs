//! A question or an approval of the original program as a form. Choices stay local
//! until the user confirms them. Then each key is checked against the live
//! dialog, which still belongs to the original program. The questions of
//! OpenCode come from its service and are answered there in one step.
use super::{Draft, adapter::permission_colors, sections::diff_background};
#[path = "question.rs"]
mod question;
use crate::{
    Client, Foreground, Frame, Mode, Projection,
    button::SETTLE,
    chat::{
        CONVERSATION_CHANGED, Chat, Harness, PROMPT_CHANGED,
        answer::{self, CHANGED, Goal},
        form::{
            self, Action, Body, Change, Choice, Form, Kind, Own, Records, Request, TextRows, codex,
        },
    },
    context_menu::matches_shortcut,
    feed::Review,
    i18n::{msg, shortcut, tr},
    platform::{
        files::{Inspect, open_no_follow},
        shortcuts::words,
        transcript::{self, Dialog},
    },
    speech::Spoken,
    tabs::tip,
    theme::{Theme, UiColors},
    views::{MarkdownEvent, MarkdownPreview},
    wire::Claim,
    worker::{
        SessionKey,
        profile::{Detector, Profile},
        rich::Gutter,
    },
};
use gladterm_control::REQUESTS;
use gpui::{
    AnyElement, App, AsyncWindowContext, ClickEvent, Context, Div, Entity, FocusHandle, FontWeight,
    KeyDownEvent, MouseButton, MouseDownEvent, Role, ScrollHandle, Stateful, Subscription, Task,
    WeakEntity, Window, accesskit::Live, canvas, div, prelude::*, px, rgb,
};
use std::{
    cell::Cell,
    io::Read,
    path::PathBuf,
    rc::Rc,
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(15);
/// The dialog must stand still this long before a key.
const QUIET: Duration = Duration::from_millis(45);
/// Keys that come sooner after a page appears were meant for something else.
const UNREAD: Duration = Duration::from_millis(500);
static PAGES: AtomicUsize = AtomicUsize::new(1);
const UNEXPECTED: &str = "{} did not react as expected. Check the original prompt.";
/// Enter alone sends the text as a wish to change the plan.
const APPROVE: &str = "Ctrl+Enter";
const PLAN_CHANGED: &str = "The plan changed. Review it again.";

/// The files in which a program says what it waits for.
#[derive(Clone)]
enum Source {
    Claude(u32),
    Codex(PathBuf),
    Agy(u32),
}

impl Source {
    fn read(self, claude: &mut transcript::Pending) -> Records {
        match self {
            Self::Claude(group) => Records::Claude(claude.read(group)),
            Self::Codex(path) => Records::Codex(read_requests(&path).unwrap_or_default()),
            Self::Agy(group) => Records::Agy(transcript::agy_pending(group)),
        }
    }
}

fn read_requests(path: &std::path::Path) -> Option<Vec<codex::Pending>> {
    const LIMIT: u64 = 4 * 1024 * 1024;
    let file = open_no_follow(path).ok()?;
    if !file.info().ok()?.is_file() {
        return None;
    }
    let mut data = Vec::new();
    file.take(LIMIT).read_to_end(&mut data).ok()?;
    serde_json::from_slice(&data).ok()
}

/// The requests that the program recorded. They are read only while it waits
/// for an answer.
#[derive(Default)]
pub(crate) struct Lookup {
    pub(crate) records: Option<Records>,
    /// Agents in the background cause many events during one dialog.
    claude: transcript::Pending,
    reading: Option<Task<()>>,
    tries: usize,
}

#[derive(Clone, Default)]
struct Picks {
    checked: Vec<bool>,
    text: String,
    /// The user changed something that the terminal does not show yet.
    touched: bool,
}

struct Plan {
    path: PathBuf,
    text: String,
    view: Entity<MarkdownPreview>,
    /// Nobody can approve a plan before all of it is there to read.
    complete: bool,
    _events: [Subscription; 2],
}

/// An answer on its way. Without this nothing more of it is written.
struct Sending {
    _task: Task<()>,
    /// The key that was sent last, until its effect is known.
    write: Option<Claim>,
    /// The dialog ends with that key.
    leaves: bool,
}

impl Sending {
    /// Take the key back. Returns whether the program can have it already.
    fn withdraw(&mut self) -> bool {
        self.write.take().is_some_and(|claim| !claim.take())
    }
}

impl Drop for Sending {
    fn drop(&mut self) {
        self.withdraw();
    }
}

pub(crate) struct FormView {
    /// All pages of a question from OpenCode. No screen has to match them.
    asked: Option<question::Asked>,
    form: Form,
    picks: Picks,
    /// The row that the keyboard acts on.
    row: usize,
    /// Choices on other tabs that were not sent.
    kept: Vec<(Form, Picks)>,
    text: Entity<Draft>,
    _typing: Subscription,
    focus: FocusHandle,
    tabs: ScrollHandle,
    choices: ScrollHandle,
    details: ScrollHandle,
    plan: Option<Plan>,
    reading: Option<Task<()>>,
    sending: Option<Sending>,
    /// The task sends the choices of this page and not only a change of tab.
    confirming: bool,
    /// The original prompt has to be used for this page.
    failed: bool,
    /// The dialog on screen is this page and can be read.
    present: bool,
    /// When the user could first see this dialog.
    since: Instant,
    /// When the program's page was on the screen, from which its keys count.
    drawn: Rc<Cell<Option<Instant>>>,
    /// When Tab came here from a draft.
    entered: Option<Instant>,
    rows: TextRows,
    /// Tells pages apart, also those of different forms. A press on one must not
    /// click the next.
    page: usize,
}

impl Picks {
    fn of(form: &Form) -> Self {
        let typed = form.typed.then(|| form.options.last()).flatten();
        Self {
            checked: form.options.iter().map(|o| o.checked).collect(),
            text: typed.map_or_else(String::new, |o| o.label.clone()),
            touched: false,
        }
    }

    /// The choices as the submit page lists them.
    fn answer<'a>(&'a self, form: &'a Form) -> Vec<&'a str> {
        let own = form.text_row();
        let count = form.options.len();
        let chosen = (0..count).filter(|&i| self.checked[i]).map(|i| {
            if own == Some(i) {
                self.text.trim()
            } else {
                form.options[i].label.as_str()
            }
        });
        chosen.collect()
    }

    fn chosen(&self) -> Option<usize> {
        self.checked.iter().position(|checked| *checked)
    }
}

impl FormView {
    /// The page, as long as the screen of the program shows it.
    pub(crate) fn shown(&self) -> Option<&Form> {
        self.present.then_some(&self.form)
    }

    fn new(form: Form, rows: TextRows, cx: &mut Context<Client>) -> Self {
        let text = cx.new(|cx| Draft::field(tr("Type your answer"), "", cx));
        let typing = cx.observe(&text, |client, text, cx| {
            let text = text.read(cx).text().to_owned();
            if let Some(view) = client.form()
                && view.picks.text != text
                && let Some(row) = view.form.text_row()
            {
                // The answer on its way already has its text.
                if view.confirming {
                    return view.fill(cx);
                }
                view.picks.text = text;
                view.picks.touched = true;
                view.row = row;
                let own = !view.picks.text.trim().is_empty();
                if own != view.picks.checked[row] {
                    view.pick(row);
                }
                cx.notify();
            }
        });
        let mut view = Self {
            asked: None,
            picks: Picks::default(),
            row: 0,
            kept: Vec::new(),
            text,
            _typing: typing,
            focus: cx.focus_handle(),
            tabs: ScrollHandle::new(),
            choices: ScrollHandle::new(),
            details: ScrollHandle::new(),
            plan: None,
            reading: None,
            sending: None,
            confirming: false,
            failed: false,
            present: true,
            since: Instant::now(),
            drawn: Rc::default(),
            entered: None,
            rows,
            page: 0,
            form: form.clone(),
        };
        view.show(form, cx);
        view
    }

    fn show(&mut self, form: Form, cx: &mut Context<Client>) {
        if self.picks.touched && !self.confirming && !self.form.tabs.is_empty() {
            let old = (self.form.clone(), std::mem::take(&mut self.picks));
            self.kept.retain(|(form, _)| !form.same_page(&old.0));
            self.kept.push(old);
        }
        let kept = self.kept.iter().position(|(old, _)| old.same_page(&form));
        self.picks = match kept {
            Some(at) => self.kept.remove(at).1,
            None => Picks::of(&form),
        };
        self.row = form.start(self.picks.chosen());
        if !self.form.same_dialog(&form) {
            self.since = Instant::now();
        }
        self.form = form;
        self.drawn = Rc::default();
        self.present = true;
        self.failed = false;
        self.confirming = false;
        self.plan = None;
        self.reading = None;
        self.choices = ScrollHandle::new();
        self.details = ScrollHandle::new();
        self.page = PAGES.fetch_add(1, Ordering::Relaxed);
        self.tabs.scroll_to_item(self.form.tab);
        self.fill(cx);
    }

    /// Nobody can have read this page yet, so no key can be an answer to it.
    fn unread(&self) -> bool {
        self.drawn.get().is_none_or(|at| at.elapsed() < UNREAD)
    }

    /// Mark a row for the keyboard and keep it in sight.
    fn move_to(&mut self, row: usize) {
        self.row = row;
        // The question stands above the choices.
        let question = usize::from(!self.form.question.is_empty());
        self.choices.scroll_to_item(row + question);
    }

    /// Show another part of what the user is asked to approve.
    fn turn(&self, back: bool, cx: &mut App) {
        if let Some(plan) = &self.plan {
            return plan.view.update(cx, |view, cx| view.turn(back, cx));
        }
        let long = self.details.max_offset().y > px(0.);
        let area = if long { &self.details } else { &self.choices };
        let page = area.bounds().size.height * if back { 0.9 } else { -0.9 };
        let mut offset = area.offset();
        offset.y = (offset.y + page).clamp(-area.max_offset().y, px(0.));
        area.set_offset(offset);
    }

    /// The text was typed that the user can approve the plan with.
    fn approves_with_text(&self) -> bool {
        self.form.approves_with_text()
            && self.picks.checked.last() == Some(&true)
            && !self.picks.text.trim().is_empty()
    }

    fn fill(&self, cx: &mut Context<Client>) {
        let text = self.picks.text.clone();
        let card =
            (self.form.kind == Kind::Permission).then(|| permission_colors(Theme::get(cx).ui()));
        self.text.update(cx, |field, cx| {
            field.card = card;
            if field.text() != text {
                field.set_text(text, cx);
            }
        });
    }

    fn pick(&mut self, row: usize) {
        self.move_to(row);
        self.picks.touched = true;
        if self.form.kind == Kind::Multiple {
            self.picks.checked[row] ^= true;
        } else {
            self.picks.checked.fill(false);
            self.picks.checked[row] = true;
        }
    }

    /// What the confirm button sends, or what is missing.
    fn goal(&self) -> Result<Goal, &'static str> {
        const CHOOSE: &str = "Choose an answer first.";
        const TYPE: &str = "Type your answer first.";
        if self.form.kind == Kind::Submit {
            return Ok(Goal::Choose(0));
        }
        let row = self.form.text_row();
        // Without text an option with a field for more is one like the others.
        let own = row.is_some_and(|row| self.picks.checked[row])
            && (self.form.own != Own::Extra || !self.picks.text.trim().is_empty());
        let text = own.then(|| answer_text(&self.picks.text)).transpose()?;
        if text.as_ref().is_some_and(String::is_empty) {
            return Err(TYPE);
        }
        if self.form.kind == Kind::Multiple {
            let fixed = row.unwrap_or(self.form.options.len());
            let checked = self.picks.checked[..fixed].to_vec();
            if text.is_none() && !checked.contains(&true) {
                return Err(CHOOSE);
            }
            return Ok(Goal::Fill { checked, text });
        }
        match text {
            Some(text) => Ok(Goal::Text(text)),
            None => self.picks.chosen().map(Goal::Choose).ok_or(CHOOSE),
        }
    }

    /// Whether the confirm button ends a dialog with several questions.
    fn submits(&self) -> bool {
        self.form.kind == Kind::Submit || !self.form.tabs.is_empty() && self.form.finish == "Submit"
    }

    /// A question whose choices here differ from the answer that Submit sends.
    fn unsent(&self) -> Option<&str> {
        let (form, _) = self.kept.iter().find(|(form, picks)| {
            let answer = picks.answer(form);
            !self.form.sends(form.tab, &answer)
        })?;
        Some(&form.tabs[form.tab].label)
    }

    fn ready(&self) -> bool {
        self.present
            && !self.failed
            && (self.form.kind != Kind::Plan
                || self.plan.as_ref().is_some_and(|plan| plan.complete))
    }
}

fn program(harness: &Profile) -> Option<Harness> {
    match harness.detector {
        Detector::Native(harness) => Some(harness),
        _ => None,
    }
}

/// Clean typed text like a pasted prompt. Spaces inside are part of the answer.
fn answer_text(text: &str) -> Result<String, &'static str> {
    let clean = super::clean_paste(text);
    let line = clean.trim();
    if !line.is_empty() {
        super::check_paste(line, false)?;
    }
    Ok(line.to_owned())
}

impl Chat {
    /// The dialog on the screen, if the program waits for it and every row is
    /// known.
    pub(crate) fn dialog(&self, frame: &Frame) -> Option<Form> {
        let recorded = || {
            let shown = self.form.as_ref().map(|view| &view.form);
            self.lookup.records.as_ref()?.parse(frame, shown)
        };
        let approves = |form: &Form| matches!(form.kind, Kind::Plan | Kind::Permission);
        match program(&self.harness)? {
            Harness::Claude | Harness::Agy if self.state.permission => {
                let form = self.parse_form(frame).or_else(recorded)?;
                let expected = match self.state.dialog {
                    None => true,
                    Some(Dialog::Question) => !approves(&form),
                    Some(Dialog::Approval) => approves(&form),
                    Some(Dialog::Other) => false,
                };
                expected.then_some(form)
            }
            // Codex asks about a plan after the turn and reports no request.
            Harness::Codex => {
                recorded().filter(|form| self.state.permission || form.kind == Kind::Plan)
            }
            _ => None,
        }
    }

    /// A dialog that the screen alone proves.
    fn parse_form(&self, frame: &Frame) -> Option<Form> {
        let harness = program(&self.harness)?;
        (harness == Harness::Claude).then(|| form::parse(frame))?
    }
}

impl Client {
    /// The records of the program, if it waits for more than the screen proves.
    fn request_source(&self, cx: &App) -> Option<Source> {
        let target = self.native_target()?;
        let chat = self.chat.as_ref()?;
        if !self.in_chat() || !self.local_terminal(cx) {
            return None;
        }
        match program(&chat.harness)? {
            Harness::Claude
                if chat.state.permission
                    && matches!(chat.state.dialog, None | Some(Dialog::Approval)) =>
            {
                Some(Source::Claude(target.group))
            }
            Harness::Codex if chat.state.permission || codex::offers_plan(&self.frame) => {
                let log = self.feed.as_ref()?.local_path()?;
                Some(Source::Codex(log.with_file_name(REQUESTS)))
            }
            Harness::Agy if chat.state.permission => Some(Source::Agy(target.group)),
            _ => None,
        }
    }

    /// New events can belong to a new request.
    pub(crate) fn look_again(&mut self) {
        if let Some(chat) = &mut self.chat {
            chat.lookup.tries = 0;
        }
    }

    /// Read what the program recorded about a dialog that is not known yet. The
    /// dialog and its record can appear one after the other.
    fn look_up(&mut self, known: bool, w: &mut Window, cx: &mut Context<Self>) {
        const TRIES: usize = 8;
        let source = self.request_source(cx);
        let Some(chat) = &mut self.chat else { return };
        let lookup = &mut chat.lookup;
        let Some(source) = source else {
            // Another view can be open for a while. The form waits for it.
            if chat.form.is_none() {
                *lookup = Lookup::default();
            }
            return;
        };
        if known {
            lookup.tries = 0;
        } else if lookup.reading.is_none() && lookup.tries < TRIES {
            lookup.tries += 1;
            let mut claude = std::mem::take(&mut lookup.claude);
            let read = cx.background_spawn(async move { (source.read(&mut claude), claude) });
            lookup.reading = Some(cx.spawn_in(w, async move |this, cx| {
                let (records, claude) = read.await;
                let _ = this.update_in(cx, |this, w, cx| {
                    if let Some(chat) = &mut this.chat {
                        chat.lookup.records = Some(records);
                        chat.lookup.claude = claude;
                    }
                    this.sync_form(w, cx);
                });
                async_io::Timer::after(Duration::from_millis(250)).await;
                let _ = this.update_in(cx, |this, w, cx| {
                    if let Some(chat) = &mut this.chat {
                        chat.lookup.reading = None;
                    }
                    this.sync_form(w, cx);
                });
            }));
        }
    }

    fn program_title(&self) -> String {
        let chat = self.chat.as_ref();
        chat.map_or_else(String::new, |chat| chat.harness.title.clone())
    }

    fn read_form(&self) -> Option<Form> {
        self.native_target()?;
        let chat = self.chat.as_ref().filter(|_| self.in_chat())?;
        chat.dialog(&self.frame)
    }

    fn form(&mut self) -> Option<&mut FormView> {
        self.chat.as_mut()?.form.as_deref_mut()
    }

    pub(crate) fn form_visible(&self) -> bool {
        let shown = self.chat.as_ref().and_then(|chat| chat.form.as_ref());
        shown.is_some_and(|view| view.ready())
            && self.in_chat()
            && !self.original_active()
            && if shown.is_some_and(|view| view.asked.is_some()) {
                !self.view.watching() && self.frame.exit.is_none()
            } else {
                self.native_target().is_some()
            }
    }

    pub(crate) fn form_composing(&self, cx: &App) -> bool {
        let shown = self.chat.as_ref().and_then(|chat| chat.form.as_ref());
        self.form_visible() && shown.is_some_and(|view| view.text.read(cx).composing())
    }

    /// Follow the dialog after a new frame or a new state of the session.
    pub(crate) fn sync_form(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.sync_permission(w, cx);
        if self
            .chat
            .as_ref()
            .is_some_and(|chat| chat.harness.is_opencode())
        {
            return self.sync_question(w, cx);
        }
        let Some(chat) = &mut self.chat else { return };
        let session = chat.state.session;
        // It can become known a little later.
        let before = std::mem::replace(&mut chat.asked_in, session);
        if before.is_some() && before != session {
            self.close_form(CONVERSATION_CHANGED, w, cx);
        }
        let mut next = self.read_form();
        let ended = self.form_ended(next.as_ref());
        if ended && !self.form_answered(cx) {
            self.close_form(CHANGED, w, cx);
            next = self.read_form();
        }
        self.look_up(next.is_some(), w, cx);
        let Some(chat) = self.chat.as_mut() else {
            return;
        };
        if let (Some(view), Some(form)) = (chat.form.as_deref_mut(), &next)
            && !view.rows.admit(form)
        {
            next = None;
        }
        match (chat.form.as_deref_mut(), next) {
            (None, None) => {}
            // The dialog can be drawn in parts between two keys.
            (Some(view), None) if view.sending.is_some() => {}
            (Some(_), None) if ended => self.close_form(CHANGED, w, cx),
            // Another view is open or the dialog cannot be read right now. The
            // choices wait for the same page.
            (Some(view), None) => {
                if std::mem::take(&mut view.present) {
                    self.blur_form(w, cx);
                    cx.notify();
                }
            }
            (Some(view), Some(form)) if view.form.same_page(&form) => {
                let named = view.plan.is_none() && view.form.file != form.file;
                let hidden = !std::mem::replace(&mut view.present, true);
                if hidden {
                    view.since = Instant::now();
                }
                if hidden || view.form != form {
                    if !view.picks.touched {
                        view.picks = Picks::of(&form);
                        view.fill(cx);
                    }
                    view.form = form;
                    cx.notify();
                }
                // A wider window can show the whole name.
                if named {
                    self.read_plan(cx);
                }
            }
            (Some(view), Some(form)) => {
                if ended {
                    view.kept.clear();
                    view.picks.touched = false;
                }
                self.leave_field(w, cx);
                self.form().unwrap().show(form, cx);
                self.read_plan(cx);
                cx.notify();
            }
            (None, Some(form)) => {
                let mut rows = TextRows::default();
                if !rows.admit(&form) {
                    return;
                }
                chat.form = Some(Box::new(FormView::new(form, rows, cx)));
                self.read_plan(cx);
                cx.notify();
            }
        }
    }

    /// The dialog that the form shows has ended. While another view is open
    /// only the screen can tell. A screen that cannot be read proves nothing.
    fn form_ended(&self, next: Option<&Form>) -> bool {
        let Some(chat) = &self.chat else { return false };
        let Some(view) = &chat.form else { return false };
        if let Some(next) = next {
            return !view.form.same_dialog(next);
        }
        let request = view.form.request.as_ref();
        // Only this one is no request to the program that reports it.
        let plan = request.is_some_and(|request| matches!(request.body, Body::Plan(_)));
        self.frame.exit.is_some()
            || program(&chat.harness).is_none_or(|harness| harness.accepts_prompt(&self.frame))
            || self.in_chat() && self.native_target().is_some() && !chat.state.permission && !plan
            || !self.in_chat()
                && chat
                    .parse_form(&self.frame)
                    .is_some_and(|form| !view.form.same_dialog(&form))
    }

    /// Whether an answer from here ended the dialog. The next one can follow at
    /// once and keeps the keyboard.
    fn form_answered(&mut self, cx: &mut Context<Self>) -> bool {
        let chat = self.chat.as_mut().unwrap();
        let view = chat.form.as_mut().unwrap();
        let Some(sending) = &mut view.sending else {
            return chat.answered.is_some();
        };
        let answered = sending.leaves && sending.withdraw();
        if answered {
            view.sending = None;
            self.await_state(cx);
        }
        answered
    }

    /// The program did not take the answer, so it can be changed again.
    pub(crate) fn thaw_form(&mut self) {
        if let Some(view) = self.form() {
            view.confirming = false;
        }
    }

    /// The dialog is over or belongs to another conversation, where it can look
    /// the same. Nothing of its form goes over to the next one.
    fn close_form(&mut self, reason: &str, w: &mut Window, cx: &mut Context<Self>) {
        if self.form().is_some_and(|view| view.sending.is_some()) {
            self.status(reason, cx);
        }
        self.stop_form(cx);
        self.blur_form(w, cx);
        if let Some(chat) = self.chat.as_mut() {
            chat.form = None;
            chat.lookup = Lookup::default();
        }
        cx.notify();
    }

    /// Another page takes the place of this one. They share the text field, and
    /// nobody chose it on the new page, so the choices get its keyboard.
    fn leave_field(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.form()
            && view.text.read(cx).focus.is_focused(w)
        {
            w.focus(&view.focus.clone(), cx);
        }
    }

    /// Keys still on their way were meant for the form, not for a draft.
    fn blur_form(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.form()
            && view.focus.contains_focused(w, cx)
        {
            self.conversation.catch_keys(w, cx);
        }
    }

    /// End a send whose page was hidden, moved or is over. No key may follow
    /// while nobody can see the form. Returns whether the last one can be written.
    pub(crate) fn stop_form(&mut self, cx: &mut Context<Self>) -> bool {
        let sending = self.form().and_then(|view| {
            view.confirming = false;
            view.sending.take()
        });
        let lost = sending.is_some_and(|mut sending| sending.withdraw());
        if lost {
            self.status(crate::chat::UNCONFIRMED, cx);
        }
        lost
    }

    /// Load the plan of exactly this session. Without it the original prompt
    /// stays, which shows the plan too.
    fn read_plan(&mut self, cx: &mut Context<Self>) {
        let group = self.native_target().map(|target| target.group);
        let local = self.local_terminal(cx);
        let folder = self.frame.terminal.directory.clone().unwrap_or_default();
        let Some(view) = self.form() else { return };
        if let Some(request) = &view.form.request {
            if let Body::Plan(text) = &request.body {
                let text = text.clone();
                // Relative links start in the folder of the session.
                self.show_plan(PathBuf::from(folder).join("plan.md"), text, cx);
            }
            return;
        }
        let (Some(group), Kind::Plan, true) = (group, view.form.kind, local) else {
            return;
        };
        let name = view.form.file.clone();
        let page = view.page;
        let read = cx.background_spawn(async move { transcript::plan(group, &name) });
        view.reading = Some(cx.spawn(async move |this, cx| {
            let Some((path, text)) = read.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if this.form().is_some_and(|view| view.page == page) {
                    this.show_plan(path, text, cx);
                }
            });
        }));
    }

    fn show_plan(&mut self, path: PathBuf, text: String, cx: &mut Context<Self>) {
        let preview = cx.new(|cx| MarkdownPreview::document(&path, &text, cx));
        let events = cx.subscribe(&preview, |client, _, event, cx| match event {
            MarkdownEvent::Open(path, line) => {
                client.open_chat_path(path.clone(), line.unwrap_or(1), 1, cx)
            }
            MarkdownEvent::Folder(path) => client.open_chat_path(path.clone(), 1, 1, cx),
            MarkdownEvent::Failed(error) => client.status(error.clone(), cx),
            // The plan of an agent is only for reading.
            MarkdownEvent::Task(..) => {}
        });
        let changed = cx.observe(&preview, |client, preview, cx| {
            let complete = preview.read(cx).complete();
            if let Some(view) = client.form()
                && let Some(plan) = &mut view.plan
                && plan.view == preview
                && std::mem::replace(&mut plan.complete, complete) != complete
            {
                view.since = Instant::now();
            }
            cx.notify();
        });
        let view = self.form().unwrap();
        view.plan = Some(Plan {
            path,
            text,
            view: preview,
            complete: false,
            _events: [events, changed],
        });
        cx.notify();
    }

    /// Go from the composer to the form. While the user writes, Tab can be
    /// meant for a completion, and the next keys for the draft.
    pub(crate) fn enter_form(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let writing = !self.conversation.editor.read(cx).text().is_empty();
        if let Some(view) = self.form() {
            if writing && view.since.elapsed() < SETTLE {
                return;
            }
            view.entered = writing.then(Instant::now);
            self.focus_form(w, cx);
        }
    }

    fn focus_form(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.form() {
            w.focus(&view.focus.clone(), cx);
            cx.notify();
        }
    }

    /// Return from the original prompt to a form that was given up before.
    pub(super) fn restore_form(&mut self) {
        if let Some(view) = self.form() {
            view.failed = false;
        }
    }

    fn pick_answer(&mut self, row: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.form() else { return };
        if view.sending.is_some() || view.form.kind == Kind::Submit {
            return;
        }
        let own = view.form.text_row() == Some(row);
        // Text in the field already means that its row is chosen.
        if !(own && view.picks.checked[row] && !view.picks.text.trim().is_empty()) {
            view.pick(row);
        }
        let focus = if own && view.picks.checked[row] {
            view.text.read(cx).focus.clone()
        } else {
            view.focus.clone()
        };
        w.focus(&focus, cx);
        cx.notify();
    }

    fn confirm_form(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.form() else { return };
        if view.submits()
            && let Some(name) = view.unsent()
        {
            let message = msg(
                "Your answer to “{}” was not sent. Confirm it first.",
                &[&name],
            );
            return self.status(message, cx);
        }
        match view.goal() {
            Ok(goal) => self.answer_form(goal, w, cx),
            Err(message) => self.status(message, cx),
        }
    }

    fn approve_with_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.form() else { return };
        match answer_text(&view.picks.text) {
            Ok(text) if text.is_empty() => self.status("Type your answer first.", cx),
            Ok(text) => self.answer_form(Goal::Approve(text), w, cx),
            Err(message) => self.status(message, cx),
        }
    }

    /// Every write starts here, after a click or key of the user.
    fn answer_form(&mut self, goal: Goal, w: &mut Window, cx: &mut Context<Self>) {
        if !self.form_visible() {
            return;
        }
        if self.composing(cx) {
            return self.status(crate::COMPOSING, cx);
        }
        let checking = matches!(
            self.mode,
            Mode::Chat(Projection::Events {
                checking: Some(_),
                ..
            })
        );
        if checking || self.chat.as_ref().is_some_and(|chat| chat.sending) {
            return self.status("Waiting for submission. Check F6 before retrying.", cx);
        }
        if self.form().is_some_and(|view| view.asked.is_some()) {
            return self.answer_question(goal, w, cx);
        }
        let target = self.native_target().unwrap().clone();
        let source = self.request_source(cx);
        let session = self.chat.as_ref().unwrap().asked_in;
        let view = self.form().unwrap();
        if view.sending.is_some() {
            return;
        }
        let shown = (view.form.clone(), session);
        let plan = view
            .plan
            .as_ref()
            .filter(|_| goal != Goal::Cancel && view.form.request.is_none())
            .map(|plan| (plan.path.clone(), plan.text.clone()));
        view.confirming = !matches!(goal, Goal::Tab(_));
        let task = cx.spawn_in(w, async move |this, cx| {
            let result = deliver(&this, shown, goal, plan, source, target, cx).await;
            let _ = this.update_in(cx, |this, w, cx| this.finish_form(result, w, cx));
        });
        view.sending = Some(Sending {
            _task: task,
            write: None,
            leaves: false,
        });
        cx.notify();
    }

    fn finish_form(&mut self, result: Result<(), String>, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.form() {
            view.sending = None;
            view.confirming = false;
            match &result {
                Ok(()) => {}
                Err(error) if error == PLAN_CHANGED => {
                    view.plan = None;
                    self.read_plan(cx);
                }
                Err(_) => view.failed = true,
            }
        }
        match result {
            Ok(()) => self.await_state(cx),
            Err(error) => {
                self.unconfirmed |= error == crate::chat::UNCONFIRMED;
                self.blur_form(w, cx);
                self.status(error, cx)
            }
        }
        self.sync_form(w, cx);
        cx.notify();
    }

    /// The program reports its new state a little later. Do not show the original
    /// prompt in between.
    fn await_state(&mut self, cx: &mut Context<Self>) {
        let task = cx.spawn(async move |this, cx| {
            async_io::Timer::after(Duration::from_secs(1)).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(chat) = &mut this.chat {
                    chat.answered = None;
                }
                cx.notify();
            });
        });
        if let Some(chat) = &mut self.chat {
            chat.answered = Some(task);
        }
    }

    fn form_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let Some(view) = self.form() else { return };
        let typing = view.text.read(cx).focus.is_focused(w);
        let focus = view.focus.clone();
        if view.text.read(cx).composing() {
            return;
        }
        // No answer and no other page before the user can see where the keys go.
        if view.entered.is_some_and(|at| at.elapsed() < SETTLE)
            && ["enter", "space", "escape", "left", "right"].contains(&k.key.as_str())
        {
            return cx.stop_propagation();
        }
        if matches_shortcut(e, APPROVE) && view.approves_with_text() {
            if !e.is_held {
                self.approve_with_text(w, cx);
            }
            return cx.stop_propagation();
        }
        if k.modifiers != gpui::Modifiers::default() {
            return;
        }
        let count = view.form.options.len();
        let row = view.row;
        let tab = view.form.tab;
        let tabs = view.form.tabs.len();
        let kind = view.form.kind;
        match k.key.as_str() {
            "enter" if e.is_held => {}
            "enter" if typing || kind == Kind::Submit || kind == Kind::Multiple => {
                self.confirm_form(w, cx)
            }
            "enter" if view.picks.checked[row] => self.confirm_form(w, cx),
            "enter" => self.pick_answer(row, w, cx),
            "escape" if typing => w.focus(&focus, cx),
            "escape" if e.is_held => {}
            "escape" => self.answer_form(Goal::Cancel, w, cx),
            "tab" if e.is_held => {}
            "tab" => self.conversation.focus_input(w, cx),
            "pageup" | "pagedown" => view.turn(k.key == "pageup", cx),
            _ if typing => return,
            "up" => view.move_to(row.saturating_sub(1)),
            "down" => view.move_to((row + 1).min(count - 1)),
            "left" if tab > 0 => self.answer_form(Goal::Tab(tab - 1), w, cx),
            "right" if tab + 1 < tabs => self.answer_form(Goal::Tab(tab + 1), w, cx),
            "space" if !e.is_held => self.pick_answer(row, w, cx),
            key => match key.parse::<usize>() {
                Ok(n) if (1..=count).contains(&n) && !e.is_held => self.pick_answer(n - 1, w, cx),
                _ => return,
            },
        }
        cx.notify();
        cx.stop_propagation();
    }

    /// An action of the page that was drawn. It can arrive when another one has
    /// taken its place, even before that one is drawn.
    fn on_page<E: 'static>(
        page: usize,
        cx: &Context<Self>,
        act: impl Fn(&mut Self, &E, &mut Window, &mut Context<Self>) + 'static,
    ) -> impl Fn(&E, &mut Window, &mut App) + 'static {
        cx.listener(move |client, e, w, cx| match client.form() {
            Some(view) if view.page == page => act(client, e, w, cx),
            _ => cx.stop_propagation(),
        })
    }

    pub(super) fn form_panel(&self, cx: &Context<Self>) -> AnyElement {
        let view = self.chat.as_ref().unwrap().form.as_ref().unwrap();
        let theme = Theme::get(cx);
        let form = &view.form;
        let ui = match form.kind {
            Kind::Permission => permission_colors(theme.ui()),
            _ => theme.ui(),
        };
        let sending = view.sending.is_some();
        let room = self.area.unwrap().h;
        let agy = matches!(
            self.chat.as_ref().unwrap().harness.detector,
            Detector::Native(Harness::Agy)
        );
        let title = match form.kind {
            Kind::Plan => tr("Plan approval").to_owned(),
            Kind::Submit => tr("Your answers").to_owned(),
            Kind::Permission => tr("Tool permission requested").to_owned(),
            _ => msg("Question from {}", &[&self.program_title()]),
        };
        // The announcement also has to tell one question from the next.
        let heading = [title.as_str(), &form.title, &form.question];
        let heading = heading.into_iter().filter(|text| !text.is_empty());
        let heading = heading.collect::<Vec<_>>().join(" · ");
        let mut rows = div()
            .id(("form-rows", view.page))
            .role(if form.kind == Kind::Multiple {
                Role::Group
            } else {
                Role::RadioGroup
            })
            .aria_label(form.question.clone())
            .aria_size_of_set(form.options.len())
            .flex()
            .flex_col()
            .gap_1()
            .pr_3()
            .min_h_0()
            .max_h(px((room * 0.42).max(96.)))
            .overflow_y_scroll()
            .track_scroll(&view.choices);
        if !form.question.is_empty() {
            rows = rows.child(
                div()
                    .id("form-question")
                    .pb_1()
                    .whitespace_normal()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(form.question.clone()),
            );
        }
        rows = if form.kind == Kind::Submit {
            rows.children(
                form.answers
                    .iter()
                    .enumerate()
                    .map(|(i, (name, text))| Self::answer_row(view.page, i, name, text, ui, cx)),
            )
        } else {
            rows.children((0..form.options.len()).map(|i| self.choice_row(view, i, ui, cx)))
        };
        div()
            .id("form")
            .role(Role::Group)
            .aria_label(title.clone())
            .track_focus(&view.focus)
            // Also the text field and the buttons take no key before that.
            .capture_key_down(cx.listener(|client, _, _, cx| {
                if client.form().is_some_and(|view| view.unread()) {
                    cx.stop_propagation();
                }
            }))
            .on_key_down(Self::on_page(view.page, cx, Self::form_key))
            .child(seen(&view.drawn))
            .map(|s| card(s, ui))
            .flex()
            .flex_col()
            .gap_2()
            .focus(|s| s.border_color(rgb(ui.accent)))
            .text_color(rgb(ui.text))
            .text_size(crate::theme::ui_text(cx))
            .child(
                div()
                    .id(("form-title", view.page))
                    .role(Role::Heading)
                    .aria_label(heading.clone())
                    // VoiceOver is only told of a node with a value.
                    .aria_value(heading)
                    .announced(if form.kind == Kind::Permission {
                        Live::Assertive
                    } else {
                        Live::Polite
                    })
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .map(|s| match form.kind {
                        Kind::Permission => s
                            .text_color(rgb(ui.warning))
                            .font_weight(FontWeight::SEMIBOLD),
                        _ => s.text_color(rgb(ui.muted)),
                    })
                    .child(crate::icon!("message-square-exclamation-point", 16.))
                    .child(div().flex_none().child(title))
                    .when(!form.title.is_empty(), |s| {
                        s.child(div().min_w_0().truncate().child(form.title.clone()))
                    })
                    .when_some(form.place, |s, (place, count)| {
                        let place = format!("{place}/{count}");
                        s.child(div().flex_none().ml_auto().child(place))
                    }),
            )
            .when(!form.tabs.is_empty(), |s| {
                s.child(self.form_tabs(view, ui, cx))
            })
            .when_some(view.plan.as_ref(), |s, plan| {
                let limit = px((room * 0.36).clamp(90., 420.));
                // The border takes a pixel on both sides.
                let height = plan.view.read(cx).height();
                let height = height.map_or(limit, |height| (height + px(2.)).min(limit));
                s.child(
                    div()
                        .h(height)
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(ui.border))
                        .overflow_hidden()
                        .child(plan.view.clone()),
                )
            })
            .when_some(form.request.as_ref(), |s, request| {
                self.request_parts(s, view, request, ui, cx)
            })
            .child(rows.child(crate::scrollbar::always(&view.choices, cx)))
            // Its dialog has a field for text that Chat leaves alone.
            .when(agy && form.kind != Kind::Permission, |s| {
                let hint = tr("To write your own answer, use the original prompt.");
                s.child(
                    div()
                        .id("form-hint")
                        .spoken(hint)
                        .text_color(rgb(ui.muted))
                        .child(hint),
                )
            })
            .child(self.form_buttons(view, sending, ui, cx))
            .into_any_element()
    }

    /// Everything that the user allows, whole and in the words of the program.
    fn request_parts(
        &self,
        panel: Stateful<Div>,
        view: &FormView,
        request: &Request,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let mut about = request.about.clone();
        if !request.folder.is_empty() {
            about.push(format!("{}: {}", tr("Working directory"), request.folder));
        }
        let mut spoken = String::new();
        let mut rows = Vec::new();
        match &request.body {
            Body::Plan(_) | Body::Question => {}
            Body::Text(text) => {
                spoken.push_str(text);
                rows.push(div().child(text.replace('\t', "    ")));
            }
            Body::Changes(changes) => {
                for change in changes {
                    let head = heading(change);
                    spoken.push_str(&format!("{head}\n{}\n", change.lines.join("\n")));
                    rows.push(div().text_color(rgb(ui.warning)).child(head));
                    rows.extend(change.lines.iter().map(|line| patch_line(line)));
                }
            }
        }
        panel
            .children(about.into_iter().enumerate().map(|(i, line)| {
                div()
                    .id(("form-about", i))
                    .spoken(line.clone())
                    .whitespace_normal()
                    .text_color(rgb(ui.muted))
                    .child(line)
            }))
            .when(!rows.is_empty(), |s| {
                let details = self.request_details(view.page as u64, spoken, ui, cx);
                let details = details.track_scroll(&view.details).children(rows);
                s.child(details.child(crate::scrollbar::always(&view.details, cx)))
            })
            .children(request.notes.iter().enumerate().map(|(i, line)| {
                div()
                    .id(("form-note", i))
                    .spoken(line.clone())
                    .whitespace_normal()
                    .text_color(rgb(ui.warning))
                    .child(line.clone())
            }))
    }

    /// A click on a tab moves the original dialog there.
    fn form_tabs(&self, view: &FormView, ui: UiColors, cx: &Context<Self>) -> Stateful<Div> {
        div()
            .id(("form-tabs", view.page))
            .role(Role::TabList)
            .aria_label(tr("Questions"))
            .flex()
            .flex_wrap()
            // Three rows. OpenCode can ask hundreds of questions at once.
            .max_h(px(83.))
            .overflow_y_scroll()
            .track_scroll(&view.tabs)
            .gap_1()
            .children(view.form.tabs.iter().enumerate().map(|(i, tab)| {
                let current = i == view.form.tab;
                div()
                    .id(("form-tab", i))
                    .role(Role::Tab)
                    .aria_label(tab.label.clone())
                    .aria_selected(current)
                    .when(tab.answered, |s| s.aria_description(tr("Answered")))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .min_h(px(25.))
                    .rounded_md()
                    .when(current, |s| {
                        s.bg(rgb(ui.selected)).font_weight(FontWeight::SEMIBOLD)
                    })
                    .hover(|s| s.bg(rgb(ui.hover)))
                    .when(tab.answered, |s| {
                        s.child(crate::icon!("check", 14.).text_color(rgb(ui.link)))
                    })
                    .child(tab.label.clone())
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(Self::on_page(view.page, cx, move |client, _, w, cx| {
                        if !current {
                            client.focus_form(w, cx);
                            client.answer_form(Goal::Tab(i), w, cx);
                        }
                    }))
            }))
    }

    fn answer_row(
        page: usize,
        i: usize,
        name: &str,
        text: &str,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        crate::button::button(("form-answer", i), format!("{name} · {text}"))
            .flex()
            .gap_2()
            .px_2()
            .py_1()
            .rounded_md()
            .hover(|s| s.bg(rgb(ui.hover)))
            .tooltip(crate::tabs::tip(tr("Change this answer")))
            .child(
                div()
                    .flex_none()
                    .text_color(rgb(ui.muted))
                    .child(name.to_owned()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_normal()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(text.to_owned()),
            )
            .child(crate::icon!("pencil", 14.).text_color(rgb(ui.muted)))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(Self::on_page(page, cx, move |client, _, w, cx| {
                client.focus_form(w, cx);
                client.answer_form(Goal::Tab(i), w, cx);
            }))
    }

    fn choice_row(
        &self,
        view: &FormView,
        i: usize,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let Choice { label, detail, .. } = &view.form.options[i];
        let several = view.form.kind == Kind::Multiple;
        let checked = view.picks.checked[i];
        let own = view.form.text_row() == Some(i);
        let warns = view.form.options[i].warns();
        let mark = if several {
            crate::icons::checkbox(checked, ui)
        } else {
            radio(checked, ui)
        };
        let label = if own && view.form.typed {
            tr("Type your answer").to_owned()
        } else {
            label.clone()
        };
        // Color and an icon say this on the screen.
        let description = match (warns, detail.is_empty()) {
            (false, _) => detail.clone(),
            (true, true) => tr("Warning").to_owned(),
            (true, false) => format!("{} · {detail}", tr("Warning")),
        };
        div()
            .id(("form-choice", i))
            .role(if several {
                Role::CheckBox
            } else {
                Role::RadioButton
            })
            .aria_label(label.clone())
            .aria_description(description)
            .aria_toggled(checked.into())
            .aria_position_in_set(i)
            // Screen readers follow the row, as the form keeps the focus.
            .when(i == view.row, |s| s.aria_active_descendant())
            .cursor_pointer()
            .flex()
            .gap_2()
            .px_2()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(rgb(if i == view.row { ui.accent } else { ui.panel }))
            .when(checked, |s| s.bg(rgb(ui.selected)))
            .hover(|s| s.bg(rgb(ui.hover)))
            .child(div().flex_none().pt(px(3.)).child(mark))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .whitespace_normal()
                    .child(
                        div()
                            .flex()
                            .gap_1()
                            .when(warns, |s| {
                                s.text_color(rgb(ui.warning)).child(
                                    div()
                                        .flex_none()
                                        .pt(px(3.))
                                        .child(crate::icon!("triangle-exclamation-point", 16.)),
                                )
                            })
                            .child(div().min_w_0().child(label)),
                    )
                    .when(!detail.is_empty(), |s| {
                        s.child(div().text_color(rgb(ui.muted)).child(detail.clone()))
                    })
                    .when(own, |s| {
                        s.child(
                            div()
                                .id("form-text")
                                // Only the first click in the field chooses its row.
                                .on_click(Self::on_page(view.page, cx, move |client, _, w, cx| {
                                    if !checked {
                                        client.pick_answer(i, w, cx);
                                    }
                                    cx.stop_propagation();
                                }))
                                .h(Draft::field_height(cx))
                                .mt_1()
                                .child(view.text.clone()),
                        )
                    }),
            )
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(Self::on_page(view.page, cx, move |client, _, w, cx| {
                client.pick_answer(i, w, cx)
            }))
    }

    fn form_buttons(
        &self,
        view: &FormView,
        sending: bool,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Div {
        type Act = fn(&mut Client, &mut Window, &mut Context<Client>);
        let button = |id: &'static str, label: &str, primary: bool, act: Act| {
            crate::button::button((id, view.page), label.to_owned())
                .flex()
                .items_center()
                .px_3()
                .min_h(px(27.))
                .rounded_md()
                .font_weight(FontWeight::MEDIUM)
                .map(|s| {
                    if primary {
                        s.bg(rgb(ui.accent))
                            .text_color(rgb(ui.on_accent))
                            .hover(|s| s.bg(rgb(ui.accent_hover)))
                    } else {
                        s.bg(rgb(ui.control)).hover(|s| s.bg(rgb(ui.hover)))
                    }
                })
                .when(sending, |s| crate::button::disabled(s).opacity(0.5))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .on_click(Self::on_page(
                    view.page,
                    cx,
                    move |client, e: &ClickEvent, w, cx| {
                        if e.click_count() == 1 {
                            act(client, w, cx);
                        }
                    },
                ))
                .child(label.to_owned())
        };
        let confirm = match view.form.kind {
            Kind::Submit => "Submit",
            _ if view.form.finish == "Submit" => "Submit",
            _ if !view.form.tabs.is_empty() => "Next",
            Kind::Plan
                if view.form.own == Own::Needed && view.picks.checked.last() == Some(&true) =>
            {
                "Send feedback"
            }
            _ => "Confirm",
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap_2()
            // X11 cancels a composition before it reports the press. A click
            // would then send the text without it.
            .capture_any_mouse_down(cx.listener(|client, e: &MouseDownEvent, w, cx| {
                if e.button == MouseButton::Left
                    && client
                        .form()
                        .is_some_and(|view| view.text.read(cx).canceling_composition())
                {
                    w.prevent_default();
                    cx.stop_propagation();
                    client.status(crate::COMPOSING, cx);
                }
            }))
            .when(view.form.kind == Kind::Permission, |s| {
                let hint = tr("Scroll to review the full request");
                s.child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_color(rgb(ui.muted))
                        .child(hint),
                )
            })
            .when(sending, |s| {
                s.child(
                    div()
                        .id("form-sending")
                        .spoken(tr("Sending…"))
                        .text_color(rgb(ui.muted))
                        .child(tr("Sending…")),
                )
            })
            .child(button(
                "form-cancel",
                tr("Cancel"),
                false,
                |client, w, cx| client.answer_form(Goal::Cancel, w, cx),
            ))
            // The dialog names this shortcut itself. It approves the plan.
            .when(view.approves_with_text(), |s| {
                let label = approve_label(&view.form.approve);
                s.child(
                    button("form-approve", &label, false, Self::approve_with_text)
                        .aria_keyshortcuts(words(shortcut(APPROVE)))
                        .tooltip(tip(shortcut(APPROVE))),
                )
            })
            .child(button(
                "form-confirm",
                tr(confirm),
                true,
                Self::confirm_form,
            ))
    }
}

/// The frame of a form or permission request above the draft.
/// Note when this page is on the screen. Keys that waited behind a busy window
/// come before the next frame.
fn seen(drawn: &Rc<Cell<Option<Instant>>>) -> impl IntoElement + use<> {
    let drawn = drawn.clone();
    canvas(
        move |_, w, _| {
            if drawn.get().is_none() {
                w.on_next_frame(move |_, _| {
                    drawn.set(drawn.get().or_else(|| Some(Instant::now())));
                });
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_0()
}

pub(super) fn card(panel: Stateful<Div>, ui: UiColors) -> Stateful<Div> {
    panel
        .flex_none()
        .mx_3()
        .mb_2()
        .p_3()
        .rounded_lg()
        .border_1()
        .border_color(rgb(ui.border))
        .bg(rgb(ui.panel))
}

pub(super) fn patch_line(line: &str) -> Div {
    let gutter = match line.chars().next() {
        Some('@') => Some(Gutter::Hunk),
        Some(sign @ ('+' | '-')) => Some(Gutter::Patch {
            line: 0,
            added: sign == '+',
        }),
        _ => None,
    };
    let text = if line.is_empty() { " " } else { line };
    div()
        .when_some(gutter.and_then(diff_background), |s, color| {
            s.bg(rgb(color))
        })
        .child(text.replace('\t', "    "))
}

fn heading(change: &Change) -> String {
    let path = &change.path;
    match &change.action {
        Action::Edit => path.clone(),
        Action::Add => format!("{} · {path}", tr("New file")),
        Action::Delete => format!("{} · {path}", tr("Delete")),
        Action::Move(to) => format!("{} · {path} · {to}", tr("Rename")),
    }
}

fn radio(checked: bool, ui: UiColors) -> Div {
    div()
        .size(px(16.))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .border_color(rgb(if checked { ui.accent } else { ui.muted }))
        .when(checked, |s| {
            s.child(crate::icon!("circle-fill", 8.).text_color(rgb(ui.accent)))
        })
}

/// `shift+tab to approve with …` without the key.
fn approve_label(hint: &str) -> String {
    let text = hint.strip_prefix("shift+tab to ").unwrap_or(hint);
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// Send one key, wait until the dialog shows its effect, and go on. Any other
/// result stops here. Nothing is ever sent twice.
async fn deliver(
    this: &WeakEntity<Client>,
    (mut form, session): (Form, Option<SessionKey>),
    goal: Goal,
    plan: Option<(PathBuf, String)>,
    source: Option<Source>,
    target: Foreground,
    cx: &mut AsyncWindowContext,
) -> Result<(), String> {
    const GONE: &str = "Chat was closed.";
    let mut claude = transcript::Pending::default();
    // The screen shows this text with line breaks of its own.
    let mut typed: Option<String> = None;
    let mut strayed = 0;
    // Every option, letter group and tab takes one step. A program that draws all
    // the time can refuse a key for a while.
    let (mut steps, mut since) = (0, Instant::now());
    let mut last = (true, since);
    while steps < 64 && since.elapsed() < 2 * LIMIT {
        quiet(this, &form, &mut last, cx).await?;
        // The same dialog can belong to another conversation by now. Claude Code
        // can also be writing the file that tells, so look again. All checks and
        // the write are for this one frame.
        let look = this.read_with(cx, |this, _| {
            let seq = this.frame.seq;
            (seq, this.stale(&target, &Review::Viewport(seq), session))
        });
        let (seq, stale) = look.map_err(|_| GONE.to_owned())?;
        if cx.background_spawn(stale).await {
            strayed += 1;
            if strayed == 4 {
                return Err(CONVERSATION_CHANGED.into());
            }
            last = (true, Instant::now());
            continue;
        }
        // The dialog does not show the whole plan or request. Each of them can
        // change between two keys, so look right before every one.
        if let Some(plan) = &plan {
            let (group, name) = (target.group, form.file.clone());
            let now = cx.background_spawn(async move { transcript::plan(group, &name) });
            // A narrower window can have cut the name since.
            if now.await.ok_or(CHANGED)? != *plan {
                return Err(PLAN_CHANGED.into());
            }
        }
        let mut records = None;
        if form.request.is_some() {
            let source = source.clone().ok_or(CHANGED)?;
            let read = cx.background_spawn(async move { (source.read(&mut claude), claude) });
            let (now, seen) = read.await;
            (records, claude) = (Some(now), seen);
        }
        let sent = this.update(cx, |this, cx| {
            if let Some(chat) = &mut this.chat
                && records.is_some()
            {
                chat.lookup.records = records;
            }
            if this.frame.seq != seq {
                return Err(PROMPT_CHANGED.to_owned());
            }
            let now = this.read_form();
            let now = now.filter(|now| answer::same_state(&form, now));
            let mut now = now.ok_or(CHANGED)?;
            if let (Some(text), Some(own)) = (&typed, now.options.last_mut()) {
                own.label.clone_from(text);
            }
            if this.native_target() != Some(&target) || this.original_active() {
                return Err(CHANGED.to_owned());
            }
            let Some(step) = answer::next(&now, &goal)? else {
                return Ok(None);
            };
            let reply = this
                .writer(cx)?
                .guarded(step.keys, seq, Some(target.clone()))?;
            let sending = this.form().and_then(|view| view.sending.as_mut());
            let sending = sending.ok_or(CHANGED)?;
            sending.write = Some(reply.claim.clone());
            sending.leaves = step.then == answer::Then::Leave;
            Ok(Some((now, step.then, reply)))
        });
        let refused = |reason: &str| crate::chat::refused_before_writing(reason).is_some();
        let (before, then, reply) = match sent.map_err(|_| GONE.to_owned())? {
            Ok(Some(sent)) => sent,
            Ok(None) => return Ok(()),
            // The dialog was drawn again, and no key reached it.
            Err(reason) if refused(&reason) => continue,
            Err(reason) => return Err(reason),
        };
        let written = reply.recv().await;
        let written = written.map_err(|_| crate::chat::UNCONFIRMED.to_owned())?;
        let _ = this.update(cx, |this, _| {
            if let Some(sending) = this.form().and_then(|view| view.sending.as_mut())
                && (written.is_err() || !sending.leaves)
            {
                sending.write = None;
            }
        });
        match written {
            Ok(_) => (steps, since) = (steps + 1, Instant::now()),
            Err(reason) if refused(&reason) => continue,
            Err(reason) => return Err(reason),
        }
        let start = Instant::now();
        loop {
            let now = this.read_with(cx, |this, _| this.read_form());
            let now = now.map_err(|_| GONE.to_owned())?;
            if then.reached(&before, now.as_ref()) {
                match now {
                    _ if then == answer::Then::Leave => return Ok(()),
                    Some(now) => form = now,
                    None => return Err(CHANGED.into()),
                }
                if let answer::Then::Page(wanted) = then
                    && wanted.typed
                {
                    typed = wanted.options.last().map(|own| own.label.clone());
                }
                last = (true, Instant::now());
                break;
            }
            if start.elapsed() > LIMIT {
                let name = this.read_with(cx, |this, _| this.program_title());
                return Err(msg(UNEXPECTED, &[&name.unwrap_or_default()]));
            }
            async_io::Timer::after(POLL).await;
        }
    }
    Err(CHANGED.into())
}

/// Wait until the dialog keeps the state that the next key is for. The program
/// can draw it again and again meanwhile. `last` is what was seen and since when,
/// so that another try goes on at once.
async fn quiet(
    this: &WeakEntity<Client>,
    form: &Form,
    last: &mut (bool, Instant),
    cx: &mut AsyncWindowContext,
) -> Result<(), String> {
    let start = Instant::now();
    while start.elapsed() < LIMIT {
        let same = this.read_with(cx, |this, _| {
            let now = this.read_form();
            now.is_some_and(|now| answer::same_state(form, &now))
        });
        let same = same.map_err(|_| "Chat was closed.".to_owned())?;
        if last.0 != same {
            *last = (same, Instant::now());
        } else if last.1.elapsed() >= QUIET {
            return if same { Ok(()) } else { Err(CHANGED.into()) };
        }
        async_io::Timer::after(POLL).await;
    }
    Err(CHANGED.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_answer_takes_its_key_back() {
        let sending = |write: &Claim| Sending {
            _task: Task::ready(()),
            write: Some(write.clone()),
            leaves: true,
        };
        let write = Claim::default();
        drop(sending(&write));
        assert!(!write.take(), "the writer got a key that was taken back");
        // The writer was first, so nobody knows what became of the key.
        let write = Claim::default();
        assert!(write.take() && sending(&write).withdraw());
    }
}
