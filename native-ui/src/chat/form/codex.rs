//! Approvals and questions of Codex. The observer records each request of the
//! app server. The dialog on screen must belong to exactly one of them.
use super::{
    Action, Body, Change, Choice, Form, Item, Kind, Line, Own, Request, Tab, choice,
    exact::{holds, torn, visible, visible_command},
    join, numbered, one_arrow, wrapped,
};
use crate::{powershell, wire::Frame};
use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeSet, path::Path};
use unicode_width::UnicodeWidthChar;

const COMMAND: &str = "Would you like to run the following command?";
const EDITS: &str = "Would you like to make the following edits?";
const PLAN: &str = "Implement this plan?";
const PLAN_HINTS: &str = "enter select · esc back";
const NONE: &str = "None of the above";
/// An open field for notes without text.
pub const NOTES: &str = "Add notes";
/// Larger changes stay in the original prompt.
const LINES: usize = 500;
const BYTES: usize = 64 * 1024;

/// A request without an answer, or the plan that a turn ended with.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Pending {
    pub id: Value,
    pub method: String,
    pub params: Value,
    /// The files that an approval of edits is about.
    #[serde(default)]
    pub changes: Value,
    /// The subagent that asks, as the dialog names it.
    #[serde(default)]
    pub agent: Option<String>,
}

impl Pending {
    /// The first lines of the dialog of a subagent. None if it has no name, as
    /// the request could then belong to another one.
    fn thread(&self) -> Option<Vec<String>> {
        let Some(name) = &self.agent else {
            return Some(Vec::new());
        };
        (!name.is_empty()).then(|| vec![format!("Thread: {name}")])
    }
}

pub fn parse(f: &Frame, requests: &[Pending]) -> Option<Form> {
    if f.exit.is_some() || f.offset != 0 || requests.is_empty() {
        return None;
    }
    // Codex has its own arrow.
    let lines = f.lines.iter().map(|runs| {
        let mut line = Line::new(runs);
        if let Some(rest) = line.body().strip_prefix("› ") {
            line.text = format!("{}❯ {rest}", " ".repeat(line.indent));
        }
        line
    });
    let lines: Vec<_> = lines.collect();
    let last = lines.iter().rposition(|line| !line.blank())?;
    let footer = lines[..=last].iter().rposition(|line| {
        line.indent == 2
            && ["Press ", "enter ", "tab "]
                .iter()
                .any(|key| line.body().starts_with(key))
    })?;
    let hints: Vec<_> = lines[footer..=last]
        .iter()
        .flat_map(|line| line.body().split(" | "))
        .collect();
    let rows = &lines[..footer];
    let mut found: Option<Form> = None;
    for request in requests {
        let form = match request.method.as_str() {
            "item/commandExecution/requestApproval" => command(rows, &hints, request, f.cols),
            "item/fileChange/requestApproval" => edits(rows, &hints, request, f.cols),
            // How Codex shows these for a subagent is not known.
            _ if request.agent.is_some() => None,
            // An answer allows nothing, so one that looks the same does no harm.
            "item/tool/requestUserInput" => {
                let whole = request.params.is_object();
                whole.then(|| question(rows, &hints, request))
            }
            "mcpServer/elicitation/request" => tool(rows, &hints, request),
            "plan" => plan(rows, &hints, request),
            _ => None,
        };
        // The dialog could mean a request that asks for more than it shows.
        let Some(form) = form? else { continue };
        let parts = |form: &Form| {
            let request = form.request.clone();
            request.map(|request| (request.about, request.folder, request.body))
        };
        // Two requests that look the same can still have different folders.
        if found.as_ref().is_some_and(|old| parts(old) != parts(&form)) {
            return None;
        }
        found.get_or_insert(form);
    }
    found
}

/// Whether the program asks what to do with its plan.
pub fn offers_plan(f: &Frame) -> bool {
    let mut rows = f.lines.iter().rev().map(|runs| Line::new(runs));
    let last = rows.find(|line| !line.blank());
    last.is_some_and(|line| line.body() == PLAN_HINTS)
}

/// The rows below the last one with this text.
fn below<'a, 'b>(rows: &'a [Line<'b>], title: &str) -> Option<&'a [Line<'b>]> {
    let at = rows
        .iter()
        .rposition(|line| line.indent == 2 && line.body() == title)?;
    Some(&rows[at + 1..])
}

/// The rows without the blank ones at the end.
fn ended<'a, 'b>(rows: &'a [Line<'b>]) -> &'a [Line<'b>] {
    let end = rows.iter().rposition(|line| !line.blank());
    &rows[..end.map_or(0, |end| end + 1)]
}

/// The rows above the list, the list, and what follows after a blank row.
type Parts<'a, 'b> = [&'a [Line<'b>]; 3];

fn split<'a, 'b>(rows: &'a [Line<'b>], base: usize) -> Option<Parts<'a, 'b>> {
    let first = |line: &Line| Item::read(line, base).is_some_and(|item| item.number == 1);
    let (above, list) = rows.split_at(rows.iter().rposition(first)?);
    let end = list.iter().position(Line::blank).unwrap_or(list.len());
    let (list, rest) = list.split_at(end);
    Some([above, list, rest])
}

