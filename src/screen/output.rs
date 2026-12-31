//! Numbered rows for the command line. A row keeps its number while it scrolls
//! and when the history drops others. Marked commands come from OSC 133.
//! Nothing here runs per cell or per scroll. Only a new width costs a walk.
use super::{
    Facts,
    graphics::cells::is_picture,
    vt::{Cell as Glyph, Grid, Ink, Paint, Row, style},
};
use std::{
    cell::Cell,
    collections::{HashMap, VecDeque},
    fmt::Write,
    rc::{Rc, Weak},
};

const COMMANDS: usize = 8;
const POSITIONS: usize = 64;

/// A cell by row number and column.
pub type At = (u64, usize);

/// A command between OSC 133;C and 133;D.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marked {
    pub number: u64,
    /// Where its output starts and ends. Row 0 is lost.
    pub start: At,
    pub end: Option<At>,
    pub exit: Option<i32>,
    /// A new width behind a full-screen program moved the rows, so nobody knows
    /// where the output is.
    pub lost: bool,
}

#[derive(Default)]
pub(super) struct Marks {
    commands: VecDeque<Marked>,
    begun: u64,
    /// How many ends were reported, also without a start, and the last code.
    ended: (u64, Option<i32>),
    /// Where typed text starts, from OSC 133;B.
    input: Option<At>,
    /// What stands there without being typed: a second prompt at the right edge,
    /// or what an earlier program left.
    beside: String,
    /// Whether input came since this prompt. Then new text there can be typed.
    touched: bool,
    /// The last end belonged to no command. Bash also reports one when it only
    /// draws its prompt again, with the text at it.
    repeated: bool,
    /// Rows removed by clearing, a reset or a new width. `evicted` leaves these out.
    removed: u64,
    /// Rows below this number were renumbered by a new width or a reset.
    epoch: u64,
    /// Positions in answers: as given and as they are now. 0 is lost.
    given: VecDeque<(u64, u64)>,
    /// Positions of commands that wait right now.
    waiting: Vec<Weak<Cell<u64>>>,
}

impl Marks {
    /// Change every row that somebody still needs. A mark also has a column.
    fn rows(&mut self, mut change: impl FnMut(&mut u64, Option<&mut usize>)) {
        let ends = self.commands.iter_mut();
        let ends = ends.flat_map(|command| [Some(&mut command.start), command.end.as_mut()]);
        for (row, column) in ends.chain([self.input.as_mut()]).flatten() {
            change(row, Some(column))
        }
        for (_, row) in &mut self.given {
            change(row, None)
        }
        self.waiting.retain(|cell| {
            cell.upgrade().is_some_and(|cell| {
                let mut row = cell.get();
                change(&mut row, None);
                cell.set(row);
                true
            })
        });
    }

    /// Returns whether a command was open.
    fn end(&mut self, at: At, exit: Option<i32>) -> bool {
        let open = self.commands.back_mut().filter(|c| c.end.is_none());
        open.map(|open| (open.end, open.exit) = (Some(at), exit))
            .is_some()
    }
}

/// Where things are. Rows are numbers from 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// The oldest row that still exists.
    pub first: u64,
    /// The screen without the history.
    pub top: u64,
    pub bottom: u64,
    /// The last row with text.
    pub last: u64,
    pub cursor: At,
    /// The row where the line with the cursor starts.
    pub line: u64,
    pub alternate: bool,
}

/// What to read.
#[derive(Clone, Copy, Debug)]
pub struct Range {
    pub from: At,
    /// Up to this cell, without it. Column 0 leaves out the row.
    pub to: At,
    /// Keep wrapped rows apart.
    pub wrapped: bool,
    pub ansi: bool,
    /// Keep the spaces between the text and the cursor, as in `Password: `.
    pub prompt: bool,
}

pub struct Text {
    pub first: u64,
    pub last: u64,
    pub text: String,
}

/// The rows of a resize, counted in lines from the last one down, and
/// the cells between the start of the line and a mark.
pub(super) struct Reflow {
    bottom: u64,
    counts: Vec<(i64, usize)>,
}

/// A line of the screen and a new column.
pub(super) type Moved = (i32, Option<usize>);

/// Prompts and pictures of the shell while a full-screen program hides them, by
/// their line on the screen and column. All others are lost in a new width.
#[derive(Default)]
pub(super) struct Hidden {
    cols: u16,
    /// Lines between them and the one with the cursor, and the rows of these.
    spots: HashMap<(i32, usize), (usize, usize)>,
}

impl Hidden {
    /// How many rows above the cursor to look at when a program starts.
    const REACH: u64 = 1000;

    /// The screen gets this width. `wraps` is false if the engine cuts rows then.
    pub(super) fn resize(&mut self, cols: u16, wraps: bool) {
        // A wide character can leave the last cell of each row empty.
        let parts = match cols {
            2.. if wraps => usize::from(self.cols.div_ceil(cols - 1)),
            _ => usize::MAX,
        };
        // The history could have lost the start of the others.
        self.spots
            .retain(|_, (_, rows)| rows.saturating_mul(parts) <= super::HISTORY_LIMIT);
    }
}

/// The text and the marks of a terminal, whichever engine draws it.
pub struct View<'a> {
    pub(super) grid: &'a dyn Grid,
    pub(super) facts: &'a mut Facts,
}

