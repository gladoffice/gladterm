//! Read a dialog of Claude Code from the live screen. The parser accepts only
//! layouts it knows completely. For everything else Chat shows the original
//! prompt, so no guess can reach the program.
pub mod agy;
pub mod claude;
pub mod codex;
mod exact;
pub(crate) use exact::hidden;

use crate::wire::{Frame, Run};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// The row that takes typed text, before the user types.
pub const TYPE_ELSE: &str = "Type something else";
pub const TELL_CLAUDE: &str = "Tell Claude what to change";
/// Such a row looks as if nobody had typed.
pub const PLACEHOLDERS: [&str; 5] = [
    TYPE_ELSE,
    TELL_CLAUDE,
    claude::DIFFERENTLY[0],
    claude::DIFFERENTLY[1],
    codex::NOTES,
];
const TICK: &str = "✔";
/// Claude wraps a few columns before the right edge. A word that ends inside
/// this margin says nothing about whether the line was wrapped.
const MARGIN: usize = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Kind {
    #[default]
    Single,
    Multiple,
    /// The answers of several questions before they are sent.
    Submit,
    Plan,
    /// Whether the program may do what `request` says.
    Permission,
}

/// Whether the last option takes text of the user.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Own {
    #[default]
    Never,
    /// Typing starts in the row itself. The option is nothing without text.
    Needed,
    /// Tab opens a field for text, which can also stay closed.
    Extra,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub label: String,
    pub answered: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    pub label: String,
    pub detail: String,
    pub checked: bool,
    /// It allows more than this one time.
    pub lasting: bool,
}

impl Choice {
    /// Claude writes this name in capitals because nothing asks again.
    fn bypasses(&self) -> bool {
        self.label.contains("BYPASS PERMISSIONS")
    }

    pub fn warns(&self) -> bool {
        self.lasting || self.bypasses()
    }
}

/// What a program wants to do, in its own records and on its screen alike.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub id: String,
    /// Such as the description of a command or the reason for it.
    pub about: Vec<String>,
    /// Where it happens, if the dialog does not say so.
    pub folder: String,
    pub body: Body,
    /// Remarks of the program below the request.
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    /// A command, an address or the arguments of a tool.
    Text(String),
    Changes(Vec<Change>),
    /// A plan as Markdown.
    Plan(String),
    /// The question and its options say everything.
    Question,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Edit,
    Add,
    Delete,
    Move(String),
}

/// The change of one file.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub path: String,
    pub action: Action,
    /// The first character is `+`, `-`, a space or the `@` of a hunk.
    pub lines: Vec<String>,
}

/// What a program recorded about the requests that wait for an answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Records {
    Claude(Vec<claude::Call>),
    Codex(Vec<codex::Pending>),
    Agy(Vec<claude::Call>),
}

