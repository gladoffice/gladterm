//! Where the characters of an open text are. The places come from the layout
//! that draws the text, so the caret always fits the glyphs.
use super::{
    drawing::{Area, Spot, corners, turned},
    editor::Placement,
};
use crate::chat_view::Stage;
use gpui::{Bounds, Pixels, Point, point, px, size};
use resvg::usvg;
use std::{cell::Cell, ops::Range, rc::Rc};
use unicode_bidi::{BidiInfo, Level};
use unicode_segmentation::UnicodeSegmentation;

/// The distance between two lines, for each pixel of the text size.
pub(super) const LEADING: f32 = 1.3;

/// What is drawn for a part of a line.
pub(super) fn drawn(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\t' => out.push_str("    "),
            // XML cannot have the first two. Nothing after the last one is laid out.
            '\u{fffe}' | '\u{ffff}' | '\u{2029}' => {}
            ch if ch.is_control() => {}
            ch => out.push(ch),
        }
    }
    out
}

/// Characters that share glyphs, as a range of the drawn line.
struct Cluster {
    range: Range<usize>,
    left: f32,
    right: f32,
    rtl: bool,
}

impl Cluster {
    /// The place of a byte. Characters of a ligature share its width.
    fn part(&self, at: usize) -> f32 {
        let at = at.clamp(self.range.start, self.range.end) - self.range.start;
        let width = (self.right - self.left) * at as f32 / self.range.len() as f32;
        if self.rtl {
            self.right - width
        } else {
            self.left + width
        }
    }
}

/// The glyphs come from left to right and do not say which characters they
/// belong to. Repeat how the layout has put the characters in that order.
fn clusters(drawn: &str, text: &usvg::Text) -> Vec<Cluster> {
    let bidi = BidiInfo::new(drawn, Some(Level::ltr()));
    let Some(paragraph) = bidi.paragraphs.first() else {
        return vec![];
    };
    let mut glyphs = (text.layouted().iter())
        .flat_map(|span| &span.positioned_glyphs)
        .map(|glyph| (glyph.text.len(), glyph.transform().tx));
    let end = text.bounding_box().right();
    let mut found: Vec<Cluster> = vec![];
    let (levels, runs) = bidi.visual_runs(paragraph, paragraph.range.clone());
    'runs: for mut rest in runs {
        let rtl = levels[rest.start].is_rtl();
        while !rest.is_empty() {
            // Only one of several glyphs for the same characters has their
            // text: the last one, or the first one from right to left.
            let mut left = None;
            let length = loop {
                let Some((length, x)) = glyphs.next() else {
                    break 'runs;
                };
                if rtl || left.is_none() {
                    left = Some(x);
                }
                if length > 0 {
                    break length.min(rest.len());
                }
            };
            let range = if rtl {
                rest.end -= length;
                rest.end..rest.end + length
            } else {
                rest.start += length;
                rest.start - length..rest.start
            };
            let left = left.unwrap_or(end);
            if let Some(before) = found.last_mut() {
                before.right = left.max(before.left);
            }
            found.push(Cluster {
                range,
                left,
                right: end.max(left),
                rtl,
            });
        }
    }
    found.sort_by_key(|cluster| cluster.range.start);
    found
}

/// A displayed character, up to the byte `end` of its line.
#[derive(Debug)]
pub(super) struct Character {
    end: usize,
    left: f32,
    right: f32,
    rtl: bool,
}

/// The characters of a line. `text` is its layout, maybe with more at the end.
pub(super) fn characters(line: &str, text: Option<&usvg::Text>) -> Vec<Character> {
    let clusters = text.map_or_else(Vec::new, |text| {
        let all: String = text.chunks().iter().map(|chunk| chunk.text()).collect();
        clusters(&all, text)
    });
    let (mut to, mut edge) = (0, 0.);
    line.grapheme_indices(true)
        .map(|(start, character)| {
            let from = to;
            to += drawn(character).len();
            let first = clusters.partition_point(|cluster| cluster.range.end <= from);
            let (left, right, rtl) = (clusters[first..].iter())
                .take_while(|cluster| cluster.range.start < to)
                .map(|cluster| {
                    let (a, b) = (cluster.part(from), cluster.part(to));
                    (a.min(b), a.max(b), cluster.rtl)
                })
                .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1), a.2))
                .unwrap_or((edge, edge, false));
            edge = if rtl { left } else { right };
            Character {
                end: start + character.len(),
                left,
                right,
                rtl,
            }
        })
        .collect()
}

pub(super) struct Row {
    pub(super) start: usize,
    pub(super) characters: Rc<[Character]>,
}

impl Row {
    fn end(&self) -> usize {
        self.start + self.characters.last().map_or(0, |last| last.end)
    }

    fn width(&self) -> f32 {
        (self.characters.iter()).fold(0., |width, character| character.right.max(width))
    }