impl View<'_> {
    /// Rows above the screen. A full-screen program hides the history.
    fn above(&self) -> usize {
        if self.grid.alternate() {
            self.facts.hidden
        } else {
            self.grid.history()
        }
    }

    pub(super) fn top(&self) -> u64 {
        self.facts.evicted + self.facts.marks.removed + self.above() as u64 + 1
    }

    fn line(&self, row: u64) -> i32 {
        (row as i64 - self.top() as i64) as i32
    }

    pub(super) fn bottom(&self) -> u64 {
        self.top() + u64::from(self.grid.size().1) - 1
    }

    fn first(&self) -> u64 {
        self.top() - self.grid.history() as u64
    }

    fn cursor(&self) -> At {
        let (x, y) = self.grid.cursor();
        (self.top() + y as u64, x)
    }

    /// Where printed text ends. After the last column that is behind it.
    fn pen(&self) -> At {
        let (row, column) = self.cursor();
        (row, column + usize::from(self.grid.wrap_pending()))
    }

    fn wraps(&self, row: u64) -> bool {
        self.grid.wraps(self.line(row))
    }

    /// Visit the rows of one line that go on in the next row, with the number of
    /// cells in each. A wide character that did not fit leaves the last cell out.
    fn wrapped(&self, row: u64, mut visit: impl FnMut(u64, usize) -> bool) {
        let lines = self.line(row)..self.line(self.bottom() + 1);
        self.grid.rows(lines, &mut |y, cells| {
            let row = (self.top() as i64 + i64::from(y)) as u64;
            let gap = matches!(cells.cells[..], [.., a, b] if a.width != 2 && b.width == 0);
            cells.wraps && visit(row, cells.cells.len() - usize::from(gap))
        });
    }

    /// The cells of one line before each of its rows. Many marks can be on the
    /// same long line, so callers keep the result.
    fn cells_above(&self, start: u64) -> Vec<usize> {
        let mut above = vec![0];
        if self.wraps(start) {
            let mut cells = 0;
            self.wrapped(start, |_, count| {
                cells += count;
                above.push(cells);
                true
            });
        }
        above
    }

    /// The text from here to the end of the line.
    fn rest(&self, at: At) -> String {
        let mut text = String::new();
        let range = Range {
            from: at,
            to: (self.bottom() + 1, 0),
            wrapped: false,
            ansi: false,
            prompt: false,
        };
        self.lines(range, |line| {
            text = line.text;
            false
        });
        text
    }

    /// Whether there is a gap and then text up to the right edge, as Zsh shows
    /// its second prompt.
    fn at_edge(&self, at: At) -> bool {
        let mut edge = false;
        let line = self.line(at.0);
        self.grid.rows(line..line + 1, &mut |_, row| {
            let last = row.cells.len().saturating_sub(4).max(at.1);
            edge = !row.wraps
                && row.cells.get(at.1).is_some_and(Glyph::is_blank)
                && !row.cells[last.min(row.cells.len())..]
                    .iter()
                    .all(Glyph::is_blank);
            false
        });
        edge
    }

    /// The last row with text.
    fn last(&self) -> Option<u64> {
        let (history, height) = (self.grid.history() as i32, i32::from(self.grid.size().1));
        let mut last = None;
        let mut end = height;
        while last.is_none() && end > -history {
            let start = (end - height).max(-history);
            self.grid.rows(start..end, &mut |line, row| {
                if !row.cells.iter().all(Glyph::is_blank) {
                    last = Some((self.top() as i64 + i64::from(line)) as u64);
                }
                true
            });
            end = start;
        }
        last
    }

    fn starts(&self, row: u64) -> bool {
        row == self.first() || !self.wraps(row - 1)
    }

    /// The first row of the line that contains this one.
    pub fn line_start(&self, mut row: u64) -> u64 {
        while row > self.first() && self.wraps(row - 1) {
            row -= 1;
        }
        row
    }

    /// Where the first line after this row starts. A line that only continues
    /// there belongs to the row.
    pub fn next_line(&self, row: u64) -> u64 {
        let first = self.first();
        let mut next = (row + 1).max(first);
        while next > first && next <= self.bottom() && self.wraps(next - 1) {
            next += 1;
        }
        next
    }

    /// Where the last `count` lines before row `to` start.
    pub fn back(&self, mut to: u64, count: usize, from: u64) -> u64 {
        for _ in 0..count {
            if to <= from {
                break;
            }
            to = self.line_start(to - 1);
        }
        to.max(from)
    }

    pub fn place(&self) -> Place {
        let (first, top, bottom) = (self.first(), self.top(), self.bottom());
        let last = self.last().unwrap_or(first - 1);
        let cursor = self.cursor();
        Place {
            first,
            top,
            bottom,
            last,
            cursor,
            line: self.line_start(cursor.0),
            alternate: self.grid.alternate(),
        }
    }

    /// Whether the shell marks its commands, and whether one runs.
    pub fn runs_command(&self) -> Option<bool> {
        self.facts.runs_command()
    }

    pub fn last_exit(&self) -> Option<i32> {
        self.facts.marks.ended.1
    }

    pub fn reported_directory(&self) -> Option<&str> {
        self.facts.info.directory.as_deref()
    }

    /// Rows that the view is scrolled up.
    pub fn scrolled(&self) -> usize {
        self.grid.offset()
    }

    /// Whether text stands at the prompt that nobody has entered yet. The cursor
    /// can be back at its start.
    pub fn typed(&self) -> bool {
        let marks = &self.facts.marks;
        let Some(at) = marks.input.filter(|_| self.facts.info.phase == Some('B')) else {
            return false;
        };
        let rest = self.rest(at);
        // The second prompt moves with the right edge.
        let known = rest.trim_start() == marks.beside.trim_start();
        at != self.pen() || !rest.is_empty() && !known && (marks.touched || !self.at_edge(at))
    }

    /// Input comes. What stands at the prompt before the first one is not typed.
    pub fn touch(&mut self) {
        if self.facts.marks.touched || matches!(self.facts.info.phase, None | Some('C')) {
            return;
        }
        if let Some(at) = self.facts.marks.input.filter(|_| !self.typed()) {
            self.facts.marks.beside = self.rest(at);
        }
        self.facts.marks.touched = true;
    }

    pub fn commands(&self) -> impl DoubleEndedIterator<Item = &Marked> {
        self.facts.marks.commands.iter()
    }

    /// How many commands have started and ended.
    pub fn counts(&self) -> (u64, u64) {
        (self.facts.marks.begun, self.facts.marks.ended.0)
    }

    /// Remember a position from an answer until the caller uses it.
    pub fn give(&mut self, row: u64) -> u64 {
        let given = &mut self.facts.marks.given;
        if !given.contains(&(row, row)) {
            if given.len() == POSITIONS {
                given.pop_front();
            }
            given.push_back((row, row));
        }
        row
    }

    /// Keep a position valid while a command waits.
    pub fn follow_position(&mut self, row: u64) -> Rc<Cell<u64>> {
        let cell = Rc::new(Cell::new(row));
        self.facts
            .marks
            .waiting
            .retain(|cell| cell.strong_count() != 0);
        self.facts.marks.waiting.push(Rc::downgrade(&cell));
        cell
    }

    /// The row after which text is new for somebody who knows everything up to
    /// `position`, and whether some of it is lost.
    pub fn after(&self, position: u64) -> (u64, bool) {
        self.after_above(position, self.line_start(self.cursor().0))
    }

    /// The first row that is new for somebody who reads row by row, and whether
    /// some are lost. An answer can end inside a line, also in the last one.
    pub fn next_row(&self, position: u64) -> (u64, bool) {
        let (row, lost) = self.after_above(position, self.cursor().0);
        // A new width keeps only the line of a position, so that line comes again.
        let moved = position != 0 && position + 1 < self.facts.marks.epoch;
        (row + u64::from(!moved || lost), lost)
    }

    /// A position below `last` is from before the program drew the screen again.
    fn after_above(&self, position: u64, last: u64) -> (u64, bool) {
        let mut row = position;
        let mut lost = false;
        if row != 0 && row + 1 < self.facts.marks.epoch {
            let given = self.facts.marks.given.iter().rev();
            row = given
                .clone()
                .find(|(given, _)| *given == position)
                .map_or(0, |(_, now)| *now);
            lost = row == 0;
        }
        if self.grid.alternate() || last < row {
            return (row.min(self.top() - 1), lost);
        }
        let first = self.first();
        (row.max(first - 1), lost || position != 0 && row + 1 < first)
    }

    /// Visit the lines of a range from top to bottom until `visit` says false.
    pub fn lines(&self, range: Range, mut visit: impl FnMut(Text) -> bool) {
        let cols = usize::from(self.grid.size().0);
        let (from, mut skip) = range.from;
        let from = if from < self.first() {
            skip = 0;
            self.first()
        } else {
            from
        };
        let to = range.to.min((self.bottom() + 1, 0));
        // Column 0 leaves out the row.
        let end = to.0 + u64::from(to.1 > 0);
        if from >= end {
            return;
        }
        let cursor = self.cursor();
        let mut line = Styled {
            ansi: range.ansi,
            ..Default::default()
        };
        let mut start = from;
        let lines = self.line(from)..self.line(end);
        self.grid.rows(lines, &mut |y, cells| {
            let row = (self.top() as i64 + i64::from(y)) as u64;
            let until = if row == to.0 { to.1.min(cols) } else { cols };
            // A space in front of the cursor was printed. Others can be empty cells.
            line.keep = if range.prompt && cursor.0 == row {
                cursor.1
            } else {
                0
            };
            line.push(cells, skip.min(until)..until);
            skip = 0;
            if !range.wrapped && cells.wraps && row + 1 < end {
                return true;
            }
            let text = Text {
                first: start,
                last: row,
                text: line.take(),
            };
            start = row + 1;
            visit(text)
        });
    }

    pub(super) fn mark_prompt(&mut self) {
        // A nested shell shows its prompt while the outer command still runs.
        let at = self.pen();
        let marks = &mut self.facts.marks;
        marks.end(at, None);
        marks.input = None;
        if !std::mem::take(&mut marks.repeated) {
            marks.touched = false;
        }
    }

    pub(super) fn mark_input(&mut self) {
        let at = self.pen();
        // Drawing the prompt again leaves typed text there.
        if !self.facts.marks.touched {
            self.facts.marks.beside = self.rest(at);
        }
        self.facts.marks.input = Some(at);
    }

    pub(super) fn mark_start(&mut self) {
        let start = self.pen();
        let marks = &mut self.facts.marks;
        marks.end(start, None);
        marks.begun += 1;
        if marks.commands.len() == COMMANDS {
            marks.commands.pop_front();
        }
        marks.commands.push_back(Marked {
            number: marks.begun,
            start,
            end: None,
            exit: None,
            lost: false,
        });
    }

    /// Returns whether a command ended. An empty line also reports an end.
    pub(super) fn mark_end(&mut self, exit: Option<i32>) -> bool {
        let at = self.pen();
        let marks = &mut self.facts.marks;
        marks.ended = (marks.ended.0 + 1, exit);
        let open = marks.end(at, exit);
        marks.repeated = !open;
        open
    }

    /// Clearing the history leaves the numbers of the other rows alone. `top` is
    /// the number of the first row of the screen before.
    pub(super) fn keep_numbers(&mut self, top: u64) {
        self.facts.marks.removed += top.saturating_sub(self.top());
    }

    /// Remember which program sent a notification.
    pub fn notice_from(&mut self, number: u64, group: Option<u32>) {
        self.facts.notices.sent_by(number, group)
    }

    /// What to tell the program after the user opened or removed one.
    pub fn answer_notice(&mut self, number: u64, opened: bool) -> Option<(Option<u32>, String)> {
        self.facts.notices.answer(number, opened)
    }

    /// No window shows the notification. Mark the session like OSC 9 does.
    pub fn alert(&mut self) {
        self.facts.reports.notify(crate::overview::State::Unknown)
    }

    /// Give all rows numbers that nobody has seen. One number stays free, so
    /// that the old last row differs from the position before the new first row.
    pub(super) fn renumber(&mut self, bottom: u64) {
        // The history can be hidden and have a new width too.
        let first = self.facts.evicted + self.facts.marks.removed + 1;
        self.facts.marks.removed += (bottom + 2).saturating_sub(first);
        self.facts.marks.epoch = bottom + 2;
    }

    /// The last row with text or the cursor. A new width can put a cursor above it
    /// into another line, but the last line stays the last one.
    fn end(&self, wanted: bool) -> u64 {
        let last = wanted.then(|| self.last()).flatten();
        last.unwrap_or(0).max(self.cursor().0)
    }

    /// Call this before a program hides the shell. The cursor comes back with the
    /// shell, so lines count from there. Only a cursor below all text stays in its
    /// line in every size.
    pub(super) fn hide(&self, spots: Vec<(i32, usize)>) -> Hidden {
        let cols = self.grid.size().0;
        let mut hidden = Hidden {
            cols,
            ..Hidden::default()
        };
        let cursor = self.cursor().0;
        let mut below = false;
        let rows = self.line(cursor) + 1..self.grid.size().1.into();
        self.grid.rows(rows, &mut |_, row| {
            below = !row.cells.iter().all(Glyph::is_blank);
            !below
        });
        if spots.is_empty() || below {
            return hidden;
        }
        let from = self.first().max(cursor.saturating_sub(Hidden::REACH));
        let starts: Vec<u64> = (from..=cursor).filter(|row| self.starts(*row)).collect();
        for spot in spots {
            let row = self.top().saturating_add_signed(spot.0.into());
            // Those on a later row of a line are rare.
            if let Ok(i) = starts.binary_search(&row) {
                let place = (starts.len() - 1 - i, (cursor - row + 1) as usize);
                hidden.spots.insert(spot, place);
            }
        }
        hidden
    }

    /// Find them again when the program has ended.
    pub(super) fn show(&self, spots: Vec<(i32, usize)>, hidden: &Hidden) -> Vec<Option<Moved>> {
        let most = hidden.spots.values().map(|(lines, _)| lines + 1).max();
        let starts: Vec<u64> = (self.first()..=self.cursor().0)
            .rev()
            .filter(|row| self.starts(*row))
            .take(most.unwrap_or(0))
            .collect();
        let mut wrapped = HashMap::new();
        spots
            .into_iter()
            .map(|spot| {
                let (lines, _) = hidden.spots.get(&spot)?;
                let start = *starts.get(*lines)?;
                let above = wrapped
                    .entry(start)
                    .or_insert_with(|| self.cells_above(start));
                // The column can lie to the right of a narrower screen.
                let row = above.partition_point(|count| *count <= spot.1) - 1;
                Some((self.line(start + row as u64), Some(spot.1 - above[row])))
            })
            .collect()
    }

    /// Before a new width replaces every row, count the lines between the last
    /// one and the rows that somebody still needs. `spots` are more of them, as
    /// lines of the screen with a column.
    pub(super) fn before_reflow(&mut self, spots: &[(i32, usize)]) -> Reflow {
        let (first, top, bottom) = (self.first(), self.top(), self.bottom());
        let mut rows = Vec::new();
        // A shorter screen can have dropped rows below the cursor.
        self.facts
            .marks
            .rows(|row, column| rows.push(((*row).min(bottom + 1), column.copied())));
        rows.extend(spots.iter().map(|(line, column)| {
            let row = top.saturating_add_signed((*line).into());
            (if row > bottom { 0 } else { row }, Some(*column))
        }));
        let end = self.end(!rows.is_empty());
        let known = |row: &u64| *row >= first && !self.grid.alternate();
        let rows_known = rows.iter().map(|(row, _)| *row).filter(known);
        let lowest = self.line_start(rows_known.clone().min().unwrap_or(end).min(end));
        let highest = rows_known.max().unwrap_or(end).max(end);
        let starts: Vec<u64> = (lowest..=highest).filter(|row| self.starts(*row)).collect();
        let line = |row: u64| starts.partition_point(|start| *start <= row) as i64;
        let mut lines = HashMap::new();
        let counts = rows
            .iter()
            .map(|(row, column)| {
                if !known(row) {
                    return (i64::MIN, 0);
                }
                let count = line(*row);
                let start = starts[count as usize - 1];
                let cells = column.map_or(0, |column| {
                    if start == *row {
                        return column;
                    }
                    let above = lines
                        .entry(start)
                        .or_insert_with(|| self.cells_above(start));
                    column + above.get((row - start) as usize).unwrap_or(&0)
                });
                (count - line(end), cells)
            })
            .collect();
        Reflow { bottom, counts }
    }

    /// Returns the new places of the spots. Some are lost, and some keep their
    /// column.
    pub(super) fn after_reflow(&mut self, old: Reflow) -> Vec<Option<Moved>> {
        self.renumber(old.bottom);
        let (first, bottom) = (self.first(), self.bottom());
        let end = self.end(!old.counts.is_empty());
        let counts = old.counts.iter().map(|(count, _)| *count);
        let counts = counts.filter(|count| *count != i64::MIN);
        let above = counts.clone().min().unwrap_or(0).min(0).unsigned_abs();
        let below = counts.max().unwrap_or(0).max(0);
        // Starts of lines from the last one up, and from there down.
        let up: Vec<u64> = (first..=end)
            .rev()
            .filter(|row| self.starts(*row))
            .take(above as usize + 1)
            .collect();
        let down: Vec<u64> = (end + 1..=bottom)
            .filter(|row| self.starts(*row))
            .take(below as usize)
            .collect();
        let mut lines = HashMap::new();
        let places: Vec<(u64, Option<usize>)> = old
            .counts
            .into_iter()
            .map(|(count, cells)| {
                let start = match count {
                    i64::MIN => return (0, None),
                    1.. => down.get(count as usize - 1).ok_or(bottom),
                    _ => up.get(count.unsigned_abs() as usize).ok_or(0),
                };
                match start {
                    Ok(start) if cells > 0 => {
                        // The column can lie to the right of a narrower screen.
                        let above = lines
                            .entry(*start)
                            .or_insert_with(|| self.cells_above(*start));
                        let row = above.partition_point(|count| *count <= cells) - 1;
                        (start + row as u64, Some(cells - above[row]))
                    }
                    Ok(start) => (*start, None),
                    Err(row) => (row, None),
                }
            })
            .collect();
        let mut places = places.into_iter();
        let edge = usize::from(self.grid.size().0);
        self.facts.marks.rows(|row, column| {
            let (now, cell) = places.next().unwrap_or_default();
            *row = now;
            if let (Some(column), Some(cell)) = (column, cell) {
                *column = cell.min(edge)
            }
        });
        let spots: Vec<_> = places
            .map(|(row, cell)| (row > 0).then(|| (self.line(row), cell)))
            .collect();
        // The rows behind a full-screen program are unknown. Whoever waits has
        // seen them, so go on at the screen instead of searching all again.
        if self.grid.alternate() {
            for command in &mut self.facts.marks.commands {
                command.lost = true
            }
            let seen = self.top() - 1;
            for cell in self.facts.marks.waiting.iter().filter_map(Weak::upgrade) {
                cell.set(seen);
            }
        }
        spots
    }
}

