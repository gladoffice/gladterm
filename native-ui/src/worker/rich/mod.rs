//! Paint metadata is private to the client. Projection runs once on a validated
//! worker reply, never during a mouse drag or while painting a GPUI row.
pub(crate) mod diff;
pub(super) mod markdown;
pub mod syntax;

use gladterm_plugin::{Block, Link, Screen, SectionKind};
use std::{borrow::Cow, ops::Range};

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Emphasis {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Marker {
    Bullet,
    Quote,
    Task(bool),
    /// A whole line such as `---`.
    Rule,
}

/// Text with a place of its own before the rest of the line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slot {
    /// The number of a list item with its delimiter.
    Number,
    /// The spaces before text of a list item or a nested one.
    Indent(Inset),
}

/// The list items around a line, by the kind of their markers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Inset {
    pub bullets: u8,
    pub numbers: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ink {
    Marker(Marker),
    Slot(Slot),
    Inline(Emphasis),
    Keyword,
    Function,
    Type,
    String,
    Number,
    Comment,
    Property,
    Deleted,
    Inserted,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gutter {
    Code(usize),
    Patch {
        line: usize,
        added: bool,
    },
    Table([pulldown_cmark::Alignment; 8], [u8; 8]),
    Hunk,
    Diff {
        old: Option<usize>,
        new: Option<usize>,
    },
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Line {
    pub display: Option<Box<Block>>,
    pub spans: Vec<(Range<usize>, Ink)>,
    pub gutter: Option<Gutter>,
    /// Belongs to a fenced block, whatever its gutter shows.
    pub code: bool,
    /// The list items around a fenced block.
    pub inset: Inset,
}

fn language(lang: &str) -> Option<&str> {
    (lang.len() <= 32
        && lang
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_+.-#".contains(&b)))
    .then_some(lang)
}

/// The links of a text in bytes. Their offsets count Unicode scalar values.
pub(crate) fn links(block: &Block) -> Vec<Range<usize>> {
    let mut chars = block.text.char_indices();
    let mut scalar = 0;
    let mut at = |target| {
        while scalar < target {
            chars.next();
            scalar += 1;
        }
        chars.offset()
    };
    let bounds = block.links.iter().map(|link| link.bounds());
    bounds.map(|(start, end)| at(start)..at(end)).collect()
}

/// The columns of spaces and tabs before a line, and the rest of it.
fn indentation(text: &str) -> (usize, &str) {
    let mut columns = 0;
    for (at, c) in text.char_indices() {
        columns += match c {
            ' ' => 1,
            '\t' => 4 - columns % 4,
            _ => return (columns, &text[at..]),
        };
    }
    (columns, "")
}

/// A line of code without the indentation of its fence.
pub(crate) fn unindent<'a>(fence: &str, code: &'a str) -> &'a str {
    let (limit, _) = indentation(fence);
    let mut columns = 0;
    for (at, c) in code.char_indices() {
        columns += match c {
            ' ' => 1,
            '\t' => 4 - columns % 4,
            _ => return &code[at..],
        };
        // A tab that reaches further stays.
        if columns > limit {
            return &code[at..];
        }
    }
    ""
}

/// The code of a fence as its box shows it.
fn unindented<'a>(fence: &str, code: &'a [Block]) -> Cow<'a, [Block]> {
    if !fence.starts_with([' ', '\t']) {
        return code.into();
    }
    let blocks = code.iter().map(|block| {
        let text = unindent(fence, &block.text);
        // Indentation is ASCII, so bytes and characters are the same.
        let cut = block.text.len() - text.len();
        let links = block.links.iter().map(|link| {
            let (start, end) = link.bounds();
            Link::Copy(start.saturating_sub(cut), end.saturating_sub(cut))
        });
        Block {
            text: text.into(),
            style: block.style.clone(),
            links: links.filter(|link| link.bounds().1 > 0).collect(),
        }
    });
    blocks.collect()
}

// A CommonMark fence opener. Inside a list item, `column` is the indentation
// of the item's content, which its closing fence may share. `item` tells that
// the marker of the item is on the same line. `quote` counts the block quotes
// around both.
struct Fence<'a> {
    mark: char,
    len: usize,
    quote: usize,
    column: usize,
    item: bool,
    info: &'a str,
}

