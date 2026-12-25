//! Read a dialog of Antigravity. A form appears only if the dialog on
//! the screen asks about a call that waits in the transcript, so it can show
//! the full request. Layouts that nobody saw stay in the original prompt.
use super::{Choice, Form, Kind, Line, choice, join, same_text};
use crate::{
    chat_view::check_paste,
    platform::transcript::{Question, Request},
    wire::Frame,
};

/// Starts every option that also allows later calls.
const ALWAYS: &str = "Yes, and always allow ";
/// The option that opens a field for text. Nobody tested that field, so it is
/// only the row below the options.
const WRITE_IN: &str = "Write-in...";

pub fn parse(f: &Frame, requests: &[Request]) -> Option<Form> {
    if f.exit.is_some() || f.offset != 0 {
        return None;
    }
    // The name of the dialog, a rule, the request, the options, the keys and
    // the status line. A status line of the user can follow.
    let lines: Vec<_> = f.lines.iter().map(|runs| Line::new(runs)).collect();
    let status = lines
        .iter()
        .rposition(|line| line.indent == 0 && line.text.starts_with("esc to cancel"))?;
    let rule = lines[..status].iter().rposition(|line| {
        line.indent == 0 && line.end == f.cols && line.text.chars().all(|c| c == '─')
    })?;
    let name = &lines[rule.checked_sub(1)?];
    let body = &lines[rule + 1..status];
    let gap = body.iter().rposition(Line::blank)?;
    let keys = &body[gap + 1..];
    let mut hints = String::new();
    for line in keys {
        join(&mut hints, line.body());
    }
    let [first, rows @ ..] = &body[..gap] else {
        return None;
    };
    if name.indent != 0 || !first.blank() || keys.iter().any(|line| line.indent != 2) {
        return None;
    }
    let mut found = requests
        .iter()
        .filter_map(|request| match (name.text.as_str(), request) {
            ("Command", Request::Command(command)) => run(rows, &hints, command),
            ("Create file", Request::Create { path, content }) => {
                create(rows, &hints, path, content)
            }
            ("Question", Request::Ask(questions)) => ask(rows, &hints, questions),
            _ => None,
        });
    found.next()
}

