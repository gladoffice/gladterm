//! A deliberately local Markdown projection. Unsupported constructs leave the
//! entire source line visible, including image syntax, HTML and unknown URLs.
use super::{Emphasis, Ink, Line};
use crate::rules;
use gladterm_plugin::{Block, Link};
use pulldown_cmark::{Event, HeadingLevel, LinkType, Options, Parser, Tag, TagEnd};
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

pub(super) fn project(block: &Block) -> Option<Line> {
    let source = block.text.as_str();
    if !(source.starts_with(['#', '>', '-', '+'])
        || source
            .bytes()
            .any(|b| matches!(b, b'*' | b'_' | b'`' | b'~'))
        || source.contains("]("))
        || source.starts_with(char::is_whitespace)
        || source.ends_with(char::is_whitespace)
    {
        return None;
    }
    let mut style = if block.style == "markdown" {
        "body"
    } else {
        &block.style
    };
    let mut text = String::new();
    let mut pieces = vec![];
    let mut spans = vec![];
    let mut font = Emphasis::default();
    let mut stack = Vec::new();
    let mut link = None;
    for (event, range) in Parser::new_ext(source, Options::ENABLE_STRIKETHROUGH).into_offset_iter()
    {
        let mut ink = font;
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
            Event::Start(Tag::List(None)) => {
                text.push_str("•  ");
                continue;
            }
            Event::Start(Tag::BlockQuote(_)) => {
                text.push_str("▎ ");
                style = "accent";
                continue;
            }
            Event::Start(tag @ (Tag::Strong | Tag::Emphasis | Tag::Strikethrough)) => {
                stack.push(font);
                match tag {
                    Tag::Strong => font.bold = true,
                    Tag::Emphasis => font.italic = true,
                    _ => font.strike = true,
                }
                continue;
            }
            Event::End(TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough) => {
                font = stack.pop()?;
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