/// The text of one line, with escape sequences for its styles if wanted.
#[derive(Default)]
struct Styled {
    ansi: bool,
    /// Spaces before this column belong to the text.
    keep: usize,
    text: String,
    /// The end of the text without trailing blanks.
    end: usize,
    style: Option<(Paint, Paint, u16)>,
}

const SHOWN: u16 =
    style::BOLD | style::ITALIC | style::DIM | style::INVERSE | style::STRIKE | style::UNDERLINE;

impl Styled {
    fn push(&mut self, row: &Row, columns: std::ops::Range<usize>) {
        for x in columns {
            let Some((ch, marks, _)) = row.glyph(x) else {
                continue;
            };
            let mut visible = ch != ' ' || x < self.keep;
            if self.ansi {
                let cell = &row.cells[x];
                let flags = cell.style & SHOWN;
                let plain = (Paint::default(), Paint::default(), 0);
                let fg = if is_picture(cell.ch()) {
                    plain.0
                } else {
                    cell.fg
                };
                let style = (fg, cell.bg, flags);
                visible |= cell.bg != plain.1
                    || flags & (style::INVERSE | style::STRIKE | style::UNDERLINE) != 0;
                if self.style.unwrap_or(plain) != style {
                    sgr(&mut self.text, style);
                    self.style = (style != plain).then_some(style);
                }
            }
            self.text.push(ch);
            self.text.extend(marks);
            if visible {
                self.end = self.text.len();
            }
        }
    }

