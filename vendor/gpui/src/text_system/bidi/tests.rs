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
const MIXED: [&str; 18] = [
    "שלום", "עולם", "א", " ", "  ", "abc", "12", "(", ")", "لا", "سلام", "שָׁ", "\t", "-", "\u{661}",
    "i", "W", "\u{200f}",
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

/// Characters with their marks, and Arabic "la".
fn parts(text: &str) -> Vec<Range<usize>> {
    let mut parts: Vec<Range<usize>> = Vec::new();
    for (at, character) in text.grapheme_indices(true) {
        match parts.last_mut() {
            Some(last) if &text[last.clone()] == "ل" && character == "ا" => {
                last.end += character.len()
            }
            _ => parts.push(at..at + character.len()),
        }
    }
    parts
}

fn width(text: &str) -> Pixels {
    px(text.chars().map(advance).sum())
}

/// A line with these parts from left to right. The glyphs of a part share its place, and
/// the number of a glyph is the byte of its character.
fn line(text: &str, parts: impl IntoIterator<Item = Range<usize>>) -> LineLayout {
    let mut line = LineLayout {
        font_size: px(14.),
        len: text.len(),
        ..Default::default()
    };
    for range in parts {
        let part = &text[range.clone()];
        let id = FontId(part.chars().next().unwrap() as usize >> 8);
        if line.runs.last().is_none_or(|run| run.font_id != id) {
            line.runs.push(ShapedRun {
                font_id: id,
                glyphs: Default::default(),
            });
        }
        for (at, _) in part.char_indices() {
            line.runs.last_mut().unwrap().glyphs.push(ShapedGlyph {
                id: GlyphId((range.start + at) as u32),
                position: point(line.width, px(0.)),
                index: range.start,
                is_emoji: false,
            });
        }
        line.width += width(part);
    }
    line
}

/// A platform that puts the whole line in the order on screen, as the real ones do.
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

    fn layout_line(&self, text: &str, _: Pixels, _: &[FontRun]) -> LineLayout {
        let parts = parts(text);
        let bidi = ParagraphBidiInfo::new(text, None);
        let levels: Vec<_> = parts.iter().map(|part| bidi.levels[part.start]).collect();
        let shown = ParagraphBidiInfo::reorder_visual(&levels);
        line(text, shown.into_iter().map(|index| parts[index].clone()))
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
    /// Without a limit of rows.
    whole: WrappedLine,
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
        let whole = lay_out(&system, &text, width, None);
        let sample = Sample { text, width, whole };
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

/// The color of each glyph, as GPUI's painter finds it.
fn colors(line: &WrappedLine) -> Vec<crate::Hsla> {
    let styles = line.decoration_runs.iter();
    let styles: Vec<_> = styles
        .flat_map(|run| std::iter::repeat_n(run.color, run.len as usize))
        .collect();
    let glyphs = glyphs(&line.unwrapped_layout);
    glyphs.iter().map(|glyph| styles[glyph.2]).collect()
}

/// A part of a text on screen. The sides count from the left end of its row.
struct Place {
    range: Range<usize>,
    row: usize,
    left: Pixels,
    right: Pixels,
    rtl: bool,
}

/// What the standard says about these rows, from left to right, and the width of each.
fn places(text: &str, rows: &[usize]) -> (Vec<Place>, Vec<Pixels>) {
    let bidi = BidiInfo::new(text, None);
    let paragraph = &bidi.paragraphs[0];
    let all = parts(text);
    let (mut places, mut widths) = (Vec::new(), Vec::new());
    for (row, ends) in rows.windows(2).enumerate() {
        let letters = text[ends[0]..ends[1]].trim_end_matches(' ').len() + ends[0];
        let hidden = paragraph.level.is_rtl() && ends[1] < text.len();
        let (levels, runs) = bidi.visual_runs(paragraph, ends[0]..ends[1]);
        let mut left = px(0.);
        for run in runs {
            let rtl = levels[run.start].is_rtl();
            let mut inside: Vec<_> = all.iter().filter(|p| run.contains(&p.start)).collect();
            if rtl {
                inside.reverse();
            }
            for part in inside {
                let blank = hidden && part.start >= letters;
                let right = left
                    + if blank {
                        px(0.)
                    } else {
                        width(&text[part.clone()])
                    };
                places.push(Place {
                    range: part.clone(),
                    row,
                    left,
                    right,
                    rtl,
                });
                left = right;
            }
        }
        widths.push(left);
    }
    (places, widths)
}

/// Nothing changes for a text without letters from right to left.
#[test]
fn other_lines_are_those_of_gpui() {
    samples(&LATIN, 4000, |system, sample| {
        let text = &sample.text;
        let shaped = Shaper(NoopTextSystem::new()).layout_line(text, px(14.), &[]);
        let glyphs = glyphs(&shaped);
        // A mark for the direction can change the order, and GPUI does not know it.
        let sorted = glyphs == self::glyphs(&line(text, parts(text)));
        for limit in [None, Some(0), Some(1), Some(2), Some(3)] {
            let line = lay_out(system, text, sample.width, limit);
            assert!(line.order.is_none() && !line.has_rtl(), "{text:?}");
            assert_eq!(self::glyphs(&line.unwrapped_layout), glyphs);
            let wraps = wraps(&shaped, text, sample.width, limit);
            assert_eq!(line.wrap_boundaries, wraps, "{text:?}");
            let styles = line.decoration_runs.iter().map(|run| (run.len, run.color));
            let chars = text.chars().enumerate();
            assert!(styles.eq(chars.map(|(n, c)| (c.len_utf8() as u32, color(n)))));

            if !sorted {
                continue;
            }
            let rows = rows(&line, text.len());
            let place = |at: usize| width(&text[..at]);
            for (row, ends) in rows.windows(2).enumerate() {
                let y = HEIGHT * row as f32;
                for x in -2..15 {
                    let x = px(x as f32 * 10.);
                    let wanted = if x < px(0.) {
                        Err(ends[0])
                    } else if x >= place(ends[1]) - place(ends[0]) {
                        Err(ends[1])
                    } else {
                        let before = glyphs.iter().rfind(|g| g.3 <= place(ends[0]) + x);
                        Ok(before.unwrap().2)
                    };
                    let at = point(x, y + HEIGHT / 2.);
                    assert_eq!(line.index_for_position(at, HEIGHT), wanted, "{text:?}");
                    assert_eq!(line.caret_for_position(at, HEIGHT), wanted, "{text:?}");
                }
                // The start of a row also ends the one above, where GPUI shows it.
                for part in parts(text) {
                    let at = part.start;
                    if ends[0] < at && at <= ends[1] || at == 0 && row == 0 {
                        let caret = line.position_for_index(at, HEIGHT).unwrap();
                        assert_eq!(caret, point(place(at) - place(ends[0]), y), "{text:?}");
                    }
                }
            }
        }
    });
    assert!(!starts_from_right("\u{200f}abc") && !starts_from_right("\u{661}\u{662}"));
    assert!(starts_from_right("(12) שלום abc") && !starts_from_right("abc שלום"));
}

/// Numbers by hand: which character each glyph shows, and its place. Their widths are
/// א 13, ב 9, a 11, b 7, 1 5, 2 12 and blank 4.
#[test]
fn some_texts_look_as_written_here() {
    let system = system();
    for (text, width, rows, wanted) in [
        (
            "אב 12 ab",
            None,
            vec![0],
            vec![
                (6, 0.),
                (7, 11.),
                (5, 18.),
                (3, 22.),
                (4, 27.),
                (2, 39.),
                (1, 43.),
                (0, 52.),
            ],
        ),
        (
            "ab אב ab",
            Some(px(50.)),
            vec![0, 6],
            vec![
                (0, 0.),
                (1, 11.),
                (2, 18.),
                (4, 22.),
                (3, 31.),
                (5, 44.),
                (6, 48.),
                (7, 59.),
            ],
        ),
        (
            "אב אב ab",
            Some(px(30.)),
            vec![0, 3, 6],
            vec![
                (2, 0.),
                (1, 0.),
                (0, 9.),
                (5, 22.),
                (4, 22.),
                (3, 31.),
                (6, 44.),
                (7, 55.),
            ],
        ),
    ] {
        let line = lay_out(&system, text, width, None);
        let glyphs = glyphs(&line.unwrapped_layout);
        let shown: Vec<_> = glyphs
            .iter()
            .map(|g| (text[..g.1.0 as usize].chars().count(), f32::from(g.3)))
            .collect();
        assert_eq!(shown, wanted, "{text}");
        let wanted: Vec<_> = wanted.iter().map(|(number, _)| color(*number)).collect();
        assert_eq!(colors(&line), wanted, "{text}");
        let starts = line.wrap_boundaries().iter();
        let starts = starts.map(|at| {
            line.runs()[..at.run_ix]
                .iter()
                .map(|run| run.glyphs.len())
                .sum::<usize>()
                + at.glyph_ix
        });
        assert_eq!(
            [0].into_iter().chain(starts).collect::<Vec<_>>(),
            rows,
            "{text}"
        );
    }
    let line = lay_out(&system, "אב 12 ab", None, None);
    let caret = |at| f32::from(line.position_for_index(at, HEIGHT).unwrap().x);
    assert_eq!(
        [0, 2, 5, 6, 8, 9, 10].map(caret),
        [65., 52., 22., 27., 0., 11., 18.]
    );
    assert!(
        lay_out(&system, "אב", Some(px(9.)), Some(usize::MAX))
            .wrap_boundaries()
            .len()
            == 1
    );
}

/// GPUI breaks the rows as in a text from left to right with the same advances.
#[test]
fn rows_break_as_in_other_text() {
    let mut limited = 0;
    samples(&MIXED, 4000, |system, sample| {
        let (text, width) = (&sample.text, sample.width);
        let ordered = line(text, parts(text));
        let plain = wraps(&ordered, text, width, None);
        let starts = plain
            .iter()
            .map(|at| ordered.runs[at.run_ix].glyphs[at.glyph_ix].index);
        let all: Vec<_> = [0].into_iter().chain(starts).chain([text.len()]).collect();
        for limit in 1..all.len() + 1 {
            let line = lay_out(system, text, width, Some(limit));
            let Some(order) = &line.order else { return };
            let rows = rows(&line, order.end);
            assert_eq!(rows, all[..all.len().min(limit + 1)], "{text:?} {limit}");
            limited += usize::from(rows.len() < all.len());

            // Each character of these rows is there once, and nothing of the others.
            let glyphs = glyphs(&line.unwrapped_layout);
            let mut shown: Vec<_> = glyphs.iter().map(|g| g.1.0 as usize).collect();
            shown.sort();
            let wanted = text[..order.end].char_indices().map(|c| c.0);
            assert!(shown.into_iter().eq(wanted), "{text:?} {limit}");
        }
    });
    assert!(limited > 1000, "{limited}");
}

#[test]
fn rows_show_in_the_order_of_the_standard() {
    samples(&MIXED, 4000, |_, sample| {
        let (text, line) = (&sample.text, &sample.whole);
        let Some(order) = &line.order else { return };
        let (places, widths) = places(text, &rows(line, text.len()));
        let mut glyphs = glyphs(&line.unwrapped_layout).into_iter().zip(colors(line));
        for place in places {
            let row_x = widths[..place.row]
                .iter()
                .fold(px(0.), |sum, width| sum + *width);
            let part = &text[place.range.clone()];
            for (at, _) in part.char_indices() {
                let at = place.range.start + at;
                let (glyph, style) = glyphs.next().unwrap();
                assert_eq!(glyph.1.0 as usize, at, "{text:?} {:?}", sample.width);
                let far = glyph.3 - row_x - place.left;
                assert!(far.abs() < px(0.01), "{text:?} {at}");
                let number = text[..place.range.start].chars().count();
                assert_eq!(style, color(number), "{text:?} {at}");
            }
            let spans = order.spans(&place.range);
            if place.left < place.right {
                let [(row, span)] = &spans[..] else {
                    panic!("{text:?} {spans:?}")
                };
                assert_eq!(*row, place.row);
                let far = (span.start - place.left).abs() + (span.end - place.right).abs();
                assert!(far < px(0.01), "{text:?} {spans:?}");
            }
        }
        assert!(glyphs.next().is_none());
    });
}

#[test]
fn the_pointer_finds_letters_and_carets() {
    let (mut shared, mut all) = (0, 0);
    samples(&MIXED, 4000, |_, sample| {
        let (text, line) = (&sample.text, &sample.whole);
        if !line.has_rtl() {
            return;
        }
        let rows = rows(line, text.len());
        let (places, widths) = places(text, &rows);
        for place in &places {
            let at = place.range.start;
            let y = HEIGHT * place.row as f32;
            let (lead, inside) = if place.rtl {
                (place.right, px(-0.3))
            } else {
                (place.left, px(0.3))
            };
            let caret = line.position_for_index(at, HEIGHT).unwrap();
            assert!(
                caret.y == y && (caret.x - lead).abs() < px(0.01),
                "{text:?} {at}"
            );
            if place.left == place.right {
                continue;
            }
            let middle = point(lead + inside, y + HEIGHT / 2.);
            assert_eq!(line.index_for_position(middle, HEIGHT), Ok(at), "{text:?}");
            // Where two carets share a place, each is on its own side of it.
            let near = [-inside, px(0.), inside].map(|d| {
                line.caret_for_position(point(lead + d, middle.y), HEIGHT)
                    .unwrap()
            });
            assert!(near.contains(&at), "{text:?} {at} {near:?}");
            all += 1;
            shared += usize::from(near.iter().any(|found| *found != at));
        }
        let rtl = BidiInfo::new(text, None).paragraphs[0].level.is_rtl();
        for (row, ends) in rows.windows(2).enumerate() {
            let y = HEIGHT * (row as f32 + 0.5);
            let beside = [px(-5.), widths[row] + px(5.)].map(|x| point(x, y));
            let found = beside.map(|at| line.index_for_position(at, HEIGHT));
            let (left, right) = if rtl { (1, 0) } else { (0, 1) };
            assert_eq!(found, [Err(ends[left]), Err(ends[right])], "{text:?} {row}");
            // A caret stays in its row.
            for at in beside.map(|at| line.caret_for_position(at, HEIGHT).unwrap()) {
                let caret = line.position_for_index(at, HEIGHT).unwrap();
                assert_eq!(caret.y, HEIGHT * row as f32, "{text:?} {row} {at}");
            }
        }
    });
    assert!(shared > 0 && shared < all / 2, "{shared} of {all}");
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

    // A mark without a glyph, as from DirectWrite, behind a letter and in front of one.
    for (text, letters, places) in [
        (
            "א\u{200f}ב",
            [5, 0],
            [(0, 20.), (2, 10.), (5, 10.), (7, 0.)],
        ),
        (
            "\u{200f}אב",
            [5, 3],
            [(0, 20.), (3, 20.), (5, 10.), (7, 0.)],
        ),
    ] {
        let layout = LineLayout {
            width: px(20.),
            len: 7,
            runs: vec![ShapedRun {
                font_id: FontId(1),
                glyphs: [glyph(letters[0], 0.), glyph(letters[1], 10.)]
                    .into_iter()
                    .collect(),
            }],
            ..Default::default()
        };
        let (_, _, order) = arrange(&layout, text, None, |_, _| SmallVec::new()).unwrap();
        for (at, x) in places {
            assert_eq!(order.caret(at), (0, px(x)), "{text:?} {at}");
        }
    }

    // "ba", "nu" and "tun" of Core Text: a mark has its own index and hangs over either side.
    let layout = LineLayout {
        width: px(17.272),
        len: 12,
        runs: vec![ShapedRun {
            font_id: FontId(1),
            glyphs: [
                glyph(10, 1.835),
                glyph(8, 0.),
                glyph(6, 8.462),
                glyph(4, 8.968),
                glyph(2, 13.627),
                glyph(0, 13.12),
            ]
            .into_iter()
            .collect(),
        }],
        ..Default::default()
    };
    let text = "ب\u{650}ن\u{652}ت\u{64c}";
    let (line, _, order) = arrange(&layout, text, None, |_, _| SmallVec::new()).unwrap();
    let close = |a: Pixels, b: f32| (f32::from(a) - b).abs() < 0.001;
    assert!(close(line.width, 17.272), "{:?}", line.width);
    for (at, x) in [(0, 17.272), (4, 13.12), (8, 8.968), (12, 0.)] {
        assert!(close(order.caret(at).1, x), "{at}: {:?}", order.caret(at));
    }
    // Letters come first, and each glyph stays where Core Text put it.
    let places = glyphs(&line).into_iter().map(|glyph| glyph.3);
    let wanted = [0., 1.835, 8.968, 8.462, 13.12, 13.627];
    assert_eq!(places.len(), wanted.len());
    assert!(places.zip(wanted).all(|(x, wanted)| close(x, wanted)));

    // A non-joiner with a glyph, behind a ligature of two letters.
    let layout = LineLayout {
        width: px(20.),
        len: 9,
        runs: vec![ShapedRun {
            font_id: FontId(1),
            glyphs: [glyph(7, 0.), glyph(4, 10.), glyph(0, 10.)]
                .into_iter()
                .collect(),
        }],
        ..Default::default()
    };
    let (_, _, order) = arrange(&layout, "لا\u{200c}ه", None, |_, _| SmallVec::new()).unwrap();
    let carets = [0, 2, 7, 9].map(|at| order.caret(at).1);
    assert!(carets[0] == px(20.) && carets[2..] == [px(10.), px(0.)]);
    assert!(carets[1] > px(11.) && carets[1] < px(19.), "{carets:?}");

    let empty = LineLayout::default();
    let (_, _, order) = arrange(&empty, "ש", None, |_, _| SmallVec::new()).unwrap();
    assert_eq!(order.caret(0), (0, px(0.)));
    assert_eq!(order.letter_at(0, px(5.)), Err(0));
}