/// The numbered options at the end, and the row of the arrow.
fn options<'a>(rows: &'a [Line<'a>]) -> Option<(&'a [Line<'a>], Vec<String>, usize)> {
    let number = |line: &Line, n: usize| {
        let text = line.text.strip_prefix(['>', ' '])?;
        text.strip_prefix(&format!(" {n}. ")).map(str::to_owned)
    };
    let start = rows
        .iter()
        .rposition(|line| line.indent < 3 && number(line, 1).is_some())?;
    let mut list: Vec<String> = Vec::new();
    let mut arrow = None;
    for line in &rows[start..] {
        if line.blank() {
            return None;
        }
        if line.text.starts_with('>') && arrow.replace(list.len()).is_some() {
            return None;
        }
        match number(line, list.len() + 1) {
            Some(label) => list.push(label),
            // A narrow window wraps a long option.
            None if line.indent > 2 => join(list.last_mut()?, line.body()),
            None => return None,
        }
    }
    Some((&rows[..start], list, arrow?))
}

fn permission(title: &str, question: String, labels: Vec<String>, cursor: usize) -> Option<Form> {
    // Never offer more than the dialog, and nothing that cannot be read.
    check_paste(&question, true).ok()?;
    let options = labels.into_iter().map(|label| Choice {
        lasting: label.starts_with(ALWAYS),
        ..choice(label)
    });
    Some(Form {
        title: title.to_owned(),
        question,
        options: options.collect(),
        cursor,
        kind: Kind::Permission,
        ..Form::default()
    })
}

fn run(rows: &[Line], hints: &str, command: &str) -> Option<Form> {
    if hints != "↑/↓ Navigate · tab Amend · ctrl+g edit/expand command" {
        return None;
    }
    let (above, labels, cursor) = options(rows)?;
    let [head, shown @ .., gap, ask] = above else {
        return None;
    };
    let text: Vec<_> = shown.iter().map(Line::body).collect();
    let known = head.text == "Requesting permission for:"
        && shown.iter().all(|line| line.blank() || line.indent >= 3)
        && gap.blank()
        && ask.text == "Run this command?"
        && same_text(&text.join("\n"), command);
    let [yes, always @ .., no] = &labels[..] else {
        return None;
    };
    // Each of these must be complete, as it says what is allowed from now on.
    let complete = |label: &String| {
        label.starts_with(ALWAYS)
            && (label.ends_with('\'') || label.ends_with("' (Persist to settings.json)"))
    };
    let known =
        known && yes == "Yes, run command" && no == "No, cancel" && always.iter().all(complete);
    if !known {
        return None;
    }
    permission("Command", command.trim_end().to_owned(), labels, cursor)
}

fn create(rows: &[Line], hints: &str, path: &str, content: &str) -> Option<Form> {
    if hints != "↑/↓ Navigate · f full diff" {
        return None;
    }
    let (above, labels, cursor) = options(rows)?;
    let [head, shown @ .., gap, ask] = above else {
        return None;
    };
    let lines: Vec<_> = content.lines().collect();
    let text = |line: &Line, i: usize| {
        let rest = line.body().strip_prefix(&(i + 1).to_string())?;
        Some(rest.trim_start().strip_prefix('+')?.trim().to_owned())
    };
    // A cut or wrapped line would hide a part of the file.
    let same = shown.len() == lines.len()
        && shown
            .iter()
            .zip(&lines)
            .enumerate()
            .all(|(i, (line, wanted))| text(line, i).as_deref() == Some(wanted.trim()));
    let known = head.text == format!("{path}  +{}", lines.len())
        && same
        && gap.blank()
        && ask.text == "Allow creation of this file?"
        && labels == ["Yes, allow creation", "No, deny creation"];
    if !known {
        return None;
    }
    // Tabs would be refused as controls, and the terminal shows spaces too.
    let content = content.trim_end().replace('\t', "    ");
    permission(
        "Create file",
        format!("{path}\n\n{content}"),
        labels,
        cursor,
    )
}

fn ask(rows: &[Line], hints: &str, questions: &[Question]) -> Option<Form> {
    let (above, mut labels, cursor) = options(rows)?;
    let [shown @ .., gap] = above else {
        return None;
    };
    if !gap.blank() || labels.pop()? != WRITE_IN || shown.iter().any(|line| line.indent != 0) {
        return None;
    }
    let mut text = String::new();
    for line in shown {
        join(&mut text, line.body());
    }
    let (place, text) = text.strip_prefix("Question ")?.split_once(": ")?;
    let (at, count) = place.split_once('/')?;
    let (at, count) = (at.parse::<usize>().ok()?, count.parse::<usize>().ok()?);
    let question = questions.get(at.checked_sub(1)?)?;
    let mut form = Form {
        kind: if question.several {
            Kind::Multiple
        } else {
            Kind::Single
        },
        ..Form::default()
    };
    // Every hint must be known, because each one can change what a key does.
    let mut confirms = false;
    for hint in hints.split(" · ") {
        match hint {
            "↑/↓ Navigate" | "→ Next" | "← Back" | "esc Skip" => {}
            "space Toggle" if question.several => {}
            "enter Submit All" => {
                confirms = true;
                "Submit".clone_into(&mut form.finish);
            }
            "enter Select" if !question.several => confirms = true,
            _ => return None,
        }
    }
    if !confirms || count != questions.len() || labels.len() != question.options.len() {
        return None;
    }
    for (label, wanted) in labels.iter().zip(&question.options) {
        let (checked, label) = if question.several {
            let boxed = label.strip_prefix("[ ] ").map(|label| (false, label));
            boxed.or_else(|| label.strip_prefix("[x] ").map(|label| (true, label)))?
        } else {
            (false, label.as_str())
        };
        if !same_text(label, wanted) {
            return None;
        }
        form.options.push(Choice {
            label: wanted.clone(),
            checked,
            ..Choice::default()
        });
    }
    if form.options.is_empty() || !same_text(text, &question.text) {
        return None;
    }
    if count > 1 {
        form.title = place.to_owned();
    }
    form.question.clone_from(&question.text);
    form.cursor = cursor;
    Some(form)
}

#[cfg(test)]
pub(in crate::chat) mod tests {
    use super::super::tests::frame;
    use super::*;

    const STATUS: &str = "\
esc to cancel                                             Model · low · 1 needs you
status line of the user
";
    pub const COMMAND: &str = "\
● Ran (wc -c a.txt) (ctrl+o to expand)

Command
[RULE]

Requesting permission for:
   wc -c a.txt

Run this command?
> 1. Yes, run command
  2. Yes, and always allow in this conversation for commands that start with 'wc'
  3. Yes, and always allow for commands that start with 'wc' (Persist to settings.json)
  4. No, cancel

  ↑/↓ Navigate · tab Amend · ctrl+g edit/expand command
";
    const CREATE: &str = "\
Create file
[RULE]

/work/a.txt  +2
  1  +  one
  2  +  two

Allow creation of this file?
> 1. Yes, allow creation
  2. No, deny creation

  ↑/↓ Navigate · f full diff
";
    const FRUIT: &str = "\
Question
[RULE]

Question 1/2: Which fruit?

  1. Apple
> 2. Pear
  3. Write-in...

  ↑/↓ Navigate · → Next · enter Select · esc Skip
";
    pub const COLORS: &str = "\
Question
[RULE]

Question 2/2: Which colors?

> 1. [x] Red
  2. [ ] Green
  3. Write-in...

  ↑/↓ Navigate · ← Back · space Toggle · enter Submit All · esc Skip
";

    fn requests() -> Vec<Request> {
        let question = |text: &str, options: [&str; 2], several| Question {
            text: text.into(),
            options: options.map(str::to_owned).into(),
            several,
        };
        vec![
            Request::Command("wc -c a.txt".into()),
            Request::Create {
                path: "/work/a.txt".into(),
                content: "one\ntwo\n".into(),
            },
            Request::Ask(vec![
                question("Which fruit?", ["Apple", "Pear"], false),
                question("Which colors?", ["Red", "Green"], true),
            ]),
        ]
    }

    fn read(cols: usize, text: &str) -> Option<Form> {
        parse(&frame(cols, &format!("{text}{STATUS}")), &requests())
    }

    pub fn form(text: &str) -> Form {
        read(100, text).unwrap()
    }

    fn refused(text: &str) {
        assert_eq!(read(100, text), None, "{text}");
    }

    #[test]
    fn a_command_shows_the_request_and_marks_what_lasts() {
        let form = form(COMMAND);
        assert_eq!((form.kind, form.cursor), (Kind::Permission, 0));
        assert_eq!(form.question, "wc -c a.txt");
        let warns: Vec<_> = form.options.iter().map(Choice::warns).collect();
        assert_eq!(warns, [false, true, true, false]);
        assert_eq!((form.text_row(), form.start(None)), (None, 0));
        assert!(form.options.iter().all(|option| !option.checked));
    }

    #[test]
    fn a_dialog_that_differs_from_the_transcript_is_refused() {
        refused(&COMMAND.replace("   wc -c a.txt", "   rm a.txt"));
        refused(&COMMAND.replace("   wc -c a.txt", "   wc -c a.t…"));
        refused(&CREATE.replace("/work/a.txt", "/work/b.txt"));
        refused(&CREATE.replace("+  two", "+  three"));
        refused(&CREATE.replace("  2  +  two\n", ""));
        refused(&FRUIT.replace("Pear", "Plum"));
        refused(&FRUIT.replace("1/2", "2/2"));
        refused(&COLORS.replace("[ ] ", ""));
        assert_eq!(parse(&frame(100, &format!("{COMMAND}{STATUS}")), &[]), None);
    }

    #[test]
    fn unknown_layouts_are_refused() {
        refused(&COMMAND.replace("Command\n", "Sandbox\n"));
        refused(&COMMAND.replace("tab Amend", "tab Approve"));
        refused(&COMMAND.replace("Yes, run command", "Yes, run all commands"));
        refused(&COMMAND.replace(" (Persist to settings.json)", " (Persist"));
        refused(&COMMAND.replace("> 1.", "  1."));
        refused(&COMMAND.replace("  4. No, cancel", "> 4. No, cancel"));
        refused(&CREATE.replace("  +2", "  +2  outside workspace"));
        refused(&FRUIT.replace("Write-in...", "Other"));
        refused(&FRUIT.replace("enter Select", "enter Submit"));
        assert_eq!(parse(&frame(100, COMMAND), &requests()), None);
        let mut scrolled = frame(100, &format!("{COMMAND}{STATUS}"));
        scrolled.offset = 1;
        assert_eq!(parse(&scrolled, &requests()), None);
    }

    #[test]
    fn a_new_file_is_shown_with_its_content() {
        let form = form(CREATE);
        assert_eq!(form.question, "/work/a.txt\n\none\ntwo");
        assert_eq!(form.options.len(), 2);
    }

    #[test]
    fn questions_leave_out_the_row_for_own_words() {
        let fruit = form(FRUIT);
        assert_eq!((fruit.kind, fruit.cursor), (Kind::Single, 1));
        assert_eq!((fruit.title.as_str(), fruit.options.len()), ("1/2", 2));
        // The arrow says nothing about an answer.
        assert!(!fruit.options[1].checked);
        let colors = form(COLORS);
        assert_eq!(
            (colors.kind, colors.finish.as_str()),
            (Kind::Multiple, "Submit")
        );
        assert!(colors.options[0].checked && !colors.options[1].checked);
        assert!(!fruit.same_dialog(&colors));
        let below = COLORS.replace("> 1.", "  1.").replace("  3.", "> 3.");
        assert_eq!(form(&below).cursor, 2);
    }

    #[test]
    fn a_narrow_window_wraps_options_and_keys() {
        let text = COMMAND
            .replace("conversation for", "conversation\n     for")
            .replace(
                "commands that start with 'wc' (",
                "commands that start\n     with 'wc' (",
            )
            .replace("· ctrl+g", "·\n  ctrl+g");
        let narrow = read(66, &text).unwrap();
        assert!(narrow.same_page(&form(COMMAND)));
        assert_eq!(narrow.options, form(COMMAND).options);
    }
}
