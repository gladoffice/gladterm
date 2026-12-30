//! One line for each tool call and one title for a run of them.
use super::tasks::{Change, Outcome, Tasks};
use crate::{
    i18n::{msg, tr},
    worker::opencode::{MOST, Tool},
};
use gladterm_plugin::harness::Event;
use serde_json::{Value, json};
#[allow(dead_code)]
#[path = "../../../shared/activity.rs"]
mod text;
pub(crate) use text::clip;

pub(crate) const ID: &str = "work-";
/// The longest line, below the limit in validate().
pub(crate) const LINE: usize = 400;
const PART: usize = text::LINE;
const PLAN: usize = 32 * 1024;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Kind {
    Command,
    Read,
    Edit,
    Search,
    Agent,
    Other,
}

impl Kind {
    /// The word for plugins.
    pub fn word(self) -> &'static str {
        match self {
            Self::Command => "command",
            Self::Read => "read",
            Self::Edit => "edit",
            Self::Search => "search",
            Self::Agent => "agent",
            Self::Other => "other",
        }
    }
}

/// What the original program shows next to the name of a call.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Detail {
    /// The transcript reports an error, even if no hook did.
    pub failed: bool,
    change: Option<Box<Change>>,
    outcome: Option<Outcome>,
    line: String,
    error: String,
    kind: Option<Kind>,
    files: usize,
    added: usize,
    removed: usize,
    /// The plan that Claude asks to approve.
    pub plan: String,
    /// Each question to the user and the answers, one per line.
    pub answers: String,
}

impl Detail {
    /// A result adds to what the request said.
    pub fn merge(&mut self, next: Self, tasks: &mut Tasks) {
        self.failed |= next.failed;
        if self.failed {
            self.change = None;
        } else if let Some(result) = next.outcome {
            if let Some(change) = self.change.take() {
                change.apply(tasks, result);
            }
        } else if next.change.is_some() {
            self.change = next.change;
        }
        if !next.line.is_empty() {
            self.line = next.line;
        }
        if !next.error.is_empty() {
            self.error = next.error;
        }
        self.kind = next.kind.or(self.kind);
        self.files = self.files.max(next.files);
        self.added = self.added.max(next.added);
        self.removed = self.removed.max(next.removed);
        if !next.plan.is_empty() {
            self.plan = next.plan;
        }
        if !next.answers.is_empty() {
            self.answers = next.answers;
        }
    }

    /// The line that the ACP helper records.
    pub fn acp(line: &str) -> Self {
        Self {
            line: clip(line, PART),
            ..Self::default()
        }
    }

    /// The call as the OpenCode helper records it.
    pub fn opencode(tool: &Tool) -> Self {
        Self {
            failed: tool.status == "failed",
            line: clip(&tool.line, PART),
            error: clip(&tool.error, PART),
            added: tool.added.min(MOST),
            removed: tool.removed.min(MOST),
            answers: tool.answers.clone(),
            ..Self::default()
        }
    }

    pub fn failed(reason: &str) -> Self {
        Self {
            failed: true,
            error: clip(reason, PART),
            ..Self::default()
        }
    }

    pub fn line(&self) -> &str {
        &self.line
    }

    /// Read the fields that the Codex launcher records.
    pub fn codex(row: &Value) -> Self {
        let number = |key: &str| row[key].as_u64().unwrap_or(0).min(MOST as u64) as usize;
        Self {
            failed: row["failed"] == true,
            line: clip(row["line"].as_str().unwrap_or_default(), PART),
            error: String::new(),
            kind: match row["kind"].as_str() {
                Some("read") => Some(Kind::Read),
                Some("search") => Some(Kind::Search),
                _ => None,
            },
            files: number("files"),
            added: number("added"),
            removed: number("removed"),
            ..Self::default()
        }
    }
}

/// Tool requests and results in one row of a Claude transcript. A result has no
/// name. Arguments and output beyond the displayed line are dropped here.
pub(crate) fn claude(row: &Value) -> Vec<(Event, Detail)> {
    if row["isMeta"] == true || row["isSidechain"] == true {
        return Vec::new();
    }
    let blocks = row["message"]["content"].as_array();
    blocks
        .into_iter()
        .flatten()
        .filter_map(|block| {
            let (id, name, phase, detail) = match (row["type"].as_str()?, block["type"].as_str()?) {
                ("assistant", "tool_use") => (
                    &block["id"],
                    block["name"].as_str()?,
                    "PreToolUse",
                    request(
                        block["name"].as_str()?,
                        &block["input"],
                        row["cwd"].as_str().unwrap_or_default(),
                    ),
                ),
                ("user", "tool_result") if block["is_error"] == true => (
                    &block["tool_use_id"],
                    "",
                    "PostToolUseFailure",
                    failure(&block["content"]),
                ),
                ("user", "tool_result") => (
                    &block["tool_use_id"],
                    "",
                    "PostToolUse",
                    result(&row["toolUseResult"]),
                ),
                _ => return None,
            };
            let event = Event::Tool {
                id: id.as_str().filter(|id| !id.is_empty())?.into(),
                name: name.into(),
                phase: phase.into(),
            };
            Some((event, detail))
        })
        .collect()
}

