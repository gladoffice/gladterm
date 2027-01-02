//! Permission prompts of Claude Code. The dialog on screen must show exactly
//! what the transcript says about one pending call.
use super::{
    Action, Body, Change, Choice, Form, Item, Kind, Line, Own, Request, choice,
    exact::{hidden, holds, torn, visible, visible_command},
    join, last_row, numbered, one_arrow, same_text, wrapped,
};
use crate::wire::Frame;
use serde_json::Value;
use std::path::{Component, Path, PathBuf};

const PROCEED: &str = "Do you want to proceed?";
/// What stands behind `No` while its field for text is open and empty. The
/// second one belongs to the tools of MCP servers.
pub const DIFFERENTLY: [&str; 2] = [
    "and tell Claude what to do differently",
    "tell Claude what to do differently",
];

const CUT: &str = "(ctrl+o to expand description)";
/// Stands between the title and the name of the agent that asks.
const AGENT: &str = " · from the ";
const REPORT: &str = "ctrl+x r to report unwanted prompt";

/// A tool call without a result.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub id: String,
    pub name: String,
    pub input: Value,
    pub folder: String,
}

/// The records can hold a request that equals the shown one. As long as both
/// have a place, the shown one keeps its call.
pub fn parse(f: &Frame, calls: &[Call], shown: Option<&Form>) -> Option<Form> {
    if f.exit.is_some() || f.offset != 0 || calls.is_empty() {
        return None;
    }
    let lines: Vec<_> = f.lines.iter().map(|runs| Line::new(runs)).collect();
    let last = last_row(f)?;
    let top = lines[..last]
        .iter()
        .rposition(|line| rule(line, '─', f.cols))?;
    let footer = Footer::read(&lines[last])?;
    let rows = trim(&lines[top + 1..last]);
    if !lines[last - 1].blank() {
        return None;
    }
    let first = |line: &Line| Item::read(line, 1).is_some_and(|item| item.number == 1);
    let start = rows.iter().rposition(first)?;
    let mut form = options(&rows[start..], &footer, f.cols)?;
    let above = trim(&rows[..start]);
    let asks = |line: &Line| line.indent == 1 && !line.body().starts_with('│');
    let at = above.iter().rposition(|line| !asks(line))? + 1;
    for line in &above[at..] {
        join(&mut form.question, line.body());
    }
    let dialog = Dialog::read(&above[..at], f.cols)?;
    form.title = dialog.title.to_owned();
    form.place = dialog.place;
    // Agents can ask for the same in different folders, and a call that ended
    // early can stay open. The dialog does not tell them apart. Only the place
    // tells equal ones from each other.
    let shown = shown.filter(|old| old.same_place(&form));
    let shown = shown.and_then(|old| Some(&old.request.as_ref()?.id));
    let mut first_call: Option<&Call> = None;
    for call in calls.iter().rev() {
        let Some(request) = dialog.request(call, &form.question) else {
            // This one could look the same and ask for more.
            if dialog.request(&bare(call), &form.question).is_some() {
                return None;
            }
            continue;
        };
        if let (Some(first), Some(other)) = (&form.request, first_call) {
            // Two file changes can differ only inside a gap.
            if (&request.about, &request.body, &call.folder)
                != (&first.about, &first.body, &other.folder)
                || matches!(request.body, Body::Changes(_)) && call.input != other.input
                || form.place.is_none() && request.id != first.id
            {
                return None;
            }
            if Some(&request.id) == shown {
                form.request = Some(request);
            }
        } else {
            first_call = Some(call);
            form.request = Some(request);
        }
    }
    // The shown change can belong to a call that matches nothing here, such as
    // an edit whose middle is hidden in a gap or a path with "..". If that call
    // changes another file of the same name, the dialog could be about it.
    let chosen = first_call?;
    if matches!(chosen.name.as_str(), "Edit" | "Write") {
        let file = target(chosen)?;
        for call in calls.iter().filter(|call| call.name == chosen.name) {
            let other = target(call)?;
            if other != file && dialog.may_show(call, &other) {
                return None;
            }
        }
    }
    // A server chooses the title and the description of its tools.
    let request = form.request.as_ref()?;
    let labels = form.options.iter().map(|option| &option.label);
    let shown = labels.chain(&request.about).chain(&request.notes);
    if !shown.chain([&form.title]).all(|text| visible(text)) {
        return None;
    }
    // Only this dialog says from the start that No goes on with a message.
    let fetches = dialog.tool() == "Fetch";
    (fetches == footer.confirms && fetches == (form.own == Own::Never)).then_some(form)
}

/// A call with only what a dialog can show: neither hidden characters nor
/// arguments that it does not mention.
fn bare(call: &Call) -> Call {
    let known: &[&str] = match call.name.as_str() {
        "Bash" => &["command", "description"],
        "Write" => &["file_path", "content"],
        "Edit" => &["file_path", "old_string", "new_string", "replace_all"],
        "NotebookEdit" => &["notebook_path", "cell_id", "new_source"],
        "Read" => &["file_path", "offset", "limit"],
        "WebFetch" => &["url", "prompt"],
        _ => &[],
    };
    let mut call = call.clone();
    if let Some(input) = call.input.as_object_mut()
        && !known.is_empty()
    {
        input.retain(|key, _| known.contains(&key.as_str()));
    }
    let tabs = known.is_empty() || call.name == "WebFetch";
    call.input = seen(&call.input, tabs);
    call
}

fn seen(value: &Value, tabs: bool) -> Value {
    let text = |text: &str| {
        let text = text.replace(hidden, "");
        let lines: Vec<_> = text.split('\n').map(str::trim_end).collect();
        let text = lines.join("\n");
        if tabs { expand(&text) } else { text }
    };
    match value {
        Value::String(value) => text(value).into(),
        Value::Array(items) => items.iter().map(|item| seen(item, tabs)).collect(),
        Value::Object(map) => map
            .iter()
            .map(|(key, value)| (text(key), seen(value, tabs)))
            .collect(),
        _ => value.clone(),
    }
}

fn rule(line: &Line, mark: char, cols: usize) -> bool {
    line.end + 1 >= cols && line.text.chars().all(|c| c == mark)
}

fn trim<'a, 'b>(mut rows: &'a [Line<'b>]) -> &'a [Line<'b>] {
    while let [first, rest @ ..] = rows
        && first.blank()
    {
        rows = rest;
    }
    while let [rest @ .., last] = rows
        && last.blank()
    {
        rows = rest;
    }
    rows
}

#[derive(Default)]
struct Footer {
    amends: bool,
    confirms: bool,
}

impl Footer {
    /// Other hints say that the dialog leaves something out.
    fn read(line: &Line) -> Option<Self> {
        let mut footer = Self::default();
        let hints: Vec<_> = line.body().split(" · ").collect();
        let (last, hints) = hints.split_last()?;
        for (i, hint) in hints.iter().enumerate() {
            match *hint {
                hint if hints[..i].contains(&hint) => return None,
                "tab to amend" => footer.amends = true,
                "enter to confirm" => footer.confirms = true,
                REPORT | "ctrl+x ctrl+k twice to stop background agents" => {}
                _ => return None,
            }
        }
        (*last == "esc to cancel" && line.indent == 1).then_some(footer)
    }
}