/// The text of rows below a title. Codex indents them by two columns.
fn texts<'a>(rows: &'a [Line]) -> Option<Vec<&'a str>> {
    let rows = rows.iter().skip_while(|line| line.blank()).map(|line| {
        if line.blank() {
            Some("")
        } else {
            line.text.strip_prefix("  ")
        }
    });
    rows.collect()
}

fn new(request: &Pending, about: Vec<String>, body: Body) -> Option<Request> {
    let plain = |text: &str| visible(text) && !text.contains('\t');
    about.iter().all(|line| plain(line)).then(|| Request {
        id: request.id.to_string(),
        about,
        folder: String::new(),
        body,
        notes: Vec::new(),
    })
}

/// The form of one request, or None inside if the dialog is another one. None
/// outside if a form cannot show everything about the request.
type Match = Option<Option<Form>>;

fn command(rows: &[Line], hints: &[&str], request: &Pending, cols: usize) -> Match {
    let p = &request.params;
    let mut about = request.thread()?;
    if let Some(name) = p["environmentId"].as_str() {
        about.push(format!("Environment: {name}"));
    }
    if let Some(reason) = p["reason"].as_str() {
        about.push(format!("Reason: {reason}"));
    }
    if let Some(rule) = rule(&p["additionalPermissions"])? {
        about.push(format!("Permission rule: {rule}"));
    }
    // Requests for one host of the network look different.
    if !p["networkApprovalContext"].is_null() {
        return None;
    }
    let words = p["command"].as_str().and_then(shlex::split)?;
    let script = script(&words).filter(|text| visible_command(text) && !text.contains('\t'))?;
    let whole = format!("{}\n\n$ {script}", about.join("\n\n"));
    let mut request = new(request, about, Body::Text(script))?;
    // The dialog does not name another folder than that of the session.
    request.folder = p["cwd"]
        .as_str()
        .filter(|path| visible(path) && Path::new(path).is_absolute())?
        .to_owned();
    let prefix: Option<Vec<String>> =
        p["proposedExecpolicyAmendment"]
            .as_array()
            .and_then(|words| {
                words
                    .iter()
                    .map(|word| word.as_str().map(Into::into))
                    .collect()
            });
    let again = prefix
        .and_then(|words| script_or_words(&words))
        .map(|text| format!("Yes, and don't ask again for commands that start with `{text}` (p)"));
    Some(approval(
        COMMAND,
        whole.trim_start(),
        rows,
        hints,
        request,
        again.as_deref(),
        cols,
    ))
}

/// The words after `-c`, which is how Codex starts a shell. The dialog does not
/// name the shell, and the model can choose one, so only a usual one will do.
fn script(words: &[String]) -> Option<String> {
    match words {
        [shell, flag, script] if matches!(flag.as_str(), "-c" | "-lc") => {
            usual(shell, cfg!(windows)).then(|| script.clone())
        }
        [shell, ..] if powershell::script(words).is_some() && !usual(shell, cfg!(windows)) => None,
        _ => script_or_words(words),
    }
}

