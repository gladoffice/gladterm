//! Texts from the service in the form that Chat shows.
use super::{
    acp::{Choice, Field, Review},
    event::{Event, MOST, Tool},
    journal::LINE as LINE_OF_LOG,
    observer::File,
    permission,
};
use crate::activity::{LINE, clip, short};
use serde::Deserialize;
use serde_json::Value;
use std::{env, path::PathBuf};

/// The log takes one line of 1 MiB for an event. This leaves room for the rest.
const ROOM: usize = LINE_OF_LOG / 2;

/// Cut the texts of the conversation that the log cannot take, and show it.
pub fn fit(event: &mut Event) {
    match event {
        Event::Said(text)
        | Event::Note(text)
        | Event::Submitted { text, .. }
        | Event::Text { text, .. }
        | Event::Reply { text, .. } => cut(text, ROOM),
        Event::Queue(texts) => {
            let room = ROOM / texts.len().max(1);
            texts.iter_mut().for_each(|text| cut(text, room));
        }
        _ => {}
    }
}

fn cut(text: &mut String, room: usize) {
    let mut size = 0;
    let end = text.char_indices().find(|(_, c)| {
        size += match c {
            // JSON writes these with an escape.
            '\0'..' ' => 6,
            '"' | '\\' => 2,
            _ => c.len_utf8(),
        };
        size > room
    });
    if let Some((end, _)) = end {
        text.truncate(end);
        text.push_str("\n…");
    }
}

/// A reason in one line.
pub fn shown(reason: &str) -> String {
    clip(reason, 2 * LINE)
}

/// Why a call failed. The text of an interrupted command is its output, and the
/// end of the turn already says that the user stopped it.
pub fn failure(reason: &str, metadata: &Value) -> String {
    match metadata["interrupted"].as_bool() {
        Some(true) => String::new(),
        _ => shown(reason),
    }
}

/// The line that the TUI shows next to the name of a call. `folder` is the one
/// of the conversation.
pub fn call(name: &str, input: &Value, folder: Option<&str>) -> String {
    if name == "question" {
        let questions = input["questions"].as_array().into_iter().flatten();
        let questions: Vec<_> = questions.filter_map(|q| q["question"].as_str()).collect();
        return clip(&questions.join(" · "), LINE);
    }
    let text = |key: &str| input[key].as_str().filter(|text| !text.trim().is_empty());
    let keys: &[&str] = match name {
        "shell" | "bash" => &["command"],
        "skill" => &["id", "name"],
        _ => &[
            "description",
            "filePath",
            "path",
            "pattern",
            "query",
            "url",
            "command",
            "name",
        ],
    };
    let line = keys.iter().find_map(|key| text(key)).unwrap_or_default();
    let other = text("workdir").filter(|_| name == "shell");
    match other.and_then(|other| elsewhere(other, folder)) {
        // The folder matters most for a command that waits for approval.
        Some(other) => clip(&format!("cd {other} && {line}"), LINE),
        _ => clip(short(line), LINE),
    }
}

/// How `other` is named from the folder of the conversation. Nothing if it is
/// that folder.
fn elsewhere(other: &str, folder: Option<&str>) -> Option<String> {
    let folder = folder
        .map(PathBuf::from)
        .or_else(|| env::current_dir().ok());
    let inside = folder.and_then(|folder| {
        let path = folder.join(other);
        Some(path.strip_prefix(folder).ok()?.to_str()?.to_owned())
    });
    let name = inside.unwrap_or_else(|| other.to_owned());
    (!name.is_empty()).then_some(name)
}

/// A message with a mark for each of its files, as the TUI shows it.
pub fn files(mut text: String, files: &[File]) -> String {
    for (i, file) in files.iter().enumerate() {
        text.push_str(match i {
            0 if text.is_empty() => "file ",
            0 => "\n\nfile ",
            _ => "\nfile ",
        });
        text.push_str(&clip(&file.name, LINE));
    }
    text
}

/// The line that the TUI shows for another agent,
pub fn agent(previous: Option<&str>, agent: &str) -> String {
    let from = previous.map_or_else(String::new, |old| format!(" from {old}"));
    clip(&format!("Switched agent{from} to {agent}"), LINE)
}

/// and for another model.
pub fn model(model: &str) -> String {
    clip(&format!("Switched model to {model}"), LINE)
}

/// The line that the TUI shows when work in the background ends.
pub fn task(description: &str, metadata: &Value) -> String {
    let who = match metadata["source"].as_str() {
        Some("subagent") => metadata["agent"].as_str().unwrap_or("Agent"),
        Some("shell") => "Shell",
        _ => return description.to_owned(),
    };
    let state = match metadata["state"].as_str() {
        None | Some("completed") => "finished",
        Some(other) => other,
    };
    let line = format!("{who} {state} · {description}");
    line.trim_end_matches(" · ").to_owned()
}

