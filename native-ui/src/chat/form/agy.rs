//! Read a dialog of Antigravity. A form appears only if the dialog on
//! the screen asks about a call that waits in the transcript, so it can show
//! the full request. Layouts that nobody saw stay in the original prompt.
use super::{
    Action, Body, Change, Choice, Form, Kind, Line, Request, choice,
    claude::Call,
    exact::{holds, torn, visible, visible_command},
    join, same_text,
};
use crate::{i18n::tr, wire::Frame};
use serde_json::Value;
use std::path::Path;

/// Starts every option that also allows later calls.
const ALWAYS: &str = "Yes, and always allow ";
/// The option that opens a field for text. Nobody tested that field, so it is
/// only the row below the options.
const WRITE_IN: &str = "Write-in...";

/// What the transcript says about a call that a dialog can ask about.
enum Asked<'a> {
    Command {
        command: &'a str,
        folder: &'a str,
    },
    Create {
        path: &'a str,
        content: &'a str,
        overwrites: bool,
    },
    Questions(Vec<Question<'a>>),
}

struct Question<'a> {
    text: &'a str,
    options: Vec<&'a str>,
    several: bool,
}

/// None if anything in the call could change what the user allows and would
/// not be in the form.
fn asked(call: &Call) -> Option<Asked<'_>> {
    let args = call.input.as_object()?;
    // Descriptions for the user, and waits of the model.
    const HARMLESS: [&str; 6] = [
        "explanation",
        "toolAction",
        "toolSummary",
        "waitForPreviousTools",
        "WaitMsBeforeAsync",
        "NotificationTimeoutSeconds",
    ];
    let known = |shown: &[&str], off: &[&str]| {
        args.iter().all(|(key, value)| {
            let key = key.as_str();
            shown.contains(&key)
                || HARMLESS.contains(&key)
                // Such an option of the tool counts only when it is on.
                || off.contains(&key) && (value.is_null() || *value == false)
        })
    };
    let text = |key: &str| args.get(key)?.as_str();
    match call.name.as_str() {
        "run_command" if known(&["CommandLine", "Cwd"], &["IsDaemon", "BypassSandbox"]) => {
            let folder = match args.get("Cwd") {
                None => call.folder.as_str(),
                Some(folder) => folder.as_str()?,
            };
            let command = text("CommandLine")?;
            (Path::new(folder).is_absolute() && visible(folder) && visible_command(command))
                .then_some(Asked::Command { command, folder })
        }
        "write_file"
            if known(
                &["Path", "Content", "Overwrite", "ArtifactMetadata"],
                &["Append"],
            ) =>
        {
            // Other metadata belongs to a plan.
            let metadata = args.get("ArtifactMetadata");
            let plain = metadata.is_none_or(|data| data.as_object().is_some_and(|o| o.is_empty()));
            let overwrites = args.get("Overwrite").map_or(Some(false), Value::as_bool)?;
            let (path, content) = (text("Path")?, text("Content")?);
            (plain && visible(path) && visible(content)).then_some(Asked::Create {
                path,
                content,
                overwrites,
            })
        }
        "ask_question" if known(&["questions"], &[]) => {
            let questions = args.get("questions")?.as_array()?.iter().map(|question| {
                const KEYS: [&str; 3] = ["question", "options", "is_multi_select"];
                let fields = question.as_object()?;
                let text = question["question"].as_str()?;
                let options = question["options"].as_array()?.iter().map(Value::as_str);
                let options: Vec<_> = options.collect::<Option<_>>()?;
                let known = fields.keys().all(|key| KEYS.contains(&key.as_str()))
                    && visible(text)
                    && options.iter().all(|option| visible(option));
                known.then_some(Question {
                    text,
                    options,
                    several: question["is_multi_select"] == true,
                })
            });
            questions.collect::<Option<_>>().map(Asked::Questions)
        }
        _ => None,
    }
}

