//! A question or an approval of the original program as a form. Choices stay local
//! until the user confirms them. Then each key is checked against the live
//! dialog, which still belongs to the original program. The questions of
//! OpenCode come from its service and are answered there in one step.
use super::Draft;
#[path = "question.rs"]
mod question;
use crate::{
    Client, Foreground, Mode, Projection,
    chat::{
        Harness,
        answer::{self, CHANGED, Goal},
        form::{self, Choice, Form, Kind, TextRows},
    },
    i18n::{msg, tr},
    platform::transcript::{self, Dialog},
    speech::Spoken,
    theme::{Theme, UiColors},
    views::{MarkdownEvent, MarkdownPreview},
    worker::profile::Detector,
};
use gpui::{
    AnyElement, App, AsyncWindowContext, ClickEvent, Context, Div, Entity, FocusHandle, FontWeight,
    KeyDownEvent, MouseButton, Role, Stateful, Subscription, Task, WeakEntity, Window,
    accesskit::Live, div, prelude::*, px, rgb,
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(15);
/// The dialog must stand still this long before a key.
const QUIET: Duration = Duration::from_millis(45);
const UNEXPECTED: &str = "The app did not react as expected. Check the original prompt.";
const PLAN_CHANGED: &str = "The plan changed. Review it again.";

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
    _events: [Subscription; 2],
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
    plan: Option<Plan>,
    reading: Option<Task<()>>,
    sending: Option<Task<()>>,
    /// The task sends the choices of this page and not only a change of tab.
    confirming: bool,
    /// The original prompt has to be used for this page.
    failed: bool,
    /// The dialog on screen is this page and can be read.
    present: bool,
    rows: TextRows,
    /// Tells pages apart. A press on one must not click the next.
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

    /// The answer as the submit page lists it.
    fn answer(&self, form: &Form) -> String {
        let own = form.text_row();
        let count = form.options.len();
        let chosen = (0..count).filter(|&i| self.checked[i]).map(|i| {
            if own == Some(i) {
                self.text.trim()
            } else {
                form.options[i].label.as_str()
            }
        });
        chosen.collect::<Vec<_>>().join(", ")
    }

    fn chosen(&self) -> Option<usize> {
        self.checked.iter().position(|checked| *checked)
    }
}

