//! Added by GladTerm: rows, carets and selections of text with letters from
//! right to left, after the Unicode Bidirectional Algorithm (UAX #9).
//!
//! GPUI works on lines whose glyphs go from left to right. The clusters of such a text
//! are first put in the order of the text, so that GPUI chooses the rows as in any other
//! text. Then each row is sorted as it shows, and the index of a glyph counts the bytes
//! from the left. A row has the same range of bytes in both orders, so GPUI can paint
//! the result as it is. `Order` leads from the places on screen to the text.
use super::DecorationRun;
use crate::{FontId, LineLayout, Pixels, ShapedGlyph, ShapedGlyphs, ShapedRun, WrapBoundary, px};
use smallvec::SmallVec;
use std::ops::Range;
use unicode_bidi::{BidiClass::*, Level, ParagraphBidiInfo};
use unicode_segmentation::UnicodeSegmentation;

/// Whether a text has a character of the classes R or AL, which are nearly all letters.
/// Marks for the direction and Arabic digits do not count. All are in these blocks.
pub fn has_rtl_letter(text: &str) -> bool {
    !text.is_ascii()
        && text.chars().any(|c| {
            matches!(c,
                '\u{590}'..='\u{61b}' | '\u{61d}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}'
                | '\u{fe70}'..='\u{feff}' | '\u{10800}'..='\u{10fff}' | '\u{1e800}'..='\u{1efff}')
                && matches!(unicode_bidi::bidi_class(c), R | AL)
        })
}

/// Whether a text has such letters and starts from the right (rules P2 and P3).
pub fn starts_from_right(text: &str) -> bool {
    has_rtl_letter(text) && unicode_bidi::get_base_direction(text) == unicode_bidi::Direction::Rtl
}

/// Glyphs for the same characters. Their places count from the left end of the cluster.
struct Cluster {
    start: usize,
    advance: Pixels,
    glyphs: SmallVec<[(FontId, ShapedGlyph); 1]>,
}

/// The clusters in the order of the text. Each starts at a character with a glyph of its
/// own. A mark can have another index than its letter. It belongs to the letter, or to the
/// ligature that has the letter.
fn clusters(layout: &LineLayout, text: &str) -> Vec<Cluster> {
    let glyphs = layout.runs.iter().flat_map(|run| &run.glyphs);
    let mut drawn: Vec<_> = glyphs.map(|glyph| glyph.index).collect();
    drawn.sort_unstable();
    let characters: Vec<_> = (text.grapheme_indices(true).map(|(at, _)| at))
        .filter(|at| *at == 0 || drawn.binary_search(at).is_ok())
        .collect();
    let mut clusters: Vec<Cluster> = Vec::new();
    for run in &layout.runs {
        for glyph in &run.glyphs {
            let character = characters.partition_point(|at| *at <= glyph.index);
            let start = characters[character - 1];
            let glyph = (run.font_id, glyph.clone());
            match clusters.last_mut() {
                Some(last) if last.start == start => last.glyphs.push(glyph),
                _ => clusters.push(Cluster {
                    start,
                    advance: px(0.),
                    glyphs: SmallVec::from_iter([glyph]),
                }),
            }
        }
    }
    let mut end = layout.width;
    for cluster in clusters.iter_mut().rev() {
        // A mark can stand in front of its letter, and hang over either side of it. GPUI
        // takes the first glyph for the left end.
        let start = cluster.start;
        cluster.glyphs.sort_by(|(_, a), (_, b)| {
            let marks = (a.index != start).cmp(&(b.index != start));
            marks.then(a.position.x.0.total_cmp(&b.position.x.0))
        });
        let left = cluster.glyphs[0].1.position.x;
        for (_, glyph) in &mut cluster.glyphs {
            glyph.position.x -= left;
        }
        cluster.advance = (end - left).max(px(0.));
        end = left;
    }
    clusters.sort_by_key(|cluster| cluster.start);
    clusters.dedup_by(|next, cluster| {
        let same = next.start == cluster.start;
        if same {
            for (font_id, mut glyph) in next.glyphs.drain(..) {
                glyph.position.x += cluster.advance;
                cluster.glyphs.push((font_id, glyph));
            }
            cluster.advance += next.advance;
        }
        same
    });
    clusters
}

