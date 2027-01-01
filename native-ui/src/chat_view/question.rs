//! A question of OpenCode. Its service describes every field, so all pages are
//! known at once and one answer settles them all.
use super::*;
use crate::worker::acp;
use serde_json::{Map, Value};

pub(super) struct Asked {
    question: acp::Question,
    pages: Vec<Form>,
    /// All of them, for the one page that shows. Empty for a single question.
    tabs: Vec<form::Tab>,
    picks: Vec<Picks>,
}

fn page(kind: Kind, title: &str, question: &str) -> Form {
    Form {
        title: title.into(),
        question: question.into(),
        kind,
        ..Form::default()
    }
}

fn choice(label: &str, detail: &str) -> Choice {
    Choice {
        label: label.into(),
        detail: detail.into(),
        ..Choice::default()
    }
}

fn pages(question: &acp::Question) -> (Vec<Form>, Vec<form::Tab>) {
    let fields = &question.fields;
    let title = |field: &acp::Field, i: usize| {
        if field.title.is_empty() {
            format!("{}", i + 1)
        } else {
            field.title.clone()
        }
    };
    let mut pages: Vec<_> = fields
        .iter()
        .map(|field| {
            let kind = if field.several {
                Kind::Multiple
            } else {
                Kind::Single
            };
            let title = Some(&field.title).filter(|title| **title != field.text);
            let mut form = page(kind, title.map_or("", |title| title), &field.text);
            let options = field.options.iter();
            form.options = options.map(|o| choice(&o.label, &o.detail)).collect();
            if field.custom {
                form.own = Own::Needed;
                form.options.push(choice(tr("Type your answer"), ""));
            }
            form
        })
        .collect();
    let mut tabs = Vec::new();
    if pages.len() > 1 {
        let mut submit = page(Kind::Submit, "", "");
        submit.options.push(choice(tr("Submit"), ""));
        pages.push(submit);
        tabs.extend(fields.iter().enumerate().map(|(i, field)| form::Tab {
            label: title(field, i),
            answered: false,
        }));
        tabs.push(form::Tab {
            label: tr("Submit").into(),
            answered: false,
        });
        for (i, page) in pages.iter_mut().enumerate() {
            // The tab already has the title.
            page.title.clear();
            page.tab = i;
        }
    }
    (pages, tabs)
}

impl Asked {
    fn new(question: acp::Question) -> Self {
        let (pages, tabs) = pages(&question);
        Self {
            picks: pages.iter().map(Picks::of).collect(),
            question,
            pages,
            tabs,
        }
    }

    /// The answer to one field, if there is one.
    fn answer(&self, i: usize) -> Result<Option<Value>, &'static str> {
        let (field, picks) = (&self.question.fields[i], &self.picks[i]);
        let mut values: Vec<_> = field
            .options
            .iter()
            .zip(&picks.checked)
            .filter(|(_, checked)| **checked)
            .map(|(option, _)| option.value.clone())
            .collect();
        let own = self.pages[i].text_row();
        if own.is_some_and(|row| picks.checked[row]) {
            let text = answer_text(&picks.text)?;
            if text.is_empty() {
                return Ok(None);
            }
            values.push(text.into());
        }
        Ok(if values.is_empty() {
            None
        } else if field.several {
            Some(values.into())
        } else {
            values.pop()
        })
    }

    /// All answers, or the first field without one.
    fn answers(&self) -> Result<Map<String, Value>, (usize, &'static str)> {
        let fields = self.question.fields.iter().enumerate();
        fields
            .map(|(i, field)| match self.answer(i) {
                Ok(Some(value)) => Ok((field.key.clone(), value)),
                Ok(None) => Err((i, "Choose an answer first.")),
                Err(message) => Err((i, message)),
            })
            .collect()
    }

    /// A page with what is chosen on all of them.
    fn page(&self, i: usize) -> Form {
        let mut form = self.pages[i].clone();
        if self.tabs.is_empty() {
            return form;
        }
        form.tabs.clone_from(&self.tabs);
        for i in 0..self.question.fields.len() {
            let answered = matches!(self.answer(i), Ok(Some(_)));
            form.tabs[i].answered = answered;
            if form.kind == Kind::Submit {
                let text = if answered {
                    self.picks[i].answer(&self.pages[i]).join(", ")
                } else {
                    tr("Not answered").into()
                };
                form.answers.push((form.tabs[i].label.clone(), text));
            }
        }
        form
    }
}

/// Whether OpenCode no longer waits for this question. The next one can have a
/// form that only Terminal shows.
fn settled(key: u64, live: Option<&crate::worker::Live>) -> bool {
    live.and_then(|live| live.review) != Some(key)
}

impl Client {
    fn turn_to(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let asked = self.form().unwrap().asked.as_ref().unwrap();
        let (form, picks) = (asked.page(i), asked.picks[i].clone());
        self.leave_field(w, cx);
        let view = self.form().unwrap();
        // All pages keep their choices here, sent or not.
        view.picks.touched = false;
        // The user turned this page, and no program.
        let drawn = view.drawn.clone();
        view.show(form, cx);
        view.drawn = drawn;
        view.row = view.form.start(picks.chosen());
        view.picks = picks;
        view.fill(cx);
    }