impl<'a> Fence<'a> {
    /// `column` is that of the list item above, as `Items` counts it.
    fn open(mut text: &'a str, column: usize) -> Option<Self> {
        let mut quote = 0;
        while let Some(rest) = unquote(text) {
            text = rest;
            quote += 1;
        }
        let (indent, line) = indentation(text);
        let column = if quote == 0 { column } else { 0 };
        if indent > column + 3 {
            return None;
        }
        let item = list_item(line);
        let body = item.unwrap_or(line);
        let mark = body.chars().next().filter(|c| matches!(c, '`' | '~'))?;
        let info = body.trim_start_matches(mark);
        let len = body.len() - info.len();
        (len >= 3 && !(mark == '`' && info.contains('`'))).then(|| Self {
            mark,
            len,
            quote,
            column: item.map_or(column.min(indent), |_| indent + line.len() - body.len()),
            item: item.is_some(),
            info: info.trim(),
        })
    }

    // The line's text inside the fence's quotes, or None after they end.
    fn inner<'b>(&self, text: &'b str) -> Option<&'b str> {
        (0..self.quote).try_fold(text, |text, _| unquote(text))
    }

    fn closed_by(&self, text: &str) -> bool {
        let Some(text) = self.inner(text) else {
            return false;
        };
        let (indent, line) = indentation(text);
        let rest = line.trim_start_matches(self.mark);
        indent <= self.column + 3
            && line.len() - rest.len() >= self.len
            && rest.trim_matches([' ', '\t']).is_empty()
    }

    /// Whether a line stands outside of the item around the fence.
    fn left_by(&self, text: &str) -> bool {
        let (indent, line) = indentation(text);
        indent < self.column && !line.trim().is_empty()
    }

    /// Whether the next item ends the fence. Other text outside of the item can
    /// be code without indentation, which many write.
    fn ended_by(&self, text: &str) -> bool {
        self.quote == 0 && self.left_by(text) && list_item(indentation(text).1).is_some()
    }

    fn language(&self) -> &'a str {
        self.info
            .split(|c: char| c == ',' || c.is_whitespace())
            .next()
            .and_then(language)
            .unwrap_or_default()
    }
}

/// Counts the lines at `start`, possibly cut mid-line, that belong to a fence
/// opened above it. The closing fence is one of them.
pub(super) fn carried(body: &str, start: usize) -> usize {
    let mut open: Option<Fence> = None;
    let (mut at, mut count) = (0, 0);
    let mut items = Items::default();
    for raw in body.split_inclusive('\n') {
        let line = raw.lines().next().unwrap_or_default();
        let inside = (open.as_ref()).is_some_and(|f| f.inner(line).is_some() && !f.ended_by(line));
        if inside {
            open = open.filter(|f| !f.closed_by(line));
        } else if at >= start {
            break;
        } else {
            open = Fence::open(line, items.column);
            items.pass(line);
        }
        at += raw.len();
        if at > start && (inside || open.is_some()) {
            count += 1;
        }
    }
    count
}

fn unquote(text: &str) -> Option<&str> {
    let line = text.trim_start_matches(' ');
    if text.len() - line.len() > 3 {
        return None;
    }
    let rest = line.strip_prefix('>')?;
    Some(rest.strip_prefix(' ').unwrap_or(rest))
}

fn list_item(line: &str) -> Option<&str> {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let rest = match digits {
        0 => line.strip_prefix(['-', '+', '*']),
        1..=9 => line[digits..].strip_prefix(['.', ')']),
        _ => None,
    }?;
    let body = rest.trim_start_matches(' ');
    (1..=4).contains(&(rest.len() - body.len())).then_some(body)
}

/// The list items that the next line can belong to.
#[derive(Default)]
struct Items {
    /// Where the marker and the text of each item start, and whether it has a
    /// number, from the outermost.
    open: Vec<(usize, usize, bool)>,
    /// Where the text of the last item starts, or 0 outside of lists. Nested
    /// items and paragraphs can be indented by up to three more spaces. More
    /// than that is code.
    column: usize,
}