impl Records {
    pub fn parse(&self, f: &Frame, shown: Option<&Form>) -> Option<Form> {
        match self {
            Self::Claude(calls) => claude::parse(f, calls, shown),
            Self::Codex(requests) => codex::parse(f, requests),
            Self::Agy(calls) => agy::parse(f, calls),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Form {
    pub kind: Kind,
    pub title: String,
    /// Which of the waiting requests this is and how many there are. Claude
    /// counts them only while there are several.
    pub place: Option<(usize, usize)>,
    /// Empty for a single question. The last tab is the submit page.
    pub tabs: Vec<Tab>,
    pub tab: usize,
    pub question: String,
    pub options: Vec<Choice>,
    /// The option with the arrow, or the row below the options.
    pub cursor: usize,
    pub own: Own,
    /// The field for extra text is open.
    pub open: bool,
    /// The field takes text as a paste. After fast keys Codex reads Enter as a
    /// line break.
    pub pastes: bool,
    /// The last option holds text of the user.
    pub typed: bool,
    /// The row below several choices: Next or Submit.
    pub finish: String,
    pub answers: Vec<(String, String)>,
    /// The path of the plan file as the footer shows it. A narrow window cuts
    /// its start, such as `…lake.md`.
    pub file: String,
    /// What Shift+Tab does in a plan approval, in the words of the dialog.
    pub approve: String,
    /// The arrow keys change the tab now.
    pub switches: bool,
    /// Only a form that needs no other evidence than the screen lacks it.
    pub request: Option<Request>,
}

impl Form {
    /// The option that takes typed text.
    pub fn text_row(&self) -> Option<usize> {
        (self.own != Own::Never).then(|| self.options.len() - 1)
    }

    /// More requests can come while this one waits, but none leaves. Two equal
    /// ones in a row differ only in their place.
    fn same_place(&self, other: &Self) -> bool {
        let place = |form: &Self| form.place.unwrap_or((1, 1));
        let ((at, count), (now, total)) = (place(self), place(other));
        at == now && count <= total
    }

    /// Whether the questions have the same names, answered or not.
    fn same_tabs(&self, other: &Self) -> bool {
        // A narrow window may cut the end of a name, such as `Environ…`.
        let same = |a: &str, b: &str| match (a.strip_suffix('…'), b.strip_suffix('…')) {
            (None, None) => a == b,
            (a_cut, b_cut) => {
                let (a, b) = (a_cut.unwrap_or(a), b_cut.unwrap_or(b));
                b_cut.is_some() && a.starts_with(b) || a_cut.is_some() && b.starts_with(a)
            }
        };
        let mut tabs = self.tabs.iter().zip(&other.tabs);
        self.tabs.len() == other.tabs.len() && tabs.all(|(a, b)| same(&a.label, &b.label))
    }

    /// Whether a later form shows the same page, whatever is chosen on it.
    pub fn same_page(&self, other: &Self) -> bool {
        let fixed = |form: &Self| form.text_row().unwrap_or(form.options.len());
        // Another width wraps the same words at other places.
        let mut options = self.options[..fixed(self)].iter().zip(&other.options);
        let mut answers = self.answers.iter().zip(&other.answers);
        self.kind == other.kind
            && self.title == other.title
            && self.same_place(other)
            && self.request == other.request
            && self.tab == other.tab
            && self.same_tabs(other)
            && same_text(&self.question, &other.question)
            && self.answers.len() == other.answers.len()
            && answers.all(|(a, b)| a.0 == b.0 && same_text(&a.1, &b.1))
            && same_file(&self.file, &other.file)
            && self.options.len() == other.options.len()
            && options
                .all(|(a, b)| same_text(&a.label, &b.label) && same_text(&a.detail, &b.detail))
    }

    /// Whether the submit page sends exactly these choices for a tab. Without
    /// any of them nothing is chosen.
    pub fn sends(&self, tab: usize, answer: &[&str]) -> bool {
        // Claude can quote a label that contains a comma.
        let quoted = |text: &&str| match text.contains(',') {
            true => format!("\"{text}\""),
            false => (*text).to_owned(),
        };
        let sent = self.answers.get(tab).map(|(_, sent)| sent.as_str());
        match sent.filter(|sent| *sent != "Not answered") {
            Some(sent) => {
                sent == answer.join(", ")
                    || sent == answer.iter().map(quoted).collect::<Vec<_>>().join(", ")
            }
            None => answer.is_empty(),
        }
    }

    /// Whether a later form belongs to the same dialog, maybe on another tab.
    pub fn same_dialog(&self, other: &Self) -> bool {
        let id = |form: &Self| form.request.as_ref().map(|request| request.id.clone());
        self.same_page(other)
            || !self.tabs.is_empty() && self.same_tabs(other) && id(self) == id(other)
    }

    /// Whether Shift+Tab can be offered. Nobody knows which permissions it
    /// leaves behind when the dialog could also switch them off.
    pub fn approves_with_text(&self) -> bool {
        self.kind == Kind::Plan
            && self.own != Own::Never
            && !self.options.iter().any(Choice::bypasses)
    }

    /// The row where the keyboard starts: the chosen one, but never a warning.
    pub fn start(&self, chosen: Option<usize>) -> usize {
        let harmless = || self.options.iter().position(|o| !o.warns());
        chosen.or_else(harmless).unwrap_or(0)
    }
}

/// Compare words without the places where the terminal wrapped them.
pub fn same_text(a: &str, b: &str) -> bool {
    let letters = |text: &str| -> String { text.split_whitespace().collect() };
    letters(a) == letters(b)
}

/// The part of a path that is on screen for certain, after any cut.
pub fn shown(path: &str) -> &str {
    path.rsplit('…').next().unwrap_or_default()
}

/// Another width can cut the same path at another place.
fn same_file(a: &str, b: &str) -> bool {
    let (a, b) = (shown(a), shown(b));
    a.ends_with(b) || b.ends_with(a)
}

/// The pages whose last row was seen before anybody typed there. Only then is
/// it certain that this row takes text and is not another choice.
#[derive(Default)]
pub struct TextRows(Vec<Form>);

impl TextRows {
    pub fn admit(&mut self, form: &Form) -> bool {
        if self.0.first().is_some_and(|old| !old.same_dialog(form)) {
            self.0.clear();
        }
        let known = self.0.iter().any(|old| old.same_page(form));
        if !known && !form.typed && form.text_row().is_some() {
            self.0.push(form.clone());
        }
        known || !form.typed
    }
}

/// One row of the screen with its text at the original columns.
struct Line<'a> {
    text: String,
    /// The column of the first visible character.
    indent: usize,
    /// The column after the last one.
    end: usize,
    runs: &'a [Run],
}

impl<'a> Line<'a> {
    fn new(runs: &'a [Run]) -> Self {
        let mut text = super::run_text(runs);
        text.truncate(text.trim_end().len());
        let indent = text.len() - text.trim_start().len();
        Self {
            end: text.width(),
            text,
            indent,
            runs,
        }
    }

    fn blank(&self) -> bool {
        self.text.is_empty()
    }

    fn body(&self) -> &str {
        self.text.trim_start()
    }
}

/// Scripts that wrap between any two characters, without a space.
fn dense(c: char) -> bool {
    c.width() == Some(2)
}

/// The width of what cannot be separated at the start of a line.
fn first_word(text: &str) -> usize {
    match text.chars().next() {
        Some(c) if dense(c) => 2,
        _ => {
            let end = text
                .find(|c: char| c.is_whitespace() || dense(c))
                .unwrap_or(text.len());
            text[..end].width()
        }
    }
}

/// The next line would have had room here, so its author ended this one.
fn ended(line: &Line, next: &str, cols: usize) -> bool {
    line.end + 1 + first_word(next) + MARGIN <= cols
}

fn join(text: &mut String, next: &str) {
    let dense =
        text.chars().next_back().is_some_and(dense) && next.chars().next().is_some_and(dense);
    if !dense && !text.is_empty() {
        text.push(' ');
    }
    text.push_str(next);
}

/// Join the rows of one paragraph. Only a wrapped row continues the last one.
fn paragraph<'a>(rows: impl Iterator<Item = (&'a Line<'a>, &'a str)>, cols: usize) -> String {
    let mut text = String::new();
    let mut last: Option<&Line> = None;
    for (line, part) in rows {
        match last {
            Some(last) if ended(last, part, cols) => {
                text.push('\n');
                text.push_str(part);
            }
            _ => join(&mut text, part),
        }
        last = Some(line);
    }
    text
}

