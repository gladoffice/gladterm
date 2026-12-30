//! Marks search matches in the rows on screen. Only a new frame, pattern or
//! selection runs the pattern again, and nothing here reads the PTY.
use super::{Client, Frame, Run};
use crate::{tabs::Hits, wire::Transcript};
use gpui::Context;
use std::{cell::RefCell, ops::Range, rc::Rc, sync::Arc};

#[derive(Clone)]
pub struct Search {
    pattern: Rc<regex::Regex>,
    /// The row since the start of the output and the byte within that row.
    selected: Option<(usize, usize)>,
    text: Option<Text>,
    found: Rc<RefCell<Option<Found>>>,
}

/// The output that the search has read and what it found there. The viewport can
/// cut its first and last line, which only the search knows as a whole.
#[derive(Clone)]
pub struct Text {
    pub transcript: Arc<Transcript>,
    /// The last line first.
    pub hits: Hits,
    /// The rows of the output before the first line.
    pub evicted: usize,
    pub cols: usize,
}

impl Text {
    /// The matches in the text that starts at a row, and whether they start there.
    /// `below` says that the line goes on under the viewport.
    fn matches(
        &self,
        frame: &Frame,
        row: usize,
        text: &str,
        below: bool,
    ) -> Option<Vec<(Range<usize>, bool)>> {
        if frame.cols != self.cols {
            return None;
        }
        let row = frame.absolute((row, 0)).0.checked_sub(self.evicted)?;
        let (line, start) = self.transcript.line_at(row);
        let rest = self.transcript.lines.get(line)?.1.get(start..)?;
        // The screen can have changed since.
        if !rest.starts_with(text) || !below && rest.len() != text.len() {
            return None;
        }
        let Ok(hit) = self.hits.binary_search_by(|hit| line.cmp(&hit.line)) else {
            return Some(Vec::new());
        };
        let end = start + text.len();
        let spans = self.hits[hit].within(start..end);
        let shown = |span: Range<usize>| {
            let from = span.start.max(start) - start;
            (from..span.end.min(end) - start, span.start >= start)
        };
        Some(spans.map(shown).collect())
    }

    fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.transcript, &other.transcript)
            && Rc::ptr_eq(&self.hits, &other.hits)
            && (self.evicted, self.cols) == (other.evicted, other.cols)
    }
}

/// The matches in a part of a line that hold whatever the viewport hides on the
/// open sides. An anchor or a word boundary at the cut does not, nor does a match
/// that needs a hidden character.
fn certain(
    pattern: &regex::Regex,
    text: &str,
    above: bool,
    below: bool,
) -> Vec<(Range<usize>, bool)> {
    // A letter that hardly any search contains, and no letter.
    let [mut found, other] = ["ŋ", " "].map(|hidden| {
        let before = if above { hidden } else { "" };
        let after = if below { hidden } else { "" };
        let line = format!("{before}{text}{after}");
        let end = before.len() + text.len();
        let spans = pattern.find_iter(&line);
        let spans = spans.filter(|m| m.start() >= before.len() && m.end() <= end);
        let spans = spans.map(|m| m.start() - before.len()..m.end() - before.len());
        spans.collect::<Vec<_>>()
    });
    // Both are in the order of the text.
    let mut other = other.into_iter().peekable();
    found.retain(|span| {
        while other.next_if(|o| o.start < span.start).is_some() {}
        other.peek() == Some(span)
    });
    found.into_iter().map(|span| (span, true)).collect()
}

struct Found {
    // Holding the frame keeps its address unique for the comparison.
    frame: Rc<Frame>,
    marks: Rc<[Mark]>,
}

#[derive(Debug, PartialEq)]
pub(super) struct Mark {
    pub row: usize,
    pub columns: Range<usize>,
    pub selected: bool,
}

impl Search {
    pub fn new(
        pattern: Rc<regex::Regex>,
        selected: Option<(usize, usize)>,
        text: Option<Text>,
    ) -> Self {
        Self {
            pattern,
            selected,
            text,
            found: Default::default(),
        }
    }

    fn same(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.pattern, &other.pattern)
            && self.selected == other.selected
            && match (&self.text, &other.text) {
                (Some(old), Some(new)) => old.same(new),
                (None, None) => true,
                _ => false,
            }
    }

    pub(super) fn marks(&self, frame: &Rc<Frame>) -> Rc<[Mark]> {
        let mut found = self.found.borrow_mut();
        if let Some(found) = &*found
            && Rc::ptr_eq(&found.frame, frame)
        {
            return found.marks.clone();
        }
        let marks: Rc<[Mark]> = frame
            .search(&self.pattern, self.selected, self.text.as_ref())
            .into();
        *found = Some(Found {
            frame: frame.clone(),
            marks: marks.clone(),
        });
        marks
    }
}