pub fn parse(f: &Frame, calls: &[Call]) -> Option<Form> {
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
    let (above, labels, cursor) = options(rows, f.cols)?;
    let tool = match name.text.as_str() {
        "Command" => "run_command",
        "Create file" => "write_file",
        "Question" => "ask_question",
        _ => return None,
    };
    // The dialog could mean a call that asks for more than it shows.
    let calls = calls.iter().filter(|call| call.name == tool);
    let calls: Vec<_> = calls
        .map(|call| Some((call, asked(call)?)))
        .collect::<Option<_>>()?;
    let mut found = calls.into_iter().filter_map(|(call, asked)| {
        let mut request = Request {
            id: call.id.clone(),
            about: Vec::new(),
            folder: String::new(),
            body: Body::Question,
            notes: Vec::new(),
        };
        let mut form = match asked {
            Asked::Command { command, folder } => {
                request.folder = folder.to_owned();
                request.body = Body::Text(command.trim_end().to_owned());
                run(above, &labels, &hints, command)?
            }
            Asked::Create {
                path,
                content,
                overwrites,
            } => {
                request.body = Body::Changes(vec![Change {
                    path: path.to_owned(),
                    action: Action::Add,
                    lines: content.lines().map(|line| format!("+{line}")).collect(),
                }]);
                if overwrites {
                    request
                        .notes
                        .push(tr("If the file exists by then, it is replaced.").into());
                }
                create(above, &labels, &hints, path, content)?
            }
            Asked::Questions(questions) => ask(above, &labels, &hints, &questions)?,
        };
        form.cursor = cursor;
        form.request = Some(request);
        Some(form)
    });
    let form = found.next()?;
    // The screen does not say which of two equal calls it means.
    found.next().is_none().then_some(form)
}

/// The numbered options at the end, and the row of the arrow.
fn options<'a>(rows: &'a [Line<'a>], cols: usize) -> Option<(&'a [Line<'a>], Vec<String>, usize)> {
    let number = |line: &Line, n: usize| {
        let text = line.text.strip_prefix(['>', ' '])?;
        text.strip_prefix(&format!(" {n}. ")).map(str::to_owned)
    };
    let start = rows
        .iter()
        .rposition(|line| line.indent < 3 && number(line, 1).is_some())?;
    let mut list: Vec<String> = Vec::new();
    let mut arrow = None;
    for (i, line) in rows.iter().enumerate().skip(start) {
        if line.blank() {
            return None;
        }
        if line.text.starts_with('>') && arrow.replace(list.len()).is_some() {
            return None;
        }
        match number(line, list.len() + 1) {
            Some(label) => list.push(label),
            // A narrow window wraps a long option.
            None if line.indent > 2 && !torn(&rows[i - 1], line.body(), cols.saturating_sub(8)) => {
                join(list.last_mut()?, line.body())
            }
            None => return None,
        }
    }
    Some((&rows[..start], list, arrow?))
}

fn permission(title: &str, question: &str, labels: &[String]) -> Option<Form> {
    let options = labels.iter().map(|label| Choice {
        lasting: label.starts_with(ALWAYS),
        ..choice(label)
    });
    labels.iter().all(|label| visible(label)).then(|| Form {
        title: title.to_owned(),
        question: question.to_owned(),
        options: options.collect(),
        kind: Kind::Permission,
        ..Form::default()
    })
}

fn run(above: &[Line], labels: &[String], hints: &str, command: &str) -> Option<Form> {
    const ASKS: &str = "Run this command?";
    const INDENT: usize = 3;
    let [head, shown @ .., gap, ask] = above else {
        return None;
    };
    let indented = |line: &Line| line.blank() || line.indent >= INDENT;
    if hints != "↑/↓ Navigate · tab Amend · ctrl+g edit/expand command"
        || head.text != "Requesting permission for:"
        || !shown.iter().all(indented)
        || !gap.blank()
        || ask.text != ASKS
    {
        return None;
    }
    let text: Vec<_> = shown
        .iter()
        .map(|line| line.text.get(INDENT..).unwrap_or_default())
        .collect();
    let [yes, always @ .., no] = labels else {
        return None;
    };
    // Each of these must be complete, as it says what is allowed from now on.
    let complete = |label: &String| {
        let ends = ["'", "' (Persist to settings.json)"];
        // `go test ./...` is a usual command.
        label.starts_with(ALWAYS) && quoted(label, &ends).is_some_and(|scope| !scope.contains('…'))
    };
    let known = holds(&text, command)
        && yes == "Yes, run command"
        && no == "No, cancel"
        && always.iter().all(complete);
    known.then(|| permission("Command", ASKS, labels))?
}

/// What a choice allows, between its first quote and one of these ends.
fn quoted<'a>(label: &'a str, ends: &[&str]) -> Option<&'a str> {
    let (_, rest) = label.split_once('\'')?;
    let scope = ends.iter().find_map(|end| rest.strip_suffix(end))?;
    (!scope.trim().is_empty()).then_some(scope)
}

