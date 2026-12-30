//! Turn an answer from Chat into single keys for the dialog on screen. Each
//! step names what must be visible before the next key can be sent.
use super::form::{Form, Kind, Own, PLACEHOLDERS, same_text};

const UP: &[u8] = b"\x1b[A";
const DOWN: &[u8] = b"\x1b[B";
const RIGHT: &[u8] = b"\x1b[C";
const LEFT: &[u8] = b"\x1b[D";
const ENTER: &[u8] = b"\r";
const SPACE: &[u8] = b" ";
const ESCAPE: &[u8] = b"\x1b";
const TAB: &[u8] = b"\t";
const SHIFT_TAB: &[u8] = b"\x1b[Z";

pub const CHANGED: &str = "The question changed. Check the original prompt.";
const HOLDS_TEXT: &str = "The original prompt already has typed text. Answer it there.";

#[derive(Clone, Debug, PartialEq)]
pub enum Goal {
    Choose(usize),
    /// Type into the last option and confirm it.
    Text(String),
    /// Approve a plan together with typed feedback.
    Approve(String),
    Fill {
        checked: Vec<bool>,
        text: Option<String>,
    },
    Tab(usize),
    Cancel,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Then {
    /// The same page in exactly this state.
    Page(Box<Form>),
    /// Another question of the same dialog.
    Tab(usize),
    /// The page is gone. Nothing is left to do.
    Leave,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub keys: Vec<u8>,
    pub then: Then,
}

/// Whether a later form shows the same page in the same state.
pub fn same_state(a: &Form, b: &Form) -> bool {
    a.same_page(b)
        && a.cursor == b.cursor
        && a.typed == b.typed
        && a.open == b.open
        && a.options
            .iter()
            .zip(&b.options)
            .all(|(a, b)| a.checked == b.checked)
        && match (a.options.last(), b.options.last()) {
            (Some(a), Some(b)) => same_text(&a.label, &b.label),
            _ => true,
        }
}

impl Then {
    pub fn reached(&self, before: &Form, now: Option<&Form>) -> bool {
        match self {
            Self::Page(wanted) => now.is_some_and(|now| same_state(wanted, now)),
            Self::Tab(tab) => {
                now.is_some_and(|now| now.tab == *tab && now.tabs.len() == before.tabs.len())
            }
            Self::Leave => now.is_none_or(|now| !before.same_page(now)),
        }
    }
}

/// The next key on the way to the goal. None when it is reached. Text in the
/// original prompt must equal that of the goal, with every space.
pub fn next(form: &Form, goal: &Goal) -> Result<Option<Step>, &'static str> {
    let step = match goal {
        // Escape does not close every permission dialog. Its last option refuses.
        Goal::Cancel if form.kind == Kind::Permission => {
            go(form, form.options.len() - 1).unwrap_or_else(|| leave(ENTER))
        }
        Goal::Cancel => leave(ESCAPE),
        Goal::Tab(tab) if form.tab == *tab => return Ok(None),
        Goal::Tab(tab) => switch(form, *tab)?,
        Goal::Choose(i) => {
            if *i >= form.options.len() || form.kind == Kind::Multiple {
                return Err(CHANGED);
            }
            // The arrows and Enter belong to an open field.
            if form.open {
                return Err(HOLDS_TEXT);
            }
            go(form, *i).unwrap_or_else(|| leave(ENTER))
        }
        Goal::Text(text) => write(form, text)?.unwrap_or_else(|| leave(ENTER)),
        Goal::Approve(text) => {
            if !form.approves_with_text() {
                return Err(CHANGED);
            }
            write(form, text)?.unwrap_or_else(|| leave(SHIFT_TAB))
        }
        Goal::Fill { checked, text } => fill(form, checked, text.as_deref())?,
    };
    Ok(Some(step))
}

fn leave(keys: &[u8]) -> Step {
    Step {
        keys: keys.into(),
        then: Then::Leave,
    }
}

fn page(keys: &[u8], form: &Form, change: impl FnOnce(&mut Form)) -> Step {
    let mut wanted = form.clone();
    change(&mut wanted);
    Step {
        keys: keys.into(),
        then: Then::Page(Box::new(wanted)),
    }
}