    /// The left side of the caret before a byte of the text.
    fn caret(&self, index: usize) -> f32 {
        let at = index - self.start;
        let next = self.characters.partition_point(|c| c.end <= at);
        match (self.characters.get(next), self.characters.last()) {
            (Some(next), _) if next.rtl => next.right,
            (Some(next), _) => next.left,
            (None, Some(last)) if last.rtl => last.left,
            (None, Some(last)) => last.right,
            (None, None) => 0.,
        }
    }

    fn hit(&self, x: f32) -> usize {
        let far = |c: &Character| (c.left - x).max(x - c.right).max(0.);
        let nearest =
            (self.characters.iter().enumerate()).min_by(|(_, a), (_, b)| far(a).total_cmp(&far(b)));
        let Some((i, nearest)) = nearest else {
            return self.start;
        };
        if (x > (nearest.left + nearest.right) / 2.) != nearest.rtl {
            self.start + nearest.end
        } else {
            self.start + i.checked_sub(1).map_or(0, |i| self.characters[i].end)
        }
    }

    /// The sides of the characters that start in a range of the text. One in
    /// both directions can have gaps.
    fn spans(&self, range: &Range<usize>) -> Vec<(f32, f32)> {
        let mut spans: Vec<(f32, f32)> = vec![];
        let mut start = self.start;
        for c in self.characters.iter() {
            let inside = range.contains(&start);
            start = self.start + c.end;
            if !inside || c.left == c.right {
                continue;
            }
            match spans.last_mut() {
                Some(last) if last.1 == c.left => last.1 = c.right,
                Some(last) if last.0 == c.right => last.0 = c.left,
                _ => spans.push((c.left, c.right)),
            }
        }
        spans
    }
}

/// An open text at its place in the window.
pub(super) struct Written {
    /// At least one.
    pub(super) rows: Vec<Row>,
    pub(super) size: f32,
    pub(super) at: Spot,
    pub(super) turns: u8,
    pub(super) place: Rc<Cell<Placement>>,
}

impl Written {
    /// The room for the lines in the picture. Empty text has some too.
    pub(super) fn area(&self) -> Area {
        let width = (self.rows.iter()).fold(self.size / 2., |width, row| row.width().max(width));
        let height = self.rows.len() as f32 * LEADING * self.size;
        corners(self.at, self.at + turned(point(width, height), self.turns))
    }

    fn row(&self, index: usize) -> usize {
        self.rows.partition_point(|row| row.start <= index) - 1
    }

    fn window(&self, a: Spot, b: Spot, least: f32) -> Bounds<Pixels> {
        let to = |p| self.at + turned(p, self.turns);
        let mut area = self.place.get().area(corners(to(a), to(b)));
        area.size = area.size.max(&size(px(least), px(least)));
        area
    }

    /// Bounds between two heights of the lines with a range.
    fn cover(&self, range: Range<usize>, top: f32, bottom: f32) -> Vec<Bounds<Pixels>> {
        (self.rows.iter().enumerate())
            .flat_map(|(i, row)| row.spans(&range).into_iter().map(move |span| (i, span)))
            .map(|(i, (left, right))| {
                let y = |part: f32| (i as f32 * LEADING + part) * self.size;
                self.window(point(left, y(top)), point(right, y(bottom)), 1.)
            })
            .collect()
    }
}

impl Stage for Written {
    fn caret(&self, index: usize) -> Bounds<Pixels> {
        let row = self.row(index);
        let x = self.rows[row].caret(index);
        let y = |row: usize| row as f32 * LEADING * self.size;
        self.window(point(x, y(row)), point(x, y(row + 1)), 2.)
    }

    fn hit(&self, p: Point<Pixels>) -> usize {
        let p = turned(self.place.get().spot(p) - self.at, 4 - self.turns);
        let row = (p.y / (LEADING * self.size)).max(0.) as usize;
        self.rows[row.min(self.rows.len() - 1)].hit(p.x)
    }

    fn step(&self, index: usize, up: bool, wanted: Option<Pixels>) -> (usize, Pixels) {
        let row = self.row(index);
        let x = wanted.map_or_else(|| self.rows[row].caret(index), f32::from);
        let next = if up {
            row.checked_sub(1)
        } else {
            Some(row + 1)
        };
        let index = match next.map(|row| self.rows.get(row)) {
            None => 0,
            Some(None) => self.rows[row].end(),
            Some(Some(row)) => row.hit(x),
        };
        (index, px(x))
    }

    fn areas(&self, range: Range<usize>) -> Vec<Bounds<Pixels>> {
        self.cover(range, 0., LEADING)
    }

    fn underlines(&self, range: Range<usize>) -> Vec<Bounds<Pixels>> {
        self.cover(range, 1.12, 1.16)
    }
}