fn request(name: &str, input: &Value, folder: &str) -> Detail {
    match name {
        "AskUserQuestion" => {
            let questions = parts(&input["questions"], |question| {
                question["question"].as_str().map(str::to_owned)
            });
            return Detail {
                line: clip(&questions, PART),
                ..Detail::default()
            };
        }
        "ExitPlanMode" => {
            let plan = input["plan"].as_str().unwrap_or_default().trim();
            return Detail {
                plan: plan[..plan.floor_char_boundary(PLAN)].into(),
                ..Detail::default()
            };
        }
        _ => {}
    }
    let text = [
        "description",
        "file_path",
        "notebook_path",
        "pattern",
        "query",
        "url",
        "command",
        "skill",
        "summary",
    ]
    .into_iter()
    .find_map(|key| input[key].as_str().filter(|text| !text.trim().is_empty()))
    .unwrap_or_default();
    Detail {
        change: Change::request(name, input).map(Box::new),
        line: clip(inside(text, folder), PART),
        ..Detail::default()
    }
}

/// A path in the folder of the agent without that folder.
fn inside<'a>(text: &'a str, folder: &str) -> &'a str {
    text.strip_prefix(folder)
        .and_then(|rest| rest.strip_prefix('/'))
        .unwrap_or(text)
}

/// What a call of Antigravity does.
pub(crate) fn agy(name: &str, input: &Value, folder: &str) -> Detail {
    let text = |key: &str| input[key].as_str().filter(|text| !text.trim().is_empty());
    let first = |keys: &[&str]| keys.iter().find_map(|key| text(key)).unwrap_or_default();
    let mut detail = Detail::default();
    let line = match name {
        "ask_question" => parts(&input["questions"], |question| {
            question["question"].as_str().map(str::to_owned)
        }),
        "invoke_subagent" if input["Subagents"].is_array() => parts(&input["Subagents"], |agent| {
            agent["Role"].as_str().map(str::to_owned)
        }),
        "invoke_subagent" => first(&["Role", "Prompt"]).to_owned(),
        "write_file" => {
            let content = text("Content").unwrap_or_default();
            if input["ArtifactMetadata"]["RequestFeedback"] == true {
                let plan = content.trim();
                detail.plan = plan[..plan.floor_char_boundary(PLAN)].into();
            }
            // Nothing tells what an existing file contained before.
            if input["Overwrite"] != true {
                detail.added = content.lines().count();
            }
            inside(first(&["Path"]), folder).to_owned()
        }
        _ => {
            let keys = [
                "CommandLine",
                "Path",
                "query",
                "Url",
                "Uri",
                "ToolName",
                "Message",
                "toolSummary",
            ];
            inside(first(&keys), folder).to_owned()
        }
    };
    detail.line = clip(&line, PART);
    detail
}

/// The result has one line for each question, such as `A2: Red, Blue`.
pub(crate) fn agy_answers(input: &Value, text: &str) -> Detail {
    let mut questions = Vec::new();
    let mut answers = serde_json::Map::new();
    let mut lines = text.lines().peekable();
    let list = input["questions"].as_array().into_iter().flatten();
    for (i, question) in list.enumerate() {
        let (Some(name), Some(line)) = (question["question"].as_str(), lines.next()) else {
            break;
        };
        let Some(answer) = line.strip_prefix(&format!("A{}: ", i + 1)) else {
            break;
        };
        let mut answer = answer.to_owned();
        // An answer in the user's own words can have several lines.
        let next = format!("A{}: ", i + 2);
        while let Some(line) = lines.next_if(|line| !line.starts_with(&next)) {
            answer.push(' ');
            answer.push_str(line);
        }
        answers.insert(name.into(), answer.into());
        let options = question["options"].as_array().into_iter().flatten();
        let options: Vec<_> = options.map(|label| json!({"label": label})).collect();
        questions.push(json!({
            "question": name,
            "options": options,
            "multiSelect": question["is_multi_select"],
        }));
    }
    result(&json!({"questions": questions, "answers": answers}))
}