/// One row towards `row`, or None when the arrow is there.
fn go(form: &Form, row: usize) -> Option<Step> {
    match form.cursor.cmp(&row) {
        std::cmp::Ordering::Less => Some(page(DOWN, form, |form| form.cursor += 1)),
        std::cmp::Ordering::Greater => Some(page(UP, form, |form| form.cursor -= 1)),
        std::cmp::Ordering::Equal => None,
    }
}

fn switch(form: &Form, tab: usize) -> Result<Step, &'static str> {
    if tab >= form.tabs.len() {
        return Err(CHANGED);
    }
    if form.open {
        return Err(HOLDS_TEXT);
    }
    if !form.switches {
        // In the text row the arrows move the caret, and the button below it
        // does not offer to switch.
        return match form.text_row() {
            Some(row) if row > 0 && form.cursor >= row => Ok(go(form, row - 1).unwrap()),
            _ => Err(CHANGED),
        };
    }
    let (keys, next) = if tab > form.tab {
        (RIGHT, form.tab + 1)
    } else {
        (LEFT, form.tab - 1)
    };
    Ok(Step {
        keys: keys.into(),
        then: Then::Tab(next),
    })
}

/// Go to the last option and type. None when the text is there.
fn write(form: &Form, text: &str) -> Result<Option<Step>, &'static str> {
    let row = form.text_row().ok_or(CHANGED)?;
    let same = form.typed && form.options[row].label == text;
    if form.typed && !same {
        return Err(HOLDS_TEXT);
    }
    if let Some(step) = go(form, row) {
        return Ok(Some(step));
    }
    if same {
        return Ok(None);
    }
    if text.is_empty() || PLACEHOLDERS.contains(&text) {
        return Err("Type your answer first.");
    }
    if form.own == Own::Extra && !form.open {
        return Ok(Some(page(TAB, form, |form| form.open = true)));
    }
    let keys = if form.pastes {
        format!("\x1b[200~{text}\x1b[201~")
    } else {
        text.to_owned()
    };
    Ok(Some(page(keys.as_bytes(), form, |form| {
        form.typed = true;
        form.options[row].label = text.into();
        // Claude checks the box as soon as there is text.
        form.options[row].checked = form.kind == Kind::Multiple;
    })))
}

fn fill(form: &Form, checked: &[bool], text: Option<&str>) -> Result<Step, &'static str> {
    let last = form.text_row().unwrap_or(form.options.len());
    if form.kind != Kind::Multiple || checked.len() != last {
        return Err(CHANGED);
    }
    let differs = (0..last).find(|&i| form.options[i].checked != checked[i]);
    if let Some(i) = differs {
        return Ok(go(form, i)
            .unwrap_or_else(|| page(SPACE, form, |form| form.options[i].checked ^= true)));
    }
    if form.own == Own::Never {
        // Enter confirms on every option, but the row below them can open a
        // field for text.
        return match (text, form.cursor < last) {
            (Some(_), _) => Err(CHANGED),
            (None, true) => Ok(leave(ENTER)),
            (None, false) => Ok(go(form, last - 1).unwrap()),
        };
    }
    match text {
        // The arrow has already left the row for the button below it.
        Some(text)
            if form.typed && form.options[last].checked && form.options[last].label == text => {}
        Some(text) => {
            if let Some(step) = write(form, text)? {
                return Ok(step);
            }
            return Err(HOLDS_TEXT);
        }
        None if form.typed || form.options[last].checked => return Err(HOLDS_TEXT),
        None => {}
    }
    Ok(go(form, last + 1).unwrap_or_else(|| leave(ENTER)))
}

#[cfg(test)]
mod tests {
    use super::super::form::{
        TYPE_ELSE,
        agy::tests as agy,
        tests::{MULTIPLE, PLAN, SINGLE, SUBMIT, TABS, form},
    };
    use super::*;

    /// Play a program that reacts as each step expects. Returns all keys.
    fn play(mut now: Form, goal: &Goal) -> Vec<String> {
        let mut keys = Vec::new();
        while let Some(step) = next(&now, goal).unwrap() {
            assert!(keys.len() < 20, "{keys:?}");
            keys.push(String::from_utf8(step.keys).unwrap().replace('\x1b', "^"));
            match step.then {
                Then::Page(page) => now = *page,
                Then::Tab(tab) => now.tab = tab,
                Then::Leave => break,
            }
        }
        keys
    }