fn options(rows: &[Line], footer: &Footer, cols: usize) -> Option<Form> {
    let list = numbered(rows, 1)?;
    let cursor = one_arrow(&list)?;
    let end = list.len() - 1;
    let mut form = Form {
        kind: Kind::Permission,
        cursor,
        ..Form::default()
    };
    let mut at = 0;
    for (i, (item, below)) in list.iter().enumerate() {
        // Text of the user stands behind the word No.
        let shifted = i == end && item.label.starts_with("No, ");
        let fits = |line: &Line| {
            line.indent == item.column || shifted && line.indent == item.column + "No, ".len()
        };
        if item.checked.is_some() || !below.iter().all(fits) {
            return None;
        }
        let mut row = &rows[at];
        for next in below.iter().filter(|_| i < end) {
            if torn(row, next.body(), cols.saturating_sub(item.column + 8)) {
                return None;
            }
            row = next;
        }
        let label = wrapped(rows, at, item, below, cols)?;
        let known = match i {
            0 => label == "Yes",
            _ if i == end => label == "No" || label.starts_with("No, "),
            _ => label.starts_with("Yes, "),
        };
        if !known {
            return None;
        }
        form.options.push(Choice {
            lasting: i > 0 && i < end,
            ..choice(label)
        });
        at += 1 + below.len();
    }
    if footer.confirms {
        let last = &form.options[end].label;
        return (last.strip_prefix("No, ") == Some(DIFFERENTLY[0])).then_some(form);
    }
    form.own = Own::Extra;
    let last = &mut form.options[end].label;
    if let Some(text) = last.strip_prefix("No, ") {
        form.open = true;
        form.typed = !DIFFERENTLY.contains(&text);
        *last = if form.typed { text } else { "No" }.to_owned();
        if cursor != end {
            return None;
        }
    }
    let amends = !form.open && (cursor == 0 || cursor == end);
    (footer.amends == amends).then_some(form)
}

/// Split what Claude adds at the right edge from the title: how to report the
/// prompt, and which of the waiting requests this is. Nothing else can be there.
fn heading<'a>(line: &'a Line, cols: usize) -> Option<(&'a str, Option<(usize, usize)>)> {
    let Some((title, right)) = line.body().split_once("  ") else {
        // A narrow window leaves out the hint first and then the place of the
        // request of an agent. Without room for both digits the place is unknown.
        let room = line.end + "  10 of 12".len() < cols;
        let known = room || !line.body().contains(AGENT);
        return known.then_some((line.body(), None));
    };
    let right = right.trim_start();
    let number = |text: &str| {
        let digits = !text.starts_with('0') && text.bytes().all(|c| c.is_ascii_digit());
        digits.then(|| text.parse().ok()).flatten()
    };
    let place = |text: &str| {
        let (at, count) = text.split_once(" of ")?;
        Some((number(at)?, number(count)?)).filter(|(at, count)| at <= count)
    };
    // A narrow window shortens the hint or leaves it out.
    let hint = |text| text == REPORT || text == "ctrl+x r to report";
    let (known, count) = match right.split_once(" · ") {
        Some((left, count)) => (hint(left), Some(count)),
        None if hint(right) => (true, None),
        None => (true, Some(right)),
    };
    let place = count.and_then(place);
    (known && place.is_some() == count.is_some() && line.end + 1 == cols).then_some((title, place))
}

struct Dialog<'a> {
    title: &'a str,
    place: Option<(usize, usize)>,
    about: Vec<&'a str>,
    body: Vec<&'a str>,
    /// The same rows with their columns.
    lines: &'a [Line<'a>],
    notes: Vec<String>,
}

/// The text of rows that have a bar on their left when there are several.
fn texts<'a>(rows: &'a [Line]) -> Option<Vec<&'a str>> {
    let bar = rows.first().is_some_and(|line| line.text.starts_with(" │"));
    let rows = rows.iter().map(|line| {
        if line.blank() && !bar {
            return Some("");
        }
        let rest = line.text.strip_prefix(' ')?;
        if !bar {
            return Some(rest);
        }
        let rest = rest.strip_prefix('│')?;
        Some(rest.strip_prefix(' ').unwrap_or(rest))
    });
    rows.collect()
}