/// Put a cluster at the end of a line, with `at` as the index of its glyphs.
fn push(line: &mut LineLayout, cluster: &Cluster, at: usize, x: Pixels) -> WrapBoundary {
    let mut first = None;
    for (font_id, glyph) in &cluster.glyphs {
        if line.runs.last().is_none_or(|run| run.font_id != *font_id) {
            line.runs.push(ShapedRun {
                font_id: *font_id,
                glyphs: ShapedGlyphs::default(),
            });
        }
        let run_ix = line.runs.len() - 1;
        let glyphs = &mut line.runs[run_ix].glyphs;
        let glyph_ix = glyphs.len();
        first.get_or_insert(WrapBoundary { run_ix, glyph_ix });
        let mut glyph = glyph.clone();
        glyph.position.x += x;
        glyph.index = at;
        glyphs.push(glyph);
    }
    first.unwrap()
}

/// Rule L1: tabs, and blanks in front of them or at the end of a row, have the direction
/// of the paragraph.
fn levels(row: &[Cluster], bidi: &ParagraphBidiInfo) -> Vec<Level> {
    let mut levels: Vec<_> = row.iter().map(|c| bidi.levels[c.start]).collect();
    let mut reset = true;
    for (level, cluster) in levels.iter_mut().zip(row).rev() {
        reset = match bidi.original_classes[cluster.start] {
            B | S => true,
            WS | FSI | LRI | RLI | PDI | LRE | LRO | RLE | RLO | PDF | BN => reset,
            _ => false,
        };
        if reset {
            *level = bidi.paragraph_level;
        }
    }
    levels
}

/// Put a line in the order on screen, or nothing if it has no letter from right to left.
/// `wrap` chooses the rows of a line from left to right, up to a number of them.
///
/// Rare limits: a width below one character can part it from its marks, a first character
/// without a glyph lends its style to the next one, and separators of paragraphs inside
/// the line do not end the order of the first one.
pub(super) fn arrange(
    layout: &LineLayout,
    text: &str,
    max_lines: Option<usize>,
    wrap: impl FnOnce(&LineLayout, Option<usize>) -> SmallVec<[WrapBoundary; 1]>,
) -> Option<(LineLayout, SmallVec<[WrapBoundary; 1]>, Order)> {
    if !has_rtl_letter(text) {
        return None;
    }
    let empty = || LineLayout {
        runs: Vec::new(),
        width: px(0.),
        ..*layout
    };
    let clusters = clusters(layout, text);
    let mut line = empty();
    for cluster in &clusters {
        let x = line.width;
        push(&mut line, cluster, cluster.start, x);
        line.width += cluster.advance;
    }
    let max_lines = max_lines.map(|max| max.max(1));
    // One more row tells where the last visible one ends.
    let breaks = wrap(&line, max_lines.map(|max| max.saturating_add(1)));
    let mut ends: Vec<_> = (breaks.iter())
        .map(|at| line.runs[at.run_ix].glyphs[at.glyph_ix].index)
        .map(|start| clusters.partition_point(|cluster| cluster.start < start))
        .collect();
    ends.push(clusters.len());
    ends.truncate(max_lines.unwrap_or(usize::MAX));

    let bidi = ParagraphBidiInfo::new(text, None);
    let byte = |cluster: usize| match clusters.get(cluster) {
        _ if cluster == 0 => 0,
        Some(cluster) => cluster.start,
        None => text.len(),
    };
    let mut line = empty();
    let mut boundaries = SmallVec::new();
    let mut order = Order {
        letters: Vec::new(),
        rows: Vec::new(),
        parts: Vec::new(),
        end: byte(ends[ends.len() - 1]),
        rtl: bidi.paragraph_level.is_rtl(),
    };
    let mut first = 0;
    for (number, end) in ends.into_iter().enumerate() {
        let row = &clusters[first..end];
        let blanks = (row.iter().rev())
            .take_while(|cluster| text.as_bytes()[cluster.start] == b' ')
            .count();
        let levels = levels(row, &bidi);
        let (row_x, mut left, mut at) = (line.width, px(0.), byte(first));
        let mut boxes = Vec::with_capacity(row.len());
        for index in ParagraphBidiInfo::reorder_visual(&levels) {
            // Blanks in front of a wrap would move a row that starts at the right.
            let hidden = order.rtl && index >= row.len() - blanks && end < clusters.len();
            let advance = if hidden { px(0.) } else { row[index].advance };
            let place = push(&mut line, &row[index], at, row_x + left);
            if boundaries.len() < number {
                boundaries.push(place);
            }
            let range = byte(first + index)..byte(first + index + 1);
            // DirectWrite can give a mark for the direction no glyph of its own. It takes
            // no room from the letter that it shares one with.
            let mark = |c| matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}');
            let part = &text[range.clone()];
            let start = range.end - part.trim_start_matches(mark).len();
            let end = range.start + part.trim_end_matches(mark).len();
            let body = if start < end {
                start..end
            } else {
                range.clone()
            };
            let letter = Letter {
                range: body.clone(),
                left,
                right: left + advance,
                rtl: levels[index].is_rtl(),
            };
            for (range, leading) in [
                (range.start..body.start, true),
                (body.end..range.end, false),
            ] {
                if !range.is_empty() {
                    let x = letter.side(leading);
                    boxes.push(Letter {
                        range,
                        left: x,
                        right: x,
                        ..letter
                    });
                }
            }
            boxes.push(letter);
            order.parts.push((at, range.start));
            at += range.len();
            left += advance;
        }
        line.width += left;
        boxes.sort_by_key(|cluster| cluster.range.start);
        order.rows.push(order.letters.len());
        order.letters.extend(letters(&boxes, text));
        first = end;
    }
    order.parts.push((order.end, order.end));
    Some((line, boundaries, order))
}

