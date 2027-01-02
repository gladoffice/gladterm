//! Translate byte ranges in the displayed paragraph to GPUI text runs.
use super::buttons::Control;
use crate::worker::rich::Ink;
use gpui::{
    FontStyle, FontWeight, HighlightStyle, StrikethroughStyle, StyledText, UnderlineStyle,
    combine_highlights, px, rgb,
};
use std::ops::Range;

fn highlight(ink: Ink, light: bool) -> HighlightStyle {
    let mut style = HighlightStyle::default();
    let color = match ink {
        // One after other text has no element of its own.
        Ink::Marker(_) | Ink::Slot(_) => return style,
        Ink::Inline(font) => {
            if font.bold {
                style.font_weight = Some(FontWeight::BOLD);
            }
            if font.italic {
                style.font_style = Some(FontStyle::Italic);
            }
            if font.strike {
                style.strikethrough = Some(StrikethroughStyle {
                    thickness: px(1.),
                    color: None,
                });
            }
            if font.code {
                let (back, ink) = if light {
                    (0xd3e0ec, 0x07598c)
                } else {
                    (0x243b56, 0xa6d6ff)
                };
                style.background_color = Some(rgb(back).into());
                ink
            } else {
                return style;
            }
        }
        Ink::Keyword => 0xd4adff,
        Ink::Function => 0x88c8ff,
        Ink::Type => 0x72e0ce,
        Ink::String => 0xb9df91,
        Ink::Number => 0xffc18c,
        Ink::Comment => {
            style.font_style = Some(FontStyle::Italic);
            0x91a3ba
        }
        Ink::Property => 0xffdd9d,
        Ink::Deleted | Ink::Inserted => {
            style.background_color = Some(
                rgb(if ink == Ink::Deleted {
                    0x783848
                } else {
                    0x236451
                })
                .into(),
            );
            return style;
        }
    };
    style.color = Some(rgb(color).into());
    style
}

/// Ranges in order without overlaps.
fn joined(ranges: impl Iterator<Item = Range<usize>>) -> Vec<Range<usize>> {
    let mut ranges: Vec<_> = ranges.collect();
    ranges.sort_by_key(|range| range.start);
    let mut joined: Vec<Range<usize>> = vec![];
    for range in ranges {
        match joined.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => joined.push(range),
        }
    }
    joined
}

/// The color of a link and its line. Code in it keeps its own color.
fn link_runs(
    link: Range<usize>,
    code: impl Iterator<Item = Range<usize>>,
    light: bool,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let color = Some(rgb(if light { 0x07598c } else { 0x82baff }).into());
    let line = HighlightStyle {
        underline: Some(UnderlineStyle {
            thickness: px(1.),
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut runs = vec![(link.clone(), line)];
    let mut at = link.start;
    for code in code.chain(std::iter::once(link.end..link.end)) {
        let end = code.start.min(link.end);
        if at < end {
            let color = HighlightStyle {
                color,
                ..Default::default()
            };
            runs.push((at..end, color));
        }
        at = at.max(code.end);
    }
    runs
}

/// Hidden direction characters show where they could make code or an address read
/// as another one.
fn drawn(text: &str, exact: bool) -> String {
    if exact {
        crate::views::mark_directions(text).into_owned()
    } else {
        text.to_owned()
    }
}

/// `prose` is the family of a text that adjusts its spaces. Code and links in it
/// keep them.
#[allow(clippy::too_many_arguments)]
pub(super) fn fragment(
    text: &str,
    range: Range<usize>,
    spans: &[(Range<usize>, Ink)],
    links: &[Range<usize>],
    selected: Range<usize>,
    light: bool,
    code: bool,
    prose: Option<&str>,
) -> StyledText {
    let part = drawn(&text[range.clone()], code || !links.is_empty());
    if spans.is_empty() && links.is_empty() {
        return super::selected_text(part, selected, light);
    }
    let start = spans.partition_point(|(span, _)| span.end <= range.start);
    let runs = spans[start..]
        .iter()
        .take_while(|(span, _)| span.start < range.end)
        .map(|(span, ink)| {
            let from = span.start.saturating_sub(range.start);
            let to = span.end.min(range.end) - range.start;
            (from..to, *ink)
        });
    let code = runs
        .clone()
        .filter(|(_, ink)| highlight(*ink, light).color.is_some())
        .map(|(range, _)| range);
    let opens = |link: &&Range<usize>| {
        let control = Control::of_link(&text[(*link).clone()], link.start);
        matches!(control, Control::Open(_))
    };
    let links = links
        .iter()
        .filter(opens)
        .map(|link| link.start - range.start..link.end - range.start);
    let literal: Vec<_> = prose
        .into_iter()
        .flat_map(|family| {
            let family = crate::spacing::literal(family);
            joined(code.clone().chain(links.clone()))
                .into_iter()
                .map(move |range| (range, family.clone()))
        })
        .collect();
    let links = links.flat_map(|link| link_runs(link, code.clone(), light));
    let runs = runs
        .map(|(range, ink)| (range, highlight(ink, light)))
        .chain(links);
    let text = StyledText::new(part);
    let selection = super::selection_highlight(light);
    let selected = (!selected.is_empty()).then_some((selected, selection));
    let text = text.with_highlights(combine_highlights(runs, selected));
    text.with_font_family_overrides(literal)
}

#[test]
fn a_hidden_override_before_an_address_shows() {
    let text = "א \u{202e}https://b.test/tset.a//:sptth";
    assert_eq!(drawn(text, true), "א ⇄https://b.test/tset.a//:sptth");
    assert_eq!(drawn(text, false), text);
}

#[test]
fn code_in_a_link_keeps_its_color() {
    let runs = link_runs(2..12, [0..4, 6..8, 20..22].into_iter(), false);
    let colored: Vec<_> = runs
        .iter()
        .filter(|(_, style)| style.color.is_some())
        .collect();
    assert_eq!(runs[0].0, 2..12);
    assert!(runs[0].1.underline.is_some());
    assert_eq!(colored[0].0, 4..6);
    assert_eq!(colored[1].0, 8..12);
    assert_eq!(colored.len(), 2);
    assert_eq!(joined([6..8, 1..3, 2..5].into_iter()), [1..5, 6..8]);
}

#[test]
fn deleted_text_has_a_line_that_shows() {
    let ink = Ink::Inline(crate::worker::rich::Emphasis {
        strike: true,
        ..Default::default()
    });
    let line = highlight(ink, false).strikethrough.unwrap();
    assert!(line.thickness > px(0.));
}