impl<'a> Dialog<'a> {
    fn read(rows: &'a [Line<'a>], cols: usize) -> Option<Self> {
        let (title, rest) = rows.split_first()?;
        if title.indent != 1 {
            return None;
        }
        let cut = |line: &Line| rule(line, '╌', cols);
        let gap = rest.iter().position(|line| line.blank() || cut(line));
        let about = &rest[..gap.unwrap_or(rest.len())];
        let rest = trim(&rest[about.len()..]);
        let (lines, notes) = match (rest.iter().position(cut), rest.iter().rposition(cut)) {
            (Some(0), Some(end)) if end > 0 => (&rest[1..end], &rest[end + 1..]),
            (None, None) => (&rest[..0], rest),
            _ => return None,
        };
        let (title, place) = heading(title, cols)?;
        if rest.iter().any(|line| line.body() == CUT) {
            return None;
        }
        let changes = [
            "Create file",
            "Edit file",
            "Overwrite file",
            "Edit notebook",
        ];
        // The rows of a change have numbers instead. A remark can say that some
        // of its places are missing.
        let numbers = changes.iter().any(|name| title.starts_with(name));
        if numbers && !notes.iter().all(Line::blank) {
            return None;
        }
        Some(Self {
            title,
            place,
            about: texts(about)?,
            body: if numbers { Vec::new() } else { texts(lines)? },
            lines,
            notes: notes
                .split(Line::blank)
                .filter(|rows| !rows.is_empty())
                .map(|rows| {
                    let mut text = String::new();
                    for line in rows {
                        let row = line.body().trim_start_matches('│').trim_start();
                        join(&mut text, row);
                    }
                    text
                })
                .collect(),
        })
    }

    /// The title without the agent that asks.
    fn tool(&self) -> &str {
        let end = self.title.find(AGENT);
        &self.title[..end.unwrap_or(self.title.len())]
    }

    fn request(&self, call: &Call, question: &str) -> Option<Request> {
        let input = call.input.as_object()?;
        let text = |key: &str| call.input[key].as_str();
        let only = |keys: &[&str]| input.keys().all(|key| keys.contains(&key.as_str()));
        let about = || {
            let mut text = String::new();
            self.about.iter().for_each(|row| join(&mut text, row));
            text
        };
        let mut lines = Vec::new();
        let mut asks = PROCEED.to_owned();
        let body = match (self.tool(), call.name.as_str()) {
            ("Bash command", "Bash") => {
                let known = ["command", "description", "timeout", "run_in_background"];
                let command = text("command").filter(|text| visible_command(text))?;
                let command = expand(command);
                let named = text("description").unwrap_or("Run shell command");
                if !only(&known) || !holds(&self.body, &command) || !holds(&self.about, named) {
                    return None;
                }
                lines.push(about());
                Body::Text(command)
            }
            (title @ ("Create file" | "Overwrite file"), "Write") => {
                let path = self.names(text("file_path")?, &call.folder)?;
                let content = plain(text("content")?)?;
                if !only(&["file_path", "content"]) {
                    return None;
                }
                let verb = title.split(' ').next()?.to_lowercase();
                asks = format!("Do you want to {verb} {}?", file_name(path)?);
                let overwrite = title == "Overwrite file";
                let rows = changed(self.lines, overwrite, &[&content])?;
                if overwrite {
                    change(path, Action::Edit, rows, Some(&content))?
                } else {
                    complete(path, Action::Add, rows, &content)?
                }
            }
            ("Edit file", "Edit") => {
                let path = self.names(text("file_path")?, &call.folder)?;
                let (old, new) = (plain(text("old_string")?)?, plain(text("new_string")?)?);
                if !only(&["file_path", "old_string", "new_string", "replace_all"]) {
                    return None;
                }
                asks = format!("Do you want to make this edit to {}?", file_name(path)?);
                let rows = changed(self.lines, true, &[&old, &new])?;
                if old.is_empty() || old == new {
                    return None;
                }
                let mut places = 0;
                for part in &rows {
                    let before = part.side('+');
                    let after = part.side('-');
                    let count = before.matches(&old).count();
                    if count == 0 || before == after || before.replace(&old, &new) != after {
                        return None;
                    }
                    places += count;
                }
                if places != 1 && call.input["replace_all"] != true {
                    return None;
                }
                change(path, Action::Edit, rows, None)?
            }
            ("Edit notebook", "NotebookEdit") => {
                let (path, cell) = (text("notebook_path")?, text("cell_id")?);
                let known = [
                    "notebook_path",
                    "cell_id",
                    "cell_type",
                    "new_source",
                    "edit_mode",
                ];
                let named = format!("{path}\nReplace cell contents for cell {cell}");
                let mode = text("edit_mode").unwrap_or("replace");
                if !only(&known)
                    || mode != "replace"
                    || call.input["cell_type"].is_string()
                    || !visible(&named)
                    || !holds(&self.about, &named)
                {
                    return None;
                }
                asks = format!("Do you want to make this edit to {}?", file_name(path)?);
                lines.push(format!("Replace cell contents for cell {cell}"));
                let source = plain(text("new_source")?)?;
                let rows = changed(self.lines, true, &[&source])?;
                complete(path, Action::Edit, rows, &source)?
            }
            ("Read file", "Read") if self.about.is_empty() => {
                let path = text("file_path").filter(|path| visible(path))?;
                let range = match (call.input.get("offset"), call.input.get("limit")) {
                    (None, None) => String::new(),
                    (Some(from), Some(count)) => {
                        let (from, count) = (from.as_u64()?, count.as_u64()?);
                        format!(
                            " · lines {from}-{}",
                            from.checked_add(count)?.checked_sub(1)?
                        )
                    }
                    _ => return None,
                };
                let text = format!("Read({path}{range})");
                if !only(&["file_path", "offset", "limit"]) || !holds(&self.body, &text) {
                    return None;
                }
                Body::Text(text)
            }
            ("Fetch", "WebFetch") => {
                let (url, prompt) = (text("url")?, text("prompt")?);
                let body = format!("url: {url}\nprompt: {prompt}");
                let from = format!("Claude wants to fetch content from {}", host(url)?);
                if !only(&["url", "prompt"])
                    || !visible(&body)
                    || body.contains('\t')
                    || !holds(&self.body, &body)
                    || !holds(&self.about, &from)
                {
                    return None;
                }
                asks = "Do you want to allow Claude to fetch this content?".into();
                lines.push(from);
                Body::Text(body)
            }
            ("Tool use", name) => {
                let (server, _) = name.strip_prefix("mcp__")?.split_once("__")?;
                let shown = about();
                let (host, _) = shown.strip_suffix(" Tool: (MCP)")?.split_once(" — ")?;
                let letters = |text: &str| -> String {
                    text.chars()
                        .filter(|c| c.is_alphanumeric())
                        .flat_map(char::to_lowercase)
                        .collect()
                };
                if letters(host) != letters(server) {
                    return None;
                }
                // A server can give its tool any title, so name the tool too.
                lines.extend([shown.clone(), name.to_owned()]);
                Body::Text(arguments(&self.body, input)?)
            }
            _ => return None,
        };
        same_text(question, &asks).then(|| Request {
            id: call.id.clone(),
            about: lines,
            folder: String::new(),
            body,
            notes: self.notes.clone(),
        })
    }

    /// Whether the name on the screen could stand for the file of this call.
    fn may_show(&self, call: &Call, file: &Path) -> bool {
        let shows = |path: &str| holds(&self.about, &path.replace(hidden, ""));
        let paths = [call.input["file_path"].as_str(), file.to_str()];
        // Without its folder, nobody knows how the dialog shortens the path.
        !Path::new(&call.folder).is_absolute()
            || paths.into_iter().flatten().any(|path| {
                shows(path) || relative(path, &call.folder).is_some_and(|short| shows(&short))
            })
    }

    /// The path, if the dialog names this file from the folder of the session.
    fn names<'p>(&self, path: &'p str, folder: &str) -> Option<&'p str> {
        let known = visible(path)
            && (holds(&self.about, path)
                || relative(path, folder).is_some_and(|short| holds(&self.about, &short)));
        known.then_some(path)
    }
}

fn file_name(path: &str) -> Option<&str> {
    Path::new(path).file_name()?.to_str()
}

/// The whole path of the file that a call changes, without "." and "..". A
/// path from an unknown folder names no certain file.
fn target(call: &Call) -> Option<PathBuf> {
    let path = Path::new(&call.folder).join(call.input["file_path"].as_str()?);
    let mut whole = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                whole.pop();
            }
            part => whole.push(part),
        }
    }
    whole.is_absolute().then_some(whole)
}

fn relative(path: &str, folder: &str) -> Option<String> {
    let (path, folder) = (Path::new(path), Path::new(folder));
    let known = |path: &Path| {
        path.is_absolute() && !path.components().any(|c| matches!(c, Component::ParentDir))
    };
    if !known(path) || !known(folder) {
        return None;
    }
    let shared = path
        .components()
        .zip(folder.components())
        .take_while(|(a, b)| a == b)
        .count();
    let up = folder
        .components()
        .skip(shared)
        .map(|_| Component::ParentDir);
    let short: PathBuf = up.chain(path.components().skip(shared)).collect();
    short.to_str().map(str::to_owned)
}

/// The host in an address without a user name, which could look like one.
fn host(url: &str) -> Option<&str> {
    let (_, rest) = url.split_once("://")?;
    let host = rest.split(['/', '?', '#', '\\']).next()?;
    let host = host.rsplit_once(':').map_or(host, |(host, _)| host);
    (!host.is_empty() && !host.contains('@')).then_some(host)
}

/// Commands keep the tab stops of a terminal.
fn expand(text: &str) -> String {
    let mut out = String::new();
    let mut column = 0;
    for c in text.chars() {
        match c {
            '\t' => {
                let next = column / 8 * 8 + 8;
                out.extend(std::iter::repeat_n(' ', next - column));
                column = next;
            }
            _ => {
                out.push(c);
                column = if c == '\n' {
                    0
                } else {
                    column + unicode_width::UnicodeWidthChar::width(c).unwrap_or(0)
                };
            }
        }
    }
    out
}

/// The text of a file as a change shows it.
fn plain(text: &str) -> Option<String> {
    if !visible(text) {
        return None;
    }
    let mut out = String::new();
    for line in text.replace('\t', "  ").split_inclusive('\n') {
        match line.strip_suffix('\n') {
            Some(line) => {
                out.push_str(line.trim_end());
                out.push('\n');
            }
            None => out.push_str(line),
        }
    }
    Some(out)
}

struct Part {
    // First line in the new file, even if the part starts with removals.
    start: usize,
    lines: Vec<(usize, char, String)>,
}

