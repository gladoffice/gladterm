//! A deliberately local Markdown projection. Unsupported constructs leave the
//! entire source line visible, including image syntax, HTML and unknown URLs.
use super::{Emphasis, Gutter, Ink, Line, Marker};
use crate::rules;
use gladterm_plugin::{Block, Link};
use pulldown_cmark::{Alignment, Event, HeadingLevel, LinkType, Options, Parser, Tag, TagEnd};
use std::ops::Range;

// Remap an inline range only if its complete source text survives inside
// one literal and the new endpoints are still grapheme boundaries.
fn remap(block: &Block, text: &str, pieces: &[(Range<usize>, usize)]) -> Option<Vec<Link>> {
    if block.links.is_empty() {
        return Some(vec![]);
    }
    let source = rules::boundaries(&block.text);
    let output = rules::boundaries(text);
    let byte = |c| {
        source
            .binary_search_by_key(&c, |p| p.1)
            .ok()
            .map(|i| source[i].0)
    };
    let scalar = |b| {
        output
            .binary_search_by_key(&b, |p| p.0)
            .ok()
            .map(|i| output[i].1)
    };
    block
        .links
        .iter()
        .map(|link| {
            let (a, b) = link.bounds();
            let range = byte(a)?..byte(b)?;
            let (piece, base) = pieces
                .iter()
                .find(|(r, _)| r.start <= range.start && range.end <= r.end)?;
            let start = base + (range.start - piece.start);
            let (start, stop) = (scalar(start)?, scalar(start + range.len())?);
            Some(match link {
                Link::Copy(..) => Link::Copy(start, stop),
                Link::Action { copy, action, .. } => Link::Action {
                    start,
                    stop,
                    copy: *copy,
                    action: action.clone(),
                },
            })
        })
        .collect()
}

#[derive(Default)]
struct Inline {
    style: Emphasis,
    stack: Vec<Emphasis>,
}

impl Inline {
    fn consume(&mut self, event: &Event<'_>) -> bool {
        match event {
            Event::Start(tag @ (Tag::Strong | Tag::Emphasis | Tag::Strikethrough)) => {
                self.stack.push(self.style);
                match tag {
                    Tag::Strong => self.style.bold = true,
                    Tag::Emphasis => self.style.italic = true,
                    _ => self.style.strike = true,
                }
            }
            Event::End(TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough) => {
                self.style = self.stack.pop().expect("paired markdown events");
            }
            _ => return false,
        }
        true
    }
}

// Keep plain-text equivalents for selection and quoting. Reader replaces
// these ranges with vector elements, without touching lookalike user text.
impl Marker {
    fn insert(self, text: &mut String, spans: &mut Vec<(Range<usize>, Ink)>) {
        let start = text.len();
        text.push_str(match self {
            Self::Bullet => "•  ",
            Self::Quote => "▎ ",
            Self::Task(true) => "☑  ",
            Self::Task(false) => "☐  ",
        });
        spans.push((start..text.len(), Ink::Marker(self)));
    }
}

pub(super) fn project(block: &Block) -> Option<Line> {
    let source = block.text.as_str();
    let content = source.trim_start_matches(' ');
    if !(content.starts_with(['#', '>', '-', '+'])
        || content.starts_with(|c: char| c.is_ascii_digit())
        || source
            .bytes()
            .any(|b| matches!(b, b'*' | b'_' | b'`' | b'~'))
        || source.contains("]("))
        || content.starts_with(char::is_whitespace)
        || source.ends_with(char::is_whitespace)
    {
        return None;
    }
    let parsed = Parser::new_ext(
        source,
        Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS,
    )
    .into_offset_iter();
    // Definitions such as "- [status]: passing" produce no events, so their
    // text would vanish.
    if parsed.reference_definitions().iter().next().is_some() {
        return None;
    }
    let mut parsed = parsed.peekable();
    // Keep list indentation in the displayed text and all selection offsets.
    // Indented code and arbitrary terminal alignment must stay literal.
    let indent = &source[..source.len() - content.len()];
    if !indent.is_empty() && !matches!(parsed.peek(), Some((Event::Start(Tag::List(_)), _))) {
        return None;
    }
    let mut style = if block.style == "markdown" {
        "body"
    } else {
        &block.style
    };
    let mut text = indent.to_owned();
    let mut pieces = vec![];
    let mut spans = vec![];
    let mut inline = Inline::default();
    let mut link = None;
    for (event, range) in parsed {
        if inline.consume(&event) {
            continue;
        }
        let mut ink = inline.style;
        let literal = match event {
            Event::Start(Tag::Paragraph | Tag::Item)
            | Event::End(
                TagEnd::Paragraph
                | TagEnd::Item
                | TagEnd::Heading(_)
                | TagEnd::List(_)
                | TagEnd::BlockQuote(_),
            ) => continue,
            Event::Start(Tag::Heading { level, .. }) => {
                // Markdown attributes and trailing decorations are not controls.
                style = if level == HeadingLevel::H1 {
                    "title"
                } else {
                    "label"
                };
                continue;
            }
            Event::Start(Tag::List(Some(_))) => {
                // Keep the source number and delimiter, as in "3)" or "007.".
                let marker = source.get(range.start..)?.trim_start();
                let digits = marker.bytes().take_while(u8::is_ascii_digit).count();
                if digits == 0 {
                    return None;
                }
                text.push_str(&marker[..=digits]);
                text.push_str("  ");
                continue;
            }
            Event::Start(Tag::List(None)) => {
                Marker::Bullet.insert(&mut text, &mut spans);
                continue;
            }
            Event::Start(Tag::BlockQuote(_)) => {
                Marker::Quote.insert(&mut text, &mut spans);
                style = "accent";
                continue;
            }
            Event::TaskListMarker(done) => {
                if let Some((range, Ink::Marker(Marker::Bullet))) = spans.last()
                    && range.end == text.len()
                {
                    text.truncate(range.start);
                    spans.pop();
                }
                Marker::Task(done).insert(&mut text, &mut spans);
                continue;
            }
            Event::Text(s) => {
                if source[range.clone()] != *s {
                    return None;
                }
                range
            }
            Event::Code(code) => {
                ink.code = true;
                let start = range.start + source[range.clone()].find(code.as_ref())?;
                start..start + code.len()
            }
            Event::Start(Tag::Link {
                link_type: LinkType::Inline,
                dest_url,
                ..
            }) => {
                if !dest_url.starts_with("https://") && !dest_url.starts_with("http://") {
                    return None;
                }
                // Require a literal URL. Escapes, titles and decoded entities
                // must not change the destination we show or copy.
                source[range.clone()]
                    .strip_suffix(')')?
                    .strip_suffix(dest_url.as_ref())?
                    .strip_suffix("](")?;
                link = Some(range.end - 1 - dest_url.len()..range.end - 1);
                continue;
            }
            Event::End(TagEnd::Link) => {
                text.push_str("  ");
                link.take()?
            }
            _ => return None,
        };
        let start = text.len();
        text.push_str(&source[literal.clone()]);
        if !block.links.is_empty() {
            pieces.push((literal, start));
        }
        if ink != Emphasis::default() && text.len() != start {
            spans.push((start..text.len(), Ink::Inline(ink)));
        }
    }
    if text.is_empty() || (text == source && spans.is_empty()) {
        return None;
    }
    let links = remap(block, &text, &pieces)?;
    Some(Line {
        display: Some(Box::new(Block {
            style: style.into(),
            text,
            links,
        })),
        spans,
        gutter: None,
    })
}