/// Add what a finished call says about files and answers.
pub fn result(tool: &mut Tool, input: &Value, metadata: &Value) {
    for file in metadata["files"].as_array().into_iter().flatten() {
        let count = |key: &str| file[key].as_u64().and_then(|n| usize::try_from(n).ok());
        if let (Some(added), Some(removed)) = (count("additions"), count("deletions")) {
            tool.added = tool.added.saturating_add(added).min(MOST);
            tool.removed = tool.removed.saturating_add(removed).min(MOST);
        }
    }
    if tool.name == "write" && metadata["files"].is_null() {
        tool.added = input["content"].as_str().map_or(0, |s| s.lines().count());
    }
    // Code of the agent calls these, such as the tools of an MCP server.
    if tool.name == "execute" {
        let calls = metadata["toolCalls"].as_array().into_iter().flatten();
        let calls: Vec<_> = calls.filter_map(|call| call["tool"].as_str()).collect();
        tool.line = clip(&calls.join(", "), LINE);
    }
    let answers = metadata["answers"].as_array().into_iter().flatten();
    let questions = input["questions"].as_array().into_iter().flatten();
    let mut lines = Vec::new();
    for (question, answers) in questions.zip(answers) {
        lines.push(line(question["question"].as_str().unwrap_or_default()));
        let answers = answers.as_array().into_iter().flatten();
        lines.extend(answers.filter_map(|a| Some(format!("→ {}", line(a.as_str()?)))));
    }
    tool.answers = lines.join("\n");
    tool.answers
        .truncate(tool.answers.floor_char_boundary(32 * 1024));
}

fn line(text: &str) -> String {
    text.replace(char::is_control, " ")
}

/// The path and the changes of a file. Changes without a path stay in the full
/// request.
fn patch(file: &Value) -> Option<(&str, &str)> {
    let path = file["file"].as_str().filter(|path| !path.trim().is_empty());
    Some((path?, file["patch"].as_str()?))
}

/// A permission request with everything that it allows. Nothing is shortened.
pub fn review(key: u64, request: &Value, child: bool) -> Review {
    let mut fields = Vec::new();
    let mut add = |label: &str, text: &str| fields.push((label.to_owned(), text.to_owned()));
    let action = request["action"].as_str().unwrap_or_default();
    let resources: Option<Vec<_>> = request["resources"]
        .as_array()
        .map(|list| list.iter().filter_map(Value::as_str).collect());
    let resources = resources.unwrap_or_default();
    let label = match action {
        "shell" => "Command",
        "edit" | "read" => "File",
        _ => "Resource",
    };
    if !["shell", "edit", "read"].contains(&action) {
        add("Action", action);
    }
    let files = request["metadata"]["files"].as_array();
    // The path and the changes of a file belong together, so they stand together.
    let patches: Vec<_> = files.into_iter().flatten().filter_map(patch).collect();
    for resource in &resources {
        if !patches.iter().any(|(path, _)| path == resource) {
            add(label, resource);
        }
    }
    if let Some(message) = request["message"].as_str() {
        add("Reason", message);
    }
    for (path, patch) in patches {
        add("File", path);
        add("Changes", patch);
    }
    let mut full = request.clone();
    if let Some(full) = full.as_object_mut() {
        // The observer accepts only plain IDs here. They say nothing about the
        // operation.
        for key in ["id", "sessionID"] {
            full.remove(key);
        }
    }
    // Leave out only the changes that are above. Anything else stays here.
    for file in full
        .pointer_mut("/metadata/files")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        if patch(file).is_some()
            && let Some(file) = file.as_object_mut()
        {
            file.remove("patch");
        }
    }
    add(
        "Full request",
        &serde_json::to_string_pretty(&full).unwrap_or_default(),
    );
    let detail = if child {
        "OpenCode child session. Review the child and operation below."
    } else {
        ""
    };
    let described = !action.is_empty() && resources.iter().any(|text| !text.trim().is_empty());
    permission::review(key, detail, fields, described)
}

#[derive(Deserialize)]
struct Asked {
    key: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    description: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    options: Vec<Offered>,
    #[serde(default)]
    custom: bool,
    // A form with one of these follows rules that Chat does not know.
    #[serde(default)]
    hidden: bool,
    when: Option<Value>,
    format: Option<Value>,
    pattern: Option<Value>,
    #[serde(rename = "minLength")]
    min_length: Option<Value>,
    #[serde(rename = "maxLength")]
    max_length: Option<Value>,
    #[serde(rename = "minItems")]
    min_items: Option<Value>,
    #[serde(rename = "maxItems")]
    max_items: Option<Value>,
}

#[derive(Deserialize)]
struct Offered {
    value: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    description: String,
}

