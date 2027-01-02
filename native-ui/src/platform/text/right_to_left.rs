//! Text from right to left, compared with the Unicode Bidirectional Algorithm.
//! The fields, the editor and the older readers all ask a `WrappedLine` for the
//! place of the caret, the character below the pointer and the rows.
use super::tests::system;
use crate::fonts::Face;
use core::prelude::v1::test;
use gpui::{Pixels, TextRun, WrapBoundary, WrappedLine, point, px};
use std::ops::Range;
use unicode_bidi::BidiInfo;
use unicode_segmentation::UnicodeSegmentation;

const HEIGHT: Pixels = px(20.);
const NEAR: f32 = 0.1;

const LATIN: &str = "Two words (and 12 numbers), then more words [in brackets]";
const MIXED: &str = "open שלום עולם (12 קבצים) now";
const HEBREW: &str = "שלום עולם טוב";
const NUMBERS: &str = "שלום 125 קבצים (Ctrl+O) סוף";
const BLANKS: &str = "שלום עולם  ";
const LONG: &str = "הפעלה 125 תמשיך לפעול ברקע. אפשר להתחבר (Ctrl+O) אליה שוב";

fn lay_out(text: &str, width: Option<Pixels>) -> WrappedLine {
    lay_out_rows(text, width, None)
}

fn lay_out_rows(text: &str, width: Option<Pixels>, rows: Option<usize>) -> WrappedLine {
    let run = TextRun {
        len: text.len(),
        font: Face::Interface.font(&Default::default()),
        ..Default::default()
    };
    let lines = system().shape_text(text.to_owned().into(), px(14.), &[run], width, rows);
    lines.unwrap().remove(0)
}

/// A character and its sides, from the left end of its row.
struct Letter {
    start: usize,
    left: f32,
    right: f32,
    rtl: bool,
}

impl Letter {
    /// The side where reading begins.
    fn leading(&self) -> f32 {
        if self.rtl { self.right } else { self.left }
    }
}

/// The advance of every character. These texts have one glyph for each.
fn advances(text: &str, line: &WrappedLine) -> Vec<(usize, f32)> {
    let glyphs = line.runs().iter().flat_map(|run| &run.glyphs);
    let mut places: Vec<_> = glyphs
        .map(|g| (f32::from(g.position.x), line.text_index(g.index)))
        .collect();
    places.sort_by(|a, b| a.0.total_cmp(&b.0));
    let ends = places.iter().skip(1).map(|place| place.0);
    let ends = ends.chain([f32::from(line.unwrapped_layout.width)]);
    let mut advances: Vec<_> = (places.iter().zip(ends))
        .map(|(&(left, index), right)| (index, right - left))
        .collect();
    advances.sort_by_key(|advance| advance.0);
    assert!(
        (advances.iter().map(|a| a.0)).eq(text.char_indices().map(|c| c.0)),
        "the font joins characters of this text"
    );
    advances
}

/// The first byte of every row, or what the rows have when one does not go on
/// where the one above ends.
fn starts(line: &WrappedLine) -> Result<Vec<usize>, Vec<Range<usize>>> {
    let mut wraps = line.wrap_boundaries().iter().peekable();
    let mut rows: Vec<Range<usize>> = Vec::new();
    for (run_ix, run) in line.runs().iter().enumerate() {
        for (glyph_ix, glyph) in run.glyphs.iter().enumerate() {
            let at = line.text_index(glyph.index);
            let here = WrapBoundary { run_ix, glyph_ix };
            match rows.last_mut() {
                Some(row) if wraps.next_if(|wrap| **wrap == here).is_none() => {
                    *row = row.start.min(at)..row.end.max(at);
                }
                _ => rows.push(at..at),
            }
        }
    }
    if rows.windows(2).all(|pair| pair[0].end < pair[1].start) {
        Ok(rows.into_iter().map(|row| row.start).collect())
    } else {
        Err(rows)
    }
}

