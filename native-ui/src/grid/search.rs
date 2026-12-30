//! Marks search matches in the rows on screen. Only a new frame, pattern or
//! selection runs the pattern again, and nothing here reads the PTY.
use super::{Client, Frame, Run};
use crate::wire::Transcript;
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

/// The output that the search has read. The viewport can cut its first and last
/// line, and an anchor or a match must not take the cut for the end of a line.
#[derive(Clone)]
pub struct Text {
    pub transcript: Arc<Transcript>,
    /// The rows of the output before the first line.
    pub evicted: usize,
    pub cols: usize,
}

impl Text {
    /// The logical line that shows this text from a row on, without what it now has
    /// after the text unless that is below the viewport. Also the byte of the row.
    fn whole(&self, frame: &Frame, row: usize, text: &str, below: bool) -> Option<(&str, usize)> {
        if frame.cols != self.cols {
            return None;
        }
        let row = frame.absolute((row, 0)).0.checked_sub(self.evicted)?;
        let (line, start) = self.transcript.line_at(row);
        let line = self.transcript.lines.get(line)?.1.as_str();
        // The screen can have changed since.
        line.get(start..)?.starts_with(text).then(|| {
            let end = if below {
                line.len()
            } else {
                start + text.len()
            };
            (&line[..end], start)
        })
    }

    fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.transcript, &other.transcript)
            && (self.evicted, self.cols) == (other.evicted, other.cols)
    }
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
            let (line, above) = read
                .filter(|_| first == 0 || wraps)
                .and_then(|read| read.whole(self, first, &text, wraps))
                .unwrap_or((text.as_str(), 0));
            for found in pattern.find_iter(line).filter(|m| !m.is_empty()) {
                let mut chosen = false;
                for (row, bytes) in &rows {
                    let bytes = bytes.start + above..bytes.end + above;
                    let from = found.start().max(bytes.start);
                    let to = found.end().min(bytes.end);
                    if from >= to {
                        continue;
                    }
                    let at = from - bytes.start;
                    chosen |=
                        from == found.start() && selected == Some((self.absolute((*row, 0)).0, at));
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
        let read = |line: &str| Text {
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
        let text = read("abcXYZdefghi");
        assert!(search("^XYZ", &text).is_empty());
        assert!(search("def$", &text).is_empty());
        assert_eq!(search("cX", &text), [mark(0, 0..1, false)]);
        assert_eq!(
            search("YZd", &text),
            [mark(0, 1..3, true), mark(1, 0..1, true)]
        );
        assert_eq!(search("fg", &text), [mark(1, 2..3, false)]);
        // Another text or width says nothing about these rows.
        let shown = [mark(0, 0..3, false)];
        assert_eq!(search("^XYZ", &read("abcXYzdefghi")), shown);
        assert_eq!(search("^XYZ", &Text { cols: 4, ..text }), shown);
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