    fn take(&mut self) -> String {
        let mut text = std::mem::take(&mut self.text);
        text.truncate(self.end);
        // A style can only be open after an escape sequence.
        if self.ansi && text.contains('\x1b') && !text.ends_with("\x1b[0m") {
            text.push_str("\x1b[0m");
        }
        self.end = 0;
        self.style = None;
        text
    }
}

/// Set exactly this style.
pub(crate) fn sgr(out: &mut String, (fg, bg, flags): (Paint, Paint, u16)) {
    out.push_str("\x1b[0");
    for (flag, code) in [
        (style::BOLD, 1),
        (style::DIM, 2),
        (style::ITALIC, 3),
        (style::INVERSE, 7),
        (style::STRIKE, 9),
    ] {
        if flags & flag != 0 {
            write!(out, ";{code}").unwrap();
        }
    }
    match (flags & style::UNDERLINE) >> 8 {
        0 => {}
        1 => out.push_str(";4"),
        kind => write!(out, ";4:{kind}").unwrap(),
    }
    for (color, base) in [(fg, 30), (bg, 40)] {
        match color.ink() {
            Ink::Rgb([r, g, b]) => write!(out, ";{};2;{r};{g};{b}", base + 8).unwrap(),
            Ink::Index(i @ 0..=7) => write!(out, ";{}", base + i).unwrap(),
            Ink::Index(i @ 8..=15) => write!(out, ";{}", base + 52 + i).unwrap(),
            Ink::Index(i) => write!(out, ";{};5;{i}", base + 8).unwrap(),
            Ink::Default => {}
        }
    }
    out.push('m');
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::{Engine, HISTORY_LIMIT, Screen, Size, tests::ENGINES};
    use std::cell::RefCell;

    /// A terminal whose text can be read between two changes.
    struct Shell(RefCell<Box<dyn Screen>>);

    impl Shell {
        fn open(engine: Engine, cols: u16, rows: u16) -> Self {
            Self(RefCell::new(engine.open(Size(cols, rows)).unwrap().0))
        }
        fn advance(&self, data: &[u8]) {
            self.0.borrow_mut().advance(data)
        }
        fn resize(&self, size: Size) {
            self.0.borrow_mut().resize(size).unwrap()
        }
        fn read<T>(&self, read: impl FnOnce(&mut View) -> T) -> T {
            read(&mut self.0.borrow_mut().text())
        }
        fn place(&self) -> Place {
            self.read(|vt| vt.place())
        }
        fn after(&self, row: u64) -> (u64, bool) {
            self.read(|vt| vt.after(row))
        }
        fn typed(&self) -> bool {
            self.read(|vt| vt.typed())
        }
        fn command(&self) -> Marked {
            self.read(|vt| *vt.commands().next_back().unwrap())
        }
        fn runs_command(&self) -> Option<bool> {
            self.read(|vt| vt.runs_command())
        }
    }

    fn all(vt: &Shell, wrapped: bool, ansi: bool) -> Vec<(u64, String)> {
        let mut lines = Vec::new();
        let range = Range {
            from: (0, 0),
            to: (vt.place().last + 1, 0),
            wrapped,
            ansi,
            prompt: false,
        };
        vt.read(|vt| {
            vt.lines(range, |line| {
                lines.push((line.first, line.text));
                true
            })
        });
        lines
    }

    fn row_of(vt: &Shell, text: &str) -> Option<u64> {
        let lines = all(vt, false, false);
        lines
            .iter()
            .find(|(_, line)| line == text)
            .map(|(row, _)| *row)
    }

    #[test]
    fn rows_keep_their_numbers_while_the_history_moves() {
        for &engine in ENGINES {
            let vt = Shell::open(engine, 20, 4);
            vt.advance(b"one\r\ntwo\r\nthree\r\n");
            assert_eq!(row_of(&vt, "two"), Some(2));
            vt.advance(b"4\r\n5\r\n6\r\n");
            assert_eq!(row_of(&vt, "two"), Some(2));
            assert_eq!(vt.place().line, 7);
            // Clearing the history keeps the screen.
            vt.0.borrow_mut().clear_scrollback().unwrap();
            assert_eq!(row_of(&vt, "two"), None);
            assert_eq!(row_of(&vt, "5"), Some(5));
            assert_eq!(vt.place().first, 4);
            // Eviction from a full history.
            vt.advance(&b"\r\n".repeat(HISTORY_LIMIT + 10));
            vt.advance(b"end");
            assert_eq!(row_of(&vt, "end"), Some(7 + HISTORY_LIMIT as u64 + 10));
            // Another height.
            for rows in [2, 9, 4] {
                vt.resize(Size(20, rows));
                assert_eq!(row_of(&vt, "end"), Some(7 + HISTORY_LIMIT as u64 + 10));
            }
        }
    }

    #[test]
    fn clearing_the_screen_and_a_full_screen_program_never_repeat_numbers() {
        for &engine in ENGINES {
            let vt = Shell::open(engine, 20, 4);
            vt.advance(b"$ clear\r\n");
            let place = vt.place().line;
            vt.advance(b"\x1b[H\x1b[2J\x1b[3J$ next");
            assert!(vt.place().line >= place, "{:?}", vt.place());
            let before = vt.place();
            vt.advance(b"\x1b[?1049h\x1b[2J\x1b[Hmenu");
            assert!(vt.place().alternate);
            assert_eq!(vt.after(before.line), (vt.place().top - 1, false));
            vt.advance(b"\x1b[?1049l");
            assert_eq!(vt.place(), before);
            let bottom = before.bottom;
            vt.advance(b"\x1bcfresh");
            assert_eq!(row_of(&vt, "fresh"), Some(bottom + 2));
        }
    }

    #[test]
    fn positions_and_marks_survive_a_new_width() {
        for &engine in ENGINES {
            let vt = Shell::open(engine, 10, 4);
            vt.advance(b"0123456789abcdef\r\n\x1b]133;A\x07$ \x1b]133;B\x07x\r\n\x1b]133;C\x07");
            vt.advance(b"out put is long\r\nsecond\r\n\x1b]133;D;3\x07");
            let start = vt.command().start;
            let second = row_of(&vt, "second").unwrap();
            vt.read(|vt| vt.give(second));
            let waiting = vt.read(|vt| vt.follow_position(second));
            for cols in [5, 30, 7, 10] {
                vt.resize(Size(cols, 4));
                let row = row_of(&vt, "second")
                    .or_else(|| row_of(&vt, "secon"))
                    .unwrap();
                assert_eq!(vt.after(second), (row, false), "{cols}");
                assert_eq!(waiting.get(), row);
                let command = vt.command();
                let mut text = String::new();
                let range = Range {
                    from: command.start,
                    to: command.end.unwrap(),
                    wrapped: false,
                    ansi: false,
                    prompt: false,
                };
                vt.read(|vt| {
                    vt.lines(range, |line| {
                        text += &line.text;
                        text += "|";
                        true
                    })
                });
                assert_eq!(text, "out put is long|second|", "{cols}");
                assert!(command.start.0 > start.0);
            }
            // Nobody got this number, so everything counts as new.
            assert_eq!(vt.after(1), (vt.place().first - 1, true));
        }
    }

    #[test]
    fn many_marks_on_one_line_read_its_rows_once() {
        struct Counted<'a>(&'a dyn Grid, Cell<usize>);
        impl Grid for Counted<'_> {
            fn size(&self) -> Size {
                self.0.size()
            }
            fn history(&self) -> usize {
                self.0.history()
            }
            fn offset(&self) -> usize {
                self.0.offset()
            }
            fn cursor(&self) -> (usize, i32) {
                self.0.cursor()
            }
            fn wrap_pending(&self) -> bool {
                self.0.wrap_pending()
            }
            fn alternate(&self) -> bool {
                self.0.alternate()
            }
            fn wraps(&self, line: i32) -> bool {
                self.1.set(self.1.get() + 1);
                self.0.wraps(line)
            }
            fn rows(&self, lines: std::ops::Range<i32>, visit: &mut dyn FnMut(i32, &Row) -> bool) {
                self.0.rows(lines, &mut |line, row| {
                    self.1.set(self.1.get() + 1);
                    visit(line, row)
                })
            }
        }
        for &engine in ENGINES {
            let vt = Shell::open(engine, 10, 4);
            vt.advance(&[b'x'; 10_000]);
            let spots: Vec<_> = (-996..4).map(|line| (line, 3)).collect();
            vt.read(|vt| {
                let grid = Counted(vt.grid, Cell::new(0));
                let mut view = View {
                    grid: &grid,
                    facts: &mut *vt.facts,
                };
                let reflow = view.before_reflow(&spots);
                let found = view.after_reflow(reflow);
                let same = spots
                    .iter()
                    .map(|(line, column)| Some((*line, Some(*column))));
                assert_eq!(found, same.collect::<Vec<_>>());
                // Each pass reads the thousand rows a few times, not per mark.
                assert!(grid.1.get() < 10_000, "{engine:?}: {}", grid.1.get());
            });
        }
    }

    #[test]
    fn a_new_width_repeats_the_line_that_was_read_in_part() {
        for &engine in ENGINES {
            let vt = Shell::open(engine, 10, 4);
            vt.advance(b"0123456789abcdefghij");
            let next = |position| vt.read(|vt| vt.next_row(position));
            assert_eq!((next(0), next(1)), ((1, false), (2, false)));
            vt.read(|vt| vt.give(1));
            for cols in [20, 5] {
                vt.resize(Size(cols, 4));
                assert_eq!(next(1), (vt.place().line, false), "{cols}");
            }
        }
    }

    #[test]
    fn marks_inside_a_line_keep_their_place_in_a_new_width() {
        for &engine in ENGINES {
            let vt = Shell::open(engine, 80, 6);
            vt.advance(b"\x1b]133;A\x07$ \x1b]133;B\x07x\r\nab");
            vt.advance("\x1b]133;C\x07123中456\x1b]133;D;0\x07\x1b]133;A\x07".as_bytes());
            vt.advance(b"prompt> \x1b]133;B\x07");
            let output = |cols: u16| {
                let command = vt.command();
                let range = Range {
                    from: command.start,
                    to: command.end.unwrap(),
                    wrapped: false,
                    ansi: false,
                    prompt: false,
                };
                let mut text = String::new();
                vt.read(|vt| {
                    vt.lines(range, |line| {
                        text += &line.text;
                        true
                    })
                });
                assert_eq!(text, "123中456", "{cols}");
            };
            // At 6 and 3 columns the wide character does not fit in its row.
            for cols in [80, 6, 20, 10, 5, 3, 80] {
                vt.resize(Size(cols, 6));
                output(cols);
            }
            assert!(!vt.read(|vt| vt.typed()));
            vt.advance(b"y");
            assert!(vt.read(|vt| vt.typed()));
        }
    }

    #[test]
    fn output_that_fills_its_row_is_complete() {
        for &engine in ENGINES {
            let vt = Shell::open(engine, 10, 4);
            vt.advance(b"\x1b]133;C\x070123456789\x1b]133;D;0\x07");
            assert_eq!(vt.command().end, Some((1, 10)));
            vt.resize(Size(20, 4));
            assert_eq!(vt.command().end.unwrap().1, 10);
        }
    }

    #[test]
    fn a_draft_counts_with_the_cursor_at_its_start() {
        for &engine in ENGINES {
            let prompt = b"\x1b]133;A\x07\r$ \x1b]133;B\x07";
            let typed = |before: &[u8], after: &[u8]| {
                let vt = Shell::open(engine, 20, 4);
                vt.advance(before);
                vt.advance(prompt);
                assert!(!vt.read(|vt| vt.typed()), "{before:?}");
                vt.advance(after);
                vt.read(|vt| vt.typed())
            };
            assert!(typed(b"", b"; echo draft\x1b[1;3H"));
            assert!(typed(b"", b" x\x1b[1;3H"));
            // It can go on in the next row.
            assert!(typed(b"", b"                    y\x1b[1;3H"));
            // The right prompt of Zsh is no draft, and neither is what a
            // program left in the row.
            assert!(!typed(b"", b"\x1b[1;14H12:30\x1b[1;3H"));
            assert!(!typed(b"loading 100%\r", b""));
            assert!(typed(b"loading 100%\r", b"ls\x1b[1;3H"));
            // Also after the shell has cleared that.
            assert!(!typed(b"loading 100%\r", b"\x1b[K"));
        }
    }

    #[test]
    fn a_draft_up_to_the_right_edge_is_no_second_prompt() {
        for &engine in ENGINES {
            let open = |right: &[u8]| {
                let vt = Shell::open(engine, 20, 4);
                vt.advance(b"\x1b]133;D;0\x07\x1b]133;A\x07$ \x1b]133;B\x07");
                vt.advance(right);
                assert!(!vt.typed());
                vt.read(|vt| vt.touch());
                assert!(!vt.typed());
                vt
            };
            let vt = open(b"");
            vt.advance(b" ; echo unseen123\x1b[1;3H");
            assert!(vt.typed());
            // Bash draws the prompt and the draft again.
            vt.advance(b"\r\x1b]133;D;0\x07\x1b]133;A\x07$ \x1b]133;B\x07");
            assert!(vt.typed());
            // Next to a second prompt, which then stands there alone again.
            let vt = open(b"\x1b[1;14H12:30\x1b[1;3H");
            vt.advance(b" ls\x1b[1;3H");
            assert!(vt.typed());
            vt.advance(b"   \x1b[1;3H");
            assert!(!vt.typed());
            // The one of the next prompt can differ.
            vt.advance(b"\r\n\x1b]133;C\x07\x1b]133;D;0\x07\x1b]133;A\x07$ \x1b]133;B\x07");
            vt.advance(b"\x1b[2;14H12:31\x1b[2;3H");
            assert!(!vt.typed());
        }
    }

    #[test]
    fn marks_below_the_cursor_and_behind_a_program_are_right_or_lost() {
        for &engine in ENGINES {
            let vt = Shell::open(engine, 20, 6);
            vt.advance(b"\r\n12345678\x1b]133;C\x07output\x1b]133;D;0\x07\x1b[H");
            vt.resize(Size(5, 6));
            let (last, command) = (vt.place().last, vt.command());
            assert_eq!(command.start, (last - 1, 3));
            assert_eq!((command.end, command.lost), (Some((last, 4)), false));
            vt.advance(b"\x1b[?1049hmenu");
            vt.resize(Size(15, 6));
            vt.advance(b"\x1b[?1049l");
            assert!(vt.command().lost);
        }
    }

    #[test]
    fn the_last_row_and_a_hidden_history_survive_a_new_width() {
        for &engine in ENGINES {
            let vt = Shell::open(engine, 10, 3);
            vt.advance(b"old\r\n1\r\n2\r\n3\r\nask?");
            let last = vt.place().bottom;
            vt.read(|vt| vt.give(last));
            vt.resize(Size(20, 3));
            assert_eq!(vt.after(last), (row_of(&vt, "ask?").unwrap(), false));
            let waiting = vt.read(|vt| vt.follow_position(vt.place().line));
            vt.advance(b"\x1b[?1049hmenu");
            vt.resize(Size(15, 3));
            vt.advance(b"\x1b[?1049l");
            assert!(vt.after(waiting.get()).0 > row_of(&vt, "old").unwrap());
        }
    }

    #[test]
    fn a_program_that_draws_above_a_position_starts_over() {
        for &engine in ENGINES {
            let vt = Shell::open(engine, 20, 6);
            vt.advance(b"a\r\nb\r\nc\r\nd");
            assert_eq!(vt.after(3), (3, false));
            vt.advance(b"\x1b[H\x1b[Jnew");
            assert_eq!(vt.after(3), (0, false));
        }
    }

    #[test]
    fn commands_follow_the_marks_of_a_shell() {
        for &engine in ENGINES {
            let vt = Shell::open(engine, 20, 4);
            assert_eq!(vt.runs_command(), None);
            vt.advance(b"\x1b]133;A\x07$ \x1b]133;B\x07");
            assert_eq!(
                (vt.runs_command(), vt.read(|vt| vt.typed())),
                (Some(false), false)
            );
            vt.advance(b"ls");
            assert!(vt.read(|vt| vt.typed()));
            vt.advance(b"\r\n\x1b]133;C\x07");
            assert_eq!(vt.runs_command(), Some(true));
            // Output without a final line break ends inside its row.
            vt.advance(b"file\x1b]133;D;0\x07\x1b]133;A\x07$ \x1b]133;B\x07");
            let command = vt.command();
            assert_eq!((command.start, command.end), ((2, 0), Some((2, 4))));
            assert_eq!(
                (command.exit, vt.read(|vt| vt.last_exit())),
                (Some(0), Some(0))
            );
            // An empty line has an end without a start.
            vt.advance(b"\r\n\x1b]133;D;0\x07\x1b]133;A\x07$ ");
            assert_eq!(vt.read(|vt| vt.counts()), (1, 2));
            // A nested shell ends the command that started it, without a code.
            vt.advance(b"\r\n\x1b]133;C\x07\x1b]133;A\x07% ");
            let nested = vt.command();
            assert!(nested.number == 2 && nested.end.is_some() && nested.exit.is_none());
        }
    }

    #[test]
    fn lines_join_wraps_and_keep_styles_on_request() {
        for &engine in ENGINES {
            let vt = Shell::open(engine, 6, 4);
            vt.advance("abcde中e\u{301}f  \r\n\x1b[1;31mred\x1b[0m x\x1b[44m \x1b[0m".as_bytes());
            assert_eq!(
                all(&vt, false, false),
                [(1, "abcde中e\u{301}f".into()), (3, "red x".into())]
            );
            assert_eq!(
                all(&vt, true, false),
                [
                    (1, "abcde".into()),
                    (2, "中e\u{301}f".into()),
                    (3, "red x".into())
                ]
            );
            assert_eq!(
                all(&vt, false, true)[1].1,
                "\x1b[0;1;31mred\x1b[0m x\x1b[0;44m \x1b[0m"
            );
            assert_eq!(vt.read(|vt| vt.back(4, 2, 1)), 1);
            assert_eq!(vt.read(|vt| vt.back(4, 1, 1)), 3);
        }
    }

    #[test]
    fn a_search_sees_the_space_after_a_prompt() {
        for &engine in ENGINES {
            let vt = Shell::open(engine, 20, 4);
            vt.advance(b"done \r\nPassword: ");
            let mut lines = Vec::new();
            let range = Range {
                from: (1, 0),
                to: (3, 0),
                wrapped: false,
                ansi: false,
                prompt: true,
            };
            vt.read(|vt| {
                vt.lines(range, |line| {
                    lines.push(line.text);
                    true
                })
            });
            assert_eq!(lines, ["done", "Password: "]);
        }
    }
}