impl FormView {
    fn new(form: Form, rows: TextRows, cx: &mut Context<Client>) -> Self {
        let text = cx.new(|cx| Draft::field(tr("Type your answer"), "", cx));
        let typing = cx.observe(&text, |client, text, cx| {
            let text = text.read(cx).text().to_owned();
            if let Some(view) = client.form()
                && view.picks.text != text
                && let Some(row) = view.form.text_row()
            {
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
            plan: None,
            reading: None,
            sending: None,
            confirming: false,
            failed: false,
            present: true,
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
        self.form = form;
        self.present = true;
        self.failed = false;
        self.confirming = false;
        self.plan = None;
        self.reading = None;
        self.page += 1;
        self.fill(cx);
    }

    fn fill(&self, cx: &mut Context<Client>) {
        let text = self.picks.text.clone();
        self.text.update(cx, |field, cx| {
            if field.text() != text {
                field.set_text(text, cx);
            }
        });
    }

    fn pick(&mut self, row: usize) {
        self.row = row;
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
        let own = row.is_some_and(|row| self.picks.checked[row]);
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

    /// A question whose choices here differ from the answer that Submit sends.
    fn unsent(&self) -> Option<&str> {
        let (form, _) = self.kept.iter().find(|(form, picks)| {
            let answer = picks.answer(form);
            !self.form.sends(form.tab, &answer)
        })?;
        Some(&form.tabs[form.tab].label)
    }

    fn ready(&self) -> bool {
        self.present && !self.failed && (self.form.kind != Kind::Plan || self.plan.is_some())
    }
}

/// Clean typed text like a pasted prompt and keep it in one row.
fn answer_text(text: &str) -> Result<String, &'static str> {
    let clean = super::clean_paste(text);
    let line = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    if !line.is_empty() {
        super::check_paste(&line, false)?;
    }
    Ok(line)
}

impl Client {
    /// The dialog on the screen, if the program waits for it and every row is
    /// known.
    fn read_form(&self) -> Option<Form> {
        let chat = self.chat.as_ref()?;
        if !self.in_chat() || !chat.state.permission || self.native_target().is_none() {
            return None;
        }
        let form = self.parse_form()?;
        let approval = matches!(form.kind, Kind::Plan | Kind::Permission);
        let expected = match chat.state.dialog {
            None => true,
            Some(Dialog::Question) => !approval,
            Some(Dialog::Approval) => approval,
            Some(Dialog::Other) => false,
        };
        expected.then_some(form)
    }

    fn parse_form(&self) -> Option<Form> {
        let chat = self.chat.as_ref()?;
        match chat.harness.detector {
            Detector::Native(Harness::Claude) => form::parse(&self.frame),
            Detector::Native(Harness::Agy) => form::agy::parse(&self.frame, &chat.requests),
            _ => None,
        }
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
        if self
            .chat
            .as_ref()
            .is_some_and(|chat| chat.harness.is_opencode())
        {
            return self.sync_question(w, cx);
        }
        let mut next = self.read_form();
        let gone = next.is_none() && self.form_gone();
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
            (Some(_), None) if gone => self.close_form(w, cx),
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
                if !std::mem::replace(&mut view.present, true) || view.form != form {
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
                if !view.form.same_dialog(&form) {
                    view.kept.clear();
                    view.picks.touched = false;
                }
                view.show(form, cx);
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
    fn form_gone(&self) -> bool {
        let Some(chat) = &self.chat else { return true };
        let Some(view) = &chat.form else { return true };
        self.frame.exit.is_some()
            || chat.harness.prompt_blocker(&self.frame).is_none()
            || self.in_chat() && self.native_target().is_some() && !chat.state.permission
            || !self.in_chat()
                && self
                    .parse_form()
                    .is_some_and(|form| !view.form.same_dialog(&form))
    }

    fn close_form(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.blur_form(w, cx);
        if let Some(chat) = self.chat.as_mut() {
            chat.form = None;
        }
        cx.notify();
    }

    /// Keys still on their way were meant for the form, not for a draft.
    fn blur_form(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.form()
            && view.focus.contains_focused(w, cx)
        {
            w.focus(&self.conversation.focus().clone(), cx);
        }
    }

    /// End a send whose page was hidden or moved. Its task belongs to the
    /// window, and no key may follow while nobody can see the form.
    pub(crate) fn stop_form(&mut self) {
        if let Some(view) = self.form() {
            view.sending = None;
            view.confirming = false;
        }
    }

    /// Load the plan of exactly this session. Without it the original prompt
    /// stays, which shows the plan too.
    fn read_plan(&mut self, cx: &mut Context<Self>) {
        let group = self.native_target().map(|target| target.group);
        let local = self.local_terminal(cx);
        let Some(view) = self.form() else { return };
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
                if this.form().is_none_or(|view| view.page != page) {
                    return;
                }
                let preview = cx.new(|cx| MarkdownPreview::document(&path, &text, cx));
                let events = cx.subscribe(&preview, |client, _, event, cx| match event {
                    MarkdownEvent::Open(path, line) => {
                        client.open_chat_path(path.clone(), line.unwrap_or(1), 1, cx)
                    }
                    MarkdownEvent::External(path) => client.status(path.display().to_string(), cx),
                    MarkdownEvent::Failed(error) => client.status(error.clone(), cx),
                });
                let resized = cx.observe(&preview, |_, _, cx| cx.notify());
                this.form().unwrap().plan = Some(Plan {
                    path,
                    text,
                    view: preview,
                    _events: [events, resized],
                });
                cx.notify();
            });
        }));
    }

    pub(crate) fn focus_form(&mut self, w: &mut Window, cx: &mut Context<Self>) {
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
        if view.form.kind == Kind::Submit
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
        let view = self.form().unwrap();
        if view.sending.is_some() {
            return;
        }
        let form = view.form.clone();
        let plan = view
            .plan
            .as_ref()
            .filter(|_| goal != Goal::Cancel)
            .map(|plan| (plan.path.clone(), plan.text.clone()));
        view.confirming = !matches!(goal, Goal::Tab(_));
        view.sending = Some(cx.spawn_in(w, async move |this, cx| {
            let result = deliver(&this, form, goal, plan, target, cx).await;
            let _ = this.update_in(cx, |this, w, cx| this.finish_form(result, w, cx));
        }));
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
            Ok(()) => {
                // The program reports its new state a little later. Do not show
                // the original prompt in between.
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
            Err(error) => {
                self.blur_form(w, cx);
                self.status(error, cx)
            }
        }
        self.sync_form(w, cx);
        cx.notify();
    }

