//! Added by GladTerm: rows, carets and selections of text with letters from
//! right to left, after the Unicode Bidirectional Algorithm (UAX #9).
//!
//! The platform shapes a whole line. Its glyphs are put in the order of the text
//! to find the breaks, and then row by row in the order on screen. A wrap
//! boundary is still the first glyph of a row, so painting goes on as before.
use super::line_layout::WrapScratch;
use crate::{FontId, LineLayout, Pixels, ShapedGlyph, ShapedGlyphs, ShapedRun, WrapBoundary, px};
use smallvec::SmallVec;
use std::ops::Range;
use unicode_bidi::ParagraphBidiInfo;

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
    left: Pixels,
    advance: Pixels,
    glyphs: Vec<(FontId, ShapedGlyph)>,
}

/// The clusters in the order of the text.
fn clusters(layout: &LineLayout) -> Vec<Shaped> {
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

/// Put clusters next to each other. `rows` has the number of clusters in each row.
fn assemble<'a>(
    layout: &LineLayout,
    clusters: impl Iterator<Item = &'a Shaped>,
    mut rows: impl Iterator<Item = usize>,
) -> (LineLayout, SmallVec<[WrapBoundary; 1]>) {
    let mut runs: Vec<ShapedRun> = Vec::new();
    let mut boundaries = SmallVec::new();
    let mut left = rows.next();
    let mut x = px(0.);
    for cluster in clusters {
        let mut first = left == Some(0);
        if first {
            left = rows.next();
        }
        left = left.map(|left| left - 1);
        for (font_id, glyph) in &cluster.glyphs {
            let mut glyph = glyph.clone();
            glyph.position.x += x - cluster.left;
            if runs.last().is_none_or(|run| run.font_id != *font_id) {
                runs.push(ShapedRun {
                    font_id: *font_id,
                    glyphs: ShapedGlyphs::default(),
                });
            }
            let run_ix = runs.len() - 1;
            if std::mem::take(&mut first) {
                let glyph_ix = runs[run_ix].glyphs.len();
                boundaries.push(WrapBoundary { run_ix, glyph_ix });
            }
            runs[run_ix].glyphs.push(glyph);
        }
        x += cluster.advance;
    }
    let layout = LineLayout {
        font_size: layout.font_size,
        width: x,
        ascent: layout.ascent,
        descent: layout.descent,
        runs,
        len: layout.len,
    };
    (layout, boundaries)
}

/// Put the rows of a text in order, or nothing if it has only text from left to right.
pub(super) fn arrange(
    layout: &LineLayout,
    text: &str,
    wrap_width: Option<Pixels>,
    max_lines: Option<usize>,
    scratch: &mut WrapScratch,
) -> Option<(LineLayout, SmallVec<[WrapBoundary; 1]>, Places)> {
    if !may_have_rtl(text) {
        return None;
    }
    let bidi = ParagraphBidiInfo::new(text, None);
    if !bidi.has_rtl() {
        return None;
    }
    let mut clusters = clusters(layout);
    let mut starts = vec![0];
    if let Some(width) = wrap_width {
        let (logical, _) = assemble(layout, clusters.iter(), std::iter::empty());
        let breaks = logical.compute_wrap_boundaries(text, width, max_lines, scratch);
        starts.extend(
            breaks
                .iter()
                .map(|at| logical.runs[at.run_ix].glyphs[at.glyph_ix].index),
        );
    }
    if bidi.paragraph_level.is_rtl() {
        // The blanks where a row breaks are at its left end and would move it to the right.
        for &start in &starts[1..] {
            let next = clusters.partition_point(|cluster| cluster.start < start);
            (clusters[..next].iter_mut().rev())
                .take_while(|cluster| text.as_bytes()[cluster.start] == b' ')
                .for_each(|cluster| cluster.advance = px(0.));
        }
    }

    let at = |byte| clusters.partition_point(|cluster| cluster.start < byte);
    let mut order = Vec::with_capacity(clusters.len());
    let mut rows = Vec::with_capacity(starts.len());
    for (row, &start) in starts.iter().enumerate() {
        let range = start..starts.get(row + 1).copied().unwrap_or(text.len());
        let (levels, runs) = bidi.visual_runs(range.clone());
        let mut placed = Vec::with_capacity(at(range.end) - at(range.start));
        let mut left = px(0.);
        for run in runs {
            let rtl = levels[run.start].is_rtl();
            let inside = at(run.start)..at(run.end);
            for nth in 0..inside.len() {
                let index = if rtl {
                    inside.end - 1 - nth
                } else {
                    inside.start + nth
                };
                let cluster = &clusters[index];
                let next = clusters.get(index + 1).map_or(range.end, |next| next.start);
                let right = left + cluster.advance;
                placed.push(Cluster {
                    range: cluster.start..next,
                    left,
                    right,
                    rtl,
                });
                order.push(cluster);
                left = right;
            }
        }
        rows.push(Row {
            range,
            clusters: placed,
        });
    }
    let counts = rows.iter().map(|row| row.clusters.len());
    let (layout, boundaries) = assemble(layout, order.into_iter(), counts);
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

    fn x(&self, at: usize) -> Pixels {
        // At the end of the row the caret stands behind the last character.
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
    pub(super) fn position(&self, index: usize) -> Option<(usize, Pixels)> {
        let row = (self.rows.iter()).position(|row| index <= row.range.end)?;
        Some((row, self.rows[row].x(index)))
    }

    /// The character at a place, or the end of the row on that side.
    pub(super) fn index(&self, row: usize, x: Pixels, closest: bool) -> Result<usize, usize> {
        let row = self.rows.get(row).ok_or(0usize)?;
        let beside = if x < px(0.) {
            Some(self.rtl)
        } else {
            (x >= row.width()).then_some(!self.rtl)
        };
        if let Some(end) = beside {
            return Err(if end { row.range.end } else { row.range.start });
        }
        let cluster = (row.clusters.iter())
            .find(|cluster| x < cluster.right)
            .ok_or(row.range.end)?;
        let behind = (x > (cluster.left + cluster.right) / 2.) != cluster.rtl;
        Ok(if closest && behind {
            cluster.range.end
        } else {
            cluster.range.start
        })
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