/// The characters of a row from left to right: rule L2, after L1 has given the
/// blanks at the end of the row the direction of the paragraph.
fn row(text: &str, range: Range<usize>, advances: &[(usize, f32)]) -> Vec<Letter> {
    let bidi = BidiInfo::new(text, None);
    let (levels, runs) = bidi.visual_runs(&bidi.paragraphs[0], range);
    let mut letters = Vec::new();
    let mut left = 0.;
    for run in runs {
        let rtl = levels[run.start].is_rtl();
        let mut inside: Vec<_> = advances.iter().filter(|a| run.contains(&a.0)).collect();
        if rtl {
            inside.reverse();
        }
        for &&(start, advance) in &inside {
            letters.push(Letter {
                start,
                left,
                right: left + advance,
                rtl,
            });
            left += advance;
        }
    }
    letters
}

/// The characters whose caret, and those whose click, are somewhere else.
fn faults(text: &str, width: Option<Pixels>) -> (Vec<usize>, Vec<usize>) {
    let line = lay_out(text, width);
    let mut rows = starts(&line).unwrap_or_else(|rows| panic!("{text}: rows of {rows:?}"));
    rows.push(text.len());
    let advances = advances(text, &line);
    let (mut carets, mut clicks) = (Vec::new(), Vec::new());
    for (number, ends) in rows.windows(2).enumerate() {
        let top = HEIGHT * number as f32;
        for letter in row(text, ends[0]..ends[1], &advances) {
            // GPUI shows the start of a Latin row at the end of the row above.
            if letter.start != ends[0] || number == 0 || line.has_rtl() {
                let caret = line.position_for_index(letter.start, HEIGHT).unwrap();
                let far = f32::from(caret.x) - letter.leading();
                if caret.y != top || far.abs() > NEAR {
                    carets.push(letter.start);
                }
            }
            // The blank where a row breaks has no width.
            if letter.left == letter.right {
                continue;
            }
            let middle = point(px((letter.left + letter.right) / 2.), top + HEIGHT / 2.);
            if line.index_for_position(middle, HEIGHT) != Ok(letter.start) {
                clicks.push(letter.start);
            }
        }
    }
    (carets, clicks)
}

#[test]
fn text_from_left_to_right_follows_the_standard() {
    for width in [None, Some(px(160.)), Some(px(100.))] {
        assert_eq!(faults(LATIN, width), (vec![], vec![]), "{width:?}");
    }
    assert!(starts(&lay_out(LATIN, Some(px(160.)))).unwrap().len() > 2);
}

/// The order on screen is right, so a click finds the character below it.
#[test]
fn a_click_on_one_row_finds_the_character_below_it() {
    for text in [MIXED, HEBREW, NUMBERS, BLANKS] {
        let clicks = faults(text, None).1;
        assert!(clicks.is_empty(), "{text}: {clicks:?}");
    }
}