    fn form_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let Some(view) = self.form() else { return };
        let typing = view.text.read(cx).focus.is_focused(w);
        let focus = view.focus.clone();
        if k.modifiers != gpui::Modifiers::default() || view.text.read(cx).composing() {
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
            "tab" => self.conversation.focus_input(w, cx),
            _ if typing => return,
            "up" => view.row = row.saturating_sub(1),
            "down" => view.row = (row + 1).min(count - 1),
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

    pub(super) fn form_panel(&self, cx: &Context<Self>) -> AnyElement {
        let view = self.chat.as_ref().unwrap().form.as_ref().unwrap();
        let theme = Theme::get(cx);
        let ui = theme.ui();
        let form = &view.form;
        let sending = view.sending.is_some();
        let room = self.area.unwrap().h;
        let agy = matches!(
            self.chat.as_ref().unwrap().harness.detector,
            Detector::Native(Harness::Agy)
        );
        let title = match form.kind {
            Kind::Plan => tr("Plan approval"),
            Kind::Submit => tr("Your answers"),
            _ if view.asked.is_some() => tr("Question"),
            Kind::Permission => tr("Tool permission requested"),
            _ if agy => tr("Question from Antigravity"),
            _ => tr("Question from Claude"),
        };
        let mut rows = div()
            .id(("form-rows", view.page))
            .role(if form.kind == Kind::Multiple {
                Role::Group
            } else {
                Role::RadioGroup
            })
            .aria_label(form.question.clone())
            .flex()
            .flex_col()
            .gap_1()
            .pr_3()
            .min_h_0()
            .max_h(px((room * 0.42).max(96.)))
            .overflow_y_scroll();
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
                    .map(|(i, (name, text))| self.answer_row(i, name, text, ui, cx)),
            )
        } else {
            rows.children((0..form.options.len()).map(|i| self.choice_row(view, i, ui, cx)))
        };
        div()
            .id("form")
            .role(Role::Group)
            .aria_label(title)
            .track_focus(&view.focus)
            .on_key_down(cx.listener(Self::form_key))
            .flex()
            .flex_col()
            .flex_none()
            .gap_2()
            .mx_3()
            .mb_2()
            .p_3()
            .rounded_lg()
            .border_1()
            .border_color(rgb(ui.border))
            .focus(|s| s.border_color(rgb(ui.accent)))
            .bg(rgb(ui.panel))
            .text_color(rgb(ui.text))
            .text_size(crate::theme::ui_text(cx))
            .child(
                div()
                    .id(("form-title", view.page))
                    .role(Role::Heading)
                    .aria_label(title)
                    .announced(Live::Polite)
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .text_color(rgb(ui.muted))
                    .child(crate::icon!("message-square-exclamation-point", 16.))
                    .child(div().flex_none().child(title))
                    .when(!form.title.is_empty(), |s| {
                        s.child(div().min_w_0().truncate().child(form.title.clone()))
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
            .child(crate::scrollbar::Reading(rows))
            // Its dialog has a field for text that Chat leaves alone.
            .when(agy && form.kind != Kind::Permission, |s| {
                s.child(
                    div()
                        .text_color(rgb(ui.muted))
                        .child(tr("To write your own answer, use the original prompt.")),
                )
            })
            .child(self.form_buttons(view, sending, ui, cx))
            .into_any_element()
    }

    /// A click on a tab moves the original dialog there.
    fn form_tabs(&self, view: &FormView, ui: UiColors, cx: &Context<Self>) -> Stateful<Div> {
        div()
            .id("form-tabs")
            .role(Role::TabList)
            .aria_label(tr("Questions"))
            .flex()
            .flex_wrap()
            .gap_1()
            .children(view.form.tabs.iter().enumerate().map(|(i, tab)| {
                let current = i == view.form.tab;
                div()
                    .id(("form-tab", i))
                    .role(Role::Tab)
                    .aria_label(tab.label.clone())
                    .aria_selected(current)
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .h(px(25.))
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
                    .on_click(cx.listener(move |client, _, w, cx| {
                        if !current {
                            client.focus_form(w, cx);
                            client.answer_form(Goal::Tab(i), w, cx);
                        }
                    }))
            }))
    }

    fn answer_row(
        &self,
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
            .on_click(cx.listener(move |client, _, w, cx| {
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
        div()
            .id(("form-choice", i))
            .role(if several {
                Role::CheckBox
            } else {
                Role::RadioButton
            })
            .aria_label(label.clone())
            .aria_description(detail.clone())
            .aria_toggled(checked.into())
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
                                .on_click(cx.listener(move |client, _, w, cx| {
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
            .on_click(cx.listener(move |client, _, w, cx| client.pick_answer(i, w, cx)))
    }

    fn form_buttons(
        &self,
        view: &FormView,
        sending: bool,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Div {
        let button = |id: &'static str, label: String, primary: bool| {
            crate::button::button((id, view.page), label.clone())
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
                .when(sending, |s| s.opacity(0.5))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .child(label)
        };
        let confirm = match view.form.kind {
            Kind::Submit => "Submit",
            Kind::Multiple if view.form.finish == "Submit" => "Submit",
            _ if !view.form.tabs.is_empty() => "Next",
            Kind::Plan if view.picks.checked.last() == Some(&true) => "Send feedback",
            _ => "Confirm",
        };
        let own = view.form.approves_with_text()
            && view.picks.checked.last() == Some(&true)
            && !view.picks.text.trim().is_empty();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap_2()
            .when(sending, |s| {
                s.child(div().text_color(rgb(ui.muted)).child(tr("Sending…")))
            })
            .child(
                button("form-cancel", tr("Cancel").into(), false).on_click(cx.listener(
                    |client, e: &ClickEvent, w, cx| {
                        if e.click_count() == 1 {
                            client.answer_form(Goal::Cancel, w, cx);
                        }
                    },
                )),
            )
            // The dialog names this shortcut itself. It approves the plan.
            .when(own, |s| {
                s.child(
                    button("form-approve", approve_label(&view.form.approve), false).on_click(
                        cx.listener(|client, e: &ClickEvent, w, cx| {
                            if e.click_count() == 1 {
                                client.approve_with_text(w, cx);
                            }
                        }),
                    ),
                )
            })
            .child(
                button("form-confirm", tr(confirm).into(), true).on_click(cx.listener(
                    |client, e: &ClickEvent, w, cx| {
                        if e.click_count() == 1 {
                            client.confirm_form(w, cx);
                        }
                    },
                )),
            )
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
    mut form: Form,
    goal: Goal,
    plan: Option<(PathBuf, String)>,
    target: Foreground,
    cx: &mut AsyncWindowContext,
) -> Result<(), String> {
    const GONE: &str = "Chat was closed.";
    if let Some((path, text)) = plan {
        let (group, name) = (target.group, form.file.clone());
        let now = cx.background_spawn(async move { transcript::plan(group, &name) });
        // A narrower window can have cut the name since.
        if now.await.ok_or(CHANGED)? != (path, text) {
            return Err(PLAN_CHANGED.into());
        }
    }
    // Every option, letter group and tab takes one step.
    for _ in 0..64 {
        quiet(this, cx).await?;
        let sent = this.update(cx, |this, _| {
            let now = this.read_form().filter(|now| now.same_page(&form));
            let now = now.ok_or(CHANGED)?;
            if this.native_target() != Some(&target) || this.original_active() {
                return Err(CHANGED.to_owned());
            }
            let Some(step) = answer::next(&now, &goal)? else {
                return Ok(None);
            };
            let reply = this
                .view
                .guarded(step.keys, this.frame.seq, Some(target.clone()))?;
            Ok(Some((now, step.then, reply)))
        });
        let Some((before, then, reply)) = sent.map_err(|_| GONE.to_owned())?? else {
            return Ok(());
        };
        reply
            .recv()
            .await
            .map_err(|_| "Delivery unknown. Check the terminal before continuing.".to_owned())??;
        let start = Instant::now();
        loop {
            let now = this
                .read_with(cx, |this, _| this.read_form())
                .map_err(|_| GONE.to_owned())?;
            if then.reached(&before, now.as_ref()) {
                match now {
                    _ if then == answer::Then::Leave => return Ok(()),
                    Some(now) => form = now,
                    None => return Err(CHANGED.into()),
                }
                break;
            }
            if start.elapsed() > LIMIT {
                return Err(UNEXPECTED.into());
            }
            async_io::Timer::after(POLL).await;
        }
    }
    Err(CHANGED.into())
}

async fn quiet(this: &WeakEntity<Client>, cx: &mut AsyncWindowContext) -> Result<(), String> {
    let start = Instant::now();
    let mut last = (None, Instant::now());
    while start.elapsed() < LIMIT {
        let seq = this
            .read_with(cx, |this, _| this.frame.seq)
            .map_err(|_| "Chat was closed.".to_owned())?;
        if last.0 != Some(seq) {
            last = (Some(seq), Instant::now());
        } else if last.1.elapsed() >= QUIET {
            return Ok(());
        }
        async_io::Timer::after(POLL).await;
    }
    Err(CHANGED.into())
}