/// The cells that show a byte of the text `selection::append` makes of a row.
fn cells(runs: &[Run], byte: usize) -> Range<usize> {
    let (mut at, mut column) = (0, 0);
    for Run(x, text, _, _, _, width, _) in runs {
        let gap = x.saturating_sub(column);
        if byte < at + gap {
            return column + byte - at..column + byte - at + 1;
        }
        at += gap;
        if byte < at + text.len() {
            return if text.is_ascii() && text.len() == *width {
                x + byte - at..x + byte - at + 1
            } else {
                *x..x + width
            };
        }
        at += text.len();
        column = x + width;
    }
    column..column
}

impl Frame {
    fn search(
        &self,
        pattern: &regex::Regex,
        selected: Option<(usize, usize)>,
        read: Option<&Text>,
    ) -> Vec<Mark> {
        let mut marks: Vec<Mark> = Vec::new();
        let mut text = String::new();
        // The bytes of each row in one logical line.
        let mut rows: Vec<(usize, Range<usize>)> = Vec::new();
        for (row, runs) in self.lines.iter().enumerate() {
            let start = text.len();
            super::selection::append(&mut text, runs, 0..self.cols);
            rows.push((row, start..text.len()));
            let wraps = self.wraps.contains(&row);
            if wraps && row + 1 < self.lines.len() {
                continue;
            }
            // Search reads history without the blanks after a line.
            text.truncate(text.trim_end_matches(' ').len());
            let first = rows[0].0;
            // Nothing is above the first row of all output or of a full-screen program.
            let above = first == 0 && self.top() > 0 && !self.mode("alt");
            let found = if above || wraps {
                read.and_then(|read| read.matches(self, first, &text, wraps))
                    .unwrap_or_else(|| certain(pattern, &text, above, wraps))
            } else {
                let found = pattern.find_iter(&text);
                found.map(|m| (m.range(), true)).collect()
            };
            for (found, starts) in found.into_iter().filter(|(span, _)| !span.is_empty()) {
                let mut chosen = false;
                let above = rows.partition_point(|(_, bytes)| bytes.end <= found.start);
                for (row, bytes) in &rows[above..] {
                    let from = found.start.max(bytes.start);
                    let to = found.end.min(bytes.end);
                    if from >= to {
                        break;
                    }
                    let at = from - bytes.start;
                    chosen |= starts
                        && from == found.start
                        && selected == Some((self.absolute((*row, 0)).0, at));
                    let runs = &self.lines[*row];
                    let columns = cells(runs, at).start..cells(runs, to - bytes.start - 1).end;
                    match marks.last_mut() {
                        Some(last)
                            if last.row == *row
                                && last.columns.end == columns.start
                                && last.selected == chosen =>
                        {
                            last.columns.end = columns.end;
                        }
                        _ => marks.push(Mark {
                            row: *row,
                            columns,
                            selected: chosen,
                        }),
                    }
                }
            }
            text.clear();
            rows.clear();
        }
        marks
    }
}