// GFM tables span multiple source lines. Keep their source rows, including
// the separator, so whole-message copy and selection have stable coordinates.
pub(in crate::worker) fn tables(blocks: &[Block], lines: &mut [Line]) {
    if !blocks
        .iter()
        .any(|b| b.text.contains('|') && b.text.contains("---"))
    {
        return;
    }
    let source = blocks
        .iter()
        .map(|b| b.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let mut starts = vec![0];
    starts.extend(source.match_indices('\n').map(|(i, _)| i + 1));
    let mut parsed = Parser::new_ext(
        &source,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH,
    )
    .into_offset_iter();
    while let Some((event, range)) = parsed.next() {
        let Event::Start(Tag::Table(columns)) = event else {
            continue;
        };
        let start = starts.partition_point(|i| *i <= range.start) - 1;
        let end = starts.partition_point(|i| *i < range.end);
        if columns.len() > 8
            || end - start < 2
            || blocks[start..end].iter().any(|b| !b.links.is_empty())
            // Fenced code stays code even if the parser ended its list item.
            || lines[start..end].iter().any(|l| l.gutter.is_some())
        {
            continue;
        }
        let mut alignment = [Alignment::None; 8];
        alignment[..columns.len()].copy_from_slice(&columns);
        let mut rows = Vec::new();
        let mut inline = Inline::default();
        let mut row = Line::default();
        let mut text = String::new();
        let mut cells = 0;
        let mut supported = true;
        let mut cell_end = 0;
        let mut excess = false;
        for (event, range) in parsed.by_ref() {
            if inline.consume(&event) {
                continue;
            }
            let mut ink = inline.style;
            ink.code = matches!(event, Event::Code(_));
            match event {
                Event::End(TagEnd::Table) => break,
                Event::Start(Tag::TableCell) => {
                    if cells > 0 {
                        text.push('\t');
                    }
                    cells += 1;
                }
                Event::Text(s) | Event::Code(s) => {
                    let offset = text.len();
                    text.extend(s.chars().map(|c| if c == '\t' { ' ' } else { c }));
                    if ink != Emphasis::default() && text.len() > offset {
                        row.spans.push((offset..text.len(), Ink::Inline(ink)));
                    }
                }
                Event::End(TagEnd::TableCell) => cell_end = range.end,
                Event::End(TagEnd::TableHead | TagEnd::TableRow) => {
                    // The parser drops cells beyond the header's columns.
                    excess |= !matches!(source[cell_end..range.end].trim(), "" | "|");
                    row.display = Some(Box::new(Block {
                        text: std::mem::take(&mut text),
                        style: if rows.is_empty() {
                            "table-head"
                        } else {
                            "table"
                        }
                        .into(),
                        links: vec![],
                    }));
                    row.gutter = Some(Gutter::Table(alignment));
                    rows.push(std::mem::take(&mut row));
                    cells = 0;
                }
                Event::Start(Tag::TableHead | Tag::TableRow) => {}
                _ => supported = false,
            }
        }
        if excess {
            // Also undo inline styling that paired backticks across cells.
            lines[start..end].fill(Line::default());
        } else if supported && rows.len() + 1 == end - start {
            rows.insert(
                1,
                Line {
                    display: Some(Box::new(Block {
                        text: String::new(),
                        style: "separator".into(),
                        links: vec![],
                    })),
                    ..Default::default()
                },
            );
            for (row, line) in rows.into_iter().zip(&mut lines[start..end]) {
                *line = row;
            }
        }
    }
}