#[test]
fn the_caret_stands_where_reading_begins() {
    let wrong: Vec<_> = [MIXED, HEBREW, NUMBERS, BLANKS]
        .into_iter()
        .map(|text| (text, faults(text, None).0))
        .filter(|(_, carets)| !carets.is_empty())
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// In a Hebrew paragraph the text begins at the right and ends at the left.
#[test]
fn home_and_end_and_a_click_beside_the_text_agree() {
    for text in [HEBREW, NUMBERS] {
        let line = lay_out(text, None);
        let width = line.unwrapped_layout.width;
        let caret = |at| line.position_for_index(at, HEIGHT).unwrap().x;
        let beside = |x| match line.index_for_position(point(x, HEIGHT / 2.), HEIGHT) {
            Ok(at) | Err(at) => at,
        };
        let found = (
            (caret(0), caret(text.len())),
            (beside(width + px(5.)), beside(px(-5.))),
        );
        assert_eq!(found, ((width, px(0.)), (0, text.len())), "{text}");
    }
}

#[test]
fn the_first_row_has_the_first_words() {
    let found = [HEBREW, NUMBERS, LONG, LONG]
        .into_iter()
        .zip([70., 110., 260., 160.])
        .map(|(text, width)| (text, starts(&lay_out(text, Some(px(width))))));
    let wrong: Vec<_> = found.filter(|(_, starts)| starts.is_err()).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn carets_and_clicks_are_right_in_every_row() {
    for (text, width) in [
        (HEBREW, 70.),
        (NUMBERS, 110.),
        (LONG, 260.),
        (LONG, 160.),
        (MIXED, 90.),
    ] {
        assert_eq!(faults(text, Some(px(width))), (vec![], vec![]), "{text}");
    }
}

/// Two letters can share a glyph, and a vowel mark has one of its own.
#[test]
fn arabic_carets_go_from_right_to_left() {
    for text in ["سلام عليكم", "مُحَمَّد"] {
        let line = lay_out(text, None);
        let carets: Vec<_> = (text.char_indices().map(|c| c.0))
            .chain([text.len()])
            .map(|at| line.position_for_index(at, HEIGHT).unwrap().x)
            .collect();
        assert!(carets.is_sorted_by(|a, b| a >= b), "{text}: {carets:?}");
        assert_eq!((carets[0], carets.last()), (line.width(), Some(&px(0.))));
    }
}

/// A range of the text is one piece on screen, or one for each direction.
#[test]
fn a_selection_covers_its_letters() {
    let line = lay_out(MIXED, None);
    let x = |at| line.position_for_index(at, HEIGHT).unwrap().x;
    // "en שלום": the space before the Hebrew words ends at their left.
    let spans = line.bidi_spans(&(2..13)).unwrap();
    assert_eq!(spans.len(), 2, "{spans:?}");
    assert_eq!(spans[0].1.start, x(2));
    assert_eq!(spans[1].1, x(13)..x(5));

    let line = lay_out(HEBREW, Some(px(70.)));
    let rows: Vec<_> = starts(&line).unwrap();
    let all = line.bidi_spans(&(0..HEBREW.len())).unwrap();
    assert_eq!(all.len(), rows.len(), "{all:?}");
    let first = line.bidi_spans(&(0..8)).unwrap();
    let x = |at| line.position_for_index(at, HEIGHT).unwrap().x;
    assert_eq!(first, [(0, x(8)..x(0))]);
    assert!(lay_out(LATIN, None).bidi_spans(&(0..4)).is_none());
}

/// The start of a wrapped row is in that row, and a place beside a row stays in it.
#[test]
fn every_caret_is_in_one_row() {
    for (text, width) in [(HEBREW, 70.), (NUMBERS, 110.), (LONG, 160.), (LONG, 30.)] {
        let line = lay_out(text, Some(px(width)));
        for (number, start) in starts(&line).unwrap().into_iter().enumerate() {
            let top = HEIGHT * number as f32;
            assert_eq!(line.position_for_index(start, HEIGHT).unwrap().y, top);
            for x in [-5., width + 5.] {
                let beside = point(px(x), top + HEIGHT / 2.);
                let at = line.caret_for_position(beside, HEIGHT).unwrap();
                assert_eq!(line.position_for_index(at, HEIGHT).unwrap().y, top);
            }
        }
    }
}

/// Up and Down look for the caret at the place of the last one, moved a little.
#[test]
fn the_place_of_a_caret_leads_back_to_it() {
    for (text, width) in [
        (HEBREW, None),
        (MIXED, None),
        (NUMBERS, None),
        (LONG, Some(160.)),
    ] {
        let line = lay_out(text, width.map(px));
        for at in text.char_indices().map(|c| c.0).chain([text.len()]) {
            let place = line.position_for_index(at, HEIGHT).unwrap();
            let near = place + point(px(0.1), HEIGHT / 2.);
            let found = line
                .caret_for_position(near, HEIGHT)
                .unwrap_or_else(|end| end);
            // Some bytes share a place, such as a blank without width.
            let found = line.position_for_index(found, HEIGHT).unwrap();
            assert_eq!(found, place, "{text}: {at}");
        }
    }
}

#[test]
fn a_preview_of_some_rows_has_the_words_of_those_rows() {
    let whole = starts(&lay_out(LONG, Some(px(160.)))).unwrap();
    assert!(whole.len() > 2);
    for rows in 1..whole.len() {
        let line = lay_out_rows(LONG, Some(px(160.)), Some(rows));
        assert_eq!(starts(&line).unwrap(), whole[..rows]);
        let mut glyphs = line.runs().iter().flat_map(|run| &run.glyphs);
        assert!(glyphs.all(|glyph| line.text_index(glyph.index) < whole[rows]));
    }
}

/// Persian joins letters, Arabic "la" can be one glyph and vowel marks have their own.
#[test]
fn every_letter_of_real_fonts_has_its_place() {
    const PERSIAN: &str = "سلام، ۱۲۵ پرونده (Ctrl+O) را باز کنید و لا بنویسید";
    const MARKS: &str = "مُحَمَّدٌ رَسُولٌ إلا كِتَابٌ";
    for text in [MIXED, HEBREW, NUMBERS, LONG, PERSIAN, MARKS] {
        for width in [None, Some(160.), Some(70.), Some(30.)] {
            let line = lay_out(text, width.map(px));
            let rows = starts(&line).unwrap_or_else(|rows| panic!("{text}: rows of {rows:?}"));
            let mut covered = 0.;
            for (at, letter) in text.grapheme_indices(true) {
                let row = rows.partition_point(|start| *start <= at) - 1;
                let caret = line.position_for_index(at, HEIGHT).unwrap();
                assert_eq!(caret.y, HEIGHT * row as f32, "{text}: {at}");
                let spans = line.bidi_spans(&(at..at + letter.len())).unwrap();
                let Some((_, span)) = spans.first() else {
                    continue;
                };
                assert_eq!((spans.len(), spans[0].0), (1, row), "{text}: {at}");
                covered += f32::from(span.end - span.start);
                let middle = point((span.start + span.end) / 2., caret.y + HEIGHT / 2.);
                let found = line.index_for_position(middle, HEIGHT);
                assert_eq!(found, Ok(at), "{text}: {width:?}");
                let near = [-0.3, 0., 0.3].map(|d| {
                    let at = caret + point(px(d), HEIGHT / 2.);
                    line.caret_for_position(at, HEIGHT).unwrap()
                });
                assert!(near.contains(&at), "{text}: {width:?} {at} {near:?}");
            }
            let all = f32::from(line.unwrapped_layout.width);
            assert!((covered - all).abs() < 1., "{text}: {covered} of {all}");
        }
    }
}

/// The left and right side of each letter of `text`, but not of direction marks, as they
/// should be. Most fonts place letters with vowel marks as they place the `plain` ones.
#[cfg(not(target_os = "macos"))]
fn places(_text: &str, plain: &str) -> Vec<(f32, f32)> {
    let bare = lay_out(plain, None);
    let letters = plain.char_indices();
    letters
        .map(|(at, c)| sides(&bare, at, c.len_utf8()))
        .collect()
}

/// The Arabic font of macOS moves letters apart for their marks. So Core Text itself says
/// where they are.
#[cfg(target_os = "macos")]
fn places(text: &str, _plain: &str) -> Vec<(f32, f32)> {
    let line = core_text_line(text);
    let caret = |at: usize| {
        let at = text[..at].encode_utf16().count() as isize;
        line.get_string_offset_for_string_index(at) as f32
    };
    let letters = text.grapheme_indices(true);
    letters
        .filter(|(_, letter)| *letter != "\u{200f}")
        .map(|(at, letter)| (caret(at + letter.len()), caret(at)))
        .collect()
}

#[cfg(target_os = "macos")]
fn core_text_line(text: &str) -> core_text::line::CTLine {
    use core_foundation::{attributed_string::*, base::*, string::CFString};
    system(); // Registers the bundled fonts.
    let font = core_text::font::new_from_name(crate::fonts::SANS[0], 14.).unwrap();
    let mut string = CFMutableAttributedString::new();
    string.replace_str(&CFString::new(text), CFRange::init(0, 0));
    let all = CFRange::init(0, string.char_len());
    // SAFETY: the name is a constant of Core Text, and its value is a font.
    unsafe {
        string.set_attribute(
            all,
            core_text::string_attributes::kCTFontAttributeName,
            &font,
        )
    };
    core_text::line::CTLine::new_with_attributed_string(string.as_concrete_TypeRef())
}

/// TEMPORARY: what Core Text says, also when the test passes.
#[cfg(target_os = "macos")]
fn print_core_text(text: &str) {
    use core_foundation::base::{CFRange, TCFType};
    use core_graphics::geometry::CGSize;
    use std::io::Write;
    unsafe extern "C" {
        fn CTRunGetAdvances(run: core_text::run::CTRunRef, range: CFRange, buffer: *mut CGSize);
    }
    let line = core_text_line(text);
    let ours = lay_out(text, None);
    let mut out = format!(
        "RTLDIAG {text:?} width {} ours {}\n",
        line.get_typographic_bounds().width,
        ours.unwrapped_layout.width
    );
    for run in line.glyph_runs().iter() {
        let count = run.glyph_count();
        let mut advances = vec![CGSize::new(0., 0.); count as usize];
        unsafe {
            let run = run.as_concrete_TypeRef();
            CTRunGetAdvances(run, CFRange::init(0, count), advances.as_mut_ptr());
        }
        let attributes = run.attributes().unwrap();
        // SAFETY: the name is a constant of Core Text.
        let font = unsafe { attributes.get(core_text::string_attributes::kCTFontAttributeName) };
        let font = font.downcast::<core_text::font::CTFont>().unwrap();
        out += &format!("RTLDIAG  run {}\n", font.postscript_name());
        for (i, advance) in advances.iter().enumerate() {
            out += &format!(
                "RTLDIAG   utf16 {} glyph {} x {:.3} advance {:.3}\n",
                run.string_indices()[i],
                run.glyphs()[i],
                run.positions()[i].x,
                advance.width
            );
        }
    }
    for (at, letter) in text.grapheme_indices(true) {
        let caret = |at: usize| {
            line.get_string_offset_for_string_index(text[..at].encode_utf16().count() as isize)
        };
        out += &format!(
            "RTLDIAG  {letter:?} Core Text {:.3}..{:.3} ours {:?}\n",
            caret(at + letter.len()),
            caret(at),
            ours.bidi_spans(&(at..at + letter.len()))
        );
    }
    // Not captured by the test harness.
    std::io::stderr().write_all(out.as_bytes()).unwrap();
}

fn sides(line: &WrappedLine, at: usize, len: usize) -> (f32, f32) {
    let spans = line.bidi_spans(&(at..at + len)).unwrap();
    let span = spans[0].1.clone();
    (f32::from(span.start), f32::from(span.end))
}

/// Vowel marks and a direction mark take no room from the letters beside them.
#[test]
fn marks_stay_at_their_letters() {
    #[cfg(target_os = "macos")]
    for text in ["كَتَبَ بِنْتٌ", "كتب بنت", "שָׁלַח בַּיִת", "שלח בית"]
    {
        print_core_text(text);
    }
    for (text, plain) in [
        ("שָׁלַח בַּיִת", "שלח בית"),
        ("כִּי א\u{200f} ב", "כי א ב"),
        ("كَتَبَ بِنْتٌ", "كتب بنت"),
    ] {
        let line = lay_out(text, None);
        let places = places(text, plain);
        assert_eq!(places.len(), plain.chars().count());
        let letters = text
            .grapheme_indices(true)
            .filter(|(_, l)| *l != "\u{200f}");
        for (((at, letter), c), wanted) in letters.zip(plain.chars()).zip(places) {
            assert!(letter.starts_with(c));
            let found = sides(&line, at, letter.len());
            let far = (found.0 - wanted.0).abs().max((found.1 - wanted.1).abs());
            assert!(
                far < 0.5,
                "{text:?}: {letter} {found:?} {wanted:?} {:?}",
                line.runs()
            );
            // A mark can hang over the next letter, but not further.
            for glyph in line.runs().iter().flat_map(|run| &run.glyphs) {
                if (at..at + letter.len()).contains(&line.text_index(glyph.index)) {
                    let x = f32::from(glyph.position.x);
                    assert!(x > found.0 - 7. && x < found.1 + 7., "{text}: {letter} {x}");
                }
            }
        }
    }
}

/// Up and Down look for the closest caret at the same distance from the left.
#[test]
fn a_step_between_equal_lines_keeps_the_place() {
    for text in [HEBREW, MIXED, NUMBERS, "abc אבג", "اهلا وسهلا"] {
        let line = lay_out(text, None);
        let place = |at| line.position_for_index(at, HEIGHT).unwrap();
        for (at, _) in text.grapheme_indices(true).chain([(text.len(), "")]) {
            let near = place(at) + point(px(0.1), HEIGHT / 2.);
            let found = line.caret_for_position(near, HEIGHT).unwrap();
            assert_eq!(place(found), place(at), "{text}: {at}");
            let alone = (text.char_indices().map(|c| c.0).chain([text.len()]))
                .filter(|other| place(*other) == place(at))
                .count();
            assert!(found == at || alone > 1, "{text}: {at} {found}");
        }
    }
}

/// The left half of a letter is closer to the caret behind it, but a double click
/// selects the word of the letter.
#[test]
fn both_halves_of_a_letter_belong_to_its_word() {
    let text = "שלום עולם";
    let line = lay_out(text, None);
    let last = text.find('ם').unwrap();
    let sides = &line.bidi_spans(&(last..last + 2)).unwrap()[0].1;
    for x in [sides.start + px(1.), sides.end - px(1.)] {
        let at = point(x, HEIGHT / 2.);
        assert_eq!(line.index_for_position(at, HEIGHT), Ok(last));
    }
    let left = point(sides.start + px(1.), HEIGHT / 2.);
    assert_eq!(line.caret_for_position(left, HEIGHT), Ok(last + 2));
}

/// A click finds the closest caret, and beside a row its start or end. In other text it
/// is the same as ever.
#[test]
fn a_click_keeps_the_ends_of_a_row() {
    let click = |line: &WrappedLine, x| line.click_for_position(point(px(x), px(10.)), HEIGHT);
    let hebrew = lay_out("שלום", None);
    let width = f32::from(hebrew.width());
    let found = [-5., 1., width - 1., width + 5.].map(|x| click(&hebrew, x));
    assert_eq!(found, [Err(8), Ok(8), Ok(0), Err(0)]);
    let latin = lay_out(LATIN, Some(px(160.)));
    for x in -5..170 {
        let at = point(px(x as f32), px(10.));
        let found = latin.index_for_position(at, HEIGHT);
        assert_eq!(click(&latin, x as f32), found, "{x}");
    }
}

/// A mark for the direction alone does not change which of two glyphs at one place counts.
#[test]
#[cfg(target_os = "linux")]
fn marks_without_such_letters_keep_their_order() {
    let text = "\u{200f}ab\u{200e}cd";
    let line = lay_out(text, None);
    let glyphs = line.runs().iter().flat_map(|run| &run.glyphs);
    let c = text.find('c').unwrap();
    let left = glyphs.clone().find(|g| g.index == c).unwrap().position.x;
    let at = point(left + px(1.), px(10.));
    assert_eq!(line.index_for_position(at, HEIGHT), Ok(c - 3));
}

/// The arrow keys ask for the direction without a layout.
#[test]
fn the_direction_of_the_keys_is_that_of_the_layout() {
    let blanks = " ".repeat(32 * 1024) + "שלום abc";
    for (text, right) in [
        ("\u{200f}abc", false),
        ("\u{200f}שלום", true),
        (&blanks, true),
        ("(12) שלום abc", true),
        ("abc שלום", false),
        ("\u{661}\u{662}", false),
    ] {
        let text = crate::views::mark_directions(text);
        let line = lay_out(&text, None);
        assert_eq!(line.starts_from_right(), right, "{}", text.trim());
        assert_eq!(gpui::starts_from_right(&text), right, "{}", text.trim());
    }
}

/// Other text must not pay for the order of rows.
#[test]
#[ignore = "measurement: run with --ignored --nocapture"]
fn time_to_lay_out_long_lines() {
    let system = system();
    let chinese = "这是一段很长的中文文本，用来测量换行的时间。".repeat(90);
    let english = "plain words and code() in a row ".repeat(125);
    let hebrew = "הפעלה 125 תמשיך לפעול ברקע ".repeat(1000);
    for (text, width, count) in [(english, 600., 60), (chinese, 600., 60), (hebrew, 80., 6)] {
        let mut times: Vec<_> = (100..100 + count)
            .map(|number| {
                // A new text is not in the cache.
                let text = format!("{number} {text}");
                let run = TextRun {
                    len: text.len(),
                    font: Face::Interface.font(&Default::default()),
                    ..Default::default()
                };
                let start = std::time::Instant::now();
                let lines = system.shape_text(text.into(), px(14.), &[run], Some(px(width)), None);
                let time = start.elapsed();
                assert!(lines.unwrap()[0].wrap_boundaries().len() > 20);
                time
            })
            .collect();
        times.sort();
        println!(
            "{} bytes: fastest {:?}, median {:?}",
            text.len(),
            times[0],
            times[times.len() / 2]
        );
    }
}
