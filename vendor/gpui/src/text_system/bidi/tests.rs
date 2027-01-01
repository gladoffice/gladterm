//! Random texts with made-up advances, so that the results are the same on all systems.
use super::{super::line_layout::wraps, *};
use crate::{
    Font, FontMetrics, FontRun, GlyphId, NoopTextSystem, PlatformTextSystem, TextRun, TextSystem,
    WindowTextSystem, WrappedLine, font, point,
};
use std::{borrow::Cow, sync::Arc};
use unicode_bidi::BidiInfo;

const LATIN: [&str; 17] = [
    "abc",
    "W",
    "i",
    " ",
    "  ",
    "->",
    "中文",
    "e\u{301}",
    "👍🏽",
    "\u{661}\u{662}",
    "12",
    "(",
    ")",
    "\t",
    "-",
    "word",
    "\u{200f}",
];
const MIXED: [&str; 17] = [
    "שלום", "עולם", "א", " ", "  ", "abc", "12", "(", ")", "لا", "سلام", "שָׁ", "\t", "-", "\u{661}",
    "i", "W",
];
const HEIGHT: Pixels = px(20.);

fn advance(c: char) -> f32 {
    match c {
        '\u{300}'..'\u{370}' | '\u{5b0}'..'\u{5c8}' | '\u{200f}' => 0.,
        ' ' => 4.,
        '\t' => 24.,
        c => 3. + (c as u32 * 7 % 11) as f32,
    }
}

/// A platform that puts the whole line in the order on screen, as the real ones do. Its
/// clusters are characters with their marks, and Arabic "la" is one glyph.
struct Shaper(NoopTextSystem);

impl PlatformTextSystem for Shaper {
    fn add_fonts(&self, _: Vec<Cow<'static, [u8]>>) -> anyhow::Result<()> {
        Ok(())
    }
    fn all_font_names(&self) -> Vec<String> {
        Vec::new()
    }
    fn font_id(&self, font: &Font) -> anyhow::Result<FontId> {
        self.0.font_id(font)
    }
    fn font_metrics(&self, font: FontId) -> FontMetrics {
        self.0.font_metrics(font)
    }
    fn typographic_bounds(&self, f: FontId, g: GlyphId) -> anyhow::Result<crate::Bounds<f32>> {
        self.0.typographic_bounds(f, g)
    }
    fn advance(&self, font: FontId, glyph: GlyphId) -> anyhow::Result<crate::Size<f32>> {
        self.0.advance(font, glyph)
    }
    fn glyph_for_char(&self, font: FontId, c: char) -> Option<GlyphId> {
        self.0.glyph_for_char(font, c)
    }
    fn glyph_raster_bounds(
        &self,
        params: &crate::RenderGlyphParams,
    ) -> anyhow::Result<crate::Bounds<crate::DevicePixels>> {
        self.0.glyph_raster_bounds(params)
    }
    fn rasterize_glyph(
        &self,
        params: &crate::RenderGlyphParams,
        bounds: crate::Bounds<crate::DevicePixels>,
    ) -> anyhow::Result<(crate::Size<crate::DevicePixels>, Vec<u8>)> {
        self.0.rasterize_glyph(params, bounds)
    }
    fn recommended_rendering_mode(&self, _: FontId, _: Pixels) -> crate::TextRenderingMode {
        crate::TextRenderingMode::Grayscale
    }

    fn layout_line(&self, text: &str, font_size: Pixels, _: &[FontRun]) -> LineLayout {
        let mut clusters: Vec<Range<usize>> = Vec::new();
        for (at, character) in text.grapheme_indices(true) {
            match clusters.last_mut() {
                Some(last) if &text[last.clone()] == "ل" && character == "ا" => {
                    last.end += character.len()
                }
                _ => clusters.push(at..at + character.len()),
            }
        }
        let bidi = ParagraphBidiInfo::new(text, None);
        let levels: Vec<_> = clusters.iter().map(|c| bidi.levels[c.start]).collect();
        let mut line = LineLayout {
            font_size,
            len: text.len(),
            ..Default::default()
        };
        for index in ParagraphBidiInfo::reorder_visual(&levels) {
            let range = clusters[index].clone();
            let characters = text[range.clone()].chars();
            let id = FontId(characters.clone().next().unwrap() as usize >> 8);
            if line.runs.last().is_none_or(|run| run.font_id != id) {
                line.runs.push(ShapedRun {
                    font_id: id,
                    glyphs: Default::default(),
                });
            }
            for c in characters.clone() {
                line.runs.last_mut().unwrap().glyphs.push(ShapedGlyph {
                    id: GlyphId(c as u32),
                    position: point(line.width, px(0.)),
                    index: range.start,
                    is_emoji: false,
                });
            }
            line.width += px(characters.map(advance).sum());
        }
        line
    }
}

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % limit
    }
}