fn blank(runs: &std::sync::Arc<[Run]>) -> bool {
    runs.iter().all(|run| run.1.trim().is_empty())
}

/// The last row of a dialog. In a conversation with a name, Claude draws a
/// border with the name below it.
fn last_row(f: &Frame) -> Option<usize> {
    let last = f.lines.iter().rposition(|runs| !blank(runs))?;
    let line = Line::new(&f.lines[last]);
    let named = line.end + 1 >= f.cols && super::labeled(&line.text);
    if named {
        f.lines[..last].iter().rposition(|runs| !blank(runs))
    } else {
        Some(last)
    }
}

pub fn parse(f: &Frame) -> Option<Form> {
    if f.exit.is_some() || f.offset != 0 {
        return None;
    }
    // Most screens end here, so look at the footer before anything else.
    let last = last_row(f)?;
    let foot = f.lines[..last].iter().rposition(blank)? + 1;
    let mut footer = String::new();
    let mut indent = None;
    for runs in &f.lines[foot..=last] {
        let line = Line::new(runs);
        if *indent.get_or_insert(line.indent) != line.indent {
            return None;
        }
        join(&mut footer, line.body());
    }
    let hints = match indent? {
        2 => Hints::Ask(Footer::ask(&footer)?),
        3 => Hints::Plan(plan_file(&footer)?),
        _ => return None,
    };
    let above: Vec<_> = f.lines[..foot - 1]
        .iter()
        .map(|runs| Line::new(runs))
        .collect();
    let divider = above.iter().rposition(|line| {
        line.text.trim_start().chars().all(|c| c == '─') && line.end > f.cols / 2
    })?;
    let body = &above[divider + 1..];
    match (above[divider].indent, hints) {
        (0, Hints::Ask(footer)) if above[divider].end + 1 >= f.cols => ask(body, &footer, f.cols),
        (2, Hints::Plan(file)) => plan(body, file, f.cols),
        _ => None,
    }
}

enum Hints {
    Ask(Footer),
    Plan(String),
}

#[derive(Default)]
struct Footer {
    switches: bool,
    toggles: bool,
}

impl Footer {
    /// Every hint must be known, because each one can change what a key does.
    fn ask(text: &str) -> Option<Self> {
        let mut footer = Self::default();
        // A narrow window leaves out the first hint.
        let hints = text.strip_suffix(" · esc to cancel")?;
        for part in hints.split(" · ") {
            match part {
                "↑/↓ to navigate" => {}
                "←/→ to switch" => footer.switches = true,
                "space to toggle" => footer.toggles = true,
                "enter to select" | "enter to confirm" | "enter to submit" => {}
                _ if part.starts_with("ctrl+g to edit in ") => {}
                _ => return None,
            }
        }
        Some(footer)
    }
}

/// Plan mode names its file above a question.
fn skip_planning<'a, 'b>(body: &'a [Line<'b>]) -> Option<&'a [Line<'b>]> {
    let first = body.first()?;
    if first.indent != 2 || !first.body().starts_with("Planning: ") {
        return Some(body);
    }
    let end = body.iter().position(Line::blank)?;
    let path: String = body[..end].iter().map(Line::body).collect();
    let fits = body[..end].iter().all(|line| line.indent == 2);
    (fits && path.ends_with(".md")).then(|| &body[end + 1..])
}

fn ask(body: &[Line], footer: &Footer, cols: usize) -> Option<Form> {
    let body = skip_planning(body)?;
    let [head, gap, rest @ ..] = body else {
        return None;
    };
    if head.indent != 2 || !gap.blank() {
        return None;
    }
    let name = head.body().strip_prefix("Ask ")?;
    let mut form = Form {
        own: Own::Needed,
        switches: footer.switches,
        ..Form::default()
    };
    if let Some(title) = name.strip_prefix("· ") {
        form.title = title.trim().to_owned();
    } else {
        (form.tabs, form.tab) = tabs(head)?;
        if form.tab + 1 == form.tabs.len() {
            return submit(form, rest, cols);
        }
    }
    let start = rest
        .iter()
        .position(|line| Item::read(line, 2).is_some_and(|item| item.number == 1))?;
    // A single question can have a bar on its left.
    let bar = form.tabs.is_empty() && rest[0].body().starts_with('│');
    let question = rest[..start].iter().map(|line| {
        let text = line.body();
        let text = if bar {
            // The bar stands alone on an empty line.
            text.strip_prefix('│')?.trim()
        } else {
            text
        };
        (line.indent == 2 || line.blank() && !bar).then_some((line, text))
    });
    let question: Vec<_> = question.collect::<Option<_>>()?;
    form.question = paragraph(question.into_iter(), cols).trim().to_owned();
    if form.question.is_empty() {
        return None;
    }
    choices(&mut form, &rest[start..], footer.toggles, cols)?;
    Some(form)
}

