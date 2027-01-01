//! Added by GladTerm: rows, carets and selections of text with letters from
//! right to left, after the Unicode Bidirectional Algorithm (UAX #9).
//!
//! The platform shapes a whole line. Rows break in the order of the text, and the
//! glyphs of each one are put in the order on screen. A wrap boundary is still the
//! first glyph of a row, so painting goes on as before. Every byte has its caret in
//! one row: the one that it starts or is inside of.
use super::LineWrapper;
use crate::{FontId, LineLayout, Pixels, ShapedGlyph, ShapedGlyphs, ShapedRun, WrapBoundary, px};
use smallvec::SmallVec;
use std::ops::Range;
use unicode_bidi::{BidiClass::*, Level, ParagraphBidiInfo};

/// Glyphs for the same characters. The sides count from the left end of the row.
#[derive(Debug)]
struct Cluster {
    range: Range<usize>,
    left: Pixels,
    right: Pixels,
    rtl: bool,
}

#[derive(Debug)]
struct Row {
    range: Range<usize>,
    /// Where the last caret of the row stands.
    last: usize,
    /// From left to right.
    clusters: Vec<Cluster>,
}

/// Where the characters of a wrapped line are.
#[derive(Debug)]
pub(crate) struct Places {
    rows: Vec<Row>,
    rtl: bool,
}

/// Whether a text can have a letter from right to left. All of them are in these blocks.
fn may_have_rtl(text: &str) -> bool {
    !text.is_ascii()
        && text.chars().any(|c| {
            matches!(c,
                '\u{590}'..='\u{8ff}' | '\u{200f}' | '\u{202b}' | '\u{202e}' | '\u{2067}'
                | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}'
                | '\u{10800}'..='\u{10fff}' | '\u{1e800}'..='\u{1efff}')
        })
}

/// Whether the first letter of a text with a direction goes from right to left (rules
/// P2 and P3).
pub fn starts_from_right(text: &str) -> bool {
    may_have_rtl(text) && unicode_bidi::get_base_direction(text) == unicode_bidi::Direction::Rtl
}

/// The glyphs of one cluster as the platform has placed them.
struct Shaped {
    start: usize,
    blank: bool,
    left: Pixels,
    advance: Pixels,
    glyphs: Vec<(FontId, ShapedGlyph)>,
}

/// The clusters in the order of the text.
fn clusters(layout: &LineLayout, text: &str) -> Vec<Shaped> {
    let mut clusters: Vec<Shaped> = Vec::new();
    for run in &layout.runs {
        for glyph in &run.glyphs {
            let (glyph, x) = ((run.font_id, glyph.clone()), glyph.position.x);
            match clusters.last_mut() {
                Some(last) if last.start == glyph.1.index => {
                    // A mark can stand in front of its letter.
                    last.left = last.left.min(x);
                    last.glyphs.push(glyph);
                }
                _ => clusters.push(Shaped {
                    start: glyph.1.index,
                    blank: text.as_bytes()[glyph.1.index] == b' ',
                    left: x,
                    advance: px(0.),
                    glyphs: vec![glyph],
                }),
            }
        }
    }
    let mut end = layout.width;
    for cluster in clusters.iter_mut().rev() {
        cluster.advance = (end - cluster.left).max(px(0.));
        end = cluster.left;
    }
    clusters.sort_by_key(|cluster| cluster.start);
    clusters
}

