//! The question whether an agent may run a command. It never takes the
//! keyboard focus, so that typing cannot answer it.
use super::Tabs;
use crate::{
    button::button,
    context_menu::popup,
    i18n::{msg, tr},
    tabs::preferences::{Control, help_text},
    theme::{Preferences, Theme},
};
use async_channel::{Receiver, Sender};
use gladterm_control::permission::{ANSWER_LIMIT, Caller, Level, Question, Saved};
use gpui::{
    Context, FontWeight, MouseButton, Role, ScrollHandle, SharedString, SystemNotification, Window,
    div, prelude::*, px, relative, rgb,
};
use std::{
    rc::Rc,
    time::{Duration, Instant},
};

/// A press that was meant for something below the new card does not count.
const SETTLE: Duration = Duration::from_millis(400);
/// More questions than this at once are refused, so that no program can keep
/// the user busy.
const WAITING: usize = 16;
/// Characters of a very long command that the card shows.
const HEAD: usize = 2000;
const TAIL: usize = 1000;
const TAG: &str = "gladterm-permission";

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Choice {
    Once,
    Session,
    Always,
    Deny,
}

struct Card {
    question: Question,
    command: SharedString,
    scroll: ScrollHandle,
    since: Instant,
    reply: Sender<Choice>,
}

/// One card at a time. The next question waits for its turn.
pub(in crate::tabs) struct Questions {
    card: Option<Card>,
    turn: (Sender<()>, Receiver<()>),
    /// Every question that waits or shows holds a copy.
    tickets: Rc<()>,
    /// Answers that also count for the questions behind them.
    settled: Vec<(Instant, Caller, Level, Choice)>,
}

