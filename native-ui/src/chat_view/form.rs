//! A question or plan approval of Claude Code as a form. Choices stay local
//! until the user confirms them. Then each key is checked against the live
//! dialog, which still belongs to the original program.
use super::Draft;
use crate::{
    Client, Foreground, Mode, Projection,
    chat::{
        answer::{self, CHANGED, Goal},
        form::{self, Choice, Form, Kind},
    },
    i18n::tr,
    platform::transcript::{self, Dialog},
    speech::Spoken,
    theme::{Theme, UiColors},
    views::{MarkdownEvent, MarkdownPreview},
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
const UNEXPECTED: &str = "Claude did not react as expected. Check the original prompt.";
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
    _events: Subscription,
}

pub(crate) struct FormView {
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

    fn chosen(&self) -> Option<usize> {
        self.checked.iter().position(|checked| *checked)
    }
}

impl FormView {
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
        self.row = self.picks.chosen().unwrap_or(0);
        self.form = form;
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
        let last = self.form.options.len() - 1;
        let own = self.picks.checked[last];
        let text = own.then(|| answer_text(&self.picks.text)).transpose()?;
        if text.as_ref().is_some_and(String::is_empty) {
            return Err(TYPE);
        }
        if self.form.kind == Kind::Multiple {
            let checked = self.picks.checked[..last].to_vec();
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

    fn ready(&self) -> bool {
        !self.failed && (self.form.kind != Kind::Plan || self.plan.is_some())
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
    /// The dialog on the screen, if Claude waits for it and every row is known.
    fn read_form(&self) -> Option<Form> {
        let chat = self.chat.as_ref()?;
        if !self.in_chat()
            || !chat.state.permission
            || chat.harness.program != "claude"
            || self.native_target().is_none()
        {
            return None;
        }
        let form = form::parse(&self.frame)?;
        let expected = match chat.state.dialog {
            None => true,
            Some(Dialog::Question) => form.kind != Kind::Plan,
            Some(Dialog::Approval) => form.kind == Kind::Plan,
            Some(Dialog::Other) => false,
        };
        expected.then_some(form)
    }

    fn form(&mut self) -> Option<&mut FormView> {
        self.chat.as_mut()?.form.as_deref_mut()
    }

    pub(crate) fn form_visible(&self) -> bool {
        let shown = self.chat.as_ref().and_then(|chat| chat.form.as_ref());
        shown.is_some_and(|view| view.ready())
            && self.in_chat()
            && !self.original_active()
            && self.native_target().is_some()
    }

    pub(crate) fn form_composing(&self, cx: &App) -> bool {
        let shown = self.chat.as_ref().and_then(|chat| chat.form.as_ref());
        shown.is_some_and(|view| view.text.read(cx).composing())
    }

    /// Follow the dialog after a new frame or a new state of the session.
    pub(crate) fn sync_form(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let next = self.read_form();
        let Some(chat) = self.chat.as_mut() else {
            return;
        };
        match (chat.form.as_deref_mut(), next) {
            (None, None) => {}
            // The dialog can be drawn in parts between two keys.
            (Some(view), None) if view.sending.is_some() => {}
            (Some(_), None) => self.close_form(w, cx),
            (Some(view), Some(form)) if view.form.same_page(&form) => {
                if view.form != form {
                    if !view.picks.touched {
                        view.picks = Picks::of(&form);
                        view.fill(cx);
                    }
                    view.form = form;
                    cx.notify();
                }
            }
            (Some(view), Some(form)) => {
                if view.form.tabs.len() != form.tabs.len() {
                    view.kept.clear();
                    view.picks.touched = false;
                }
                view.show(form, cx);
                self.read_plan(cx);
                cx.notify();
            }
            (None, Some(form)) => {
                let text = cx.new(|cx| Draft::field(tr("Type your answer"), "", cx));
                let typing = cx.observe(&text, |client, text, cx| {
                    let text = text.read(cx).text().to_owned();
                    if let Some(view) = client.form()
                        && view.picks.text != text
                    {
                        view.picks.text = text;
                        view.picks.touched = true;
                        view.row = view.form.options.len() - 1;
                        let own = !view.picks.text.trim().is_empty();
                        if own != view.picks.checked[view.row] {
                            view.pick(view.row);
                        }
                        cx.notify();
                    }
                });
                let mut view = FormView {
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
                    page: 0,
                    form: form.clone(),
                };
                view.show(form, cx);
                chat.form = Some(Box::new(view));
                self.read_plan(cx);
                cx.notify();
            }
        }
    }

    fn close_form(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.chat.as_mut().and_then(|chat| chat.form.take()) else {
            return;
        };
        // Keys still on their way were meant for the form, not for a draft.
        if view.focus.contains_focused(w, cx) {
            w.focus(&self.conversation.focus().clone(), cx);
        }
        cx.notify();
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
                this.form().unwrap().plan = Some(Plan {
                    path,
                    text,
                    view: preview,
                    _events: events,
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
                // Claude reports its new state a little later. Do not show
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
            Err(error) => self.status(error, cx),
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
        let title = match form.kind {
            Kind::Plan => tr("Plan approval"),
            Kind::Submit => tr("Your answers"),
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
                s.child(
                    div()
                        .h(px((room * 0.36).clamp(90., 420.)))
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(ui.border))
                        .overflow_hidden()
                        .child(plan.view.clone()),
                )
            })
            .child(crate::scrollbar::Reading(rows))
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
        // Claude writes this name in capitals because nothing asks again.
        let warns = label.contains("BYPASS PERMISSIONS");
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
            _ => "Confirm",
        };
        let own = view.form.kind == Kind::Plan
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
        let group = target.group;
        let now = cx
            .background_spawn(async move { transcript::plan(group, path.file_name()?.to_str()?) });
        if now.await.is_none_or(|(_, now)| now != text) {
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