fn create(
    above: &[Line],
    labels: &[String],
    hints: &str,
    path: &str,
    content: &str,
) -> Option<Form> {
    const ASKS: &str = "Allow creation of this file?";
    let [head, shown @ .., gap, ask] = above else {
        return None;
    };
    let [yes, always @ .., no] = labels else {
        return None;
    };
    // Each of these must be complete, as it says what is allowed from now on.
    let complete = |label: &String| {
        let Some(rest) = label.strip_prefix(ALWAYS) else {
            return false;
        };
        rest == "non-workspace access"
            || rest.starts_with("access to '")
                && quoted(
                    rest,
                    &["' in this conversation", "' (Persist to settings.json)"],
                )
                .is_some_and(|path| !path.contains('…') && !path.contains("..."))
    };
    let lines: Vec<_> = content.lines().collect();
    // A cut or wrapped line would hide a part of the file.
    let same = |(i, (line, wanted)): (usize, (&Line, &&str))| {
        let text = line.body().strip_prefix(&(i + 1).to_string());
        let text = text.and_then(|text| text.strip_prefix("  +"));
        let wanted = wanted.trim_end();
        text.is_some_and(|text| match text.strip_prefix("  ") {
            Some(text) => text == wanted,
            None => text.is_empty() && wanted.is_empty(),
        })
    };
    let known = hints == "↑/↓ Navigate · f full diff"
        && head.text == format!("{path}  +{}", lines.len())
        && shown.len() == lines.len()
        && shown.iter().zip(&lines).enumerate().all(same)
        && gap.blank()
        && ask.text == ASKS
        && yes == "Yes, allow creation"
        && no == "No, deny creation"
        && always.iter().all(complete);
    known.then(|| permission("Create file", ASKS, labels))?
}

fn ask(above: &[Line], labels: &[String], hints: &str, questions: &[Question]) -> Option<Form> {
    let ([shown @ .., gap], [labels @ .., last]) = (above, labels) else {
        return None;
    };
    if !gap.blank() || last != WRITE_IN || shown.iter().any(|line| line.indent != 0) {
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
            label: (*wanted).to_owned(),
            checked,
            ..Choice::default()
        });
    }
    if form.options.is_empty() || !same_text(text, question.text) {
        return None;
    }
    if count > 1 {
        form.title = place.to_owned();
    }
    form.question = question.text.to_owned();
    Some(form)
}

#[cfg(test)]
pub(in crate::chat) mod tests {
    use super::super::tests::{frame, native, recorded};
    use super::*;
    use serde_json::json;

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
  2  +    two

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

    fn call(id: &str, name: &str, input: Value) -> Call {
        Call {
            id: id.into(),
            name: name.into(),
            input: recorded(input),
            folder: native("/work"),
        }
    }

    fn command(input: Value) -> Call {
        call("c", "run_command", input)
    }

