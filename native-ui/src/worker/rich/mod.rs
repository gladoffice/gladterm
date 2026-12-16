//! Paint metadata is private to the client. Projection runs once on a validated
//! worker reply, never during a mouse drag or while painting a GPUI row.
pub(crate) mod diff;
pub(super) mod markdown;
pub(crate) mod syntax;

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
    Table([pulldown_cmark::Alignment; 8]),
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
}

pub(super) fn fence(text: &str) -> Option<&str> {
    let lang = text.strip_prefix("```")?;
    (lang.len() <= 32
        && lang
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_+.-#".contains(&b)))
    .then_some(lang)
}

#[derive(Default)]
pub(super) struct Painter {
    syntax: syntax::Syntax,
    messages: std::collections::HashMap<String, (Vec<Block>, Vec<Line>)>,
}

impl Painter {
    pub fn render(&mut self, doc: &Screen, builtin: bool) -> Vec<Line> {
        self.paint(doc, builtin, false)
    }

    pub fn chat(&mut self, doc: &Screen) -> Vec<Line> {
        self.paint(doc, true, true)
    }

    fn paint(&mut self, doc: &Screen, builtin: bool, chat: bool) -> Vec<Line> {
        // Keep only the previous projection. A streaming tail must not cause
        // earlier Markdown, code fences and tables to be parsed again.
        let mut previous = std::mem::take(&mut self.messages);
        let mut lines = Vec::new();
        // Keep the plain path allocation-free. Section ranges have already
        // been checked for ordering, overlap and bounds by the host.
        let mut next = 0;
        for section in &doc.sections {
            let start = section.start;
            let end = start + section.count;
            self.prose(doc, next..start, builtin, &mut lines);
            lines.resize_with(end, Line::default);
            let blocks = &doc.blocks[start..end];
            match section.kind {
                SectionKind::Code => {
                    self.syntax
                        .paint(&section.title, blocks, &mut lines[start..end])
                }
                SectionKind::Diff => diff::decorate(blocks, &mut lines[start..end]),
                SectionKind::Card if chat && section.id.starts_with("message-") => {
                    let cached = previous
                        .remove(&section.id)
                        .filter(|(old, _)| old == blocks);
                    let entry = if let Some((old, projected)) = cached {
                        lines[start..end].clone_from_slice(&projected);
                        (old, projected)
                    } else {
                        self.prose(doc, start..end, builtin, &mut lines);
                        markdown::tables(blocks, &mut lines[start..end]);
                        (blocks.to_vec(), lines[start..end].to_vec())
                    };
                    self.messages.insert(section.id.clone(), entry);
                }
                SectionKind::Card | SectionKind::Activity { .. } => {
                    self.prose(doc, start..end, builtin, &mut lines)
                }
            }
            next = end;
        }
        self.prose(doc, next..doc.blocks.len(), builtin, &mut lines);
        self.syntax.finish_frame();
        lines
    }

    fn prose(&mut self, doc: &Screen, range: Range<usize>, builtin: bool, lines: &mut Vec<Line>) {
        let mut i = range.start;
        while i < range.end {
            let block = &doc.blocks[i];
            if block.style == "markdown"
                || (builtin && matches!(block.style.as_str(), "body" | "title" | "label"))
            {
                if let Some(lang) = fence(&block.text) {
                    // Event cards retain their original fences for whole-card
                    // copy. Never pair a fence with a different message.
                    let start = i + 1;
                    let Some(count) = doc.blocks[start..range.end]
                        .iter()
                        .position(|b| b.text == "```")
                    else {
                        break;
                    };
                    let end = start + count;
                    if count > 0 && block.links.is_empty() && doc.blocks[end].links.is_empty() {
                        lines.resize_with(lines.len().max(end + 1), Line::default);
                        lines[i].display = Some(Box::new(Block {
                            text: if lang.is_empty() {
                                "Source".into()
                            } else {
                                lang.into()
                            },
                            style: "label".into(),
                            links: vec![],
                        }));
                        for (n, line) in lines[start..end].iter_mut().enumerate() {
                            line.gutter = Some(Gutter::Code(n + 1));
                        }
                        self.syntax
                            .paint(lang, &doc.blocks[start..end], &mut lines[start..end]);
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

#[cfg(test)]
mod tests;
