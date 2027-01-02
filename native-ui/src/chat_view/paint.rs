//! Translate byte ranges in the displayed paragraph to GPUI text runs. Copy
//! controls can interrupt the paragraph but never appear in these coordinates.
use crate::worker::rich::Ink;
use gpui::{
    FontStyle, FontWeight, HighlightStyle, StrikethroughStyle, StyledText, combine_highlights, px,
    rgb,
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

/// `prose` is the family of a text that adjusts its spaces. Code in it keeps them.
pub(super) fn fragment(
    text: &str,
    range: Range<usize>,
    spans: &[(Range<usize>, Ink)],
    selected: Range<usize>,
    light: bool,
    code: bool,
    prose: Option<&str>,
) -> StyledText {
    let mut part = text[range.clone()].to_owned();
    if code {
        part = crate::views::mark_directions(&part).into_owned();
    }
    if spans.is_empty() {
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
    let literal: Vec<_> = prose
        .into_iter()
        .flat_map(|family| {
            let family = crate::spacing::literal(family);
            runs.clone()
                .filter(|(_, ink)| matches!(ink, Ink::Inline(font) if font.code))
                .map(move |(range, _)| (range, family.clone()))
        })
        .collect();
    let runs = runs.map(|(range, ink)| (range, highlight(ink, light)));
    let text = StyledText::new(part);
    let text = if selected.is_empty() {
        text.with_highlights(runs)
    } else {
        let selection = super::selection_highlight(light);
        text.with_highlights(combine_highlights(runs, [(selected, selection)]))
    };
    text.with_font_family_overrides(literal)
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