/// The first cluster of every row. A blank never starts a row by itself: those at the
/// end of a row take no room.
fn rows(
    clusters: &[Shaped],
    text: &str,
    wrap_width: Option<Pixels>,
    max_lines: Option<usize>,
) -> Vec<usize> {
    let mut rows = vec![0];
    let Some(wrap_width) = wrap_width else {
        return rows;
    };
    let mut breaks = LineWrapper::break_indices(text).peekable();
    let mut candidate = None;
    let (mut row_x, mut x) = (px(0.), px(0.));
    for (index, cluster) in clusters.iter().enumerate() {
        let first = index == rows[rows.len() - 1];
        while breaks.next_if(|at| *at < cluster.start).is_some() {}
        if !first && breaks.peek() == Some(&cluster.start) {
            candidate = Some((index, x));
        }
        let end = x + cluster.advance;
        if !first && !cluster.blank && end - row_x > wrap_width {
            let (start, start_x) = candidate.take().unwrap_or((index, x));
            rows.push(start);
            row_x = start_x;
            // One more row tells where the last visible one ends.
            if max_lines.is_some_and(|max| rows.len() > max) {
                break;
            }
        }
        x = end;
    }
    rows
}

/// Rule L1: tabs, and blanks in front of them or at the end of a row, have the direction
/// of the paragraph.
fn levels(clusters: &[Shaped], bidi: &ParagraphBidiInfo) -> Vec<Level> {
    let mut levels: Vec<_> = (clusters.iter())
        .map(|cluster| bidi.levels[cluster.start])
        .collect();
    let mut reset = true;
    for (level, cluster) in levels.iter_mut().zip(clusters).rev() {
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

/// Put the rows of a text in order, or nothing if it has only text from left to right.
pub(super) fn arrange(
    layout: &LineLayout,
    text: &str,
    wrap_width: Option<Pixels>,
    max_lines: Option<usize>,
) -> Option<(LineLayout, SmallVec<[WrapBoundary; 1]>, Places)> {
    if !may_have_rtl(text) {
        return None;
    }
    let bidi = ParagraphBidiInfo::new(text, None);
    if !bidi.has_rtl() {
        return None;
    }
    let mut clusters = clusters(layout, text);
    let starts = rows(&clusters, text, wrap_width, max_lines);
    let mut runs: Vec<ShapedRun> = Vec::new();
    let mut boundaries = SmallVec::new();
    let mut rows = Vec::with_capacity(starts.len());
    let mut row_x = px(0.);
    for (number, &start) in starts
        .iter()
        .take(max_lines.unwrap_or(usize::MAX).max(1))
        .enumerate()
    {
        let next = starts.get(number + 1).copied();
        let end = next.unwrap_or(clusters.len());
        let byte = |index: usize| clusters.get(index).map_or(text.len(), |c| c.start);
        let range = if number == 0 { 0 } else { byte(start) }..byte(end);
        // A caret shows at the end of the last row only. That byte starts the next one.
        let last = if next.is_some() {
            byte(end - 1)
        } else {
            range.end
        };
        let ends: Vec<_> = (start..end).map(|index| byte(index + 1)).collect();

        let inside = &mut clusters[start..end];
        let blanks = inside.iter().rev().take_while(|c| c.blank).count();
        let (visible, blanks) = inside.split_at_mut(inside.len() - blanks);
        let mut room = match (next, wrap_width) {
            (Some(_), _) => px(0.),
            (None, None) => Pixels::MAX,
            (None, Some(width)) => {
                let used = visible
                    .iter()
                    .fold(px(0.), |x, cluster| x + cluster.advance);
                (width - used).max(px(0.))
            }
        };
        for blank in blanks {
            blank.advance = blank.advance.min(room);
            room -= blank.advance;
        }

        let levels = levels(inside, &bidi);
        let mut placed = Vec::with_capacity(inside.len());
        let mut left = px(0.);
        for index in ParagraphBidiInfo::reorder_visual(&levels) {
            let cluster = &inside[index];
            for (font_id, glyph) in &cluster.glyphs {
                if runs.last().is_none_or(|run| run.font_id != *font_id) {
                    runs.push(ShapedRun {
                        font_id: *font_id,
                        glyphs: ShapedGlyphs::default(),
                    });
                }
                let run_ix = runs.len() - 1;
                let glyphs = &mut runs[run_ix].glyphs;
                if boundaries.len() < number {
                    let glyph_ix = glyphs.len();
                    boundaries.push(WrapBoundary { run_ix, glyph_ix });
                }
                let mut glyph = glyph.clone();
                glyph.position.x += row_x + left - cluster.left;
                glyphs.push(glyph);
            }
            let right = left + cluster.advance;
            placed.push(Cluster {
                range: cluster.start..ends[index],
                left,
                right,
                rtl: levels[index].is_rtl(),
            });
            left = right;
        }
        row_x += left;
        rows.push(Row {
            range,
            last,
            clusters: placed,
        });
    }
    let layout = LineLayout {
        font_size: layout.font_size,
        width: row_x,
        ascent: layout.ascent,
        descent: layout.descent,
        runs,
        len: layout.len,
    };
    let rtl = bidi.paragraph_level.is_rtl();
    Some((layout, boundaries, Places { rows, rtl }))
}

impl Cluster {
    /// The place of a byte. Characters that share a glyph share its width.
    fn part(&self, at: usize) -> Pixels {
        let (start, end) = if self.rtl {
            (self.right, self.left)
        } else {
            (self.left, self.right)
        };
        if at <= self.range.start {
            start
        } else if at >= self.range.end {
            end
        } else {
            start + (end - start) * ((at - self.range.start) as f32 / self.range.len() as f32)
        }
    }
}

impl Row {
    fn width(&self) -> Pixels {
        self.clusters.last().map_or(px(0.), |last| last.right)
    }

    /// The caret in front of a byte, or behind the last one.
    fn x(&self, at: usize) -> Pixels {
        let found = (self.clusters.iter())
            .find(|cluster| cluster.range.contains(&at))
            .or_else(|| self.clusters.iter().max_by_key(|cluster| cluster.range.end));
        found.map_or(px(0.), |cluster| cluster.part(at))
    }
}

impl Places {
    pub(super) fn starts(&self) -> impl Iterator<Item = usize> {
        self.rows.iter().map(|row| row.range.start)
    }

    /// The row and the distance from its left end.
    pub(super) fn position(&self, index: usize) -> (usize, Pixels) {
        let row = self.rows.partition_point(|row| row.range.end <= index);
        let row = row.min(self.rows.len() - 1);
        (row, self.rows[row].x(index))
    }

    /// The character at a place, or with `closest` the one whose caret is next to it.
    /// Beside the row it is the first or last caret.
    pub(super) fn index(&self, row: usize, x: Pixels, closest: bool) -> Result<usize, usize> {
        let row = self.rows.get(row).ok_or(0usize)?;
        if x < px(0.) || x >= row.width() {
            let end = (x < px(0.)) == self.rtl;
            return Err(if end { row.last } else { row.range.start });
        }
        if closest {
            let carets = (row.clusters.iter()).map(|c| (c.range.start, c.part(c.range.start)));
            let carets = carets.chain([(row.last, row.x(row.last))]);
            let nearest = carets.min_by_key(|caret| (caret.1 - x).abs());
            return nearest.map(|caret| caret.0).ok_or(row.last);
        }
        let found = row.clusters.iter().find(|cluster| x < cluster.right);
        found.map(|cluster| cluster.range.start).ok_or(row.last)
    }

    /// The parts of the rows that a range of the text covers, from left to right.
    pub(super) fn spans(&self, range: &Range<usize>) -> Vec<(usize, Range<Pixels>)> {
        let mut spans: Vec<(usize, Range<Pixels>)> = Vec::new();
        for (number, row) in self.rows.iter().enumerate() {
            for cluster in &row.clusters {
                if cluster.range.start >= range.end || cluster.range.end <= range.start {
                    continue;
                }
                let (a, b) = (cluster.part(range.start), cluster.part(range.end));
                let (left, right) = (a.min(b), a.max(b));
                match spans.last_mut() {
                    Some((last, span)) if *last == number && span.end == left => span.end = right,
                    _ => spans.push((number, left..right)),
                }
            }
        }
        spans
    }

    pub(super) fn width(&self, row: usize) -> Pixels {
        self.rows.get(row).map_or(px(0.), Row::width)
    }
}