impl Client {
    pub(crate) fn highlight(&mut self, search: Option<Search>, cx: &mut Context<Self>) {
        let same = match (&self.grid.search, &search) {
            (Some(old), Some(new)) => old.same(new),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.grid.search = search;
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{super::tests::frame, *};
    use crate::tabs::Hit;

    fn run(x: usize, text: &str, width: usize) -> Run {
        Run(x, text.to_owned().into(), 0, 0, 0, width, [None; 2])
    }

    fn mark(row: usize, columns: Range<usize>, selected: bool) -> Mark {
        Mark {
            row,
            columns,
            selected,
        }
    }

    #[test]
    fn matches_follow_soft_wraps_gaps_and_wide_cells() {
        let frame = Frame {
            cols: 8,
            history: 10,
            evicted: 5,
            // The wide glyph does not fit in the last cell of the first row.
            lines: vec![
                vec![run(0, "ab", 2), run(4, "rep", 3)].into(),
                vec![run(0, "中", 2), run(2, "eat 中", 6)].into(),
                vec![run(0, "rep", 3)].into(),
            ],
            wraps: vec![0],
            ..frame()
        };
        let search = |pattern: &str, selected| {
            frame.search(&regex::Regex::new(pattern).unwrap(), selected, None)
        };
        assert_eq!(
            search("rep中e", Some((15, 4))),
            [mark(0, 4..7, true), mark(1, 0..8, true)]
        );
        assert_eq!(
            search("rep", Some((17, 0))),
            [mark(0, 4..7, false), mark(2, 0..3, true)]
        );
        assert_eq!(search("b  r", None), [mark(0, 1..5, false)]);
        assert!(search("x*", None).is_empty());
        assert_eq!(search("p$", None), [mark(2, 2..3, false)]);
    }

    #[test]
    fn the_edges_of_the_viewport_do_not_end_a_line() {
        // One line has four rows, and the viewport shows the two in the middle.
        let frame = Frame {
            cols: 3,
            history: 2,
            offset: 1,
            evicted: 5,
            lines: vec![vec![run(0, "XYZ", 3)].into(), vec![run(0, "def", 3)].into()],
            wraps: vec![0, 1],
            ..frame()
        };
        let read = |line: &str, spans: &[Range<usize>]| Text {
            hits: Rc::new([Rc::new(Hit::of(0, spans))]),
            transcript: Arc::new(Transcript {
                seq: 1,
                offset: 0,
                wraps: vec![(0, 3), (0, 6), (0, 9)],
                lines: vec![(2, line.into())],
            }),
            evicted: 5,
            cols: 3,
        };
        let search = |pattern: &str, read: &Text| {
            let pattern = regex::Regex::new(pattern).unwrap();
            frame.search(&pattern, Some((6, 1)), Some(read))
        };
        // The search in the background found all of these in the whole line.
        let line = "abcXYZdefghi";
        let text = |spans: &[Range<usize>]| read(line, spans);
        assert!(search("^XYZ", &text(&[])).is_empty());
        assert_eq!(
            search("c", &text(&[2..3, 4..7, 11..12])),
            [mark(0, 1..3, true), mark(1, 0..1, true)]
        );
        assert_eq!(search("c", &text(&[0..1, 2..4])), [mark(0, 0..1, false)]);
        assert_eq!(search("f", &text(&[8..10, 11..12])), [mark(1, 2..3, false)]);
        // Other text or another width says nothing about these rows. Only matches
        // that need no edge remain.
        let resized = Text {
            cols: 4,
            ..text(&[])
        };
        for unknown in [read("abcXYzdefghi", &[]), resized] {
            for edge in [
                "^XYZ", "def$", r"\bXYZ", r"def\b", r"\BXYZ", "^.XYZ", "def.$",
            ] {
                assert!(search(edge, &unknown).is_empty(), "{edge}");
            }
            let shown = [mark(0, 0..3, false)];
            assert_eq!(search("XYZ", &unknown), shown);
            assert_eq!(search("def", &unknown), [mark(1, 0..3, false)]);
        }
        // Here the first row starts the output.
        let first = Frame {
            history: 1,
            evicted: 0,
            ..frame
        };
        let start = regex::Regex::new("^XYZ").unwrap();
        assert_eq!(first.search(&start, None, None), [mark(0, 0..3, false)]);
    }

    /// Run with `--ignored --nocapture`.
    #[test]
    #[ignore = "measures time"]
    fn time_per_frame_in_a_long_line() {
        let (bytes, cols, rows) = (400_000, 200, 40);
        let all: Vec<_> = (0..bytes).map(|at| at..at + 1).collect();
        let read = Text {
            hits: Rc::new([Rc::new(Hit::of(0, &all))]),
            transcript: Arc::new(Transcript {
                seq: 1,
                offset: 0,
                wraps: (1..bytes / cols).map(|row| (0, row * cols)).collect(),
                lines: vec![(0, "a".repeat(bytes))],
            }),
            evicted: 0,
            cols,
        };
        let frame = Frame {
            history: 1000,
            cols,
            lines: vec![vec![run(0, &"a".repeat(cols), cols)].into(); rows],
            wraps: (0..rows).collect(),
            ..frame()
        };
        let pattern = regex::Regex::new("a").unwrap();
        let best = (0..10).map(|_| {
            let start = std::time::Instant::now();
            assert_eq!(frame.search(&pattern, None, Some(&read)).len(), rows);
            start.elapsed()
        });
        println!("one frame: {:?}", best.min().unwrap());
    }

    #[test]
    fn repeated_matches_share_one_mark() {
        let frame = Frame {
            cols: 8,
            rows: 1,
            wraps: vec![],
            lines: vec![vec![run(0, "aaaa b", 6)].into()],
            ..frame()
        };
        let pattern = regex::Regex::new("a").unwrap();
        assert_eq!(frame.search(&pattern, None, None), [mark(0, 0..4, false)]);
        assert_eq!(
            frame.search(&pattern, Some((0, 1)), None),
            [
                mark(0, 0..1, false),
                mark(0, 1..2, true),
                mark(0, 2..4, false)
            ]
        );
    }
}