/// Two spaces or more separate the tabs. Only the current one is inverse.
fn tabs(head: &Line) -> Option<(Vec<Tab>, usize)> {
    let normal = head.runs.iter().find(|run| !run.1.trim().is_empty())?.3;
    // The service sends every wide character and symbol as a run of its own.
    let mut current: Option<(std::ops::Range<usize>, String)> = None;
    for run in head.runs.iter().filter(|run| run.3 != normal) {
        match &mut current {
            None => current = Some((run.0..run.0 + run.5, run.1.to_string())),
            Some((columns, text)) if columns.end == run.0 => {
                columns.end += run.5;
                text.push_str(&run.1);
            }
            Some(_) => return None,
        }
    }
    let (columns, marked) = current?;
    let mut tabs = Vec::new();
    let mut found = None;
    let mut column = head.indent + 3;
    for part in head.body().strip_prefix("Ask")?.split("  ") {
        let label = part.trim();
        if !label.is_empty() {
            let start = column + part.width() - part.trim_start().width();
            if columns.contains(&start) {
                if marked.trim() != label {
                    return None;
                }
                found = Some(tabs.len());
            }
            let name = label.strip_suffix(TICK);
            tabs.push(Tab {
                label: name.unwrap_or(label).trim_end().to_owned(),
                answered: name.is_some(),
            });
        }
        column += part.width() + 2;
    }
    let complete = tabs.len() > 2 && tabs.last().is_some_and(|tab| tab.label == "Submit");
    complete.then_some((tabs, found?))
}

/// `❯ 2. [✔] label`, with the arrow at `base`.
struct Item<'a> {
    number: usize,
    arrow: bool,
    /// None without a box.
    checked: Option<bool>,
    label: &'a str,
    /// The column of the label.
    column: usize,
}

impl<'a> Item<'a> {
    fn read(line: &'a Line, base: usize) -> Option<Self> {
        let (arrow, text) = arrow(line, base)?;
        let digits = text.find(". ")?;
        let number = text[..digits].parse().ok()?;
        let text = &text[digits + 2..];
        let boxed = [("[ ] ", false), ("[✔] ", true)]
            .into_iter()
            .find_map(|(mark, checked)| Some((text.strip_prefix(mark)?, checked)));
        let label = boxed.map_or(text, |(label, _)| label);
        let column = base + 2 + digits + 2 + if boxed.is_some() { 4 } else { 0 };
        (!label.starts_with(' ')).then_some(Self {
            number,
            arrow,
            checked: boxed.map(|(_, checked)| checked),
            label,
            column,
        })
    }
}

fn plain(text: &str) -> bool {
    !text.contains("   ") && !text.chars().any(|c| matches!(c, '\u{2500}'..='\u{257f}'))
}

/// The text after the place of the arrow, and whether the arrow is there.
fn arrow<'a>(line: &'a Line, base: usize) -> Option<(bool, &'a str)> {
    if line.indent == base {
        Some((true, line.body().strip_prefix("❯ ")?))
    } else {
        (line.indent == base + 2).then(|| (false, line.body()))
    }
}

/// Split the rows of a list into numbered items and the rows below each.
fn items<'a>(rows: &'a [Line<'a>], base: usize) -> Option<Vec<(Item<'a>, &'a [Line<'a>])>> {
    let list = numbered(rows, base)?;
    // Spaces inside could be a second column, such as a preview.
    let fits = list.iter().all(|(item, below)| {
        let aligned = |line: &Line| line.indent == item.column && plain(line.body());
        plain(item.label) && below.iter().all(aligned)
    });
    fits.then_some(list)
}

fn numbered<'a>(rows: &'a [Line<'a>], base: usize) -> Option<Vec<(Item<'a>, &'a [Line<'a>])>> {
    let mut starts = Vec::new();
    for (i, line) in rows.iter().enumerate() {
        if let Some(item) = Item::read(line, base) {
            if item.number != starts.len() + 1 {
                return None;
            }
            starts.push((i, item));
        } else if starts.is_empty() || line.blank() {
            return None;
        }
    }
    let ends: Vec<_> = starts.iter().skip(1).map(|(i, _)| *i).collect();
    let ends = ends.into_iter().chain([rows.len()]);
    let list: Vec<_> = starts
        .into_iter()
        .zip(ends)
        .map(|((i, item), end)| (item, &rows[i + 1..end]))
        .collect();
    (list.len() > 1).then_some(list)
}

/// The label of a row that wrapped, for rows that never have a description.
fn wrapped(
    rows: &[Line],
    first: usize,
    item: &Item,
    below: &[Line],
    cols: usize,
) -> Option<String> {
    let mut text = item.label.to_owned();
    let mut last = &rows[first];
    for line in below {
        if ended(last, line.body(), cols) {
            return None;
        }
        join(&mut text, line.body());
        last = line;
    }
    Some(text)
}