    /// Show the question that OpenCode waits for, if every part is known.
    pub(super) fn sync_question(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let in_chat = self.in_chat();
        let Some(chat) = self.chat.as_mut() else {
            return;
        };
        let shown = chat.form.as_ref().and_then(|view| view.asked.as_ref());
        let shown = shown.map(|asked| asked.question.key);
        match &chat.question {
            Some(question) if shown == Some(question.key) => {}
            Some(question) if !question.fields.is_empty() => {
                let asked = Asked::new(question.clone());
                let old = self.form().map(|view| view.focus.clone());
                let mut view = FormView::new(asked.page(0), TextRows::default(), cx);
                view.asked = Some(asked);
                // The next question can follow at once and keeps the keyboard.
                if old.is_some_and(|old| old.contains_focused(w, cx)) {
                    w.focus(&view.focus, cx);
                }
                self.chat.as_mut().unwrap().form = Some(Box::new(view));
                cx.notify();
            }
            // While Terminal is open the choices wait here.
            _ if in_chat && shown.is_some_and(|key| settled(key, chat.live.as_ref())) => {
                self.close_form(answer::CHANGED, w, cx);
            }
            _ => {}
        }
    }

    /// Everything stays here until the user submits all answers together.
    pub(super) fn answer_question(&mut self, goal: Goal, w: &mut Window, cx: &mut Context<Self>) {
        let view = self.form().unwrap();
        let tab = view.form.tab;
        let asked = view.asked.as_mut().unwrap();
        asked.picks[tab] = view.picks.clone();
        let key = asked.question.key;
        let last = asked.pages.len() - 1;
        let next = match goal {
            Goal::Tab(next) => next,
            _ if goal != Goal::Cancel && tab < last => tab + 1,
            _ => {
                let answers = match (goal, asked.answers()) {
                    (Goal::Cancel, _) => None,
                    (_, Ok(answers)) => Some(answers),
                    (_, Err((missing, message))) => {
                        self.turn_to(missing, w, cx);
                        return self.status(message, cx);
                    }
                };
                self.acp_command(acp::Command::Answer { key, answers }, w, cx);
                let sent = self.chat.as_ref().is_some_and(|chat| chat.awaiting_reply());
                self.form().unwrap().confirming = sent;
                return;
            }
        };
        self.turn_to(next, w, cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn asked() -> Asked {
        let option = |value: &str, label: &str| acp::Choice {
            value: value.into(),
            label: label.into(),
            detail: String::new(),
        };
        let field = |key: &str, title: &str, several, custom| acp::Field {
            key: key.into(),
            title: title.into(),
            text: format!("Which {title}?"),
            options: vec![option("a", "First"), option("b", "Second")],
            several,
            custom,
        };
        Asked::new(acp::Question {
            key: 4,
            fields: vec![
                field("q0", "color", false, true),
                field("q1", "sizes", true, false),
            ],
        })
    }

    #[test]
    fn all_fields_are_answered_together_with_their_own_values() {
        let mut asked = asked();
        assert_eq!(asked.pages.len(), 3);
        // Copies on every page would grow with the square of the questions.
        assert!(asked.pages.iter().all(|page| page.tabs.is_empty()));
        assert_eq!(asked.page(1).tabs.len(), 3);
        assert_eq!(asked.pages[0].text_row(), Some(2));
        assert_eq!(asked.pages[1].text_row(), None);
        assert_eq!(asked.answers().unwrap_err().0, 0);
        asked.picks[0].checked[2] = true;
        // The text row alone is no answer.
        assert_eq!(asked.answers().unwrap_err().0, 0);
        asked.picks[0].text = " dark  blue ".into();
        assert_eq!(asked.answers().unwrap_err().0, 1);
        asked.picks[1].checked = vec![true, true];
        assert_eq!(
            Value::Object(asked.answers().unwrap()),
            json!({"q0": "dark  blue", "q1": ["a", "b"]})
        );
        let submit = asked.page(2);
        assert_eq!(submit.answers[0], ("color".into(), "dark  blue".into()));
        assert_eq!(submit.answers[1], ("sizes".into(), "First, Second".into()));
        assert!(submit.tabs[0].answered && submit.tabs[1].answered);
        asked.picks[0].checked = vec![false, true, false];
        assert_eq!(asked.answers().unwrap()["q0"], "b");
    }

    #[test]
    fn a_question_goes_away_when_another_one_waits() {
        let waits = |review| crate::worker::Live {
            review,
            ..Default::default()
        };
        assert!(!settled(4, Some(&waits(Some(4)))));
        assert!(settled(4, Some(&waits(Some(5)))));
        assert!(settled(4, Some(&waits(None))) && settled(4, None));
    }

    #[test]
    fn one_question_needs_no_tabs() {
        let mut one = asked().question;
        one.fields.truncate(1);
        let asked = Asked::new(one);
        assert_eq!(asked.pages.len(), 1);
        assert!(asked.page(0).tabs.is_empty());
        assert_eq!(asked.pages[0].title, "color");
    }
}