/// Whether this is a shell in a folder where systems keep theirs.
fn usual(shell: &str, windows: bool) -> bool {
    const FOLDERS: [&str; 4] = ["/bin", "/usr/bin", "/usr/local/bin", "/opt/homebrew/bin"];
    if windows {
        // Found through PATH, so the name can end with `.EXE`.
        let shell = shell.to_ascii_lowercase();
        let version = shell
            .strip_prefix(r"c:\program files\powershell\")
            .and_then(|rest| rest.strip_suffix(r"\pwsh.exe"));
        return shell == r"c:\windows\system32\windowspowershell\v1.0\powershell.exe"
            || version.is_some_and(|name| {
                name.starts_with(|c: char| c.is_ascii_digit()) && !name.contains(['\\', '/'])
            });
    }
    shell.rsplit_once('/').is_some_and(|(folder, name)| {
        FOLDERS.contains(&folder) && ["bash", "zsh", "sh"].contains(&name)
    })
}

fn script_or_words(words: &[String]) -> Option<String> {
    match (words, powershell::script(words)) {
        ([_, flag, script], _) if flag == "-lc" => Some(script.clone()),
        (_, Some([script])) => Some(script.clone()),
        // PowerShell also runs the words that the dialog leaves out.
        (_, Some(_)) => None,
        _ => shlex::try_join(words.iter().map(String::as_str)).ok(),
    }
}

/// The permissions beyond the sandbox. None if there is more than the dialog
/// is known to show.
fn rule(value: &Value) -> Option<Option<String>> {
    if value.is_null() {
        return Some(None);
    }
    let known = ["network", "fileSystem"];
    let map = value.as_object()?;
    if !map.keys().all(|key| known.contains(&key.as_str())) {
        return None;
    }
    let mut parts = Vec::new();
    if value["network"]["enabled"] == true {
        parts.push("network".to_owned());
    }
    let files = &value["fileSystem"];
    let mut count = 0;
    for access in ["read", "write"] {
        match files[access].as_array().map(Vec::as_slice) {
            None | Some([]) => {}
            Some([path]) => {
                parts.push(format!("{access} `{}`", path.as_str()?));
                count += 1;
            }
            Some(_) => return None,
        }
    }
    let entries = files["entries"].as_array().map_or(count, Vec::len);
    (entries == count && !parts.is_empty()).then(|| Some(parts.join("; ")))
}

fn edits(rows: &[Line], hints: &[&str], request: &Pending, cols: usize) -> Match {
    let p = &request.params;
    if !p["reason"].is_null() || !p["grantRoot"].is_null() {
        return None;
    }
    let mut paths = BTreeSet::new();
    let mut changes = Vec::new();
    for change in request.changes.as_array()? {
        let path = change["path"].as_str()?;
        let mut diff = change["diff"].as_str()?;
        paths.insert(Path::new(path));
        let (action, sign) = match change["kind"]["type"].as_str()? {
            "add" => (Action::Add, "+"),
            "delete" => (Action::Delete, "-"),
            "update" => match change["kind"]["move_path"].as_str() {
                None => (Action::Edit, ""),
                Some(to) => {
                    paths.insert(Path::new(to));
                    // Codex adds the new name below the change.
                    diff = diff.strip_suffix(&format!("\n\nMoved to: {to}"))?;
                    (Action::Move(to.to_owned()), "")
                }
            },
            _ => return None,
        };
        let known = |line: &str| line.is_empty() || line.starts_with(['@', ' ', '+', '-', '\\']);
        if !visible(path)
            || !visible(diff)
            || diff.len() > BYTES
            || sign.is_empty() && !diff.lines().all(known)
        {
            return None;
        }
        changes.push(Change {
            path: path.to_owned(),
            action,
            lines: diff.lines().map(|line| format!("{sign}{line}")).collect(),
        });
    }
    let lines: usize = changes.iter().map(|change| change.lines.len()).sum();
    if changes.is_empty() || lines > LINES {
        return None;
    }
    let about = request.thread()?;
    let mut whole = about
        .iter()
        .map(|line| format!("{line}\n\n"))
        .collect::<String>();
    whole.push_str("Description: Apply proposed file edits");
    for path in paths {
        let path = path.to_str().filter(|path| visible(path))?;
        whole.push_str(&format!("\nDestination: {path}"));
    }
    let request = new(request, about, Body::Changes(changes))?;
    let again = "Yes, and don't ask again for these files (a)";
    let again = Some(again);
    Some(approval(EDITS, &whole, rows, hints, request, again, cols))
}

/// The answers below a command or change: once, maybe always, and no.
fn approval(
    question: &str,
    whole: &str,
    rows: &[Line],
    hints: &[&str],
    request: Request,
    again: Option<&str>,
    cols: usize,
) -> Option<Form> {
    const NO: &str = "No, and tell Codex what to do differently (esc)";
    let [above, rows, []] = split(ended(below(rows, question)?), 0)? else {
        return None;
    };
    let keys = hints.iter().map(|hint| {
        // For the dialog of a subagent.
        hint.strip_suffix(" or o to open thread").unwrap_or(hint)
    });
    if !keys.eq(["Press enter to confirm or esc to cancel"]) || !holds(&texts(above)?, whole) {
        return None;
    }
    let mut form = list(rows, 0, cols)?;
    let end = form.options.len() - 1;
    // The words of the program stay complete, wherever a row ends.
    for (i, (item, below)) in numbered(rows, 0)?.iter().enumerate() {
        let mut parts = vec![item.label];
        parts.extend(below.iter().map(Line::body));
        let label = match i {
            0 => "Yes, proceed (y)",
            _ if i == end => NO,
            1 => again.filter(|label| visible(label))?,
            _ => return None,
        };
        if !holds(&parts, label) {
            return None;
        }
        form.options[i] = Choice {
            lasting: i > 0 && i < end,
            ..choice(label)
        };
    }
    form.question = question.to_owned();
    form.request = Some(request);
    Some(form)
}

/// The numbered rows without anything around them.
fn list(rows: &[Line], base: usize, cols: usize) -> Option<Form> {
    let list = numbered(rows, base)?;
    let mut form = Form {
        kind: Kind::Permission,
        cursor: one_arrow(&list)?,
        ..Form::default()
    };
    let mut at = 0;
    for (item, below) in &list {
        let mut row = &rows[at];
        for next in *below {
            if next.indent != item.column || torn(row, next.body(), cols - 8) {
                return None;
            }
            row = next;
        }
        if item.checked.is_some() {
            return None;
        }
        form.options
            .push(choice(wrapped(rows, at, item, below, cols)?));
        at += 1 + below.len();
    }
    Some(form)
}

fn plan(rows: &[Line], hints: &[&str], request: &Pending) -> Match {
    let text = request.params["text"]
        .as_str()
        .filter(|text| visible(text))?;
    let request = new(request, Vec::new(), Body::Plan(text.to_owned()))?;
    Some(offered(rows, hints, request))
}

fn offered(rows: &[Line], hints: &[&str], request: Request) -> Option<Form> {
    let [above, rows, []] = split(ended(below(rows, PLAN)?), 0)? else {
        return None;
    };
    if hints != [PLAN_HINTS] || !above.iter().all(Line::blank) {
        return None;
    }
    let known = |details: [&str; 3]| {
        let labels = [
            "Yes, implement this plan",
            "Yes, clear context and implement",
            "No, stay in Plan mode",
        ];
        let known = labels.into_iter().zip(details);
        let options: Vec<_> = known
            .map(|(label, detail)| Choice {
                detail: detail.into(),
                ..choice(label)
            })
            .collect();
        Some((columns(rows, 0, &options)?, options))
    };
    // A narrow window leaves out the second column.
    let (cursor, options) = known([
        "Switch to Default and start coding",
        "Fresh thread with this plan",
        "Continue planning with the model",
    ])
    .or_else(|| known([""; 3]))?;
    Some(Form {
        kind: Kind::Plan,
        question: PLAN.to_owned(),
        cursor,
        options,
        request: Some(request),
        ..Form::default()
    })
}

/// Labels with their details in a second column, if the rows hold exactly
/// these. Returns the row with the arrow.
fn columns(rows: &[Line], base: usize, options: &[Choice]) -> Option<usize> {
    let list = numbered(rows, base)?;
    if list.len() != options.len() {
        return None;
    }
    let shown = |column: usize| {
        list.iter().zip(options).all(|((item, below), option)| {
            let mut labels = vec![];
            let mut details = vec![];
            let first = std::iter::once((item.column, item.label));
            let more = below.iter().map(|line| (line.indent, line.body()));
            for (start, text) in first.chain(more) {
                let (label, detail) = cut(text, column.saturating_sub(start));
                if start != item.column && start != column {
                    return false;
                }
                labels.push(label);
                details.push(detail);
            }
            item.checked.is_none()
                && holds(&labels, &option.label)
                && holds(&details, &option.detail)
        })
    };
    let start = list[0].0.column;
    let end = rows.iter().map(|line| line.end).max()?;
    (start..=end).any(shown).then(|| one_arrow(&list)).flatten()
}

/// Split a row at a column.
fn cut(text: &str, column: usize) -> (&str, &str) {
    let mut width = 0;
    let at = text.char_indices().find(|(_, c)| {
        let here = width >= column;
        width += c.width().unwrap_or(0);
        here
    });
    text.split_at(at.map_or(text.len(), |(at, _)| at))
}

fn question(rows: &[Line], hints: &[&str], request: &Pending) -> Option<Form> {
    let questions = request.params["questions"].as_array()?;
    let count = questions.len();
    let head = rows.iter().rposition(|line| {
        line.indent == 2 && line.body().starts_with("Question ") && line.body().ends_with(')')
    })?;
    let place = rows[head].body().strip_prefix("Question ")?;
    let (number, rest) = place.split_once('/')?;
    let number: usize = number.parse().ok()?;
    let open = rest.strip_prefix(&format!("{count} ("))?;
    let open: usize = open.strip_suffix(" unanswered)")?.parse().ok()?;
    let asked = questions.get(number.checked_sub(1)?)?;
    if open > count || asked["isSecret"] != false {
        return None;
    }
    let text = |value: &Value| {
        let text = value
            .as_str()
            .filter(|text| visible(text) && !text.contains('\t'))?;
        Some(text.to_owned())
    };
    let options = asked["options"].as_array()?;
    let options = options.iter().map(|option| {
        Some(Choice {
            detail: text(&option["description"])?,
            ..choice(text(&option["label"])?)
        })
    });
    let mut options: Vec<_> = options.collect::<Option<_>>()?;
    let other = asked["isOther"] == true;
    if other {
        options.push(Choice {
            detail: "Optionally, add details in notes (tab)".into(),
            ..choice(NONE)
        });
    }
    let [above, list, notes] = split(&rows[head + 1..], 2)?;
    let question = text(&asked["question"])?;
    if options.len() < 2 || !holds(&texts(above)?, &question) {
        return None;
    }
    let cursor = columns(list, 2, &options)?;
    let last = options.len() - 1;
    let mut form = Form {
        cursor,
        own: if other { Own::Extra } else { Own::Never },
        pastes: true,
        ..Form::default()
    };
    let mut notes = notes.iter().filter(|line| !line.blank());
    if let Some(first) = notes.next() {
        // Notes on another option are not part of this form.
        if !other || cursor != last || first.indent != 2 {
            return None;
        }
        let mut text = first.body().strip_prefix("❯ ")?.to_owned();
        for line in notes {
            if line.indent != 4 {
                return None;
            }
            join(&mut text, line.body());
        }
        form.open = true;
        form.typed = text != NOTES;
        if form.typed {
            options[last].label = text;
        }
    }
    if other {
        // The field is already here.
        options[last].detail.clear();
    }
    for hint in hints {
        match *hint {
            "tab to add notes" if !form.open => {}
            "tab or esc to clear notes" if form.open => {}
            "esc to interrupt" => {}
            "enter to submit answer" => form.finish = "Next".into(),
            "enter to submit all" => form.finish = "Submit".into(),
            "←/→ to navigate questions" => form.switches = true,
            _ => return None,
        }
    }
    if form.finish.is_empty() || form.switches && count < 2 {
        return None;
    }
    if count > 1 {
        form.tab = number - 1;
        for question in questions {
            form.tabs.push(Tab {
                label: text(&question["header"])?,
                answered: false,
            });
        }
    } else {
        form.title = text(&asked["header"])?;
    }
    form.question = question;
    form.options = options;
    form.request = Some(new(request, Vec::new(), Body::Question)?);
    Some(form)
}

/// The approval of one call of an MCP tool.
fn tool(rows: &[Line], hints: &[&str], request: &Pending) -> Match {
    let p = &request.params;
    let meta = &p["_meta"];
    if meta["codex_approval_kind"] != "mcp_tool_call"
        || p["requestedSchema"]["properties"]
            .as_object()
            .is_none_or(|fields| !fields.is_empty())
    {
        return None;
    }
    let question = p["message"]
        .as_str()
        .filter(|text| visible(text) && !text.contains('\t'))?;
    let given = match &meta["tool_params"] {
        Value::Null => 0,
        params => params.as_object()?.len(),
    };
    let shown = meta["tool_params_display"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    // The dialog leaves out every further one.
    if given > 3 || shown.len() != given {
        return None;
    }
    let mut lines = Vec::new();
    for field in shown {
        let name = field["name"].as_str()?;
        if field["display_name"] != name || meta["tool_params"][name] != field["value"] {
            return None;
        }
        let value = match &field["value"] {
            Value::String(text) => text.clone(),
            value => literal(value),
        };
        lines.push(format!("{name}: {value}"));
    }
    let body = lines.join("\n");
    // A line break in a value would look like another one.
    if lines.iter().any(|line| line.contains(['\n', '\t'])) || !visible(&body) {
        return None;
    }
    let request = new(request, Vec::new(), Body::Text(body.clone()))?;
    Some(allowed(rows, hints, question, &body, request))
}

fn allowed(
    rows: &[Line],
    hints: &[&str],
    question: &str,
    body: &str,
    request: Request,
) -> Option<Form> {
    // The title also says so once the arrow has moved.
    let fields =
        below(rows, "Field 1/1").or_else(|| below(rows, "Field 1/1 (1 required unanswered)"))?;
    let [above, list, []] = split(fields, 2)? else {
        return None;
    };
    let whole = format!("{question}\n\n{body}");
    if hints != ["enter to submit", "esc to cancel"] || !holds(&texts(above)?, whole.trim_end()) {
        return None;
    }
    let known = [
        ("Allow", "Run the tool and continue"),
        (
            "Allow for this session",
            "Run the tool and remember this choice for this session",
        ),
        (
            "Always allow",
            "Run the tool and remember this choice for future tool calls",
        ),
        ("Cancel", "Cancel this tool call"),
    ];
    let names: Vec<_> = numbered(list, 2)?
        .iter()
        .map(|(item, _)| item.label)
        .collect();
    let options: Vec<_> = known
        .into_iter()
        .filter(|(label, _)| {
            let next = |text: &str| text.is_empty() || text.starts_with("  ");
            names
                .iter()
                .any(|name| name.strip_prefix(label).is_some_and(next))
        })
        .map(|(label, detail)| Choice {
            detail: detail.into(),
            lasting: label.contains("session") || label.starts_with("Always"),
            ..choice(label)
        })
        .collect();
    if options.first()?.label != "Allow" || options.last()?.label != "Cancel" {
        return None;
    }
    Some(Form {
        kind: Kind::Permission,
        question: question.to_owned(),
        cursor: columns(list, 2, &options)?,
        options,
        request: Some(request),
        ..Form::default()
    })
}

/// JSON with the blanks that Codex writes.
fn literal(value: &Value) -> String {
    match value {
        Value::Array(items) => {
            let items: Vec<_> = items.iter().map(literal).collect();
            format!("[{}]", items.join(", "))
        }
        Value::Object(map) => {
            let items = map
                .iter()
                .map(|(key, value)| format!("{}: {}", Value::from(key.as_str()), literal(value)));
            format!("{{{}}}", items.collect::<Vec<_>>().join(", "))
        }
        _ => value.to_string(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::tests::{frame, native, recorded};
    use super::*;
    use serde_json::json;

    pub const RUN: &str = "\
• Working

  Would you like to run the following command?

  Environment: local

  Reason: Write two files?

  $ mkdir -p out && touch out/first.txt
  out/second.txt

› 1. Yes, proceed (y)
  2. Yes, and don't ask again for commands
     that start with `mkdir -p` (p)
  3. No, and tell Codex what to do
     differently (esc)

  Press enter to confirm or esc to cancel
";

    pub const ASK: &str = "\
• Done
  Question 2/2 (2 unanswered)
  Which color should the page use?

  › 1. Light (Recommended)  White paper
    2. Dark                 Black paper with
                            white text
    3. None of the above    Optionally, add
                            details in notes
                            (tab)

  tab to add notes | enter to submit all
  ←/→ to navigate questions | esc to interrupt
";

    const EDITED: &str = "\
• Done
  Would you like to make the following edits?

  Description: Apply proposed file edits
  Destination: /work/app/new.txt
  Destination: /work/app/old.txt

› 1. Yes, proceed (y)
  2. Yes, and don't ask again for these
     files (a)
  3. No, and tell Codex what to do
     differently (esc)

  Press enter to confirm or esc to cancel
";

    fn pending(method: &str, params: Value, changes: Value) -> Pending {
        Pending {
            id: 7.into(),
            method: method.into(),
            params: recorded(params),
            changes: recorded(changes),
            agent: None,
        }
    }

    /// How Codex starts the shell of this system.
    const SHELL: &[&str] = if cfg!(windows) {
        &[
            r"C:\Program Files\PowerShell\7\pwsh.EXE",
            "-NoProfile",
            "-Command",
        ]
    } else {
        &["/bin/bash", "-lc"]
    };

    pub fn run(command: &str) -> Pending {
        let words = SHELL.iter().copied().chain([command]);
        pending(
            "item/commandExecution/requestApproval",
            json!({"environmentId":"local","reason":"Write two files?","cwd":"/work/app",
                "command":shlex::try_join(words).unwrap(),
                "proposedExecpolicyAmendment":["mkdir","-p"]}),
            Value::Null,
        )
    }

    pub fn ask() -> Pending {
        let question = |header: &str| {
            json!({"header":header,"question":"Which color should the page use?",
                "isOther":true,"isSecret":false,"options":[
                    {"label":"Light (Recommended)","description":"White paper"},
                    {"label":"Dark","description":"Black paper with white text"}]})
        };
        pending(
            "item/tool/requestUserInput",
            json!({"questions":[question("Part"), question("Color")]}),
            Value::Null,
        )
    }

    fn show(text: &str, request: Pending) -> Option<Form> {
        parse(&frame(48, text), &[request])
    }

    pub const COMMAND: &str = "mkdir -p out && touch out/first.txt out/second.txt";

    #[test]
    fn a_command_is_shown_with_its_folder_and_reason() {
        let form = show(RUN, run(COMMAND)).unwrap();
        let request = form.request.as_ref().unwrap();
        assert_eq!(request.body, Body::Text(COMMAND.into()));
        assert_eq!(request.folder, native("/work/app"));
        assert_eq!(
            request.about,
            ["Environment: local", "Reason: Write two files?"]
        );
        let lasting: Vec<_> = form.options.iter().map(|option| option.lasting).collect();
        assert_eq!(lasting, [false, true, false]);
        assert_eq!(form.text_row(), None);
    }

    #[test]
    fn a_request_of_a_subagent_names_it() {
        let of = |agent: &str, mut request: Pending| {
            request.agent = Some(agent.into());
            request
        };
        let shown = |text: &str| {
            text.replace("  Environment:", "  Thread: Popper\n\n  Environment:")
                .replace("  Description:", "  Thread: Popper\n\n  Description:")
                .replace("to cancel", "to cancel or o to open thread")
        };
        let add = || {
            let files = json!([{"path":"/work/app/new.txt","diff":"a\n","kind":{"type":"add"}}]);
            pending("item/fileChange/requestApproval", json!({}), files)
        };
        let edited = EDITED.replace("  Destination: /work/app/old.txt\n", "");
        for (text, request) in [(RUN, run(COMMAND)), (edited.as_str(), add())] {
            let form = show(&shown(text), of("Popper", request.clone())).unwrap();
            assert_eq!(form.request.unwrap().about[0], "Thread: Popper");
            // The dialog must name exactly the one that asks.
            for other in [
                request.clone(),
                of("Pop", request.clone()),
                of("", request.clone()),
            ] {
                assert!(show(&shown(text), other).is_none());
            }
            assert!(show(text, of("Popper", request.clone())).is_none());
            let both = [request.clone(), of("Popper", request.clone())];
            assert!(parse(&frame(48, text), &both).is_some());
            let both = [request.clone(), of("", request)];
            assert!(parse(&frame(48, text), &both).is_none());
        }
        assert!(show(ASK, of("Popper", ask())).is_none());
    }

    #[test]
    fn a_command_that_differs_from_the_request_is_no_form() {
        for command in [
            "mkdir -p out && touch out/first.txt",
            "mkdir -p out && touch out/first.txt\tout/second.txt",
            "mkdir -p out && touch out/first.txt out/second.txt; true",
        ] {
            assert!(show(RUN, run(command)).is_none(), "{command:?}");
        }
        for (key, value) in [
            ("reason", json!("Write one file?")),
            ("reason", json!("Write two files?\n")),
            ("cwd", Value::Null),
            // The dialog does not say which shell runs the command.
            (
                "command",
                shlex::try_join(["/work/app/bash", "-lc", COMMAND])
                    .unwrap()
                    .into(),
            ),
            ("environmentId", json!("remote")),
            ("networkApprovalContext", json!({"host":"example.invalid"})),
            ("additionalPermissions", json!({"network":{"enabled":true}})),
            ("proposedExecpolicyAmendment", json!(["mkdir"])),
        ] {
            let mut request = run(COMMAND);
            request.params[key] = value;
            assert!(show(RUN, request).is_none(), "{key}");
        }
        for (old, new) in [
            ("  3. No, and", "  3. Yes, and"),
            ("Press enter", "[… 76 lines] ^a view all\n  Press enter"),
            ("1. Yes, proceed (y)", "1. Yes, always (y)"),
        ] {
            assert!(show(&RUN.replace(old, new), run(COMMAND)).is_none());
        }
        // One that cannot be shown whole could be the one on screen.
        for (key, value) in [
            ("command", json!("/work/app/bash -lc 'mkdir -p out'")),
            ("additionalPermissions", json!({"camera":true})),
        ] {
            let mut twin = run(COMMAND);
            twin.params[key] = value;
            assert!(parse(&frame(48, RUN), &[run(COMMAND), twin.clone()]).is_none());
            assert!(parse(&frame(48, RUN), &[twin, run(COMMAND)]).is_none());
        }
        assert!(parse(&frame(48, RUN), &[run(COMMAND), run("make")]).is_some());
        // Two requests with the same words but another folder.
        let mut other = run(COMMAND);
        other.params["cwd"] = native("/work/other").into();
        assert!(parse(&frame(48, RUN), &[run(COMMAND), other]).is_none());
        assert!(parse(&frame(48, RUN), &[run(COMMAND), run(COMMAND)]).is_some());
    }

    #[test]
    fn only_a_shell_of_the_system_is_left_unnamed() {
        for (shell, windows, known) in [
            ("/bin/bash", false, true),
            ("/bin/bash", true, false),
            ("/work/bash", false, false),
            (
                r"C:\WINDOWS\System32\WindowsPowerShell\v1.0\powershell.exe",
                true,
                true,
            ),
            (r"C:\Program Files\PowerShell\7\pwsh.EXE", true, true),
            (r"C:\Program Files\PowerShell\7\pwsh.exe", false, false),
            (r"C:\Program Files\PowerShell\7\x\pwsh.exe", true, false),
            (r"C:\work\app\pwsh.exe", true, false),
            ("pwsh.exe", true, false),
        ] {
            assert_eq!(usual(shell, windows), known, "{shell} {windows}");
        }
        let words = |words: &[&str]| {
            words
                .iter()
                .map(|word| word.to_string())
                .collect::<Vec<_>>()
        };
        let shown = |list: &[&str]| script_or_words(&words(list));
        for flags in [&["-Command"][..], &["-NoLogo", "-noprofile", "-c"]] {
            let list = [&["pwsh.exe"], flags, &["ls 'a b'"]].concat();
            assert_eq!(shown(&list).as_deref(), Some("ls 'a b'"));
            // The dialog would look the same with a shell from anywhere.
            assert_eq!(script(&words(&list)), None);
            assert_eq!(shown(&[&list[..], &["more"]].concat()), None);
        }
        // Codex shows these as they are.
        let whole = ["pwsh", "-File", "a.ps1"];
        assert_eq!(shown(&whole).as_deref(), Some("pwsh -File a.ps1"));
        assert_eq!(
            shown(&["cmd.exe", "/c", "dir"]).as_deref(),
            Some("cmd.exe /c dir")
        );
    }

    #[test]
    fn a_permission_rule_must_be_complete() {
        let text = RUN.replace(
            "  $ mkdir",
            "  Permission rule: network; write `/work/other`\n\n  $ mkdir",
        );
        let ask = |read: Value, count: usize| {
            let mut request = run(COMMAND);
            request.params["additionalPermissions"] = recorded(json!({"network":{"enabled":true},
                "fileSystem":{"read":read,"write":["/work/other"],"entries":vec![0; count]}}));
            show(&text, request)
        };
        assert!(ask(Value::Null, 1).is_some());
        assert!(ask(json!(["/work"]), 2).is_none());
        assert!(ask(Value::Null, 2).is_none());
        assert!(show(&text, run(COMMAND)).is_none());
    }

    #[test]
    fn edits_show_the_changes_of_every_named_file() {
        let edits = |diff: &str| {
            pending(
                "item/fileChange/requestApproval",
                json!({"reason":null,"grantRoot":null}),
                json!([{"path":"/work/app/old.txt","diff":diff,
                    "kind":{"type":"update","move_path":"/work/app/new.txt"}}]),
            )
        };
        let moved = "@@ -1 +1 @@\n-old\n+new\n\n\nMoved to: /work/app/new.txt";
        let form = show(EDITED, edits(moved)).unwrap();
        let Body::Changes(changes) = form.request.unwrap().body else {
            panic!();
        };
        assert_eq!(changes[0].action, Action::Move(native("/work/app/new.txt")));
        assert_eq!(changes[0].lines, ["@@ -1 +1 @@", "-old", "+new"]);
        assert!(show(EDITED, edits("@@ -1 +1 @@\n-old\n+new\n")).is_none());
        let one = EDITED.replace("  Destination: /work/app/old.txt\n", "");
        assert!(show(&one, edits(moved)).is_none());
        let long = format!(
            "@@ -1 +1 @@\n{}\n\nMoved to: /work/app/new.txt",
            "+a\n".repeat(LINES)
        );
        assert!(show(EDITED, edits(&long)).is_none());
        let mut lost = edits(moved);
        lost.changes = Value::Null;
        for twin in [edits(&long), lost] {
            assert!(parse(&frame(48, EDITED), &[edits(moved), twin.clone()]).is_none());
            assert!(parse(&frame(48, EDITED), &[twin, edits(moved)]).is_none());
        }
    }

    #[test]
    fn a_question_takes_its_words_from_the_request() {
        let form = show(ASK, ask()).unwrap();
        assert_eq!((form.tab, form.tabs.len()), (1, 2));
        assert_eq!(form.finish, "Submit");
        assert!(form.switches && form.text_row() == Some(2));
        assert_eq!(form.options[1].detail, "Black paper with white text");
        let changed = |old: &str, new: &str| show(&ASK.replace(old, new), ask());
        assert!(changed("white text", "red text").is_none());
        assert!(changed("Which color", "Which colour").is_none());
        assert!(changed("2/2", "3/3").is_none());
        let mut secret = ask();
        secret.params["questions"][1]["isSecret"] = true.into();
        assert!(show(ASK, secret).is_none());
    }

    #[test]
    fn notes_belong_to_the_last_option() {
        let notes = |row: usize, text: &str| {
            let text = ASK
                .replace("  › 1.", "    1.")
                .replace(&format!("    {row}."), &format!("  › {row}."))
                .replace(
                    "  tab to add notes | enter to submit all\n  ←/→ to navigate questions | esc",
                    &format!(
                        "  › {text}\n\n  tab or esc to clear notes | enter to submit all\n  esc"
                    ),
                );
            show(&text, ask())
        };
        let open = notes(3, NOTES).unwrap();
        assert!(open.open && !open.typed && !open.switches);
        let typed = notes(3, "a warm grey").unwrap();
        assert!(typed.typed && typed.options[2].label == "a warm grey");
        assert!(notes(2, "a warm grey").is_none());
    }

    #[test]
    fn a_plan_and_a_tool_need_their_request() {
        let text = "\
• Done
  Implement this plan?

› 1. Yes, implement this plan
  2. Yes, clear context and implement
  3. No, stay in Plan mode

  enter select · esc back
";
        let plan = || pending("plan", json!({"text":"# Paint"}), Value::Null);
        let form = show(text, plan()).unwrap();
        assert_eq!(form.kind, Kind::Plan);
        assert!(!form.approves_with_text() && offers_plan(&frame(48, text)));
        assert!(show(&text.replace("clear context", "skip"), plan()).is_none());
        let wide = text
            .replace(
                "this plan\n",
                "this plan          Switch to Default and start coding\n",
            )
            .replace(
                "and implement\n",
                "and implement  Fresh thread with this plan\n",
            )
            .replace(
                "Plan mode\n",
                "Plan mode             Continue planning with the model\n",
            );
        let form = parse(&frame(80, &wide), &[plan()]).unwrap();
        assert_eq!(form.options[1].detail, "Fresh thread with this plan");

        let text = "\
• Done
  Field 1/1
  Allow the box MCP server to run tool \"store\"?

  deep: [1, \"a\"]
  key: color

  › 1. Allow         Run the tool and continue
    2. Always allow  Run the tool and remember
                     this choice for future
                     tool calls
    3. Cancel        Cancel this tool call
  enter to submit | esc to cancel
";
        let tool = |params: Value| {
            let fields = params.as_object().unwrap().iter();
            let shown: Vec<_> = fields
                .map(|(name, value)| json!({"name":name,"display_name":name,"value":value}))
                .collect();
            pending(
                "mcpServer/elicitation/request",
                json!({"message":"Allow the box MCP server to run tool \"store\"?",
                    "requestedSchema":{"type":"object","properties":{}},
                    "_meta":{"codex_approval_kind":"mcp_tool_call","tool_params":params,
                        "tool_params_display":shown}}),
                Value::Null,
            )
        };
        let form = show(text, tool(json!({"deep":[1,"a"],"key":"color"}))).unwrap();
        assert!(form.options[1].lasting && !form.options[2].lasting);
        let moved = text.replace("Field 1/1", "Field 1/1 (1 required unanswered)");
        assert!(show(&moved, tool(json!({"deep":[1,"a"],"key":"color"}))).is_some());
        assert!(show(text, tool(json!({"deep":[1,"a"]}))).is_none());
        let four = json!({"a":1,"b":2,"c":3,"d":4});
        assert!(show(text, tool(four)).is_none());
        let more = tool(json!({"deep":[1,"a"],"key":"color","x":1,"y":2}));
        let known = tool(json!({"deep":[1,"a"],"key":"color"}));
        assert!(parse(&frame(48, text), &[more, known]).is_none());
    }
}