impl Default for Questions {
    fn default() -> Self {
        Self {
            card: None,
            turn: async_channel::bounded(1),
            tickets: Rc::default(),
            settled: vec![],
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
    /// `None` if too many questions wait already.
    pub(super) fn turn(&self) -> Option<impl Future<Output = Turn> + use<>> {
        if Rc::strong_count(&self.tickets) > WAITING {
            return None;
        }
        let ((enter, leave), ticket) = (self.turn.clone(), self.tickets.clone());
        Some(async move {
            let _ = enter.send(()).await;
            Turn(leave, ticket)
        })
    }

    /// The answer for this session or for always that came after `since`.
    pub(super) fn settled(&self, question: &Question, since: Instant) -> Option<Choice> {
        self.settled
            .iter()
            .find(|(at, caller, level, _)| {
                *at >= since && *caller == question.caller && *level == question.level
            })
            .map(|(.., choice)| *choice)
    }

    fn settle(&mut self, question: &Question, choice: Choice) {
        self.settled
            .retain(|(at, ..)| at.elapsed() < ANSWER_LIMIT * WAITING as u32);
        if matches!(choice, Choice::Session | Choice::Always) {
            let (caller, level) = (question.caller.clone(), question.level);
            self.settled.push((Instant::now(), caller, level, choice));
        }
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

/// A very long command would hide its end and slow down every frame. Line breaks
/// of the command are escaped, so it cannot imitate the note.
fn shortened(line: String) -> SharedString {
    let count = line.chars().count();
    if count <= HEAD + TAIL {
        return line.into();
    }
    let head: String = line.chars().take(HEAD).collect();
    let tail: String = line.chars().skip(count - TAIL).collect();
    format!("{head}\n[… {} …]\n{tail}", count - HEAD - TAIL).into()
}

pub(in crate::tabs) fn agent_title(name: &str) -> String {
    crate::chat::Harness::lookup(name).map_or_else(|| name.to_owned(), |h| h.title().to_owned())
}

impl Tabs {
    pub(super) fn show_question(
        &mut self,
        question: Question,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Receiver<Choice> {
        let (reply, answer) = async_channel::bounded(1);
        if !w.is_window_active() {
            cx.show_system_notification(SystemNotification {
                tag: TAG.into(),
                title: tr("An agent asks for permission").into(),
                body: kind(question.level).into(),
                actions: vec![],
            });
        }
        self.questions.card = Some(Card {
            command: shortened(question.call.line()),
            scroll: ScrollHandle::new(),
            question,
            since: Instant::now(),
            reply,
        });
        cx.notify();
        answer
    }

    /// Hide a question that nobody waits for: answered, too late or canceled.
    pub(super) fn drop_question(&mut self, cx: &mut Context<Self>) {
        if self
            .questions
            .card
            .as_ref()
            .is_some_and(|card| card.reply.is_closed())
        {
            self.questions.card = None;
            cx.dismiss_system_notification(TAG).detach();
            cx.notify();
        }
    }

    fn answer_question(&mut self, choice: Choice, cx: &mut Context<Self>) {
        let Some(card) = self
            .questions
            .card
            .take_if(|card| card.since.elapsed() > SETTLE)
        else {
            return;
        };
        self.questions.settle(&card.question, choice);
        if choice == Choice::Always
            && let Some(agent) = card.question.caller.agent
        {
            let saved = Saved {
                agent,
                level: card.question.level,
            };
            // Without the file it still counts for this session.
            if let Err(e) = remember(saved, cx) {
                self.show_message(
                    msg("Could not save the permission. {}", &[&tr(&e.to_string())]),
                    cx,
                );
            }
        }
        let _ = card.reply.try_send(choice);
        cx.dismiss_system_notification(TAG).detach();
        cx.notify();
    }

    fn session_name(&self, session: u64, cx: &gpui::App) -> String {
        self.pages
            .iter()
            .find(|(_, client)| {
                let page = client.read(cx);
                page.route.host().is_none() && page.view.id == session
            })
            .and_then(|(pane, _)| self.tab_with(*pane))
            .map_or_else(
                || msg("Session {}", &[&session]),
                |tab| {
                    format!(
                        "{} · {}",
                        msg("Session {}", &[&session]),
                        self.tab_title(tab, cx)
                    )
                },
            )
    }

    pub(in crate::tabs) fn render_question(
        &self,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let Card {
            question,
            command,
            scroll,
            ..
        } = self.questions.card.as_ref()?;
        let ui = Theme::get(cx).ui();
        let agent = question.caller.agent.as_deref().unwrap_or_default();
        let mut asked_by = agent_title(agent);
        if let Some(session) = question.caller.session {
            asked_by = format!("{asked_by} · {}", self.session_name(session, cx));
        }
        let detail = |name: &'static str, value: String| {
            div()
                .flex()
                .gap_2()
                .child(div().flex_none().text_color(rgb(ui.muted)).child(tr(name)))
                .child(div().flex_1().min_w_0().truncate().child(value))
        };
        let answer = |label: &'static str, choice: Choice| {
            button(label, tr(label))
                .px_3()
                .py(px(3.))
                .rounded_md()
                .flex_none()
                .bg(rgb(ui.control))
                .hover(|s| s.bg(rgb(ui.hover)))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .on_click(cx.listener(move |tabs, _, _, cx| tabs.answer_question(choice, cx)))
                .child(tr(label))
        };
        let lasting = question.level.can_last();
        let title = tr("An agent asks for permission");
        let card = popup(cx)
            .id("permission-question")
            .role(Role::AlertDialog)
            .aria_label(format!("{title}. {asked_by}. {command}"))
            .occlude()
            .w(crate::theme::ui_width(cx, 480.))
            .max_w(relative(0.94))
            .p_4()
            .gap_2()
            .line_height(relative(1.4))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(crate::icon!("shield-check", 18.).text_color(rgb(ui.accent)))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(title)),
            )
            .child(div().whitespace_normal().child(kind(question.level)))
            .child(detail("Asked by", asked_by))
            .children(
                question
                    .session
                    .map(|session| detail("Terminal", self.session_name(session, cx))),
            )
            .child(
                div()
                    .relative()
                    .child(
                        div()
                            .id("permission-command")
                            .max_h(px(160.))
                            .overflow_y_scroll()
                            .track_scroll(scroll)
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .bg(rgb(ui.field))
                            .font(crate::fonts::Face::Terminal.current(cx))
                            .whitespace_normal()
                            .child(command.clone()),
                    )
                    .children(crate::scrollbar::vertical(scroll, cx)),
            )
            .when(lasting, |card| {
                card.child(help_text(cx, ui).whitespace_normal().child(tr(
                    "The answers for this session and for always cover every command of this kind.",
                )))
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap_2()
                    .pt_1()
                    .child(answer("Deny", Choice::Deny))
                    .when(lasting, |row| {
                        row.child(answer("Always allow", Choice::Always))
                            .child(answer("Allow for this session", Choice::Session))
                    })
                    .child(
                        answer("Allow once", Choice::Once)
                            .bg(rgb(ui.accent))
                            .text_color(rgb(ui.on_accent))
                            .hover(|s| s.bg(rgb(ui.accent_hover))),
                    ),
            );
        Some(
            div()
                .absolute()
                .top(px(crate::BAR + 8.))
                .left_0()
                .w_full()
                .flex()
                .justify_center()
                .child(card),
        )
    }
}

fn remember(saved: Saved, cx: &mut Context<Tabs>) -> anyhow::Result<()> {
    let mut disk = Preferences::load()?;
    if !disk.agent_permissions.contains(&saved) {
        disk.agent_permissions.push(saved);
        disk.save()?;
    }
    cx.global_mut::<Preferences>().agent_permissions = disk.agent_permissions;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gladterm_control::commands::{Call, find};

    #[test]
    fn a_long_command_shows_its_start_and_its_end() {
        assert_eq!(shortened("pane list".into()), "pane list");
        let long = format!("{}{}end", "字".repeat(HEAD), "x".repeat(5000));
        let text = shortened(long);
        assert!(text.contains("\n[… 4003 …]\n") && text.ends_with("xend"));
        assert_eq!(text.matches('字').count(), HEAD);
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
        assert!(questions.settled(&question(Level::Read), since).is_none());
        questions.settle(&question(Level::Read), Choice::Session);
        assert!(questions.settled(&question(Level::Read), since).is_some());
        assert!(questions.settled(&question(Level::Input), since).is_none());
        let later = Instant::now() + Duration::from_secs(1);
        assert!(questions.settled(&question(Level::Read), later).is_none());
    }
}