struct Sample {
    text: String,
    width: Option<Pixels>,
    /// No limit of rows.
    whole: WrappedLine,
    /// The layout of the platform, and the same in the order of the text.
    shaped: LineLayout,
    ordered: LineLayout,
}

fn system() -> WindowTextSystem {
    let shaper = Shaper(NoopTextSystem::new());
    WindowTextSystem::new(Arc::new(TextSystem::new(Arc::new(shaper))))
}

/// Every character has a color of its own.
fn styles(text: &str) -> Vec<TextRun> {
    (text.chars().enumerate())
        .map(|(number, c)| TextRun {
            len: c.len_utf8(),
            font: font("Test"),
            color: color(number),
            ..Default::default()
        })
        .collect()
}

fn color(number: usize) -> crate::Hsla {
    crate::hsla(number as f32 / 1000., 1., 0.5, 1.)
}

fn lay_out(
    system: &WindowTextSystem,
    text: &str,
    width: Option<Pixels>,
    limit: Option<usize>,
) -> WrappedLine {
    let text_runs = styles(text);
    let lines = system.shape_text(text.to_owned().into(), px(14.), &text_runs, width, limit);
    lines.unwrap().remove(0)
}

/// Random texts of some parts. The seed is fixed.
fn samples(parts: &[&str], count: usize, mut check: impl FnMut(&WindowTextSystem, Sample)) {
    let mut random = Random(0x1234567);
    for round in 0..count {
        // The cache would keep everything otherwise.
        let system = system();
        let text: String = (0..1 + random.below(14))
            .map(|_| parts[random.below(parts.len())])
            .collect();
        let width = (round % 6 != 0).then(|| px(10. + random.below(120) as f32));
        let shaped = Shaper(NoopTextSystem::new()).layout_line(&text, px(14.), &[]);
        let mut ordered = LineLayout {
            len: text.len(),
            font_size: px(14.),
            ..Default::default()
        };
        for cluster in clusters(&shaped) {
            let x = ordered.width;
            push(&mut ordered, &cluster, cluster.start, x);
            ordered.width += cluster.advance;
        }
        let whole = lay_out(&system, &text, width, None);
        let sample = Sample {
            text,
            width,
            whole,
            shaped,
            ordered,
        };
        check(&system, sample);
    }
}

fn glyphs(line: &LineLayout) -> Vec<(FontId, GlyphId, usize, Pixels)> {
    let of = |run: &ShapedRun| {
        let font = run.font_id;
        let glyph = |g: &ShapedGlyph| (font, g.id, g.index, g.position.x);
        run.glyphs.iter().map(glyph).collect::<Vec<_>>()
    };
    line.runs.iter().flat_map(of).collect()
}

/// The start of each row and the end of the last one. The first glyph of a row tells it.
fn rows(line: &WrappedLine, end: usize) -> Vec<usize> {
    let starts = line.wrap_boundaries().iter();
    let starts = starts.map(|at| line.runs()[at.run_ix].glyphs[at.glyph_ix].index);
    [0].into_iter().chain(starts).chain([end]).collect()
}

fn order(line: &WrappedLine) -> &Order {
    line.order.as_ref().unwrap()
}

