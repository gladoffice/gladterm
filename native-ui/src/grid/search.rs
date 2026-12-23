//! Marks search matches in the rows on screen. Only a new frame, pattern or
//! selection runs the pattern again, and nothing here reads the PTY.
use super::{Client, Frame, Run};
use gpui::Context;
use std::{cell::RefCell, ops::Range, rc::Rc};

#[derive(Clone)]
pub struct Search {
    pattern: Rc<regex::Regex>,
    /// The row since the start of the output and the byte within that row.
    selected: Option<(usize, usize)>,
    found: Rc<RefCell<Option<Found>>>,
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
    pub fn new(pattern: Rc<regex::Regex>, selected: Option<(usize, usize)>) -> Self {
        Self {
            pattern,
            selected,
            found: Default::default(),
        }
    }

    fn same(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.pattern, &other.pattern) && self.selected == other.selected
    }

    pub(super) fn marks(&self, frame: &Rc<Frame>) -> Rc<[Mark]> {
        let mut found = self.found.borrow_mut();
        if let Some(found) = &*found
            && Rc::ptr_eq(&found.frame, frame)
        {
            return found.marks.clone();
        }
        let marks: Rc<[Mark]> = frame.search(&self.pattern, self.selected).into();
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
    fn search(&self, pattern: &regex::Regex, selected: Option<(usize, usize)>) -> Vec<Mark> {
        let mut marks: Vec<Mark> = Vec::new();
        let mut text = String::new();
        // The bytes of each row in one logical line.
        let mut rows: Vec<(usize, Range<usize>)> = Vec::new();
        for (row, runs) in self.lines.iter().enumerate() {
            let start = text.len();
            super::selection::append(&mut text, runs, 0..self.cols);
            rows.push((row, start..text.len()));
            if self.wraps.contains(&row) && row + 1 < self.lines.len() {
                continue;
            }
            // Search reads history without the blanks after a line.
            text.truncate(text.trim_end_matches(' ').len());
            for found in pattern.find_iter(&text).filter(|m| !m.is_empty()) {
                let mut chosen = false;
                for (row, bytes) in &rows {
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
        let search =
            |pattern: &str, selected| frame.search(&regex::Regex::new(pattern).unwrap(), selected);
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
    fn repeated_matches_share_one_mark() {
        let frame = Frame {
            cols: 8,
            rows: 1,
            wraps: vec![],
            lines: vec![vec![run(0, "aaaa b", 6)].into()],
            ..frame()
        };
        let pattern = regex::Regex::new("a").unwrap();
        assert_eq!(frame.search(&pattern, None), [mark(0, 0..4, false)]);
        assert_eq!(
            frame.search(&pattern, Some((0, 1))),
            [
                mark(0, 0..1, false),
                mark(0, 1..2, true),
                mark(0, 2..4, false)
            ]
        );
    }
}
