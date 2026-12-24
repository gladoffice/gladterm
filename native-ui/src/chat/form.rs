//! Read a dialog of Claude Code from the live screen. The parser accepts only
//! layouts it knows completely. For everything else Chat shows the original
//! prompt, so no guess can reach the program.
use crate::wire::{Frame, Run};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// The row that takes typed text, before the user types.
pub const TYPE_ELSE: &str = "Type something else";
pub const TELL_CLAUDE: &str = "Tell Claude what to change";
const TICK: &str = "✔";
/// Claude wraps a few columns before the right edge. A word that ends inside
/// this margin says nothing about whether the line was wrapped.
const MARGIN: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Single,
    Multiple,
    /// The answers of several questions before they are sent.
    Submit,
    Plan,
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
}

#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    pub kind: Kind,
    pub title: String,
    /// Empty for a single question. The last tab is the submit page.
    pub tabs: Vec<Tab>,
    pub tab: usize,
    pub question: String,
    pub options: Vec<Choice>,
    /// The option with the arrow, or the row below the options.
    pub cursor: usize,
    /// The last option holds text of the user.
    pub typed: bool,
    /// The row below several choices: Next or Submit.
    pub finish: String,
    pub answers: Vec<(String, String)>,
    /// The name of the plan file.
    pub file: String,
    /// What Shift+Tab does in a plan approval, in the words of the dialog.
    pub approve: String,
    /// The arrow keys change the tab now.
    pub switches: bool,
}

impl Form {
    /// The option that takes typed text.
    pub fn text_row(&self) -> Option<usize> {
        (self.kind != Kind::Submit).then(|| self.options.len() - 1)
    }