/// Nothing changes for a text without letters from right to left.
#[test]
fn other_lines_are_those_of_gpui() {
    samples(&LATIN, 4000, |system, sample| {
        let text = &sample.text;
        for limit in [None, Some(0), Some(1), Some(2), Some(3)] {
            let line = lay_out(system, text, sample.width, limit);
            assert!(line.order.is_none() && !line.has_rtl(), "{text:?}");
            assert_eq!(glyphs(&line.unwrapped_layout), glyphs(&sample.shaped));
            let wraps = wraps(&sample.shaped, text, sample.width, limit);
            assert_eq!(line.wrap_boundaries, wraps, "{text:?}");
            let styles = line.decoration_runs.iter().map(|run| (run.len, run.color));
            let chars = text.chars().enumerate();
            assert!(styles.eq(chars.map(|(n, c)| (c.len_utf8() as u32, color(n)))));
            for x in -2..15 {
                let at = point(px(x as f32 * 10.), HEIGHT / 2.);
                let caret = line.caret_for_position(at, HEIGHT);
                assert_eq!(caret, line.index_for_position(at, HEIGHT));
            }
        }
    });
    assert!(!starts_from_right("\u{200f}abc") && !starts_from_right("\u{661}\u{662}"));
    assert!(starts_from_right("(12) שלום abc") && !starts_from_right("abc שלום"));
}

/// GPUI breaks the rows as in a text from left to right with the same advances.
#[test]
fn rows_break_as_in_other_text() {
    let mut limited = 0;
    samples(&MIXED, 4000, |system, sample| {
        let (text, width) = (&sample.text, sample.width);
        let plain = wraps(&sample.ordered, text, width, None);
        let starts = plain
            .iter()
            .map(|at| sample.ordered.runs[at.run_ix].glyphs[at.glyph_ix].index);
        let all: Vec<_> = [0].into_iter().chain(starts).chain([text.len()]).collect();
        for limit in 1..all.len() + 1 {
            let line = lay_out(system, text, width, Some(limit));
            let Some(order) = &line.order else { return };
            let rows = rows(&line, order.end);
            assert_eq!(rows, all[..all.len().min(limit + 1)], "{text:?} {limit}");
            limited += usize::from(rows.len() < all.len());

            // Each character of these rows is there once, and nothing of the others.
            let mut shown: Vec<_> = glyphs(&line.unwrapped_layout)
                .iter()
                .map(|g| g.1.0)
                .collect();
            let mut wanted: Vec<_> = text[..order.end].chars().map(|c| c as u32).collect();
            shown.sort();
            wanted.sort();
            assert_eq!(shown, wanted, "{text:?} {limit}");
        }
    });
    assert!(limited > 1000, "{limited}");
}

#[test]
fn rows_show_in_the_order_of_the_standard() {
    samples(&MIXED, 4000, |_, sample| {
        let (text, line) = (&sample.text, &sample.whole);
        let Some(order) = &line.order else { return };
        let glyphs = glyphs(&line.unwrapped_layout);
        for pair in glyphs.windows(2) {
            assert!(pair[0].2 <= pair[1].2 && pair[0].3 <= pair[1].3, "{text:?}");
        }
        let bidi = BidiInfo::new(text, None);
        let rows = rows(line, text.len());
        for (number, ends) in rows.windows(2).enumerate() {
            let letters = order.row(number).unwrap();
            assert_eq!(letters[0].range.start, ends[0]);
            let (levels, runs) = bidi.visual_runs(&bidi.paragraphs[0], ends[0]..ends[1]);
            let wanted = runs.into_iter().flat_map(|run| {
                let inside = letters.iter().filter(|l| run.contains(&l.range.start));
                let mut inside: Vec<_> = inside.map(|letter| letter.range.start).collect();
                if levels[run.start].is_rtl() {
                    inside.reverse();
                }
                inside
            });
            // Blanks without room have no place of their own.
            let seen = |at: &usize| {
                letters
                    .iter()
                    .any(|l| l.range.start == *at && l.left < l.right)
            };
            let wanted: Vec<_> = wanted.filter(seen).collect();
            let mut shown: Vec<_> = letters.iter().filter(|l| l.left < l.right).collect();
            shown.sort_by(|a, b| a.left.0.total_cmp(&b.left.0));
            let shown: Vec<_> = shown.iter().map(|letter| letter.range.start).collect();
            assert_eq!(shown, wanted, "{text:?} {:?}", sample.width);
        }
    });
}

