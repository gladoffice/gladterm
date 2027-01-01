//! Paint metadata is private to the client. Projection runs once on a validated
//! worker reply, never during a mouse drag or while painting a GPUI row.
pub(crate) mod diff;
pub(super) mod markdown;
pub mod syntax;

use gladterm_plugin::{Block, Screen, SectionKind};
use std::ops::Range;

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
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ink {
    Marker(Marker),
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
}

fn language(lang: &str) -> Option<&str> {
    (lang.len() <= 32
        && lang
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_+.-#".contains(&b)))
    .then_some(lang)
}

// A CommonMark fence opener. Inside a list item, `column` is the indentation
// of the item's content, which its closing fence may share. `quote` counts the
// block quotes around both.
struct Fence<'a> {
    mark: char,
    len: usize,
    quote: usize,
    column: usize,
    info: &'a str,
}

impl<'a> Fence<'a> {
    fn open(mut text: &'a str) -> Option<Self> {
        let mut quote = 0;
        while let Some(rest) = unquote(text) {
            text = rest;
            quote += 1;
        }
        let line = text.trim_start_matches(' ');
        if text.len() - line.len() > 3 {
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
            column: item.map_or(0, |_| text.len() - body.len()),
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
        let line = text.trim_start_matches(' ');
        let rest = line.trim_start_matches(self.mark);
        text.len() - line.len() <= self.column + 3
            && line.len() - rest.len() >= self.len
            && rest.trim_matches([' ', '\t']).is_empty()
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
    for raw in body.split_inclusive('\n') {
        let line = raw.lines().next().unwrap_or_default();
        let inside = open.as_ref().is_some_and(|f| f.inner(line).is_some());
        if inside {
            open = open.filter(|f| !f.closed_by(line));
        } else if at >= start {
            break;
        } else {
            open = Fence::open(line);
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
            self.prose(doc, next..start, &mut lines);
            lines.resize_with(end, Line::default);
            let blocks = &doc.blocks[start..end];
            match section.kind {
                SectionKind::Code => {
                    self.syntax
                        .paint(&section.title, blocks, &mut lines[start..end])
                }
                SectionKind::Diff => diff::decorate(blocks, &mut lines[start..end]),
                SectionKind::Card
                    if section.id.starts_with("message-")
                        || section.id.starts_with(super::PLAN) =>
                {
                    let cached = previous
                        .remove(&section.id)
                        .filter(|(old, _)| old == blocks);
                    let entry = if let Some((old, projected)) = cached {
                        lines[start..end].clone_from_slice(&projected);
                        (old, projected)
                    } else {
                        self.prose(doc, start..end, &mut lines);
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
                // The programs show a prompt as the user wrote it.
                SectionKind::Card if section.id.starts_with("user-") => {}
                SectionKind::Card | SectionKind::Activity { .. } => {
                    self.prose(doc, start..end, &mut lines)
                }
            }
            next = end;
        }
        self.prose(doc, next..doc.blocks.len(), &mut lines);
        self.syntax.finish_frame();
        lines
    }

    fn prose(&mut self, doc: &Screen, range: Range<usize>, lines: &mut Vec<Line>) {
        let mut i = range.start;
        while i < range.end {
            let block = &doc.blocks[i];
            if block.style == "markdown"
                || matches!(block.style.as_str(), "body" | "title" | "label")
            {
                if let Some(fence) = Fence::open(&block.text) {
                    // Event cards retain their original fences for whole-card
                    // copy. Never pair a fence with a different message. Until
                    // a streamed fence closes, the rest of the message is code
                    // and stays literal.
                    let start = i + 1;
                    let Some(count) = doc.blocks[start..range.end]
                        .iter()
                        .position(|b| fence.closed_by(&b.text) || fence.inner(&b.text).is_none())
                    else {
                        break;
                    };
                    let end = start + count;
                    if !fence.closed_by(&doc.blocks[end].text) {
                        // The quote ended first. This line is not part of it.
                        i = end;
                        continue;
                    }
                    // A header would hide the quote or list marker before a
                    // nested fence.
                    if fence.quote == 0
                        && fence.column == 0
                        && count > 0
                        && doc.blocks[end].links.is_empty()
                    {
                        lines.resize_with(lines.len().max(end + 1), Line::default);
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
                        self.syntax.paint(
                            fence.language(),
                            &doc.blocks[start..end],
                            &mut lines[start..end],
                        );
                        lines[end].display = Some(Box::new(Block {
                            text: String::new(),
                            style: "body".into(),
                            links: vec![],
                        }));
                    }
                    i = end + 1;
                    continue;
                }
                if let Some(line) = markdown::project(block) {
                    lines.resize_with(lines.len().max(i + 1), Line::default);
                    lines[i] = line;
                }
            }
            i += 1;
        }
    }
}

/// Format a prompt like a reply. The document has it as the user wrote it. One
/// typed in the terminal has no size limit, so the end of a longer one is marked.
pub fn preview(text: &str) -> std::rc::Rc<[(Block, Line)]> {
    let shown = &text[..text.floor_char_boundary(crate::chat_view::MAX_MESSAGE)];
    let cut = (shown.len() < text.len()).then_some("…");
    let blocks: Vec<_> = shown
        .lines()
        .chain(cut)
        .map(|line| super::paragraph(line.into(), "body"))
        .collect();
    let mut lines = Vec::new();
    let mut painter = Painter::default();
    let doc = Screen {
        blocks,
        ..Screen::default()
    };
    painter.prose(&doc, 0..doc.blocks.len(), &mut lines);
    lines.resize_with(doc.blocks.len(), Line::default);
    markdown::tables(&doc.blocks, &mut lines);
    doc.blocks.into_iter().zip(lines).collect()
}

/// Whether the preview of a prompt looks different from what the user typed.
pub fn has_markdown(text: &str) -> bool {
    preview(text)
        .iter()
        .any(|(_, line)| *line != Line::default())
}

#[cfg(test)]
mod tests;
