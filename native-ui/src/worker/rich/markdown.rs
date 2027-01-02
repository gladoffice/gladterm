//! A deliberately local Markdown projection. Unsupported constructs leave the
//! entire source line visible. Pictures, links to unknown addresses and HTML
//! inside a line stay visible as they were written.
use super::{Above, Emphasis, Gutter, Ink, Inset, Line, Marker, Slot, indentation};
use crate::{
    rules,
    worker::{chat_file, links::is_cjk},
};
use gladterm_plugin::{Block, Link};
use pulldown_cmark::{Alignment, Event, HeadingLevel, LinkType, Options, Parser, Tag, TagEnd};
use std::{borrow::Cow, ops::Range};

// Remap an inline range only if its complete source text survives inside
// one literal and the new endpoints are still grapheme boundaries.
fn remap(block: &Block, text: &str, pieces: &[(Range<usize>, usize)]) -> Vec<Option<Link>> {
    if block.links.is_empty() {
        return vec![];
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
            Some(Link::Copy(start, stop))
        })
        .collect()
}

/// Keep a space between two links whose source had only marks there. They would
/// read as one address.
fn separate(shown: &mut Block, spans: &mut [(Range<usize>, Ink)]) {
    let ranges = super::links(shown);
    for (i, pair) in ranges.windows(2).enumerate().rev() {
        let at = pair[1].start;
        if pair[0].end < at {
            continue;
        }
        shown.text.insert(at, ' ');
        for (span, _) in &mut *spans {
            span.start += usize::from(span.start >= at);
            span.end += usize::from(span.end > at);
        }
        for link in &mut shown.links[i + 1..] {
            let (start, end) = link.bounds();
            *link = Link::Copy(start + 1, end + 1);
        }
    }
}

// The Markdown parser can split a single literal such as ~/src at a potential
// emphasis marker. Join only contiguous source.
fn keep(pieces: &mut Vec<(Range<usize>, usize)>, literal: Range<usize>, start: usize) {
    if let Some((prev, base)) = pieces.last_mut()
        && prev.end == literal.start
        && *base + prev.len() == start
    {
        prev.end = literal.end;
    } else {
        pieces.push((literal, start));
    }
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

// Keep plain-text equivalents for selection and quoting. ChatView replaces
// these ranges with vector elements, without touching lookalike user text.
impl Marker {
    fn insert(self, text: &mut String, spans: &mut Vec<(Range<usize>, Ink)>) {
        let start = text.len();
        text.push_str(match self {
            Self::Bullet => "•  ",
            Self::Quote => "▎ ",
            Self::Task(true) => "☑  ",
            Self::Task(false) => "☐  ",
            Self::Rule => "---",
        });
        spans.push((start..text.len(), Ink::Marker(self)));
    }
}

// Keep the literal address visible beside a link label. Escapes and decoded
// entities must never hide or change the destination. A title is left out.
fn destination(source: &str, range: Range<usize>, dest: &str, title: &str) -> Option<Range<usize>> {
    if !dest.starts_with("https://") && !dest.starts_with("http://") && chat_file(dest).is_none() {
        return None;
    }
    let mut raw = source[range.clone()].strip_suffix(')')?;
    if !title.is_empty() {
        let untitled = |quote| {
            let rest = raw.strip_suffix(quote)?.strip_suffix(title)?;
            Some(rest.strip_suffix(quote)?.trim_end())
        };
        raw = untitled('"').or_else(|| untitled('\''))?;
    }
    let end = range.start + raw.len();
    let end = if raw
        .strip_suffix('>')
        .and_then(|s| s.strip_suffix(dest))
        .is_some_and(|s| s.ends_with("](<"))
    {
        end - 1
    } else {
        raw.strip_suffix(dest)?.strip_suffix("](")?;
        end
    };
    Some(end - dest.len()..end)
}

/// The bytes of each run of asterisks that can be a delimiter.
fn asterisks(source: &str) -> Vec<Range<usize>> {
    let bytes = source.as_bytes();
    let run = |at: usize| bytes[at..].iter().take_while(|b| **b == bytes[at]).count();
    let mut runs = vec![];
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'*' => {
                runs.push(at..at + run(at));
                at += run(at);
            }
            b'`' => {
                // Code ends at a run of the same length.
                let n = run(at);
                let mut next = at + n;
                while next < bytes.len() && (bytes[next] != b'`' || run(next) != n) {
                    next += if bytes[next] == b'`' { run(next) } else { 1 };
                }
                at = if next < bytes.len() { next } else { at } + n;
            }
            _ => at += 1,
        }
    }
    runs
}