/// What the lines above say about the next one.
#[derive(Clone, Copy, Default)]
struct Above {
    /// The `column` of the items.
    column: usize,
    inset: Inset,
    /// Whether dashes would underline the line above and are no rule.
    paragraph: bool,
}

impl Items {
    /// Go on below a line. Returns the items around it, without its own.
    fn pass(&mut self, text: &str) -> Inset {
        let (indent, line) = indentation(text);
        if line.trim().is_empty() || indent > self.column + 3 {
            return Inset::default();
        }
        // Below "10." many write three spaces instead of four.
        let inside = self
            .open
            .iter()
            .take_while(|(at, ..)| at + 2 <= indent)
            .count();
        self.open.truncate(inside);
        let numbers = self.open.iter().filter(|item| item.2).count();
        let inset = Inset {
            bullets: (inside - numbers).min(99) as u8,
            numbers: numbers.min(99) as u8,
        };
        self.column = if let Some(body) = list_item(line) {
            let column = indent + line.len() - body.len();
            let numbered = line.starts_with(|c: char| c.is_ascii_digit());
            self.open.push((indent, column, numbered));
            column
        } else if inside == 0 {
            0
        } else {
            // Text of an outer item ends the inner ones.
            let mut columns = self.open.iter().rev().map(|(_, column, _)| *column);
            columns.find(|c| *c <= indent).unwrap_or(indent)
        };
        inset
    }
}

#[derive(Default)]
pub(super) struct Painter {
    syntax: syntax::Syntax,
    messages: std::collections::HashMap<String, (Vec<Block>, Vec<Line>)>,
}

impl Painter {
    pub fn chat(&mut self, doc: &Screen) -> Vec<Line> {
        let mut previous = std::mem::take(&mut self.messages);
        let mut lines = Vec::new();
        // Keep the plain path allocation-free. Section ranges have already
        // been checked for ordering, overlap and bounds by the host.
        let mut next = 0;
        for section in &doc.sections {
            let start = section.start;
            let end = start + section.count;
            self.prose(doc, next..start, false, &mut lines);
            lines.resize_with(end, Line::default);
            let blocks = &doc.blocks[start..end];
            match section.kind {
                SectionKind::Code => {
                    self.syntax
                        .paint(&section.title, blocks, &mut lines[start..end])
                }
                SectionKind::Diff => diff::decorate(blocks, &mut lines[start..end]),
                SectionKind::Card
                    if ["message-", "user-"]
                        .iter()
                        .any(|said| section.id.starts_with(said))
                        || section.id.starts_with(super::PLAN) =>
                {
                    let cached = previous
                        .remove(&section.id)
                        .filter(|(old, _)| old == blocks);
                    let entry = if let Some((old, projected)) = cached {
                        lines[start..end].clone_from_slice(&projected);
                        (old, projected)
                    } else {
                        let reply = section.id.starts_with("message-");
                        self.prose(doc, start..end, reply, &mut lines);
                        // A trimmed reply can start inside a fence. The agent
                        // styles those lines as code. Parse only what follows.
                        let carried = blocks.iter().take_while(|b| b.style == "code").count();
                        let (code, rest) = lines[start..end].split_at_mut(carried);
                        for (n, line) in code.iter_mut().enumerate() {
                            line.code = true;
                            line.gutter = Some(Gutter::Code(n + 1));
                        }
                        markdown::tables(&blocks[carried..], rest);
                        (blocks.to_vec(), lines[start..end].to_vec())
                    };
                    self.messages.insert(section.id.clone(), entry);
                }
                SectionKind::Card | SectionKind::Activity { .. } => {
                    self.prose(doc, start..end, false, &mut lines)
                }
            }
            next = end;
        }
        self.prose(doc, next..doc.blocks.len(), false, &mut lines);
        self.syntax.finish_frame();
        lines
    }