    fn calls() -> Vec<Call> {
        vec![
            command(
                json!({"CommandLine":"wc -c a.txt", "WaitMsBeforeAsync":5000,
                "toolSummary":"Count bytes"}),
            ),
            call(
                "w",
                "write_file",
                json!({"Path":"/work/a.txt", "Content":"one\n  two\n", "Overwrite":true,
                    "ArtifactMetadata":{}}),
            ),
            call(
                "q",
                "ask_question",
                json!({"questions":[
                    {"question":"Which fruit?", "options":["Apple", "Pear"], "is_multi_select":false},
                    {"question":"Which colors?", "options":["Red", "Green"], "is_multi_select":true}]}),
            ),
        ]
    }

    fn ask_about(cols: usize, text: &str, calls: &[Call]) -> Option<Form> {
        parse(&frame(cols, &format!("{text}{STATUS}")), calls)
    }

    fn read(cols: usize, text: &str) -> Option<Form> {
        ask_about(cols, text, &calls())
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
        let request = form.request.as_ref().unwrap();
        assert_eq!(request.body, Body::Text("wc -c a.txt".into()));
        assert_eq!(
            (request.id.as_str(), request.folder.as_str()),
            ("c", native("/work").as_str())
        );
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
        refused(&CREATE.replace("+    two", "+    three"));
        refused(&CREATE.replace("  2  +    two\n", ""));
        refused(&FRUIT.replace("Pear", "Plum"));
        refused(&FRUIT.replace("1/2", "2/2"));
        refused(&COLORS.replace("[ ] ", ""));
        // Spaces count too.
        refused(&COMMAND.replace("   wc -c a.txt", "   wc  -c a.txt"));
        refused(&COMMAND.replace("   wc -c a.txt", "   wc -ca.txt"));
        refused(&CREATE.replace("+    two", "+  two"));
        assert_eq!(ask_about(100, COMMAND, &[]), None);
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
        assert_eq!(parse(&frame(100, COMMAND), &calls()), None);
        let mut scrolled = frame(100, &format!("{COMMAND}{STATUS}"));
        scrolled.offset = 1;
        assert_eq!(parse(&scrolled, &calls()), None);
    }

    #[test]
    fn a_new_file_is_shown_with_its_content() {
        let form = form(CREATE);
        let request = form.request.unwrap();
        let change = Change {
            path: native("/work/a.txt"),
            action: Action::Add,
            lines: vec!["+one".into(), "+  two".into()],
        };
        assert_eq!(request.body, Body::Changes(vec![change]));
        assert_eq!(form.options.len(), 2);
        // The call says that it may replace a file.
        assert_eq!(request.notes.len(), 1);
        let mut calls = calls();
        for overwrite in [Some(false), None] {
            let args = calls[1].input.as_object_mut().unwrap();
            match overwrite {
                Some(value) => args.insert("Overwrite".into(), value.into()),
                None => args.remove("Overwrite"),
            };
            let form = ask_about(100, CREATE, &calls).unwrap();
            assert!(form.request.unwrap().notes.is_empty());
        }
    }

    #[test]
    fn a_file_can_be_allowed_for_good_only_in_full_words() {
        let with = |options: &str| {
            let text = format!("> 1. Yes, allow creation\n{options}. No, deny creation");
            let old = "> 1. Yes, allow creation\n  2. No, deny creation";
            read(100, &CREATE.replace(old, &text))
        };
        for lasting in [
            "Yes, and always allow access to '/work' in this conversation",
            "Yes, and always allow access to '/work' (Persist to settings.json)",
            "Yes, and always allow non-workspace access",
        ] {
            let form = with(&format!("  2. {lasting}\n  3")).unwrap();
            let warns: Vec<_> = form.options.iter().map(Choice::warns).collect();
            assert_eq!(warns, [false, true, false]);
            assert_eq!(form.options[1].label, lasting);
        }
        for unknown in [
            "Yes, and always allow access to '/wor…",
            "Yes, and always allow access to '/work/…/private' (Persist to settings.json)",
            "Yes, and always allow access to '/work/.../a' in this conversation",
            "Yes, and always allow access to '' in this conversation",
            "Yes, and always allow everything",
            "Yes, and never ask again",
        ] {
            assert_eq!(with(&format!("  2. {unknown}\n  3")), None, "{unknown}");
        }
    }