#[test]
fn the_pointer_finds_letters_and_carets() {
    let (mut shared, mut all) = (0, 0);
    samples(&MIXED, 4000, |_, sample| {
        let (text, line) = (&sample.text, &sample.whole);
        let Some(order) = &line.order else { return };
        let caret = |x: Pixels, row| order.caret_at(row, x).unwrap();
        for letter in &order.letters {
            let at = letter.range.start;
            let (row, x) = order.caret(at);
            assert_eq!(order.caret(caret(x, row)), (row, x), "{text:?} {at}");
            if letter.left == letter.right {
                continue;
            }
            let middle = point(
                (letter.left + letter.right) / 2.,
                HEIGHT * (row as f32 + 0.5),
            );
            assert_eq!(line.index_for_position(middle, HEIGHT), Ok(at), "{text:?}");
            // Where two carets share a place, each is on its own side of it.
            let near = [px(-0.3), px(0.), px(0.3)].map(|d| caret(x + d, row));
            assert!(near.contains(&at), "{text:?} {at} {near:?}");
            all += 1;
            shared += usize::from(near.iter().any(|found| *found != at));
        }
        assert_eq!(
            line.position_for_index(text.len(), HEIGHT).unwrap().y / HEIGHT,
            { (order.rows.len() - 1) as f32 }
        );
        for row in 0..order.rows.len() {
            for x in [px(-50.), px(3.), px(500.)] {
                let places = [order.caret_at(row, x), order.letter_at(row, x)];
                for at in places.map(|place| place.unwrap_or_else(|end| end)) {
                    assert_eq!(order.caret(at).0, row, "{text:?} {row} {x:?} {at}");
                }
            }
        }
    });
    assert!(shared > 0 && shared < all / 2, "{shared} of {all}");
}

#[test]
fn styles_and_selections_are_on_their_letters() {
    samples(&MIXED, 4000, |_, sample| {
        let (text, line) = (&sample.text, &sample.whole);
        let Some(order) = &line.order else { return };
        for glyph in glyphs(&line.unwrapped_layout) {
            let mut end = 0;
            let style = line.decoration_runs.iter().find(|run| {
                end += run.len as usize;
                end > glyph.2
            });
            let at = order.text_index(glyph.2);
            let number = text[..at].chars().count();
            assert_eq!(style.unwrap().color, color(number), "{text:?} {at}");
            let cluster = text[at..].chars().take(4).any(|c| c as u32 == glyph.1.0);
            assert!(cluster, "{text:?} {at}");
        }
        for letters in order.letters.windows(3) {
            let range = letters[0].range.start..letters[2].range.end;
            let spans = order.spans(&range);
            let width = |parts: &mut dyn Iterator<Item = (Pixels, Pixels)>| {
                parts.fold(px(0.), |sum, (left, right)| sum + right - left)
            };
            let covered = width(&mut spans.iter().map(|(_, span)| (span.start, span.end)));
            let wanted = width(&mut letters.iter().map(|l| (l.left, l.right)));
            assert!((covered - wanted).abs() < px(0.01), "{text:?} {range:?}");
        }
    });
}

/// Some layouts tell less than one cluster for each character, or more.
#[test]
fn unusual_glyphs_keep_their_characters() {
    let system = system();
    let line = lay_out(&system, "لا", None, None);
    let carets = [0, 2, 4].map(|at| order(&line).caret(at).1);
    assert!(carets[0] > carets[1] && carets[1] > carets[2] && carets[2] == px(0.));
    assert_eq!(order(&line).caret_at(0, carets[1]), Ok(2));

    // Two groups of glyphs for the same character, apart from each other.
    let glyph = |index, x| ShapedGlyph {
        id: GlyphId(1),
        position: point(px(x), px(0.)),
        index,
        is_emoji: false,
    };
    let layout = LineLayout {
        width: px(30.),
        len: 4,
        runs: vec![ShapedRun {
            font_id: FontId(1),
            glyphs: [glyph(0, 0.), glyph(2, 10.), glyph(0, 20.)]
                .into_iter()
                .collect(),
        }],
        ..Default::default()
    };
    let (line, _, order) = arrange(&layout, "שש", None, |_, _| SmallVec::new()).unwrap();
    assert_eq!((line.width, glyphs(&line).len()), (px(30.), 3));
    assert_eq!(
        [0, 2, 4].map(|at| order.caret(at).1),
        [px(30.), px(10.), px(0.)]
    );

    let empty = LineLayout::default();
    let (_, _, order) = arrange(&empty, "ש", None, |_, _| SmallVec::new()).unwrap();
    assert_eq!(order.caret(0), (0, px(0.)));
    assert_eq!(order.letter_at(0, px(5.)), Err(0));
}