/// The questions of a form. Empty if it asks for something that Chat cannot
/// show in full.
pub fn questions(form: &Value) -> Vec<Field> {
    let Ok(fields) = Vec::<Asked>::deserialize(&form["fields"]) else {
        return Vec::new();
    };
    let field = |asked: Asked| {
        let rules = [
            &asked.when,
            &asked.format,
            &asked.pattern,
            &asked.min_length,
            &asked.max_length,
            &asked.min_items,
            &asked.max_items,
        ];
        if asked.hidden || rules.into_iter().any(Option::is_some) {
            return None;
        }
        let mut options: Vec<_> = asked
            .options
            .into_iter()
            .map(|option| Choice {
                label: line(if option.label.is_empty() {
                    &option.value
                } else {
                    &option.label
                }),
                value: option.value.into(),
                detail: option.description,
            })
            .collect();
        let mut custom = asked.custom;
        match asked.kind.as_str() {
            "string" => custom |= options.is_empty(),
            "multiselect" => {}
            "boolean" => {
                options = [("Yes", true), ("No", false)]
                    .map(|(label, value)| Choice {
                        value: value.into(),
                        label: label.into(),
                        detail: String::new(),
                    })
                    .into();
            }
            _ => return None,
        }
        // The title is short, and the description is the question.
        let text = if asked.description.is_empty() {
            asked.title.clone()
        } else {
            asked.description
        };
        (!options.is_empty() || custom).then(|| Field {
            key: asked.key,
            title: line(&asked.title),
            text,
            options,
            several: asked.kind == "multiselect",
            custom,
        })
    };
    let fields: Option<Vec<_>> = fields.into_iter().map(field).collect();
    fields.unwrap_or_default()
}