/// Divide the width of a glyph among its characters, or join glyphs of one character.
fn letters(clusters: &[Letter], text: &str) -> Vec<Letter> {
    let (Some(first), Some(last)) = (clusters.first(), clusters.last()) else {
        return Vec::new();
    };
    let start = first.range.start;
    let characters = text[start..last.range.end].grapheme_indices(true);
    let mut rest = clusters;
    characters
        .map(|(at, character)| {
            let range = start + at..start + at + character.len();
            while rest[0].range.end <= range.start {
                rest = &rest[1..];
            }
            let shared = rest.iter().take_while(|c| c.range.start < range.end);
            let sides = shared.map(|cluster| (cluster.sides(&range), cluster.rtl));
            let joined = sides.reduce(|(a, _), (b, rtl)| ((a.0.min(b.0), a.1.max(b.1)), rtl));
            let ((left, right), rtl) = joined.unwrap();
            Letter {
                range,
                left,
                right,
                rtl,
            }
        })
        .collect()
}

/// A character as the reader sees it. The sides count from the left end of its row.
#[derive(Debug, Clone)]
struct Letter {
    range: Range<usize>,
    left: Pixels,
    right: Pixels,
    rtl: bool,
}

impl Letter {
    /// What a range of the text covers of it.
    fn sides(&self, range: &Range<usize>) -> (Pixels, Pixels) {
        let part = |at: usize| {
            let at = at.clamp(self.range.start, self.range.end) - self.range.start;
            let part = (self.right - self.left) * (at as f32 / self.range.len() as f32);
            if self.rtl {
                self.right - part
            } else {
                self.left + part
            }
        };
        let (start, end) = (part(range.start), part(range.end));
        (start.min(end), start.max(end))
    }

    /// The side where reading begins, or the other one.
    fn side(&self, leading: bool) -> Pixels {
        if self.rtl == leading {
            self.right
        } else {
            self.left
        }
    }
}

/// Where the letters of a line are that has some from right to left.
#[derive(Debug)]
pub(crate) struct Order {
    /// In the order of the text.
    letters: Vec<Letter>,
    /// The first letter of each row.
    rows: Vec<usize>,
    /// Where the clusters start, counted from the left and in the text.
    parts: Vec<(usize, usize)>,
    /// The end of the last row. A limit of rows can leave out more.
    end: usize,
    /// The direction of the paragraph.
    pub(super) rtl: bool,
}