fn parts(list: &Value, text: impl Fn(&Value) -> Option<String>) -> String {
    let list = list.as_array().into_iter().flatten();
    list.filter_map(text).collect::<Vec<_>>().join(" · ")
}

fn result(value: &Value) -> Detail {
    // Claude shows each question with the answer that the user chose.
    let answers = parts(&value["questions"], |question| {
        let text = question["question"].as_str()?;
        Some(format!("{text} → {}", value["answers"][text].as_str()?))
    });
    let hunks = value["structuredPatch"].as_array();
    let lines = hunks
        .into_iter()
        .flatten()
        .filter_map(|hunk| hunk["lines"].as_array())
        .flatten()
        .filter_map(Value::as_str);
    let (mut added, removed) = text::changes(lines);
    if value["type"] == "create" {
        added = value["content"].as_str().map_or(0, |s| s.lines().count());
    }
    Detail {
        line: clip(&answers, PART),
        outcome: Some(Outcome::read(value)),
        answers: chosen(value),
        added,
        removed,
        ..Detail::default()
    }
}

/// Starts each line that holds an answer.
pub(crate) const ANSWER: &str = "→ ";

/// Several answers share one string. A label can contain a comma itself, so
/// compare with the options and leave the rest as typed text.
fn chosen(value: &Value) -> String {
    let mut lines = Vec::new();
    for question in value["questions"].as_array().into_iter().flatten() {
        let Some(text) = question["question"].as_str() else {
            continue;
        };
        let Some(mut rest) = value["answers"][text].as_str() else {
            continue;
        };
        lines.push(text.replace(char::is_control, " "));
        let labels: Vec<_> = question["options"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|option| option["label"].as_str())
            .filter(|label| !label.is_empty())
            .collect();
        let several = question["multiSelect"] == true;
        while let Some((label, after)) = labels
            .iter()
            .filter(|_| several)
            .filter_map(|label| {
                // A label that contains a comma can be quoted.
                let quoted = rest.strip_prefix('"').and_then(|r| r.strip_prefix(label));
                let rest = quoted
                    .and_then(|r| r.strip_prefix('"'))
                    .or_else(|| rest.strip_prefix(label))?;
                let rest = rest.strip_prefix(", ").or(rest.is_empty().then_some(""))?;
                Some((label, rest))
            })
            .max_by_key(|(label, _)| label.len())
        {
            lines.push(format!("{ANSWER}{}", label.replace(char::is_control, " ")));
            rest = after;
        }
        if !rest.is_empty() {
            lines.push(format!("{ANSWER}{}", rest.replace(char::is_control, " ")));
        }
    }
    let mut text = lines.join("\n");
    text.truncate(text.floor_char_boundary(PLAN));
    text
}

fn failure(content: &Value) -> Detail {
    let text = content
        .as_str()
        .or_else(|| content[0]["text"].as_str())
        .unwrap_or_default();
    let text = text.trim_start();
    let first = text
        .strip_prefix("<tool_use_error>")
        .unwrap_or(text)
        .lines()
        .next()
        .unwrap_or_default();
    // The rest of a declined call tells the model what to do next.
    let first = if first.starts_with("The user doesn't want to") {
        ""
    } else {
        first
    };
    Detail::failed(first.trim_end_matches("</tool_use_error>"))
}

/// The name a person knows. Claude joins a server and its tool with underscores.
fn label(name: &str) -> String {
    clip(
        &name
            .strip_prefix("mcp__")
            .map_or_else(|| name.to_owned(), |name| name.replace("__", " - ")),
        PART / 2,
    )
}

pub(crate) fn line(name: &str, detail: Option<&Detail>, failed: bool) -> String {
    let mut parts = vec![label(name)];
    if let Some(detail) = detail {
        if !detail.line.is_empty() {
            parts.push(detail.line.clone());
        }
        if !failed && detail.added + detail.removed > 0 {
            parts.push(format!("+{} −{}", detail.added, detail.removed));
        }
    }
    if failed {
        parts.push(tr("Failed").into());
        parts.extend(
            detail
                .map(|detail| detail.error.clone())
                .filter(|error| !error.is_empty()),
        );
    }
    clip(&parts.join(" · "), LINE)
}