    #[test]
    fn a_choice_moves_the_arrow_before_enter() {
        assert_eq!(play(form(SINGLE), &Goal::Choose(1)), ["^[B", "\r"]);
        assert_eq!(play(form(TABS), &Goal::Choose(0)), ["^[A", "\r"]);
        assert_eq!(play(form(SUBMIT), &Goal::Choose(0)), ["\r"]);
        assert_eq!(play(form(SINGLE), &Goal::Cancel), ["^"]);
    }

    #[test]
    fn typed_text_is_confirmed_in_its_own_row() {
        let text = || "Use tabs".to_owned();
        assert_eq!(
            play(form(SINGLE), &Goal::Text(text())),
            ["^[B", "^[B", "Use tabs", "\r"]
        );
        let approve = Goal::Approve(text());
        assert_eq!(next(&form(PLAN), &approve), Err(CHANGED));
        let safe = PLAN.replace("BYPASS PERMISSIONS", "auto mode");
        let keys = play(form(&safe), &approve);
        assert_eq!(keys, ["^[B", "^[B", "Use tabs", "^[Z"]);
        let mut other = form(PLAN);
        other.typed = true;
        assert_eq!(next(&other, &Goal::Text(text())), Err(HOLDS_TEXT));
        // The placeholder would look as if nothing had been typed.
        let mut last = form(SINGLE);
        last.cursor = 2;
        assert!(next(&last, &Goal::Text(TYPE_ELSE.into())).is_err());
    }

    #[test]
    fn text_with_other_spaces_is_not_confirmed() {
        for (text, kind) in [("foo bar", SINGLE), ("foo bar", MULTIPLE)] {
            let mut now = form(kind);
            let row = now.text_row().unwrap();
            (now.cursor, now.typed) = (row, true);
            now.options[row].label = text.into();
            now.options[row].checked = now.kind == Kind::Multiple;
            let checked: Vec<_> = now.options[..row].iter().map(|o| o.checked).collect();
            let goal = |text: &str| match now.kind {
                Kind::Multiple => Goal::Fill {
                    checked: checked.clone(),
                    text: Some(text.into()),
                },
                _ => Goal::Text(text.into()),
            };
            assert!(next(&now, &goal(text)).is_ok());
            assert_eq!(next(&now, &goal("foobar")), Err(HOLDS_TEXT));
            assert_eq!(next(&now, &goal("foo  bar")), Err(HOLDS_TEXT));
        }
    }

    #[test]
    fn boxes_change_only_where_they_differ() {
        let fill = |checked: [bool; 2], text: Option<&str>| Goal::Fill {
            checked: checked.into(),
            text: text.map(str::to_owned),
        };
        assert_eq!(
            play(form(MULTIPLE), &fill([true, false], None)),
            ["^[B", "^[B", "\r"]
        );
        assert_eq!(
            play(form(MULTIPLE), &fill([false, true], Some("abc"))),
            ["^[A", " ", "^[B", " ", "^[B", "abc", "^[B", "\r"]
        );
    }

    #[test]
    fn dialogs_of_antigravity_are_confirmed_on_an_option() {
        let command = || agy::form(agy::COMMAND);
        assert_eq!(play(command(), &Goal::Choose(0)), ["\r"]);
        assert_eq!(play(command(), &Goal::Cancel), ["^[B", "^[B", "^[B", "\r"]);
        let colors = || agy::form(agy::COLORS);
        let fill = |checked: [bool; 2]| Goal::Fill {
            checked: checked.into(),
            text: None,
        };
        assert_eq!(play(colors(), &fill([true, true])), ["^[B", " ", "\r"]);
        assert_eq!(play(colors(), &fill([true, false])), ["\r"]);
        assert_eq!(play(colors(), &Goal::Cancel), ["^"]);
        let mut below = colors();
        below.cursor = 2;
        assert_eq!(play(below.clone(), &fill([true, false])), ["^[A", "\r"]);
        let text = Goal::Fill {
            checked: vec![true, false],
            text: Some("Blue".into()),
        };
        assert_eq!(next(&below, &text), Err(CHANGED));
        assert_eq!(next(&below, &Goal::Text("Blue".into())), Err(CHANGED));
    }