impl Order {
    fn row(&self, row: usize) -> Option<&[Letter]> {
        let end = self.rows.get(row + 1).copied();
        self.letters
            .get(*self.rows.get(row)?..end.unwrap_or(self.letters.len()))
    }

    /// The row and the distance from its left end for the caret in front of a byte. A
    /// byte belongs to the row that it starts.
    pub(super) fn caret(&self, index: usize) -> (usize, Pixels) {
        let letter = self.letters.partition_point(|l| l.range.start <= index);
        let letter = letter.saturating_sub(1);
        let row = self.rows.partition_point(|first| *first <= letter) - 1;
        let found = self.letters.get(letter);
        (row, found.map_or(px(0.), |l| l.side(index < self.end)))
    }

    /// The letter at a place, or beside the row its start or end. The end of a row is the
    /// start of the next one.
    pub(super) fn letter_at(&self, row: usize, x: Pixels) -> Result<usize, usize> {
        let letters = self.row(row).ok_or(0usize)?;
        if let Some(letter) = letters.iter().find(|l| l.left <= x && x < l.right) {
            return Ok(letter.range.start);
        }
        Err(if (x < px(0.)) != self.rtl {
            letters.first().map_or(0, |letter| letter.range.start)
        } else {
            letters.last().map_or(0, |letter| letter.range.end)
        })
    }

    /// The closest caret in a row. Two can share a place where the direction changes.
    /// Then it is that of the letter at `x`.
    pub(super) fn caret_at(&self, row: usize, x: Pixels) -> Result<usize, usize> {
        let letters = self.row(row).ok_or(0usize)?;
        let places = letters.iter().map(|letter| {
            let beside = x < letter.left || x >= letter.right;
            (letter.range.start, letter.side(true), beside)
        });
        let end = (row + 1 == self.rows.len()).then(|| (self.end, self.caret(self.end).1, true));
        let closest = places.chain(end).min_by(|a, b| {
            let far = |place: &(usize, Pixels, bool)| (place.1 - x).abs();
            far(a).0.total_cmp(&far(b).0).then(a.2.cmp(&b.2))
        });
        closest.map(|place| place.0).ok_or(0)
    }

    /// The parts of the rows that a range of the text covers.
    pub(super) fn spans(&self, range: &Range<usize>) -> Vec<(usize, Range<Pixels>)> {
        let mut spans: Vec<(usize, Range<Pixels>)> = Vec::new();
        for row in 0..self.rows.len() {
            for letter in self.row(row).into_iter().flatten() {
                let (left, right) = letter.sides(range);
                if left == right {
                    continue;
                }
                match spans.last_mut() {
                    Some((last, span)) if *last == row && span.end == left => span.end = right,
                    Some((last, span)) if *last == row && span.start == right => span.start = left,
                    _ => spans.push((row, left..right)),
                }
            }
        }
        spans
    }

    /// The byte of the text for the index of a glyph.
    pub(super) fn text_index(&self, index: usize) -> usize {
        let part = self.parts.partition_point(|part| part.0 <= index);
        self.parts[part.saturating_sub(1)].1
    }

    /// Cut the styles of the text so that they follow the glyphs.
    pub(super) fn sort(&self, runs: &[DecorationRun]) -> Vec<DecorationRun> {
        let mut ends = Vec::with_capacity(runs.len());
        for run in runs {
            ends.push(ends.last().unwrap_or(&0) + run.len as usize);
        }
        let mut sorted: Vec<DecorationRun> = Vec::new();
        let mut last = None;
        let shown = self.parts.iter().map(|part| part.0).skip(1);
        for ((start, from), end) in self.parts.iter().zip(shown) {
            let (mut at, end) = (*from, from + end - start);
            while at < end {
                let run = ends.partition_point(|end| *end <= at);
                let Some(run_end) = ends.get(run) else {
                    return sorted;
                };
                let len = (end.min(*run_end) - at) as u32;
                match sorted.last_mut() {
                    Some(same) if last == Some(run) => same.len += len,
                    _ => sorted.push(DecorationRun {
                        len,
                        ..runs[run].clone()
                    }),
                }
                last = Some(run);
                at += len as usize;
            }
        }
        sorted
    }
}

#[cfg(test)]
mod tests;