    /// Whether both show the same page, whatever is chosen on it.
    pub fn same_page(&self, other: &Self) -> bool {
        let labels = |form: &Self| {
            let fixed = form.text_row().unwrap_or(form.options.len());
            let options = form.options[..fixed].iter();
            options
                .map(|o| (o.label.clone(), o.detail.clone()))
                .collect::<Vec<_>>()
        };
        self.kind == other.kind
            && self.title == other.title
            && self.tab == other.tab
            && self.tabs.len() == other.tabs.len()
            && self.question == other.question
            && self.answers == other.answers
            && self.file == other.file
            && self.options.len() == other.options.len()
            && labels(self) == labels(other)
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
        let mut text = String::new();
        let mut column = 0;
        for run in runs {
            text.extend(std::iter::repeat_n(' ', run.0.saturating_sub(column)));
            text.push_str(&run.1);
            column = run.0 + run.5;
        }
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

pub fn parse(f: &Frame) -> Option<Form> {
    if f.exit.is_some() || f.offset != 0 {
        return None;
    }
    let lines: Vec<_> = f.lines.iter().map(|runs| Line::new(runs)).collect();
    let last = lines.iter().rposition(|line| !line.blank())?;
    let foot = lines[..last].iter().rposition(Line::blank)? + 1;
    let indent = lines[foot].indent;
    if lines[foot..=last].iter().any(|line| line.indent != indent) {
        return None;
    }
    let mut footer = String::new();
    for line in &lines[foot..=last] {
        join(&mut footer, line.body());
    }
    let above = &lines[..foot - 1];
    let divider = above.iter().rposition(|line| {
        line.text.trim_start().chars().all(|c| c == '─') && line.end > f.cols / 2
    })?;
    let body = &above[divider + 1..];
    match (lines[divider].indent, indent) {
        (0, 2) if lines[divider].end + 1 >= f.cols => ask(body, &Footer::ask(&footer)?, f.cols),
        (2, 3) => plan(body, &footer, f.cols),
        _ => None,
    }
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
        let hints = text
            .strip_prefix("↑/↓ to navigate · ")?
            .strip_suffix("esc to cancel")?;
        for part in hints.split_terminator(" · ") {
            match part {
                "←/→ to switch" => footer.switches = true,
                "space to toggle" => footer.toggles = true,
                "enter to select" | "enter to confirm" => {}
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
        kind: Kind::Single,
        title: String::new(),
        tabs: Vec::new(),
        tab: 0,
        question: String::new(),
        options: Vec::new(),
        cursor: 0,
        typed: false,
        finish: String::new(),
        answers: Vec::new(),
        file: String::new(),
        approve: String::new(),
        switches: footer.switches,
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
    let bar = form.tabs.is_empty();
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
    let marked: Vec<_> = head
        .runs
        .iter()
        .filter(|run| run.3 != normal && !run.1.trim().is_empty())
        .collect();
    let [current] = marked[..] else {
        return None;
    };
    let mut tabs = Vec::new();
    let mut found = None;
    let mut column = head.indent + 3;
    for part in head.body().strip_prefix("Ask")?.split("  ") {
        let label = part.trim();
        if !label.is_empty() {
            let start = column + part.width() - part.trim_start().width();
            if (current.0..current.0 + current.5).contains(&start) {
                if current.1.trim() != label {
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
        // Spaces inside could be a second column, such as a preview.
        (!label.starts_with(' ') && plain(label)).then_some(Self {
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
    let mut starts = Vec::new();
    for (i, line) in rows.iter().enumerate() {
        if let Some(item) = Item::read(line, base) {
            if item.number != starts.len() + 1 {
                return None;
            }
            starts.push((i, item));
        } else if starts.is_empty() || line.blank() || !plain(line.body()) {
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
    let aligned = list
        .iter()
        .all(|(item, below)| below.iter().all(|line| line.indent == item.column));
    (list.len() > 1 && aligned).then_some(list)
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
        if !boxes
            && let [.., before, tick] = rows[at].runs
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
                detail: String::new(),
                checked,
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

fn plan(body: &[Line], footer: &str, cols: usize) -> Option<Form> {
    let mut parts = footer.split(" · ");
    let (edit, path, cancel) = (parts.next()?, parts.next()?, parts.next()?);
    if !edit.starts_with("ctrl+g to edit in ")
        || cancel != "esc to cancel"
        || parts.next().is_some()
    {
        return None;
    }
    let file = path.rsplit(['/', '\\']).next()?;
    if !file.ends_with(".md") || file.contains(char::is_whitespace) {
        return None;
    }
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
        options.push(choice(wrapped(rows, at, item, label, cols)?));
        at += 1 + below.len();
    }
    let typed = options.last()?.label != TELL_CLAUDE;
    Some(Form {
        kind: Kind::Plan,
        title: String::new(),
        tabs: Vec::new(),
        tab: 0,
        question: paragraph(question.iter().map(|line| (line, line.body())), cols),
        options,
        cursor,
        typed,
        finish: String::new(),
        answers: Vec::new(),
        file: file.to_owned(),
        approve,
        switches: false,
    })
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// `{…}` is inverse and `<…>` has a color of its own. Rows end with a blank.
    pub fn frame(cols: usize, text: &str) -> Frame {
        let line = |text: &str| -> Vec<Run> {
            let mut runs = Vec::new();
            let mut column = 0;
            for part in text.split_inclusive(['{', '}', '<', '>']) {
                let (part, end) = match part.char_indices().next_back() {
                    Some((at, c)) if "{}<>".contains(c) => (&part[..at], Some(c)),
                    _ => (part, None),
                };
                let (fg, bg) = match end {
                    Some('}') => (0x111111, 0xffeeee),
                    Some('>') => (0x4eba65, 0x111111),
                    _ => (0xffeeee, 0x111111),
                };
                if !part.is_empty() {
                    let width = part.width();
                    runs.push(Run(
                        column,
                        part.to_owned().into(),
                        fg,
                        bg,
                        0,
                        width,
                        [None; 2],
                    ));
                    column += width;
                }
            }
            runs
        };
        let rule = |mark: char, width| mark.to_string().repeat(width);
        let text = text
            .replace("[RULE]", &rule('─', cols))
            .replace("[PLAN]", &format!("  {}", rule('─', cols - 4)));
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
    fn the_last_page_lists_the_answers() {
        let form = form(SUBMIT);
        assert_eq!((form.kind, form.tab), (Kind::Submit, 2));
        assert_eq!(form.answers[1], ("Parts".into(), "Menu, Search".into()));
        refused(&SUBMIT.replace("  Parts:  Menu, Search\n", ""));
        refused(&SUBMIT.replace("Submit answers", "Send"));
    }

    #[test]
    fn a_plan_names_its_file_and_the_shortcut() {
        let form = form(PLAN);
        assert_eq!(
            (form.kind, form.file.as_str()),
            (Kind::Plan, "calm-lake-of-f00.md")
        );
        assert_eq!(form.approve, "shift+tab to approve with this feedback");
        assert_eq!(form.options.len(), 3);
        let typed = self::form(&PLAN.replace("Tell Claude what to change", "Use tabs"));
        assert!(typed.typed && typed.options[2].label == "Use tabs");
        refused(&PLAN.replace("calm-lake-of-f00.md", "calm-lake"));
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