/// How many bytes at the start of `next` repeat the end of `held`.
pub fn overlap(held: &str, next: &str) -> usize {
    (0..=next.len())
        .rev()
        .find(|&n| next.is_char_boundary(n) && held.ends_with(&next[..n]))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_command_names_only_another_folder_than_the_conversation() {
        let here = env::current_dir().unwrap();
        let here = here.to_str().unwrap();
        for (folder, other, line) in [
            (None, here, "ls"),
            (Some("/work"), "/work", "ls"),
            (Some("/work"), "/work/", "ls"),
            (Some("/work"), ".", "ls"),
            (Some("/work"), "/work/src", "cd src && ls"),
            (Some("/work/src"), "/work", "cd /work && ls"),
        ] {
            let input = json!({"command": "ls", "workdir": other});
            assert_eq!(call("shell", &input, folder), line, "{other}");
        }
    }

    #[test]
    fn impossible_counts_of_files_have_a_sum() {
        let file = |n: u64| json!({"additions": n, "deletions": n});
        let mut tool = Tool::default();
        let files = json!({"files": [file(u64::MAX), file(1)]});
        result(&mut tool, &Value::Null, &files);
        assert_eq!((tool.added, tool.removed), (MOST, MOST));
    }

    #[test]
    fn a_review_shows_the_command_or_the_changes() {
        let shell = json!({"id": "per_1", "sessionID": "ses_1", "action": "shell",
            "resources": ["echo a\necho b"], "save": ["echo *"]});
        let shown = review(3, &shell, false);
        assert!(shown.can_allow && shown.detail.is_empty());
        assert_eq!(shown.fields[0], ("Command".into(), "echo a\necho b".into()));
        assert!(shown.fields[1].1.contains("echo *") && !shown.fields[1].1.contains("per_1"));
        // The full request shows only what the service sent.
        assert!(!shown.fields[1].1.contains("metadata"));
        let odd = json!({"action": "shell", "resources": ["ls"], "metadata": "note"});
        assert!(review(3, &odd, false).fields[1].1.contains("note"));
        let edit = json!({"action": "edit", "resources": ["a.txt"],
            "metadata": {"files": [{"file": "a.txt", "patch": "@@ -1 +1 @@\n-a\n+b"}]}});
        let shown = review(4, &edit, true);
        assert_eq!(shown.fields[0].0, "File");
        assert_eq!(
            shown.fields[1],
            ("Changes".into(), "@@ -1 +1 @@\n-a\n+b".into())
        );
        assert!(!shown.detail.is_empty());
        assert!(!shown.fields[2].1.contains("patch"));
        // What has no field of its own stays in the full request.
        let odd = json!({"action": "edit", "resources": ["a.txt"], "source": {"note": "s1"},
            "metadata": {"files": [{"patch": "+b"}, {"patch": {"text": "+c"}}]}});
        let full = &review(4, &odd, false).fields[1].1;
        assert!(["+b", "+c", "s1"].iter().all(|text| full.contains(text)));
        // Changes stand below the file that they belong to.
        let shown = |files: Value| {
            let edit = json!({"action": "edit", "resources": ["a.txt", "b.txt"],
                "metadata": {"files": files}});
            let mut fields = review(5, &edit, false).fields;
            fields.pop();
            fields
        };
        let field = |name: &str, text: &str| (name.to_owned(), text.to_owned());
        let (a, b) = (field("File", "a.txt"), field("File", "b.txt"));
        let patch = field("Changes", "+x");
        assert_eq!(
            shown(json!([{"file": "a.txt", "patch": "+x"}, {"file": "b.txt"}])),
            [b.clone(), a.clone(), patch.clone()]
        );
        assert_eq!(
            shown(json!([{"file": "a.txt"}, {"file": "b.txt", "patch": "+x"}])),
            [a, b, patch]
        );
        // Nothing can be allowed that the panel cannot show.
        for request in [
            json!({"action": "shell", "resources": []}),
            json!({"resources": ["x"]}),
            json!({"action": "shell", "resources": ["a\u{202e}b"]}),
            json!({"action": "shell", "resources": ["x".repeat(50_000)]}),
        ] {
            assert!(!review(1, &request, false).can_allow);
        }
    }

    #[test]
    fn a_form_is_known_completely_or_not_at_all() {
        let color = json!({"key": "q0", "title": "Color", "description": "Which?",
            "type": "string", "custom": true,
            "options": [{"value": "r", "label": "Red", "description": "warm"}]});
        let sizes = json!({"key": "q1", "title": "Sizes", "type": "multiselect",
            "options": [{"value": "Small", "label": ""}]});
        let found = questions(&json!({"fields": [color, sizes]}));
        assert_eq!((found[0].text.as_str(), found[0].custom), ("Which?", true));
        assert_eq!(found[0].options[0].value, "r");
        assert!(found[1].several && !found[1].custom && found[1].text == "Sizes");
        assert_eq!(found[1].options[0].label, "Small");
        for other in [
            json!({"key": "n", "type": "number"}),
            json!({"key": "u", "type": "external", "url": "x"}),
            json!({"key": "s", "type": "string", "pattern": "a+"}),
            json!({"key": "s", "type": "string", "when": [{"key": "q0"}]}),
            json!({"key": "m", "type": "multiselect", "options": []}),
        ] {
            assert!(questions(&json!({"fields": [color, other]})).is_empty());
        }
    }

    #[test]
    fn a_late_observer_finds_where_the_text_goes_on() {
        assert_eq!(overlap("one two", "two three"), 3);
        assert_eq!(overlap("one two", "two"), 3);
        assert_eq!(overlap("one", " two"), 0);
        assert_eq!(overlap("a好", "好b"), "好".len());
    }

    #[test]
    fn the_log_takes_every_text() {
        let long = |c: &str| c.repeat(2 * LINE_OF_LOG);
        for text in [long("\u{1}"), long("\""), long("长")] {
            for mut event in [
                Event::Said(text.clone()),
                Event::Queue(vec![text.clone(); 3]),
            ] {
                fit(&mut event);
                assert!(serde_json::to_vec(&event).unwrap().len() < LINE_OF_LOG);
                let texts = match event {
                    Event::Queue(texts) => texts,
                    Event::Said(text) => vec![text],
                    _ => panic!(),
                };
                assert!(texts.iter().all(|text| text.ends_with("\n…")));
            }
        }
        let mut event = Event::Said("a\nb".into());
        fit(&mut event);
        assert_eq!(event, Event::Said("a\nb".into()));
    }

    #[test]
    fn calls_name_what_they_work_on() {
        let input = json!({"command": "cargo\n test", "description": "Run tests"});
        assert_eq!(call("shell", &input, None), "cargo test");
        assert_eq!(
            call("subagent", &json!({"description": "Child work"}), None),
            "Child work"
        );
        assert_eq!(call("skill", &json!({"id": "review"}), None), "review");
        let input = json!({"command": "ls", "workdir": "/outside"});
        assert_eq!(call("shell", &input, None), "cd /outside && ls");
        let mut code = Tool {
            name: "execute".into(),
            ..Tool::default()
        };
        let calls = json!({"toolCalls": [{"tool": "notes.add"}, {"tool": "notes.list"}]});
        result(&mut code, &json!({"code": "…"}), &calls);
        assert_eq!(code.line, "notes.add, notes.list");
        let mut tool = Tool {
            name: "question".into(),
            ..Tool::default()
        };
        let input = json!({"questions": [{"question": "Which?"}, {"question": "How many?"}]});
        assert_eq!(call("question", &input, None), "Which? · How many?");
        result(
            &mut tool,
            &input,
            &json!({"answers": [["Red"], ["1", "2"]]}),
        );
        assert_eq!(tool.answers, "Which?\n→ Red\nHow many?\n→ 1\n→ 2");
    }
}