fn choices(form: &mut Form, rows: &[Line], toggles: bool, cols: usize) -> Option<()> {
    let boxes = Item::read(&rows[0], 2)?.checked.is_some();
    let mut rows = rows;
    let mut cursors = Vec::new();
    if boxes {
        form.kind = Kind::Multiple;
        let (last, list) = rows.split_last()?;
        let (arrow, name) = match last.body().strip_prefix("❯ ") {
            Some(name) if last.indent == 2 => (true, name.trim_start()),
            None if last.indent == 7 => (false, last.body()),
            _ => return None,
        };
        if name
            != if form.tabs.is_empty() {
                "Submit"
            } else {
                "Next"
            }
        {
            return None;
        }
        form.finish = name.to_owned();
        if arrow {
            cursors.push(usize::MAX);
        }
        rows = list;
    } else if toggles {
        return None;
    }
    let list = items(rows, 2)?;
    let count = list.len();
    let mut at = 0;
    for (i, (item, below)) in list.iter().enumerate() {
        if item.checked.is_some() != boxes {
            return None;
        }
        if item.arrow {
            cursors.push(i);
        }
        let mut checked = item.checked == Some(true);
        let mut label = item.label;
        // The answer that was chosen before has a tick in a color of its own.
        let mut drawn = rows[at]
            .runs
            .iter()
            .rev()
            .filter(|run| !run.1.trim().is_empty());
        if !boxes
            && let (Some(tick), Some(before)) = (drawn.next(), drawn.next())
            && tick.1.trim() == TICK
            && before.2 != tick.2
        {
            label = label.strip_suffix(TICK)?.trim_end();
            checked = true;
        }
        let choice = if i + 1 == count {
            let item = Item { label, ..*item };
            let label = wrapped(rows, at, &item, below, cols)?;
            form.typed = label != TYPE_ELSE;
            Choice {
                label,
                checked,
                ..Choice::default()
            }
        } else {
            // A full row can go on below. Then nothing tells the label from
            // its description.
            if let [first, ..] = below
                && !ended(&rows[at], first.body(), cols)
            {
                return None;
            }
            Choice {
                label: label.to_owned(),
                detail: paragraph(below.iter().map(|line| (line, line.body())), cols),
                checked,
                ..Choice::default()
            }
        };
        if choice.label.is_empty() {
            return None;
        }
        form.options.push(choice);
        at += 1 + below.len();
    }
    let checked = form.options.iter().filter(|o| o.checked).count();
    let [cursor] = cursors[..] else {
        return None;
    };
    form.cursor = cursor.min(count);
    (boxes || checked < 2).then_some(())
}

/// The page after several questions lists each tab with its answer.
fn submit(mut form: Form, rows: &[Line], cols: usize) -> Option<Form> {
    let gap = rows.iter().position(Line::blank)?;
    let (list, rows) = (&rows[..gap], &rows[gap + 1..]);
    let mut names = form.tabs[..form.tabs.len() - 1].iter().peekable();
    let mut last: Option<&Line> = None;
    for line in list {
        let next = names.peek().and_then(|tab| {
            let text = line.body().strip_prefix(tab.label.as_str())?;
            (line.indent == 2).then_some(text.strip_prefix(':')?.trim())
        });
        if let Some(answer) = next {
            let name = names.next()?.label.clone();
            form.answers.push((name, answer.to_owned()));
        } else {
            let (_, answer) = form.answers.last_mut()?;
            if last.is_none_or(|last| ended(last, line.body(), cols)) {
                return None;
            }
            join(answer, line.body());
        }
        last = Some(line);
    }
    if names.next().is_some() {
        return None;
    }
    let list = items(rows, 2)?;
    let labels: Vec<_> = list.iter().map(|(item, _)| item.label).collect();
    let simple = list
        .iter()
        .all(|(item, below)| below.is_empty() && item.checked.is_none());
    if labels != ["Submit answers", "Cancel"] || !simple {
        return None;
    }
    form.kind = Kind::Submit;
    form.own = Own::Never;
    form.cursor = one_arrow(&list)?;
    form.options = labels.into_iter().map(choice).collect();
    Some(form)
}

fn choice(label: impl Into<String>) -> Choice {
    Choice {
        label: label.into(),
        ..Choice::default()
    }
}

fn one_arrow(list: &[(Item, &[Line])]) -> Option<usize> {
    let mut arrows = list.iter().enumerate().filter(|(_, (item, _))| item.arrow);
    let (at, _) = arrows.next()?;
    arrows.next().is_none().then_some(at)
}

/// The footer of a plan approval names its file.
fn plan_file(footer: &str) -> Option<String> {
    let mut parts = footer.split(" · ");
    let (edit, path, cancel) = (parts.next()?, parts.next()?, parts.next()?);
    let file = path.rsplit(['/', '\\']).next()?;
    let known = edit.starts_with("ctrl+g to edit in ")
        && cancel == "esc to cancel"
        && parts.next().is_none()
        && file.ends_with(".md")
        && !file.contains(char::is_whitespace);
    known.then(|| path.to_owned())
}