impl Part {
    fn side(&self, without: char) -> String {
        self.lines
            .iter()
            .filter(|(_, sign, _)| *sign != without)
            .map(|(_, _, text)| text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn changed(rows: &[Line], signs: bool, texts: &[&str]) -> Option<Vec<Part>> {
    let known: Vec<_> = texts.iter().flat_map(|text| text.lines()).collect();
    let mut parts = Vec::new();
    let (mut old, mut new) = (1usize, 1usize);
    for rows in rows.split(|row| signs && row.text == " ...") {
        let lines = numbered_lines(rows, signs, &known)?;
        // Only removals carry old numbers. Skipped context advances both
        // counters equally. A separator must skip at least one line.
        let position = |sign: char, old, new| if sign == '-' { old } else { new };
        let (number, sign, _) = lines.first()?;
        let skip = number.checked_sub(position(*sign, old, new))?;
        if skip == 0 && !parts.is_empty() {
            return None;
        }
        old = old.checked_add(skip)?;
        new = new.checked_add(skip)?;
        let start = new;
        for (number, sign, _) in &lines {
            if *number != position(*sign, old, new) {
                return None;
            }
            if *sign != '+' {
                old = old.checked_add(1)?;
            }
            if *sign != '-' {
                new = new.checked_add(1)?;
            }
        }
        if signs && !lines.iter().any(|(_, sign, _)| *sign != ' ') {
            return None;
        }
        parts.push(Part { start, lines });
    }
    Some(parts)
}

// Each part has its own number column. A blank at a wrap can be missing
// on screen, but not in the recorded text.
fn numbered_lines(
    rows: &[Line],
    signs: bool,
    known: &[&str],
) -> Option<Vec<(usize, char, String)>> {
    let first = rows.first()?;
    let digits = first.body().bytes().take_while(u8::is_ascii_digit).count();
    // All numbers end in this column, and a blank follows.
    let width = first.indent + digits + 1;
    let mut lines: Vec<(usize, char, Vec<&str>)> = Vec::new();
    for row in rows {
        let (number, rest) = row.text.split_at_checked(width).unwrap_or((&row.text, ""));
        let (sign, rest) = match rest.chars().next() {
            _ if !signs => ('+', rest),
            None => (' ', rest),
            Some(sign @ (' ' | '+' | '-')) => (sign, &rest[1..]),
            Some(_) => return None,
        };
        if number.len() == width && !number.ends_with(' ') {
            return None;
        }
        let number = number.trim();
        if number.is_empty() {
            let (_, last, line) = lines.last_mut()?;
            if *last != sign {
                return None;
            }
            line.push(rest);
        } else if number.bytes().all(|c| c.is_ascii_digit()) {
            lines.push((number.parse().ok()?, sign, vec![rest]));
        } else {
            return None;
        }
    }
    let whole = |rows: Vec<&str>| match known.iter().find(|line| holds(&rows, line)) {
        Some(line) if rows.len() > 1 => (*line).to_owned(),
        _ => rows.concat(),
    };
    Some(
        lines
            .into_iter()
            .map(|(n, sign, rows)| (n, sign, whole(rows)))
            .collect(),
    )
}

// New files and notebook cells must be shown in full.
fn complete(path: &str, action: Action, parts: Vec<Part>, content: &str) -> Option<Body> {
    let [part] = parts.as_slice() else {
        return None;
    };
    if part.start != 1
        || !part
            .lines
            .iter()
            .filter(|(_, sign, _)| *sign != '-')
            .map(|(_, _, text)| text.as_str())
            .eq(content.lines())
    {
        return None;
    }
    change(path, action, parts, None)
}

fn change(path: &str, action: Action, parts: Vec<Part>, overwrite: Option<&str>) -> Option<Body> {
    // Claude leaves out the ends without a marker. Only Write tells us
    // how many lines the new file has.
    let (leading, trailing) = if let Some(content) = overwrite {
        let expected: Vec<_> = content.lines().collect();
        let mut end = 0;
        for part in &parts {
            end = part.start - 1;
            for (number, sign, text) in &part.lines {
                if *sign != '-' {
                    if expected.get(number - 1) != Some(&text.as_str()) {
                        return None;
                    }
                    end = *number;
                }
            }
        }
        (parts.first()?.start > 1, end < expected.len())
    } else {
        (false, false)
    };

    // Keep locations so a later screen with a different gap cannot compare equal.
    let count = parts.len();
    let numbered = leading || trailing || count > 1;
    let mut lines = Vec::new();
    for (i, part) in parts.into_iter().enumerate() {
        let before = leading || i > 0;
        let after = trailing || i + 1 < count;
        // A cut screen can look like a gap. Claude keeps three unchanged
        // lines on each visible side, regardless of wrapping.
        if before && part.lines.iter().take_while(|line| line.1 == ' ').count() < 3
            || after
                && part
                    .lines
                    .iter()
                    .rev()
                    .take_while(|line| line.1 == ' ')
                    .count()
                    < 3
        {
            return None;
        }
        if before {
            lines.push(" ...".to_owned());
        }
        lines.extend(part.lines.into_iter().map(|(number, sign, text)| {
            if numbered {
                format!("{sign}{number} {text}")
            } else {
                format!("{sign}{text}")
            }
        }));
    }
    if trailing {
        lines.push(" ...".to_owned());
    }
    Some(Body::Changes(vec![Change {
        path: path.to_owned(),
        action,
        lines,
    }]))
}

/// The arguments of an MCP tool, if each one is on screen as a whole.
fn arguments(rows: &[&str], input: &serde_json::Map<String, Value>) -> Option<String> {
    let mut seen = Vec::new();
    let mut out = String::new();
    let mut at = 0;
    while let Some(row) = rows.get(at) {
        let (key, value) = row.split_once(':')?;
        let found = input.get(key).filter(|_| !seen.contains(&key))?;
        seen.push(key);
        at += 1;
        if !out.is_empty() {
            out.push('\n');
        }
        let Some(value) = value.strip_prefix(' ') else {
            // A long text has rows of its own.
            let bar = |row: &&&str| row.starts_with("  │");
            let block: Vec<_> = rows[at..].iter().take_while(bar).collect();
            at += block.len();
            let text = found.as_str().filter(|text| !text.contains('\t'))?;
            let block: Vec<_> = block
                .into_iter()
                .map(|row| {
                    let rest = &row["  │".len()..];
                    rest.strip_prefix(' ').unwrap_or(rest)
                })
                .collect();
            if !value.is_empty() || !visible(text) || !holds(&block, text) {
                return None;
            }
            out.push_str(key);
            out.push(':');
            for line in text.lines() {
                out.push_str("\n    ");
                out.push_str(line);
            }
            continue;
        };
        if value != literal(found) || !visible(row) {
            return None;
        }
        out.push_str(row);
    }
    (seen.len() == input.len()).then_some(out)
}

/// A value as Claude Code writes it.
fn literal(value: &Value) -> String {
    let list = |parts: Vec<String>| parts.join(", ");
    match value {
        Value::Array(items) => format!("[{}]", list(items.iter().map(literal).collect())),
        Value::Object(map) if !map.is_empty() => {
            let parts = map.iter().map(|(k, v)| format!("{k}: {}", literal(v)));
            format!("{{ {} }}", list(parts.collect()))
        }
        _ => value.to_string(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::tests::{frame, native, recorded};
    use super::*;
    use serde_json::json;
    use unicode_width::UnicodeWidthStr;

    pub const BASH: &str = "\
● I will create it.
[RULE]
 Bash command
 Create a file

[CUT]
 touch new.txt && echo done
[CUT]

 This command changes folder, so what it may
 change can't be checked before it runs

 Do you want to proceed?
 ❯ 1. Yes
   2. Yes, and don't ask again for touch *
      commands in /work/app
   3. No

 tab to amend · esc to cancel
";

    const EDIT: &str = "\
[RULE]
 Edit file
 src/page.py

[CUT]
  9  def add(a, b):
 10 -    return a + b
 10 +    # A comment that needs more than one row
    + of this window
 11 +    return b
 12
[CUT]

 Do you want to make this edit to page.py?
 ❯ 1. Yes
   2. No

 tab to amend · esc to cancel
";

    fn call(name: &str, input: Value) -> Call {
        Call {
            id: "call".into(),
            name: name.into(),
            input: recorded(input),
            folder: native("/work/app"),
        }
    }

    pub fn bash(command: &str) -> Call {
        call(
            "Bash",
            json!({"command":command,"description":"Create a file"}),
        )
    }

    fn look(f: &Frame, calls: &[Call]) -> Option<Form> {
        parse(f, calls, None)
    }

    fn show(text: &str, call: Call) -> Option<Form> {
        look(&frame(48, text), &[call])
    }

    fn edit() -> Call {
        call(
            "Edit",
            json!({"file_path":"/work/app/src/page.py","old_string":"return a + b",
                "new_string":"# A comment that needs more than one row of this window\n    return b"}),
        )
    }

    #[test]
    fn a_command_is_shown_with_its_notes_and_lasting_choices() {
        let form = show(BASH, bash("touch new.txt && echo done")).unwrap();
        let request = form.request.as_ref().unwrap();
        assert_eq!(form.kind, Kind::Permission);
        assert_eq!(form.title, "Bash command");
        assert_eq!(form.question, PROCEED);
        assert_eq!(request.about, ["Create a file"]);
        assert_eq!(
            request.body,
            Body::Text("touch new.txt && echo done".into())
        );
        assert_eq!(request.notes.len(), 1);
        let lasting: Vec<_> = form.options.iter().map(|option| option.lasting).collect();
        assert_eq!(lasting, [false, true, false]);
        assert_eq!(form.text_row(), Some(2));
    }

    #[test]
    fn the_name_of_the_conversation_can_stand_below() {
        let named = format!("{BASH}{} Short ─\n", "─".repeat(40));
        let form = show(BASH, bash("touch new.txt && echo done"));
        assert!(form.is_some());
        assert_eq!(show(&named, bash("touch new.txt && echo done")), form);
    }

    /// A window with 110 columns.
    fn wide(text: &str, calls: &[Call]) -> Option<Form> {
        let text = text.replace("touch *\n      commands", "touch * commands");
        look(&frame(110, &text), calls)
    }

    fn title(left: &str, right: &str) -> String {
        if right.is_empty() {
            return BASH.replace("Bash command", left);
        }
        let gap = 108 - left.width() - right.width();
        let row = format!("{left}{}{right}", " ".repeat(gap));
        BASH.replace("Bash command", &row)
    }

    fn headed(left: &str, right: &str) -> Option<Form> {
        let call = bash("touch new.txt && echo done");
        wide(&title(left, right), &[call])
    }

    #[test]
    fn the_place_among_the_waiting_requests_is_not_part_of_the_title() {
        let agent = "Bash command · from the general-purpose agent";
        let short = "ctrl+x r to report";
        for left in ["Bash command", agent] {
            let alone = headed(left, REPORT).unwrap();
            assert_eq!((alone.title.as_str(), alone.place), (left, None));
            for (right, place) in [
                (format!("{REPORT} · 1 of 2"), (1, 2)),
                (format!("{short} · 2 of 3"), (2, 3)),
                ("5 of 16".into(), (5, 16)),
            ] {
                let form = headed(left, &right).unwrap();
                assert_eq!((form.title.as_str(), form.place), (left, Some(place)));
            }
            // More requests can wait behind this one. The next one is another.
            let first = headed(left, "1 of 2").unwrap();
            assert!(alone.same_page(&first));
            assert!(first.same_page(&headed(left, "1 of 3").unwrap()));
            assert!(!first.same_page(&headed(left, "2 of 2").unwrap()));
            // None of them leaves before this one, so another one is alone now.
            assert!(!first.same_page(&alone));
        }
        // The title of an agent hides the place where it has no room.
        for (left, cols, known) in [
            ("Bash command", 50, true),
            (agent, 50, false),
            (agent, 56, false),
            (agent, 57, true),
            (agent, 110, true),
        ] {
            let text = title(left, "").replace("touch *\n      commands", "touch *");
            let form = look(&frame(cols, &text), &[bash("touch new.txt && echo done")]);
            assert_eq!(form.map(|form| form.place), known.then_some(None), "{cols}");
        }
        for right in [
            "Later",
            "1 of",
            "of 2",
            "1 of 2 of 3",
            "1 of 2  more",
            "1 of 2 · more",
            "more · 1 of 2",
            "ctrl+x r to report wanted prompt",
            "ctrl+x r to report unwanted prompt · more · 1 of 2",
            "3 of 2",
            "0 of 2",
            "01 of 2",
            "+1 of 2",
            "1 of 2 ",
            "1 of many",
            "ctrl+x x to report · 1 of 2",
            "ctrl+x r to report ·",
        ] {
            for left in ["Bash command", agent] {
                assert!(headed(left, right).is_none(), "{left}, {right}");
            }
        }
        assert!(headed("Bash command  1 of 2  more", "").is_none());
        // Only the right edge has it. An agent can have such a name.
        let named = "Bash command · from the 1 of 2";
        assert_eq!(headed(named, "1 of 3").unwrap().title, named);
        let form = headed(named, REPORT).unwrap();
        assert_eq!((form.title.as_str(), form.place), (named, None));
    }

    #[test]
    fn the_footer_can_say_how_to_report_a_prompt() {
        let ask = |footer: &str| {
            let text = BASH.replace("tab to amend · ", footer);
            wide(&text, &[bash("touch new.txt && echo done")])
        };
        let form = ask(&format!("tab to amend · {REPORT} · ")).unwrap();
        assert_eq!(form, ask("tab to amend · ").unwrap());
        assert!(ask(&format!("{REPORT} · tab to amend · ")).is_some());
        for footer in [
            "tab to amend · ctrl+x r to report wanted prompt · ",
            "tab to amend · ctrl+x r to re… · ",
            &format!("tab to amend · {REPORT} · x to explain · "),
            &format!("tab to amend · {REPORT}"),
            &format!("tab to amend · {REPORT} · {REPORT} · "),
            "tab to amend · tab to amend · ",
            "tab to amend · esc to cancel · ",
            "tab to amend ·  · ",
        ] {
            assert!(ask(footer).is_none(), "{footer}");
        }
    }

    #[test]
    fn equal_calls_in_different_folders_are_no_form() {
        let elsewhere = |mut call: Call| {
            call.id = "other".into();
            call.folder = native("/work/copy");
            call
        };
        let command = || bash("touch new.txt && echo done");
        let mut far = edit();
        far.input["file_path"] = native("/work/copy/src/page.py").into();
        for (text, one, other) in [
            (BASH, command(), elsewhere(command())),
            (EDIT, edit(), elsewhere(far)),
        ] {
            let ask = |calls: &[Call]| look(&frame(48, text), calls);
            assert!(ask(std::slice::from_ref(&other)).is_some());
            assert!(ask(&[one.clone(), other.clone()]).is_none());
            assert!(ask(&[other, one.clone()]).is_none());
            // The same call again allows nothing else.
            assert!(ask(&[one.clone(), one]).is_some());
        }
    }

    #[test]
    fn equal_calls_need_their_place() {
        let one = bash("touch new.txt && echo done");
        let twin = Call {
            id: "twin".into(),
            ..one.clone()
        };
        let agent = "Bash command · from the test agent";
        for left in ["Bash command", agent] {
            let ask = |right: &str, calls: &[Call]| wide(&title(left, right), calls);
            let both = [one.clone(), twin.clone()];
            assert!(ask(REPORT, &both).is_none());
            let first = ask("1 of 2", &both).unwrap();
            assert!(!first.same_page(&ask("2 of 2", &both).unwrap()));
            // Another equal call does not take the place of the shown one.
            let place = |right: &str, shown: &Form| {
                let text =
                    title(left, right).replace("touch *\n      commands", "touch * commands");
                parse(&frame(110, &text), &both, Some(shown)).unwrap()
            };
            for call in &both {
                let old = ask(REPORT, std::slice::from_ref(call)).unwrap();
                assert!(old.same_page(&place("1 of 2", &old)));
                assert!(!old.same_page(&place("2 of 2", &old)));
            }
            // The first one was answered elsewhere. The rest shows no place.
            for call in &both {
                let rest = ask(REPORT, std::slice::from_ref(call)).unwrap();
                assert!(!first.same_page(&rest));
            }
        }
    }

    #[test]
    fn a_call_that_could_ask_for_more_than_it_shows_is_no_form() {
        let normal = || bash("touch new.txt && echo done");
        let mut free = normal();
        free.input["dangerouslyDisableSandbox"] = true.into();
        let mut fetch = call(
            "WebFetch",
            json!({"url":"https://a.example","prompt":"Read"}),
        );
        fetch.input["dangerouslyDisableSandbox"] = true.into();
        let mut change = edit();
        change.input["note"] = "more".into();
        for (text, one, twin) in [
            (BASH, normal(), free),
            (BASH, normal(), bash("touch new.txt && echo\u{200b} done")),
            (EDIT, edit(), change),
        ] {
            let ask = |calls: &[Call]| look(&frame(48, text), calls);
            assert!(ask(&[one.clone(), twin.clone()]).is_none());
            assert!(ask(&[twin.clone(), one.clone()]).is_none());
            // Another dialog has nothing to do with this one.
            let mut other = twin;
            for key in ["command", "new_string"] {
                if other.input[key].is_string() {
                    other.input[key] = "make".into();
                }
            }
            assert!(ask(&[one.clone(), other, fetch.clone()]).is_some());
        }
    }

    #[test]
    fn a_dialog_that_differs_from_the_call_is_no_form() {
        let ask = |text: &str| show(text, bash("touch new.txt && echo done"));
        assert!(ask(BASH).is_some());
        for command in [
            "touch new.txt",
            "touch new.txt && echo done; rm notes",
            "touch  new.txt && echo done",
            "touch new.txt && echo done\u{200b}",
        ] {
            assert!(show(BASH, bash(command)).is_none(), "{command:?}");
        }
        assert!(look(&frame(48, BASH), &[]).is_none());
        // The dialog does not tell that this one leaves the sandbox.
        let mut call = bash("touch new.txt && echo done");
        call.input["dangerouslyDisableSandbox"] = true.into();
        assert!(show(BASH, call).is_none());
        for (old, new) in [
            ("Create a file", "Another file"),
            ("1. Yes", "1. Yes, always"),
            ("   3. No", "   3. Later"),
            ("tab to amend", "ctrl+o to see more · tab to amend"),
            (" ❯ 1. Yes", "   1. Yes"),
            ("Do you want to proceed?", "Do you want to stop?"),
            ("Bash command", "Read file"),
        ] {
            assert!(ask(&BASH.replace(old, new)).is_none(), "{new}");
        }
        // A row above the dialog says how much is hidden.
        let cut = BASH.replace("[RULE]\n", "").replace(
            " tab to amend · esc to cancel",
            " tab to amend · esc to cancel\n ↑ 12 more lines",
        );
        assert!(ask(&cut).is_none());
    }

    #[test]
    fn a_command_cannot_imitate_the_end_of_its_dialog() {
        let command = "touch a\n\n Do you want to proceed?\n ❯ 1. Yes\n   2. No";
        let rows = command.replace('\n', "\n │ ");
        let text = BASH.replace(" touch new.txt && echo done", &format!(" │ {rows}"));
        let form = show(&text, bash(command)).unwrap();
        assert_eq!(form.options.len(), 3);
        assert_eq!(form.request.unwrap().body, Body::Text(command.into()));
        assert!(show(&text, bash("touch a")).is_none());
    }

    #[test]
    fn a_message_goes_with_no() {
        let last = |label: &str| {
            let text = BASH
                .replace(" ❯ 1.", "   1.")
                .replace("   3. No", &format!(" ❯ 3. {label}"))
                .replace("tab to amend · ", "");
            show(&text, bash("touch new.txt && echo done"))
        };
        for empty in DIFFERENTLY {
            let open = last(&format!("No, {empty}")).unwrap();
            assert!(open.open && !open.typed && open.cursor == 2);
            assert_eq!(open.options[2].label, "No");
        }
        let typed = last("No, use another name for the new\n          file").unwrap();
        assert!(typed.open && typed.typed);
        assert_eq!(typed.options[2].label, "use another name for the new file");
        // The footer names Tab while the field is closed.
        assert!(last("No").is_none());
    }

    #[test]
    fn a_change_must_be_the_whole_edit() {
        let form = show(EDIT, edit()).unwrap();
        let Body::Changes(changes) = &form.request.as_ref().unwrap().body else {
            panic!("{form:?}");
        };
        assert_eq!(changes[0].path, native("/work/app/src/page.py"));
        assert_eq!(
            changes[0].lines,
            [
                " def add(a, b):",
                "-    return a + b",
                "+    # A comment that needs more than one row of this window",
                "+    return b",
                " ",
            ]
        );
        for (key, value) in [
            ("file_path", "/work/other/src/page.py"),
            ("old_string", "return a"),
            ("new_string", "return b"),
        ] {
            let mut call = edit();
            call.input[key] = native(value).into();
            assert!(show(EDIT, call).is_none(), "{key}");
        }
        let more = EDIT.replace(
            "[CUT]\n\n Do you",
            "[CUT]\n\n One-time Yes only: places not shown\n\n Do you",
        );
        assert!(show(&more, edit()).is_none());
        let two = EDIT.replace("  9  def add(a, b):", "  9      return a + b");
        assert!(show(&two, edit()).is_none());
    }

    fn file_dialog(rows: &str) -> String {
        let (head, rest) = EDIT.split_once("[CUT]").unwrap();
        let (_, tail) = rest.split_once("[CUT]").unwrap();
        format!("{head}[CUT]\n{rows}\n[CUT]{tail}")
    }

    fn write(content: &str) -> Call {
        call(
            "Write",
            json!({"file_path":"/work/app/src/page.py","content":content}),
        )
    }

    fn overwrite_dialog(rows: &str) -> String {
        file_dialog(rows)
            .replace("Edit file", "Overwrite file")
            .replace("make this edit to", "overwrite")
    }

    fn overwrite(rows: &str, content: &str) -> Option<Form> {
        show(&overwrite_dialog(rows), write(content))
    }

    #[test]
    fn two_writes_that_differ_only_in_a_gap_are_ambiguous() {
        let screen = overwrite_dialog(ENDS).replace(
            "Overwrite file",
            &format!("{:<102}1 of 2", "Overwrite file"),
        );
        let content = ends();
        let one = write(&content);
        let mut other = write(&content.replace("line 20", "other"));
        other.id = "other".into();
        let form = wide(&screen, std::slice::from_ref(&one)).unwrap();
        assert_eq!(form.place, Some((1, 2)));
        assert!(wide(&screen, &[one, other]).is_none());
    }

    #[test]
    fn an_edit_with_a_gap_in_another_folder_is_ambiguous() {
        let rows = " 1 -red\n 1 +blue\n 2  a\n 3  b\n 4  c\n ...\n  8  d\n  9  e\n 10  f\n 11 -red\n 11 +blue\n 12  end";
        let screen = file_dialog(rows);
        let edit = |id: &str, folder: &str, old: &str, all: bool| Call {
            id: id.into(),
            folder: native(folder),
            ..call(
                "Edit",
                json!({"file_path":native(&format!("{folder}/src/page.py")),"old_string":old,
                    "new_string":old.replace("red", "blue"),"replace_all":all}),
            )
        };
        let one = edit("one", "/work/app", "red", true);
        let whole = "red\na\nb\nc\n5\n6\n7\nd\ne\nf\nred";
        let ask = |calls: &[Call]| look(&frame(48, &screen), calls);
        assert!(ask(std::slice::from_ref(&one)).is_some());
        let far = edit("other", "/work/copy", whole, false);
        assert!(ask(&[one.clone(), far.clone()]).is_none());
        assert!(ask(&[far, one.clone()]).is_none());
        // The dialog shows a path without "..".
        let mut around = edit("other", "/work/copy", "red", true);
        around.input["file_path"] = native("/work/copy/src/../src/page.py").into();
        assert!(ask(&[one.clone(), around]).is_none());
        // Without a folder the short path of the other call is unknown.
        let mut lost = edit("other", "/work/copy", whole, false);
        lost.folder.clear();
        assert!(ask(&[one.clone(), lost]).is_none());
        let mut both = [one.clone(), edit("other", "/work/copy", whole, false)];
        for call in &mut both {
            call.folder.clear();
            call.input["file_path"] = "src/page.py".into();
        }
        assert!(ask(&both).is_none());
        // The dialog leaves out characters that nobody can see.
        for folder in ["/work/co\u{200b}py", "/work/copy/\u{200b}"] {
            assert!(ask(&[one.clone(), edit("other", folder, whole, false)]).is_none());
        }
        // The dialog can show a path as it was given.
        let given = |mut call: Call| {
            call.input["file_path"] = "./src/page.py".into();
            call
        };
        let dotted = frame(48, &screen.replace("src/page.py", "./src/page.py"));
        let (here, there) = (
            given(one.clone()),
            given(edit("other", "/work/copy", whole, false)),
        );
        assert!(look(&dotted, std::slice::from_ref(&here)).is_some());
        assert!(look(&dotted, &[here, there]).is_none());
        // Another edit of the same file waits often.
        let mut near = edit("other", "/work/app", "other", false);
        assert!(ask(&[one.clone(), near.clone()]).is_some());
        near.input["file_path"] = "src/page.py".into();
        assert!(ask(&[one, near]).is_some());
    }

    fn changes(form: &Form) -> &[String] {
        let Body::Changes(changes) = &form.request.as_ref().unwrap().body else {
            panic!("{form:?}");
        };
        &changes[0].lines
    }

    #[test]
    fn replace_all_must_explain_each_part_separately() {
        let rows = " 2 -red\n 2 +blue\n 3 +sky\n 4  a\n 5  b\n 6  c\n ...\n  8  d\n  9  e\n 10  f\n 10 -red\n 11 +blue\n 12 +sky\n 13  end";
        let edit = |old: &str, new: &str, all: bool| {
            call(
                "Edit",
                json!({"file_path":"/work/app/src/page.py","old_string":old,
                    "new_string":new,"replace_all":all}),
            )
        };
        let both = || edit("red", "blue\nsky", true);
        let form = show(&file_dialog(rows), both()).unwrap();
        assert_eq!(
            changes(&form),
            [
                "-2 red", "+2 blue", "+3 sky", " 4 a", " 5 b", " 6 c", " ...", " 8 d", " 9 e",
                " 10 f", "-10 red", "+11 blue", "+12 sky", " 13 end"
            ]
        );
        assert!(show(&file_dialog(rows), edit("red", "blue\nsky", false)).is_none());
        for wrong in [
            rows.replace(" 6  c\n", ""),
            rows.replace("  8  d\n", ""),
            rows.replace("10 -red", "11 -red"),
            rows.replace("11 +blue", "10 +blue"),
            rows.replace("11 +blue", "11 +green"),
            rows.replace("13  end", "11 -end\n 13 +extra"),
            rows.replace("13  end", "13  red"),
        ] {
            assert!(show(&file_dialog(&wrong), both()).is_none(), "{wrong}");
        }
        let split = file_dialog(ENDS);
        for middle in ["", "line 20\n"] {
            let context = format!("line 2\nline 3\nline 4\n{middle}line 57\nline 58\nline 59");
            let old = format!("line 1\n{context}\nline 60");
            let new = format!("FIRST\n{context}\nLAST");
            assert!(show(&split, edit(&old, &new, true)).is_none());
        }
    }

    fn file(n: usize) -> String {
        (1..=n).map(|i| format!("line {i}\n")).collect()
    }

    const ENDS: &str = "  1 -line 1
  1 +FIRST
  2  line 2
  3  line 3
  4  line 4
 ...
  57  line 57
  58  line 58
  59  line 59
  60 -line 60
  60 +LAST";

    fn ends() -> String {
        file(60)
            .replace("line 1\n", "FIRST\n")
            .replace("line 60", "LAST")
    }

    #[test]
    fn changes_at_both_ends_need_context_only_inside() {
        let content = ends();
        let form = overwrite(ENDS, &content).unwrap();
        assert_eq!(
            changes(&form),
            [
                "-1 line 1",
                "+1 FIRST",
                " 2 line 2",
                " 3 line 3",
                " 4 line 4",
                " ...",
                " 57 line 57",
                " 58 line 58",
                " 59 line 59",
                "-60 line 60",
                "+60 LAST"
            ]
        );
        for wrong in [
            content.replace("line 20", "extra\nline 20"),
            content.replace("LAST", "other"),
            content.replace("line 58", "other"),
            format!("{content}extra"),
        ] {
            assert!(overwrite(ENDS, &wrong).is_none(), "{wrong}");
        }
        for wrong in [
            format!(" ...\n{ENDS}"),
            format!("{ENDS}\n ..."),
            ENDS.replace(" ...", " ...\n ..."),
            ENDS.replace(" ...", "  ..."),
            ENDS.replace(" ...", " …"),
            ENDS.replace(" ...\n", ""),
            ENDS.replace("  4  line 4\n", ""),
            ENDS.replace("  57  line 57\n", ""),
            ENDS.replace("60 -line", "59 -line"),
            ENDS.replace("58  line", "59  line"),
        ] {
            assert!(overwrite(&wrong, &content).is_none(), "{wrong}");
        }
        let mut shifted = ENDS.to_owned();
        for n in (57..=60).rev() {
            shifted = shifted.replace(&format!("  {n} "), &format!("  {} ", n + 1));
        }
        let later = overwrite(&shifted, &content.replace("line 20", "extra\nline 20")).unwrap();
        assert!(!form.same_page(&later));
    }

    #[test]
    fn wrapped_context_and_literal_dots_are_file_lines() {
        let rows = ENDS
            .replace("line 4", "blue\n     sky")
            .replace("line 57", "...");
        let content = ends()
            .replace("line 4\n", "blue sky\n")
            .replace("line 57", "...");
        let form = overwrite(&rows, &content).unwrap();
        assert_eq!(&changes(&form)[4..7], [" 4 blue sky", " ...", " 57 ..."]);
        assert!(overwrite(&rows.replace("  2  line 2\n", ""), &content).is_none());
    }

    #[test]
    fn one_overwrite_marks_only_the_missing_ends() {
        let rows = "  27  line 27
  28  line 28
  29  line 29
  30 -line 30
  30 +CHANGED 30
  31  line 31
  32  line 32
  33  line 33";
        let content = file(60).replace("line 30", "CHANGED 30");
        let form = overwrite(rows, &content).unwrap();
        assert_eq!(
            changes(&form),
            [
                " ...",
                " 27 line 27",
                " 28 line 28",
                " 29 line 29",
                "-30 line 30",
                "+30 CHANGED 30",
                " 31 line 31",
                " 32 line 32",
                " 33 line 33",
                " ..."
            ]
        );
        for cut in ["  27  line 27\n", "\n  33  line 33"] {
            assert!(overwrite(&rows.replace(cut, ""), &content).is_none());
        }
        let full = overwrite(" 1 -old\n 1 +new", "new\n").unwrap();
        assert_eq!(changes(&full), ["-old", "+new"]);
    }

    #[test]
    fn insertions_and_removals_shift_the_next_part() {
        let shift = "   2  line 2
   3  line 3
   4  line 4
   5 -line 5
   5 +NEW A
   6 +NEW B
   7 +CHANGED 5
   8  line 6
   9  line 7
  10  line 8
 ...
  29  line 27
  30  line 28
  31  line 29
  30 -line 30
  31 -line 31
  32  line 32
  33  line 33
  34  line 34
 ...
  47  line 47
  48  line 48
  49  line 49
  50 -line 50
  50 +CHANGED 50
  51  line 51
  52  line 52
  53  line 53";
        let content = file(60)
            .replace("line 5\n", "NEW A\nNEW B\nCHANGED 5\n")
            .replace("line 30\nline 31\n", "")
            .replace("line 50", "CHANGED 50");
        let form = overwrite(shift, &content).unwrap();
        assert_eq!(changes(&form).iter().filter(|s| *s == " ...").count(), 4);
        assert!(overwrite(&shift.replace("30 -line", "32 -line"), &content).is_none());

        let removal = "   7  line 7
   8  line 8
   9  line 9
  10 -line 10
  11 -line 11
  10  line 12
  11  line 13
  12  line 14
 ...
  35  line 37
  36  line 38
  37  line 39
  40 -line 40
  38  line 41
  39  line 42
  40  line 43";
        let content = file(60)
            .replace("line 10\nline 11\n", "")
            .replace("line 40\n", "");
        let form = overwrite(removal, &content).unwrap();
        assert_eq!(&changes(&form)[13..15], ["-40 line 40", " 38 line 41"]);

        let hundred = "   5  line 5
   6  line 6
   7  line 7
   8 -line 8
   8 +NEW
   9 +CHANGED 8
  10  line 9
  11  line 10
  12  line 11
 ...
  108  line 107
  109  line 108
  110  line 109
  110 -line 110
  111 +CHANGED 110
  112  line 111
  113  line 112
  114  line 113";
        let content = file(120)
            .replace("line 8\n", "NEW\nCHANGED 8\n")
            .replace("line 110", "CHANGED 110");
        let form = overwrite(hundred, &content).unwrap();
        assert_eq!(
            &changes(&form)[14..16],
            ["-110 line 110", "+111 CHANGED 110"]
        );
    }

    #[test]
    fn replace_all_with_places_not_shown_stays_in_terminal() {
        let screen = file_dialog(
            " 17  line 17
 18  line 18
 19  line 19
 20 -same old line
 20 +same
 21 +new line
 22  line 21
 23  line 22
 24  line 23",
        );
        let edit = || {
            call(
                "Edit",
                json!({"file_path":"/work/app/src/page.py","old_string":"same old line",
                    "new_string":"same\nnew line","replace_all":true}),
            )
        };
        assert!(show(&screen, edit()).is_some());
        let note = "The diff doesn't show all of what this edit changes: 3 places in the file.";
        let hint = "One-time Yes only: places not shown · ";
        let warned = screen.replace(" Do you", &format!(" {note}\n\n Do you"));
        for dialog in [&screen, &warned] {
            let footer = dialog.replace("tab to amend", &format!("{hint}tab to amend"));
            assert!(show(&footer, edit()).is_none());
        }
        assert!(show(&warned, edit()).is_none());
    }

    #[test]
    fn a_new_file_shows_its_whole_content() {
        let text = "\
[RULE]
 Create file
 notes.md

[CUT]
  1 # Notes
  2
  3   one
[CUT]

 Do you want to create notes.md?
 ❯ 1. Yes
   2. No

 tab to amend · esc to cancel
";
        let write = |content: &str| {
            call(
                "Write",
                json!({"file_path":"/work/app/notes.md","content":content}),
            )
        };
        assert!(show(text, write("# Notes\n\n\tone\n")).is_some());
        assert!(show(text, write("# Notes\n\n  one\n  two\n")).is_none());
        assert!(show(text, write("# Notes\n  one\n")).is_none());
        let gap = text.replace("  2\n", " ...\n");
        assert!(show(&gap, write("# Notes\n\n  one\n")).is_none());
    }

    #[test]
    fn other_tools_name_exactly_what_they_use() {
        let dialog = |title: &str, body: &str, question: &str, options: &str| {
            format!("[RULE]\n {title}\n\n[CUT]\n{body}\n[CUT]\n\n {question}\n{options}\n")
        };
        let amend = " ❯ 1. Yes\n   2. No\n\n tab to amend · esc to cancel";
        let read = dialog(
            "Read file",
            " Read(/etc/hosts · lines 3-11)",
            PROCEED,
            amend,
        );
        let part = |limit: u64| {
            call(
                "Read",
                json!({"file_path":"/etc/hosts","offset":3,"limit":limit}),
            )
        };
        assert!(show(&read, part(9)).is_some());
        assert!(show(&read, part(10)).is_none());

        let fetch = dialog(
            "Fetch\n Claude wants to fetch content from example.invalid",
            " url: https://example.invalid/page\n prompt: Read it",
            "Do you want to allow Claude to fetch this content?",
            " ❯ 1. Yes\n   2. No, and tell Claude what to do differently\n\n enter to confirm · esc to cancel",
        );
        let get = |url: &str| call("WebFetch", json!({"url":url,"prompt":"Read it"}));
        let form = look(&frame(60, &fetch), &[get("https://example.invalid/page")]).unwrap();
        // Here No takes no message although it says so.
        assert_eq!(form.text_row(), None);
        assert!(look(&frame(60, &fetch), &[get("https://example.invalid/other")]).is_none());
        assert_eq!(host("https://bank.example@evil.invalid/"), None);

        let tool = dialog(
            "Tool use\n box — Store Tool: (MCP)",
            " key: \"color\"\n deep: [1, 2]",
            PROCEED,
            amend,
        );
        let store = |input: Value| call("mcp__box__store", input);
        let input = json!({"key":"color","deep":[1,2]});
        assert!(show(&tool, store(input.clone())).is_some());
        assert!(show(&tool, store(json!({"key":"color"}))).is_none());
        assert_eq!(
            literal(&json!({"a":[1,"b"],"c":{}})),
            r#"{ a: [1, "b"], c: {} }"#
        );
        let mut more = input;
        more["force"] = true.into();
        assert!(show(&tool, store(more)).is_none());
    }
}