/// What a running call is doing, in the agent's own words if it gave any.
pub(crate) fn doing(name: &str, detail: Option<&Detail>) -> String {
    detail
        .map(|detail| detail.line.clone())
        .filter(|line| !line.is_empty())
        .unwrap_or_else(|| label(name))
}

/// What a call does, as the agent says or by the name of its tool.
pub(crate) fn kind(name: &str, detail: Option<&Detail>) -> Kind {
    detail.and_then(|detail| detail.kind).unwrap_or(match name {
        "Bash" | "PowerShell" | "commandExecution" | "shell" | "run_command" => Kind::Command,
        "Read" | "imageView" | "read" | "read_file" => Kind::Read,
        "Edit" | "MultiEdit" | "NotebookEdit" | "Write" | "fileChange" | "edit" | "write"
        | "patch" | "edit_file" | "write_file" => Kind::Edit,
        "Glob" | "Grep" | "LS" | "ToolSearch" | "WebSearch" | "webSearch" | "glob" | "grep"
        | "websearch" | "search_web" => Kind::Search,
        "Agent" | "Task" | "subAgentActivity" | "subagent" | "invoke_subagent" => Kind::Agent,
        _ => Kind::Other,
    })
}

#[derive(Default)]
pub(crate) struct Totals {
    counts: [usize; 6],
    added: usize,
    removed: usize,
    pub calls: usize,
    pub failed: usize,
}

impl Totals {
    pub fn add(&mut self, name: &str, detail: Option<&Detail>, failed: bool) {
        let kind = kind(name, detail);
        self.counts[kind as usize] += detail.map_or(1, |detail| detail.files.max(1));
        self.calls += 1;
        self.failed += usize::from(failed);
        if let Some(detail) = detail.filter(|_| !failed) {
            self.added += detail.added;
            self.removed += detail.removed;
        }
    }