/// Whether asterisks belong to a pattern of file names or a product, such as
/// `src/**/*.ts`, `*.rs,*.py` or `2*3*4`. The standard can take them for italics.
fn literal(source: &str, run: &Range<usize>) -> bool {
    let before = source[..run.start].chars().next_back();
    let mut rest = source[run.end..].chars();
    let (after, next) = (rest.next(), rest.next());
    let suffix = after == Some('.') && next.is_some_and(char::is_alphanumeric);
    let ascii = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
    before == Some('/') && (suffix || after == Some('/'))
        || run.len() == 2 && after == Some('/') && next == Some('*')
        || run.len() == 1
            && (suffix && !before.is_some_and(char::is_alphanumeric)
                || ascii(before) && ascii(after))
}

/// The source as the parser should read it, with all offsets as they were. The
/// asterisks of `literal` are no marks.
///
/// Markdown needs a space or punctuation beside the asterisks in `**注意：**中文`,
/// which Chinese and Japanese text does not have. Replace such a letter by
/// punctuation, but only in a line in which every mark is part of a clear pair.
/// Anything else follows the standard.
fn marks(source: &str) -> Cow<'_, str> {
    // The parser can return a changed copy of a text with these escapes.
    if !source.contains('*') || source.contains("\\|") || source.contains('&') {
        return source.into();
    }
    let mut text = Cow::from(source);
    let mut runs = asterisks(source);
    runs.retain(|run| {
        let literal = literal(source, run);
        if literal {
            let plain = "x".repeat(run.len());
            text.to_mut().replace_range(run.clone(), &plain);
        }
        !literal
    });
    if source.is_ascii() || !runs.len().is_multiple_of(2) || runs.iter().any(|run| run.len() != 2) {
        return text;
    }
    let letter = |c: char| c.len_utf8() == '。'.len_utf8() && is_cjk(c) && c.is_alphanumeric();
    let open = |c: char| "“‘\"'`（(《〈「『【[".contains(c);
    let close = |c: char| "”’\"'`）)》〉」』】]：:，,。.！!？?；;、…%".contains(c);
    let mut spaced = text.clone();
    for pair in runs.as_chunks::<2>().0 {
        let inner = &source[pair[0].end..pair[1].start];
        let (Some(first), Some(last)) = (inner.chars().next(), inner.chars().next_back()) else {
            return text;
        };
        if first.is_whitespace() || last.is_whitespace() || inner.contains('|') {
            return text;
        }
        let before = source[..pair[0].start].char_indices().next_back();
        let after = source[pair[1].end..].char_indices().next();
        let after = after.map(|(_, c)| (pair[1].end, c));
        for (inside, known, outside) in [(first, open(first), before), (last, close(last), after)] {
            let Some((at, outside)) = outside else {
                continue;
            };
            if inside.is_alphanumeric() || !outside.is_alphanumeric() {
                continue;
            }
            if !known || !letter(outside) {
                return text;
            }
            spaced
                .to_mut()
                .replace_range(at..at + outside.len_utf8(), "。");
        }
    }
    spaced
}