    #[test]
    fn a_tab_is_reached_from_the_button_below_the_list() {
        let mut now = form(TABS);
        (now.cursor, now.switches) = (now.options.len(), false);
        let step = next(&now, &Goal::Tab(1)).unwrap().unwrap();
        assert_eq!(step.keys, UP);
        now.kind = Kind::Submit;
        now.own = Own::Never;
        assert_eq!(next(&now, &Goal::Tab(1)), Err(CHANGED));
    }

    #[test]
    fn a_tab_is_reached_from_the_text_row_too() {
        assert_eq!(play(form(TABS), &Goal::Tab(2)), ["^[C", "^[C"]);
        let mut text = form(TABS);
        (text.cursor, text.switches) = (2, false);
        let step = next(&text, &Goal::Tab(1)).unwrap().unwrap();
        assert_eq!(step.keys, UP);
    }

    #[test]
    fn a_step_counts_only_when_the_screen_shows_it() {
        let before = form(SINGLE);
        let step = next(&before, &Goal::Choose(1)).unwrap().unwrap();
        assert!(!step.then.reached(&before, Some(&before)));
        assert!(!step.then.reached(&before, None));
        let mut after = before.clone();
        after.cursor = 1;
        assert!(step.then.reached(&before, Some(&after)));
        assert!(!Then::Leave.reached(&before, Some(&after)));
        assert!(Then::Leave.reached(&before, None));
        assert!(Then::Leave.reached(&before, Some(&form(MULTIPLE))));
    }

    #[test]
    fn only_another_place_among_the_requests_stops_an_answer() {
        let mut ask = form(SINGLE);
        (ask.kind, ask.own, ask.place) = (Kind::Permission, Own::Extra, Some((1, 2)));
        let goal = Goal::Text("Use blue".into());
        // More requests come after any key, together with its effect.
        let mut keys = Vec::new();
        let mut now = ask.clone();
        loop {
            let step = next(&now, &goal).unwrap().unwrap();
            keys.push(step.keys);
            let Then::Page(mut page) = step.then.clone() else {
                break;
            };
            page.place = Some((1, 3 + keys.len()));
            assert!(step.then.reached(&now, Some(&page)) && now.same_page(&page));
            // Without the effect of the key a new count is no progress.
            let mut same = now.clone();
            same.place = page.place;
            assert!(!step.then.reached(&now, Some(&same)));
            // An equal request in its place gets no further key.
            // It can also be the last one, without a count.
            for place in [Some((2, 9)), Some((1, 1)), None] {
                for state in [&ask, &page] {
                    let mut other = state.clone();
                    other.place = place;
                    assert!(!step.then.reached(&now, Some(&other)));
                    assert!(!now.same_page(&other));
                }
            }
            now = *page;
        }
        assert_eq!(keys, [DOWN, DOWN, TAB, b"Use blue", ENTER]);
        // After the last key only the next request shows that it is over.
        let mut same = now.clone();
        same.place = Some((1, 9));
        assert!(!Then::Leave.reached(&now, Some(&same)));
        let other = Form {
            place: Some((2, 9)),
            ..ask
        };
        assert!(Then::Leave.reached(&now, Some(&other)));
    }

    #[test]
    fn a_message_for_a_refusal_needs_an_open_field() {
        let mut ask = form(SINGLE);
        ask.kind = Kind::Permission;
        ask.own = Own::Extra;
        let text = || Goal::Text("Use blue".into());
        assert_eq!(
            play(ask.clone(), &text()),
            ["^[B", "^[B", "\t", "Use blue", "\r"]
        );
        let mut pasted = ask.clone();
        pasted.pastes = true;
        assert_eq!(play(pasted, &text())[3], "^[200~Use blue^[201~");
        // Without a message the row is a choice like the others.
        assert_eq!(play(ask.clone(), &Goal::Choose(2)), ["^[B", "^[B", "\r"]);
        ask.cursor = 2;
        ask.open = true;
        assert_eq!(play(ask.clone(), &text()), ["Use blue", "\r"]);
        assert_eq!(next(&ask, &Goal::Choose(0)), Err(HOLDS_TEXT));
        for name in crate::chat::form::PLACEHOLDERS {
            assert!(next(&ask, &Goal::Text(name.into())).is_err());
        }
    }
}