    pub fn title(&self) -> String {
        let [commands, reads, edits, searches, agents, others] = self.counts;
        let mut parts = Vec::new();
        let mut part = |n: usize, text: String| {
            if n > 0 {
                parts.push(if parts.is_empty() {
                    text
                } else {
                    let mut chars = text.chars();
                    let first = chars.next().map(char::to_lowercase);
                    first.into_iter().flatten().chain(chars).collect()
                });
            }
        };
        let n = commands;
        part(
            n,
            msg(
                if n == 1 {
                    "Ran {} command"
                } else {
                    "Ran {} commands"
                },
                &[&n],
            ),
        );
        let n = reads;
        part(
            n,
            msg(
                if n == 1 {
                    "Read {} file"
                } else {
                    "Read {} files"
                },
                &[&n],
            ),
        );
        let n = edits;
        part(
            n,
            msg(
                if n == 1 {
                    "Edited {} file"
                } else {
                    "Edited {} files"
                },
                &[&n],
            ),
        );
        part(
            self.added + self.removed,
            format!("+{} −{}", self.added, self.removed),
        );
        let n = searches;
        part(
            n,
            msg(
                if n == 1 {
                    "Searched {} time"
                } else {
                    "Searched {} times"
                },
                &[&n],
            ),
        );
        let n = agents;
        part(
            n,
            msg(
                if n == 1 {
                    "Launched {} agent"
                } else {
                    "Launched {} agents"
                },
                &[&n],
            ),
        );
        let n = others;
        part(
            n,
            msg(
                if n == 1 {
                    "Used {} tool"
                } else {
                    "Used {} tools"
                },
                &[&n],
            ),
        );
        part(self.failed, msg("{} failed", &[&self.failed]));
        parts.join(tr(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn only(row: Value) -> (Event, Detail) {
        let mut calls = claude(&row);
        assert_eq!(calls.len(), 1);
        calls.remove(0)
    }

    #[test]
    fn answers_are_split_at_the_options_and_not_at_commas() {
        let options = |labels: &[&str]| -> Vec<_> {
            labels
                .iter()
                .map(|l| json!({"label":l,"description":""}))
                .collect()
        };
        let row = json!({"questions":[
            {"question":"Tools?","multiSelect":true,"options":options(&["Search","Search, sort","Export"])},
            {"question":"Color?","multiSelect":false,"options":options(&["Dark, blue","Light"])},
            {"question":"Skipped?","options":[]},
        ],"answers":{"Tools?":"Search, sort, Export, red, green","Color?":"Dark, blue"}});
        assert_eq!(
            result(&row).answers,
            "Tools?\n→ Search, sort\n→ Export\n→ red, green\nColor?\n→ Dark, blue"
        );
        let row = json!({"questions":[{"question":"Tools?","multiSelect":true,
            "options":options(&["Search","Export, CSV"])}],
            "answers":{"Tools?":"Search, \"Export, CSV\", red"}});
        assert_eq!(
            result(&row).answers,
            "Tools?\n→ Search\n→ Export, CSV\n→ red"
        );
    }

    #[test]
    fn impossible_counts_of_calls_have_a_sum() {
        let codex = json!({"files": u64::MAX, "added": u64::MAX, "removed": u64::MAX});
        let opencode = Tool {
            added: usize::MAX,
            removed: usize::MAX,
            ..Tool::default()
        };
        let mut totals = Totals::default();
        for detail in [Detail::codex(&codex), Detail::opencode(&opencode)] {
            totals.add("Edit", Some(&detail), false);
        }
        assert_eq!((totals.added, totals.removed), (2 * MOST, 2 * MOST));
        assert_eq!(totals.counts[Kind::Edit as usize], MOST + 1);
    }

    #[test]
    fn text_is_clipped_to_one_visible_line() {
        for (text, expected) in [
            ("  a\n\tb  ", "a b"),
            ("a\0\u{202e}b", "ab"),
            ("“a”…", "“a”…"),
            ("abcde", "abcde"),
            ("abcdef", "abcd…"),
            ("abcd ef", "abcd…"),
            ("界界界界界界", "界界界界…"),
        ] {
            assert_eq!(clip(text, 5), expected, "{text:?}");
            assert!(clip(text, 5).chars().count() <= 5);
        }
    }

    #[test]
    fn a_claude_call_keeps_its_line_and_never_its_arguments_or_output() {
        let use_ = |name: &str, input: Value| {
            only(
                json!({"type":"assistant","cwd":"/work/app","message":{"content":[
                {"type":"tool_use","id":"t","name":name,"input":input}]}}),
            )
            .1
        };
        let bash = use_(
            "Bash",
            json!({"command":"private","description":"Run the tests"}),
        );
        assert_eq!(line("Bash", Some(&bash), false), "Bash · Run the tests");
        let mut edit = use_(
            "Edit",
            json!({"file_path":"/work/app/src/a.rs","old_string":"private"}),
        );
        let (event, done) = only(json!({"type":"user",
            "message":{"content":[{"type":"tool_result","tool_use_id":"t","content":"private"}]},
            "toolUseResult":{"originalFile":"private",
                "structuredPatch":[{"lines":[" same","+one","+two","-old"]}]}}));
        assert!(matches!(event, Event::Tool{id, name, phase}
            if id == "t" && name.is_empty() && phase == "PostToolUse"));
        edit.merge(done, &mut Tasks::default());
        assert_eq!(line("Edit", Some(&edit), false), "Edit · src/a.rs · +2 −1");
        let (event, failed) = only(json!({"type":"user","message":{"content":[
            {"type":"tool_result","tool_use_id":"t","is_error":true,"content":"Exit code 1\nprivate"}]}}));
        assert!(matches!(event, Event::Tool{phase, ..} if phase == "PostToolUseFailure"));
        assert_eq!(
            line("Bash", Some(&failed), true),
            "Bash · Failed · Exit code 1"
        );
        for detail in [bash, edit, failed] {
            assert!(!format!("{detail:?}").contains("private"));
        }
        assert_eq!(line("mcp__docs__search", None, false), "docs - search");
        let side = json!({"type":"assistant","isSidechain":true,"message":{"content":[
            {"type":"tool_use","id":"t","name":"Read","input":{}}]}});
        assert!(claude(&side).is_empty());
    }

    #[test]
    fn a_title_counts_each_kind_of_call() {
        let mut totals = Totals::default();
        for _ in 0..3 {
            totals.add("Bash", None, false);
        }
        totals.add("Read", None, false);
        totals.add(
            "commandExecution",
            Some(&Detail::codex(&json!({"kind":"read"}))),
            false,
        );
        totals.add("Agent", None, true);
        assert_eq!(
            totals.title(),
            "Ran 3 commands, read 2 files, launched 1 agent, 1 failed"
        );
        let mut edits = Totals::default();
        edits.add(
            "fileChange",
            Some(&Detail::codex(&json!({"files":2,"added":3,"removed":1}))),
            false,
        );
        let declined = Detail::codex(&json!({"added":9,"failed":true}));
        edits.add("fileChange", Some(&declined), true);
        assert_eq!(edits.title(), "Edited 3 files, +3 −1, 1 failed");
    }
}