pub(super) fn project(block: &Block, above: Above) -> Option<Line> {
    // Two spaces at the end are a line break. They show nothing by themselves.
    let source = block.text.trim_end();
    let (columns, content) = indentation(source);
    // Keep list indentation in the displayed text and all selection offsets.
    // Indented code and arbitrary terminal alignment must stay literal.
    let indent = source.len() - content.len();
    // A fence can follow in a quote inside an item, which stays literal.
    let nested = above.column > 0 && columns <= above.column + 3 && !content.starts_with('>');
    let inside = nested && indent > 0 && above.inset != Inset::default();
    if !(inside
        || content.starts_with(['#', '>', '-', '+'])
        || content.starts_with(|c: char| c.is_ascii_digit())
        || source
            .bytes()
            .any(|b| matches!(b, b'*' | b'_' | b'`' | b'~'))
        || source.contains("](")
        || source.contains("<http"))
        || content.starts_with(char::is_whitespace)
    {
        return None;
    }
    let skipped = if nested { indent } else { 0 };
    let marked = marks(source);
    let parsed = Parser::new_ext(
        &marked[skipped..],
        Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS,
    )
    .into_offset_iter();
    // Definitions such as "- [status]: passing" produce no events, so their
    // text would vanish.
    if parsed.reference_definitions().iter().next().is_some() {
        return None;
    }
    let mut parsed = parsed
        .map(|(event, range)| (event, range.start + skipped..range.end + skipped))
        .peekable();
    match parsed.peek() {
        Some((Event::Start(Tag::List(_)), _)) => {}
        _ if indent > 0 && !nested => return None,
        Some((Event::Rule, _)) if above.paragraph && content.starts_with('-') => return None,
        // The line under it can be selected and copied as it was written.
        Some((Event::Rule, _)) => {
            return Some(Line {
                spans: vec![(0..block.text.len(), Ink::Marker(Marker::Rule))],
                ..Line::default()
            });
        }
        _ => {}
    }
    let mut style = if block.style == "markdown" {
        "body"
    } else {
        &block.style
    };
    let mut text = source[..indent].to_owned();
    let mut pieces: Vec<(Range<usize>, usize)> = vec![];
    let mut spans = vec![];
    if inside {
        spans.push((0..indent, Ink::Slot(Slot::Indent(above.inset))));
    }
    let mut inline = Inline::default();
    let mut link = None;
    while let Some((event, range)) = parsed.next() {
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
                let start = text.len();
                text.push_str(&marker[..=digits]);
                text.push_str("  ");
                spans.push((start..text.len(), Ink::Slot(Slot::Number)));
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
                if marked[range.clone()] != *s {
                    return None;
                }
                range
            }
            Event::Code(code) => {
                ink.code = true;
                let start = range.start + marked[range.clone()].find(code.as_ref())?;
                start..start + code.len()
            }
            Event::Start(Tag::Link {
                link_type: LinkType::Autolink | LinkType::Email,
                ..
            }) => continue,
            Event::Start(tag @ (Tag::Link { .. } | Tag::Image { .. })) => {
                if let Tag::Link {
                    link_type: LinkType::Inline,
                    dest_url,
                    title,
                    ..
                } = tag
                {
                    link = destination(&marked, range.clone(), &dest_url, &title);
                }
                if link.is_some() {
                    continue;
                }
                // Only this part stays as its source.
                let mut depth = 1;
                while depth > 0 {
                    match parsed.next()?.0 {
                        Event::Start(_) => depth += 1,
                        Event::End(_) => depth -= 1,
                        _ => {}
                    }
                }
                range
            }
            Event::End(TagEnd::Link) => {
                let Some(dest) = link.take() else { continue };
                text.push_str("  ");
                dest
            }
            Event::InlineHtml(_) => range,
            _ => return None,
        };
        let start = text.len();
        text.push_str(&source[literal.clone()]);
        if !block.links.is_empty() {
            keep(&mut pieces, literal, start);
        }
        if ink != Emphasis::default() && text.len() != start {
            spans.push((start..text.len(), Ink::Inline(ink)));
        }
    }
    if text.is_empty() || (text == source && spans.is_empty()) {
        return None;
    }
    let links = remap(block, &text, &pieces);
    let links = links.into_iter().collect::<Option<_>>()?;
    let mut shown = Block {
        style: style.into(),
        text,
        links,
    };
    separate(&mut shown, &mut spans);
    Some(Line {
        display: Some(Box::new(shown)),
        spans,
        ..Line::default()
    })
}

fn line_break(tag: &str) -> bool {
    tag.strip_prefix('<')
        .and_then(|tag| tag.strip_suffix('>'))
        .is_some_and(|tag| {
            let name = tag.trim_end().trim_end_matches('/').trim_end();
            name.eq_ignore_ascii_case("br")
        })
}