    #[test]
    fn what_a_form_would_leave_out_stays_in_the_original_prompt() {
        let with = |key: &str, value: Value| {
            let mut call = command(json!({"CommandLine":"wc -c a.txt"}));
            call.input[key] = recorded(value);
            ask_about(100, COMMAND, &[call])
        };
        let folder = with("Cwd", "/work/other".into())
            .unwrap()
            .request
            .unwrap()
            .folder;
        assert_eq!(folder, native("/work/other"));
        assert!(with("BypassSandbox", false.into()).is_some());
        for (key, value) in [
            ("Cwd", json!("other")),
            ("Cwd", json!("/work/\u{202e}b")),
            ("Cwd", json!(1)),
            ("BypassSandbox", json!(true)),
            ("IsDaemon", json!(true)),
            ("Env", json!({"PATH":"/x"})),
            ("Future", json!(null)),
        ] {
            assert_eq!(with(key, value.clone()), None, "{key}: {value}");
        }
        for (key, value) in [
            ("Append", json!(true)),
            ("Overwrite", json!("yes")),
            ("ArtifactMetadata", json!({"Summary":"Plan"})),
            ("Mode", json!("0777")),
        ] {
            let mut call = calls().remove(1);
            call.input[key] = value;
            assert_eq!(ask_about(100, CREATE, &[call]), None, "{key}");
        }
        let mut call = calls().remove(2);
        call.input["questions"][1]["hint"] = "More".into();
        assert_eq!(ask_about(100, FRUIT, &[call]), None);
        // Nothing tells where the command would run.
        let mut call = calls().remove(0);
        call.folder.clear();
        assert_eq!(ask_about(100, COMMAND, &[call]), None);
    }

    #[test]
    fn two_equal_calls_are_ambiguous() {
        let mut calls = calls();
        let mut again = calls[0].clone();
        again.id = "d".into();
        calls.push(again);
        assert_eq!(ask_about(100, COMMAND, &calls), None);
        assert!(ask_about(100, FRUIT, &calls).is_some());
        // The dialog would look the same for a call without the sandbox.
        let mut open = calls[..1].to_vec();
        open.push(command(
            json!({"CommandLine":"wc -c a.txt", "BypassSandbox":true}),
        ));
        assert_eq!(ask_about(100, COMMAND, &open), None);
        // An equal request later is another one.
        let old = ask_about(100, COMMAND, &calls[..1]).unwrap();
        let new = ask_about(100, COMMAND, &calls[3..]).unwrap();
        assert!(!old.same_page(&new) && !old.same_dialog(&new));
    }

    #[test]
    fn hidden_characters_are_never_approved() {
        for text in ["wc\u{200b} -c a.txt", "wc \\ \n-c a.txt"] {
            let call = command(json!({"CommandLine":text}));
            let shown = COMMAND.replace(
                "   wc -c a.txt",
                &format!("   {}", text.replace('\n', "\n   ")),
            );
            assert_eq!(ask_about(100, &shown, &[call]), None, "{text:?}");
        }
    }

    #[test]
    fn a_wrapped_command_must_be_whole() {
        let shown = COMMAND.replace("   wc -c a.txt", "   first &&\n   second\n\n     third");
        let calls = |text: &str| [command(json!({"CommandLine":text}))];
        assert!(ask_about(100, &shown, &calls("first && second\n\n  third\n")).is_some());
        assert_eq!(
            ask_about(100, &shown, &calls("first && second\n\nthird")),
            None
        );
        assert_eq!(ask_about(100, &shown, &calls("first && second")), None);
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