    /// The last fence of a `reply` can still be open.
    fn prose(&mut self, doc: &Screen, range: Range<usize>, reply: bool, lines: &mut Vec<Line>) {
        let mut i = range.start;
        let mut items = Items::default();
        let mut paragraph = false;
        while i < range.end {
            let block = &doc.blocks[i];
            if block.style == "markdown"
                || matches!(block.style.as_str(), "body" | "title" | "label")
            {
                let above = Above {
                    column: items.column,
                    inset: items.pass(&block.text),
                    paragraph,
                };
                paragraph = items.column == 0
                    && !block.text.trim().is_empty()
                    && !block.text.starts_with(['#', '>', '|']);
                if let Some(fence) = Fence::open(&block.text, above.column) {
                    paragraph = false;
                    // Event cards retain their original fences for whole-card
                    // copy. Never pair a fence with a different message.
                    let start = i + 1;
                    let rest = &doc.blocks[start..range.end];
                    let count = rest.iter().position(|b| {
                        fence.closed_by(&b.text)
                            || fence.ended_by(&b.text)
                            || fence.inner(&b.text).is_none()
                    });
                    let closed = count.is_some_and(|n| fence.closed_by(&rest[n].text));
                    if count.is_some_and(|n| fence.inner(&rest[n].text).is_none()) {
                        // The quote ended first. This line is not part of it.
                        i = start + count.unwrap();
                        continue;
                    }
                    let mut count = count.unwrap_or(rest.len());
                    if !closed {
                        // An open fence ends with its item.
                        let code = &rest[..count];
                        let left = code.iter().position(|b| fence.left_by(&b.text));
                        count = left.unwrap_or(count);
                    }
                    let next = start + count;
                    if !closed && next < range.end {
                        let code = rest[..count].iter();
                        let blank = code.rev().take_while(|b| b.text.trim().is_empty());
                        count -= blank.count();
                    }
                    let end = start + count;
                    // A header would hide the quote or list marker before a
                    // nested fence.
                    if fence.quote == 0
                        && !fence.item
                        && end > start
                        && (closed && doc.blocks[end].links.is_empty() || !closed && reply)
                    {
                        lines.resize_with(lines.len().max(end), Line::default);
                        let title = if fence.info.is_empty() {
                            "Source"
                        } else {
                            fence.info
                        };
                        let mut label = super::paragraph(title.into(), "label");
                        label.links.truncate(block.links.len());
                        lines[i].display = Some(Box::new(label));
                        for (n, line) in lines[start..end].iter_mut().enumerate() {
                            line.code = true;
                            line.gutter = Some(Gutter::Code(n + 1));
                        }
                        let code = unindented(&block.text, &doc.blocks[start..end]);
                        // A reply adds to open code many times. Its colors can wait.
                        if closed {
                            self.syntax
                                .paint(fence.language(), &code, &mut lines[start..end]);
                            lines.resize_with(lines.len().max(end + 1), Line::default);
                            lines[end].display = Some(Box::new(Block {
                                text: String::new(),
                                style: "body".into(),
                                links: vec![],
                            }));
                        }
                        if let Cow::Owned(code) = code {
                            for (line, block) in lines[start..end].iter_mut().zip(code) {
                                line.display = Some(Box::new(block));
                            }
                        }
                        for line in &mut lines[i..end + usize::from(closed)] {
                            line.inset = above.inset;
                        }
                    }
                    i = next + usize::from(closed);
                    continue;
                }
                if let Some(line) = markdown::project(block, above) {
                    lines.resize_with(lines.len().max(i + 1), Line::default);
                    lines[i] = line;
                }
            }
            i += 1;
        }
    }
}

/// The lines of a prompt that only the window knows, as the worker would show them.
pub fn prompt(text: &str) -> Vec<(Block, Line)> {
    let text = super::prompt_text(text);
    let blocks = text
        .split('\n')
        .map(|line| super::paragraph(line.into(), "body"));
    let mut doc = Screen {
        blocks: blocks.collect(),
        ..Screen::default()
    };
    super::limit_links(&mut doc, 1);
    let mut lines = Vec::new();
    Painter::default().prose(&doc, 0..doc.blocks.len(), false, &mut lines);
    lines.resize_with(doc.blocks.len(), Line::default);
    markdown::tables(&doc.blocks, &mut lines);
    doc.blocks.into_iter().zip(lines).collect()
}

#[cfg(test)]
mod tests;