// GFM tables span multiple source lines. Keep their source rows, including
// the separator, so whole-message copy and selection have stable coordinates.
pub(in crate::worker) fn tables(blocks: &[Block], lines: &mut [Line]) {
    if !blocks
        .iter()
        .any(|b| b.text.contains('|') && b.text.contains('-'))
    {
        return;
    }
    let source = blocks
        .iter()
        .map(|b| b.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let marked = blocks
        .iter()
        .map(|b| marks(&b.text))
        .collect::<Vec<_>>()
        .join("\n");
    let mut starts = vec![0];
    starts.extend(source.match_indices('\n').map(|(i, _)| i + 1));
    let mut parsed = Parser::new_ext(
        &marked,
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
        // Where each literal of the row is in its own source line.
        let mut pieces = Vec::new();
        let mut text = String::new();
        let mut cells = 0;
        let mut supported = true;
        let mut cell_end = 0;
        let mut link = None;
        let mut widths = [8u8; 8];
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
                    let mut shown = s.as_ref();
                    if let Some(at) = marked[range.clone()].find(shown) {
                        let line = starts[starts.partition_point(|i| *i <= range.start) - 1];
                        let at = range.start + at;
                        shown = &source[at..at + s.len()];
                        keep(&mut pieces, at - line..at - line + s.len(), offset);
                    }
                    text.extend(shown.chars().map(|c| if c == '\t' { ' ' } else { c }));
                    if ink != Emphasis::default() && text.len() > offset {
                        row.spans.push((offset..text.len(), Ink::Inline(ink)));
                    }
                }
                // A cell has no other way to start a new line. All other HTML
                // stays visible as it was written.
                Event::InlineHtml(s) if line_break(&s) => text.push('\n'),
                Event::InlineHtml(_) => {
                    let line = starts[starts.partition_point(|i| *i <= range.start) - 1];
                    keep(
                        &mut pieces,
                        range.start - line..range.end - line,
                        text.len(),
                    );
                    text.push_str(&source[range].replace('\t', " "));
                }
                Event::Start(Tag::Link {
                    link_type: LinkType::Inline,
                    dest_url,
                    title,
                    ..
                }) => {
                    link = destination(&marked, range, &dest_url, &title);
                    supported &= link.is_some();
                }
                Event::Start(Tag::Link {
                    link_type: LinkType::Autolink,
                    ..
                }) => {}
                Event::End(TagEnd::Link) => {
                    if let Some(dest) = link.take() {
                        text.push_str("  ");
                        let line = starts[starts.partition_point(|i| *i <= dest.start) - 1];
                        keep(&mut pieces, dest.start - line..dest.end - line, text.len());
                        text.push_str(&source[dest]);
                    }
                }
                Event::End(TagEnd::TableCell) => cell_end = range.end,
                Event::End(TagEnd::TableHead | TagEnd::TableRow) => {
                    // The parser drops cells beyond the header's columns.
                    excess |= !matches!(source[cell_end..range.end].trim(), "" | "|");
                    // Allocate more room to addresses than to short labels,
                    // while keeping one long value from squeezing every peer.
                    for (width, cell) in widths.iter_mut().zip(text.split('\t')) {
                        let lines = cell.split('\n');
                        let lines = lines.map(unicode_width::UnicodeWidthStr::width);
                        let n = lines.max().unwrap_or(0);
                        *width = (*width).max(n.min(32) as u8);
                    }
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
                    rows.push((std::mem::take(&mut row), std::mem::take(&mut pieces)));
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
                (
                    Line {
                        display: Some(Box::new(Block {
                            text: String::new(),
                            style: "separator".into(),
                            links: vec![],
                        })),
                        ..Default::default()
                    },
                    vec![],
                ),
            );
            for (((mut row, pieces), line), original) in rows
                .into_iter()
                .zip(&mut lines[start..end])
                .zip(&blocks[start..end])
            {
                if let Some(shown) = &mut row.display
                    && shown.style != "separator"
                {
                    row.gutter = Some(Gutter::Table(alignment, widths));
                    if !original.links.is_empty() {
                        // Only the source says where some addresses end. One that
                        // changed gets no button instead of a wrong one.
                        let links = remap(original, &shown.text, &pieces);
                        shown.links = links.into_iter().flatten().collect();
                        separate(shown, &mut row.spans);
                    }
                }
                *line = row;
            }
        }
    }
}

#[test]
#[ignore = "run by reader_mutations"]
fn mutate_reader_chat_tables_and_links() {
    fn links(block: &Block) {
        let edges = rules::boundaries(&block.text);
        let mut end = 0;
        for link in &block.links {
            let (a, b) = link.bounds();
            assert!(end <= a && a < b);
            for i in [a, b] {
                assert!(edges.binary_search_by_key(&i, |p| p.1).is_ok());
            }
            end = b;
        }
    }
    let seed = "| 中 | Link |\n|---|---|\n| **字** | [web](https://example.com) |\n| src/main.rs:2:4 | `文.md` |";
    crate::platform::mutations::text(seed, |text| {
        let blocks: Vec<_> = text
            .lines()
            .map(|s| crate::worker::paragraph(s.into(), "markdown"))
            .collect();
        let mut lines: Vec<_> = blocks
            .iter()
            .map(|b| project(b, Above::default()).unwrap_or_default())
            .collect();
        tables(&blocks, &mut lines);
        if text == seed {
            assert!(matches!(lines[0].gutter, Some(Gutter::Table(..))));
        }
        for (block, line) in blocks.iter().zip(lines) {
            links(block);
            let shown = line.display.as_deref().unwrap_or(block);
            links(shown);
            for (range, _) in line.spans {
                assert!(shown.text.get(range).is_some());
            }
        }
    });
}