fn plan(body: &[Line], file: String, cols: usize) -> Option<Form> {
    let gap = body.iter().position(Line::blank)?;
    let (question, rows) = (&body[..gap], &body[gap + 1..]);
    if question.is_empty() || question.iter().any(|line| line.indent != 3) {
        return None;
    }
    let list = items(rows, 3)?;
    if list.iter().any(|(item, _)| item.checked.is_some()) {
        return None;
    }
    let cursor = one_arrow(&list)?;
    let mut options = Vec::new();
    let mut approve = String::new();
    let mut at = 0;
    for (i, (item, below)) in list.iter().enumerate() {
        let mut label = *below;
        if i + 1 == list.len() {
            let hint = below
                .iter()
                .position(|line| line.body().starts_with("shift+tab to "))?;
            label = &below[..hint];
            for line in &below[hint..] {
                join(&mut approve, line.body());
            }
        }
        let label = wrapped(rows, at, item, label, cols)?;
        options.push(Choice {
            // Versions word the other approvals differently. The last row takes
            // feedback.
            lasting: i + 1 < list.len() && label != "Yes, manually approve edits",
            ..choice(label)
        });
        at += 1 + below.len();
    }
    let typed = options.last()?.label != TELL_CLAUDE;
    Some(Form {
        kind: Kind::Plan,
        question: paragraph(question.iter().map(|line| (line, line.body())), cols),
        options,
        cursor,
        own: Own::Needed,
        typed,
        file,
        approve,
        ..Form::default()
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::Value;

    /// Text with the paths of this system: `/work/a` is `C:\work\a` on Windows.
    pub fn native(text: &str) -> String {
        if !cfg!(windows) {
            return text.to_owned();
        }
        let words = text.split_inclusive([' ', '\n', '`']);
        let words = words.map(|word| match word.split('/').next() {
            Some("") if word.starts_with("/work") => format!("C:{}", word.replace('/', "\\")),
            Some("src") => word.replace('/', "\\"),
            _ => word.to_owned(),
        });
        words.collect()
    }

    /// What a program on this system records.
    pub fn recorded(value: Value) -> Value {
        match value {
            Value::String(text) => native(&text).into(),
            Value::Array(items) => items.into_iter().map(recorded).collect(),
            Value::Object(map) => map.into_iter().map(|(k, v)| (k, recorded(v))).collect(),
            _ => value,
        }
    }

    /// `{…}` is inverse and `<…>` has a color of its own. Rows end with a blank.
    pub fn frame(cols: usize, text: &str) -> Frame {
        let text = &native(text);
        let line = |text: &str| -> Vec<Run> {
            let mut runs = Vec::new();
            let mut column = 0;
            // Without its opening mark, `>` is the arrow of Antigravity.
            let marks = if text.contains('<') { "{}<>" } else { "{}" };
            for part in text.split_inclusive(|c| marks.contains(c)) {
                let (part, end) = match part.char_indices().next_back() {
                    Some((at, c)) if marks.contains(c) => (&part[..at], Some(c)),
                    _ => (part, None),
                };
                let (fg, bg) = match end {
                    Some('}') => (0x111111, 0xffeeee),
                    Some('>') => (0x4eba65, 0x111111),
                    _ => (0xffeeee, 0x111111),
                };
                // Like the service, keep only ASCII together in one run.
                let mut rest = part;
                while let Some(first) = rest.chars().next() {
                    let ascii = rest.find(|c: char| !c.is_ascii()).unwrap_or(rest.len());
                    let (piece, after) = rest.split_at(ascii.max(first.len_utf8()));
                    let width = piece.width();
                    let text = piece.to_owned().into();
                    runs.push(Run(column, text, fg, bg, 0, width, [None; 2]));
                    column += width;
                    rest = after;
                }
            }
            runs
        };
        let rule = |mark: char, width| mark.to_string().repeat(width);
        let text = text
            .replace("[RULE]", &rule('─', cols))
            .replace("[PLAN]", &format!("  {}", rule('─', cols - 4)))
            .replace("[CUT]", &rule('╌', cols));
        let lines: Vec<_> = text.lines().map(|text| line(text).into()).collect();
        Frame {
            cols,
            rows: lines.len(),
            lines,
            ..crate::chat::tests::idle()
        }
    }

    pub const SINGLE: &str = "\
● Earlier output
[RULE]
  Ask · 午饭

  │ 今天吃什么？
  ❯ 1. 面条
       热的，加鸡蛋
    2. Rice, with beans
       Ready in ten minutes
    3. Type something else

  ↑/↓ to navigate · enter to select · esc to cancel
";
    pub const MULTIPLE: &str = "\
[RULE]
  Ask · Tools

  │ Which tools do you use?
    1. [✔] Search
           Find files
  ❯ 2. [ ] Editor
           Change files
    3. [ ] Type something else
       Submit

  ↑/↓ to navigate · space to toggle · esc to cancel
";
    pub const TABS: &str = "\
[RULE]
  Ask { Color ✔ }  Parts   Submit

  Which color?
    1. Light
       White paper
  ❯ 2. Dark< ✔>
       Black paper
    3. Type something else

  ↑/↓ to navigate · ←/→ to switch · enter to select · esc to cancel
";
    pub const SUBMIT: &str = "\
[RULE]
  Ask  Color ✔   Parts ✔  { Submit }

  Color:  Dark
  Parts:  Menu, Search

  ❯ 1. Submit answers
    2. Cancel

  ↑/↓ to navigate · ←/→ to switch · enter to select · esc to cancel
";
    pub const PLAN: &str = "\
  Step one
[PLAN]
   Would you like to proceed?

   ❯ 1. Yes, and switch to BYPASS PERMISSIONS (no further prompts) for this session
     2. Yes, manually approve edits
     3. Tell Claude what to change
        shift+tab to approve with this feedback

   ctrl+g to edit in Editor · ~…/calm-lake-of-f00.md · esc to cancel
";

    pub fn form(text: &str) -> Form {
        parse(&frame(100, text)).unwrap()
    }

    fn refused(text: &str) {
        assert_eq!(parse(&frame(100, text)), None, "{text}");
    }

    #[test]
    fn a_single_choice_keeps_labels_and_descriptions_apart() {
        let form = form(SINGLE);
        assert_eq!((form.kind, form.cursor), (Kind::Single, 0));
        assert_eq!(
            (form.title.as_str(), form.question.as_str()),
            ("午饭", "今天吃什么？")
        );
        assert_eq!(form.options.len(), 3);
        assert_eq!(form.options[1].label, "Rice, with beans");
        assert_eq!(form.options[1].detail, "Ready in ten minutes");
        assert!(!form.typed && !form.switches);
    }

    #[test]
    fn several_choices_have_boxes_and_a_button() {
        let form = form(MULTIPLE);
        assert_eq!((form.kind, form.cursor), (Kind::Multiple, 1));
        let checked: Vec<_> = form.options.iter().map(|o| o.checked).collect();
        assert_eq!(checked, [true, false, false]);
        assert_eq!(form.finish, "Submit");
    }

    #[test]
    fn the_name_of_the_conversation_can_stand_below() {
        for dialog in [SINGLE, TABS, SUBMIT, PLAN] {
            let form = parse(&frame(48, dialog));
            assert!(form.is_some());
            for name in ["Short", "修复 菜单"] {
                let border = "─".repeat(48 - 3 - name.width());
                let named = format!("{dialog}{border} {name} ─\n");
                assert_eq!(parse(&frame(48, &named)), form, "{named}");
            }
            // Only one full border is such a name.
            for other in ["─── Short ─\n".into(), format!("{}\n", "─".repeat(48))] {
                refused(&format!("{dialog}{other}"));
            }
        }
    }

    #[test]
    fn typed_text_replaces_the_last_option() {
        let text = MULTIPLE
            .replace("❯ 2.", "  2.")
            .replace("    3. [ ] Type something else", "  ❯ 3. [✔] a, b")
            .replace(
                "space to toggle",
                "enter to confirm · ctrl+g to edit in Editor",
            );
        let form = form(&text);
        assert!(form.typed && form.options[2].checked);
        assert_eq!((form.options[2].label.as_str(), form.cursor), ("a, b", 2));
        let button = MULTIPLE
            .replace("❯ 2.", "  2.")
            .replace("       Submit", "  ❯    Submit");
        assert_eq!(self::form(&button).cursor, 3);
    }

    #[test]
    fn tabs_show_the_current_question_and_what_is_answered() {
        let form = form(TABS);
        assert_eq!(form.tab, 0);
        let tabs: Vec<_> = form
            .tabs
            .iter()
            .map(|t| (t.label.as_str(), t.answered))
            .collect();
        assert_eq!(tabs, [("Color", true), ("Parts", false), ("Submit", false)]);
        assert_eq!(form.options[1].label, "Dark");
        assert!(form.options[1].checked && !form.options[0].checked && form.switches);
        // Without a color of its own the tick is part of the label.
        let form = self::form(&TABS.replace("< ✔>", " ✔"));
        assert_eq!(form.options[1].label, "Dark ✔");
    }

    #[test]
    fn a_tab_with_wide_letters_is_one_tab() {
        let text = TABS.replace("{ Color ✔ }  Parts ", " Color ✔  { 颜色 ✔ }");
        let form = form(&text);
        assert_eq!((form.tab, form.tabs[1].label.as_str()), (1, "颜色"));
        assert!(form.tabs[1].answered && form.options[1].checked);
        let two = text.replace(" Submit", "{ Submit }");
        refused(&two);
    }

    #[test]
    fn the_last_page_lists_the_answers() {
        let form = form(SUBMIT);
        assert_eq!((form.kind, form.tab), (Kind::Submit, 2));
        assert_eq!(form.answers[1], ("Parts".into(), "Menu, Search".into()));
        assert!(form.sends(1, &["Menu", "Search"]) && form.sends(1, &["Menu, Search"]));
        // Spaces and quotation marks can be part of an answer.
        assert!(!form.sends(1, &["Menu", "Sea rch"]) && !form.sends(1, &["Menu", "\"Search\""]));
        let quoted = self::form(&SUBMIT.replace("Menu, Search", "\"Menu, Search\""));
        assert!(quoted.sends(1, &["Menu, Search"]) && !quoted.sends(1, &["Menu", "Search"]));
        // Every box of the page was cleared, or another one is chosen.
        assert!(!form.sends(1, &[]) && !form.sends(1, &["Menu"]));
        let open = self::form(&SUBMIT.replace("Menu, Search", "Not answered"));
        assert!(open.sends(1, &[]) && !open.sends(1, &["Menu"]));
        refused(&SUBMIT.replace("  Parts:  Menu, Search\n", ""));
        refused(&SUBMIT.replace("Submit answers", "Send"));
    }

    #[test]
    fn a_plan_names_its_file_and_the_shortcut() {
        let form = form(PLAN);
        assert_eq!(
            (form.kind, form.file.as_str()),
            (Kind::Plan, "~…/calm-lake-of-f00.md")
        );
        assert_eq!(form.approve, "shift+tab to approve with this feedback");
        assert_eq!(form.options.len(), 3);
        let typed = self::form(&PLAN.replace("Tell Claude what to change", "Use tabs"));
        assert!(typed.typed && typed.options[2].label == "Use tabs");
        refused(&PLAN.replace("calm-lake-of-f00.md", "calm-lake"));
        // Another width shows more or less of the same path.
        let other = |path| self::form(&PLAN.replace("~…/calm-lake-of-f00.md", path));
        assert_eq!(other("…f00.md").file, "…f00.md");
        assert!(form.same_page(&other("…f00.md")));
        assert!(form.same_page(&other("~/.claude/plans/calm-lake-of-f00.md")));
        assert!(!form.same_page(&other("…f01.md")));
    }

    #[test]
    fn a_question_can_stand_without_a_bar() {
        let form = form(&SINGLE.replace("│ ", ""));
        assert_eq!(form.question, "今天吃什么？");
        assert!(form.same_page(&self::form(SINGLE)));
        // One row with a bar and one without could be something else.
        refused(&SINGLE.replace("  ❯ 1.", "  Sure?\n  ❯ 1."));
    }

    #[test]
    fn the_footer_depends_on_the_row_and_the_width() {
        let (navigate, select) = ("↑/↓ to navigate · ", "enter to select");
        let submit = "enter to submit · ctrl+g to edit in Editor";
        let typing = SINGLE.replace(select, submit);
        assert_eq!(form(&typing), form(SINGLE));
        let narrow = typing
            .replace(navigate, "")
            .replace("esc to ", "esc to\n  ");
        assert_eq!(form(&narrow), form(SINGLE));
        assert_eq!(form(&TABS.replace(navigate, "")), form(TABS));
        assert_eq!(form(&SUBMIT.replace(navigate, "")), form(SUBMIT));
        refused(&SINGLE.replace(select, "enter to erase"));
        refused(
            &SINGLE
                .replace(navigate, "")
                .replace("enter to select · ", ""),
        );
        refused(&SINGLE.replace(" · esc to cancel", ""));
    }

    #[test]
    fn plan_mode_can_name_its_file_above_a_question() {
        let path = "[RULE]\n  Planning: /home/me/.claude/plans/calm-\n  lake-of-f00.md\n\n";
        let form = form(&SINGLE.replace("[RULE]\n", path));
        assert_eq!(form.question, "今天吃什么？");
        refused(&SINGLE.replace("[RULE]\n", "[RULE]\n  Planned: /a.md\n\n"));
        refused(&SINGLE.replace("[RULE]\n", "[RULE]\n  Planning: soon\n\n"));
    }

    #[test]
    fn narrow_rows_are_joined_and_unclear_ones_refused() {
        let text = "\
[RULE]
  Ask · Food

  │ 今天晚上我们一起吃什么呢
  │ ？
  ❯ 1. Rice
       With beans and a lot of
       green pepper
    2. Bread
       Fresh
    3. Type something else

  ↑/↓ to navigate · enter to
  select · esc to cancel
";
        let form = parse(&frame(32, text)).unwrap();
        assert_eq!(form.question, "今天晚上我们一起吃什么呢？");
        assert_eq!(
            form.options[0].detail,
            "With beans and a lot of green pepper"
        );
        // The label reaches the edge, so the next row could belong to it.
        let long = text.replace("1. Rice", "1. Rice from the big");
        assert_eq!(parse(&frame(32, &long)), None);
    }

    #[test]
    fn typed_text_needs_a_row_that_was_empty_before() {
        let empty = form(SINGLE);
        let typed = form(&SINGLE.replace("Type something else", "Soup"));
        assert!(!TextRows::default().admit(&typed));
        let mut rows = TextRows::default();
        assert!(rows.admit(&empty) && rows.admit(&typed));
        // Another dialog starts again.
        assert!(!rows.admit(&form(&TABS.replace("Type something else", "Red"))));
        assert!(!rows.admit(&typed));
    }

    #[test]
    fn a_plan_that_can_drop_all_prompts_is_handled_with_care() {
        let plan = form(PLAN);
        assert_eq!((plan.start(None), plan.start(Some(2))), (1, 2));
        assert!(!plan.approves_with_text());
        let safe = form(&PLAN.replace("BYPASS PERMISSIONS", "auto mode"));
        assert!(safe.approves_with_text() && safe.start(None) == 1);
        for label in [
            "Yes, auto-accept edits",
            "Yes, clear context and auto-accept edits",
        ] {
            let text = PLAN.replace("Yes, manually approve edits", label);
            let plan = form(&text);
            assert!(plan.options[1].warns(), "{label}");
            assert!(!plan.options[2].warns() && plan.start(None) == 2);
        }
        assert!(!form(SINGLE).approves_with_text());
    }

    #[test]
    fn another_width_or_choice_leaves_the_page_the_same() {
        let wide = SINGLE.replace("今天吃什么？", "What would you like to eat today?");
        let narrow = wide
            .replace("like to eat", "like to\n  │ eat")
            .replace("enter to select", "enter to\n  select");
        let narrow = parse(&frame(44, &narrow)).unwrap();
        assert!(form(&wide).same_page(&narrow));
        let (first, last) = (form(TABS), form(SUBMIT));
        assert!(first.same_dialog(&last) && !first.same_page(&last));
        assert!(!first.same_dialog(&form(SINGLE)));
    }

    #[test]
    fn other_names_of_the_tabs_belong_to_another_dialog() {
        let named = |name: &str| form(&TABS.replace(" Parts ", &format!(" {name} ")));
        let staging = named("Staging");
        let production = named("Production");
        assert!(!staging.same_page(&production) && !staging.same_dialog(&production));
        // An answer and another width leave the dialog the same.
        for name in ["Staging ✔", "Stag…", "Stag… ✔"] {
            let later = named(name);
            assert!(
                staging.same_page(&later) && later.same_page(&staging),
                "{name}"
            );
        }
        assert!(!named("Stag…").same_page(&production));
    }

    #[test]
    fn unknown_and_cut_dialogs_are_refused() {
        refused(&SINGLE.replace("[RULE]\n", ""));
        refused(&SINGLE.replace("  ❯ 1.", "    1."));
        refused(&SINGLE.replace("    2.", "    3."));
        refused(&SINGLE.replace("    2.", "  ❯ 2."));
        refused(&SINGLE.replace("enter to select", "n to add notes"));
        refused(&SINGLE.replace("Ready in ten", "Ready   │ in ten"));
        refused(&SINGLE.replace("       Ready", "     Ready"));
        refused(&SINGLE.replace("something else\n", "something else\n       More\n"));
        refused(&MULTIPLE.replace("       Submit\n", ""));
        refused(&MULTIPLE.replace("[ ] Editor", "Editor"));
        refused(&TABS.replace("{ Color ✔ }", " Color ✔ "));
        refused(&format!("{SINGLE}\n  Another line\n"));
        let mut scrolled = frame(100, SINGLE);
        scrolled.offset = 1;
        assert_eq!(parse(&scrolled), None);
    }
}
