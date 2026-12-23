//! Numbered rows for the command line. A row keeps its number while it scrolls
//! and when the history drops others. Marked commands come from OSC 133.
//! Nothing here runs per cell or per scroll. Only a new width costs a walk.
use super::{Alacritty, Column, Dimensions, F, Glyph, Line, M, glyph, graphics::cells::is_picture};
use alacritty_terminal::{
    grid::Row,
    vte::ansi::{Color, NamedColor},
};
use std::{
    cell::Cell,
    collections::VecDeque,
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
}

#[derive(Default)]
pub(super) struct Marks {
    commands: VecDeque<Marked>,
    begun: u64,
    /// How many ends were reported, also without a start, and the last code.
    ended: (u64, Option<i32>),
    /// Where typed text starts, from OSC 133;B.
    input: Option<At>,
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
    fn rows(&mut self, mut change: impl FnMut(&mut u64)) {
        for command in &mut self.commands {
            change(&mut command.start.0);
            if let Some(end) = &mut command.end {
                change(&mut end.0)
            }
        }
        if let Some(input) = &mut self.input {
            change(&mut input.0)
        }
        for (_, row) in &mut self.given {
            change(row)
        }
        self.waiting.retain(|cell| {
            cell.upgrade().is_some_and(|cell| {
                let mut row = cell.get();
                change(&mut row);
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

/// The rows of a resize, counted in lines from the one with the cursor.
pub(super) struct Reflow {
    bottom: u64,
    counts: Vec<i64>,
}

impl Alacritty {
    /// Rows above the screen. A full-screen program hides the history.
    fn above(&self) -> usize {
        if self.vt.mode().contains(M::ALT_SCREEN) {
            self.primary.0
        } else {
            self.vt.grid().history_size()
        }
    }

    fn top(&self) -> u64 {
        self.evicted + self.marks.removed + self.above() as u64 + 1
    }

    pub(super) fn bottom(&self) -> u64 {
        self.top() + self.vt.grid().screen_lines() as u64 - 1
    }

    fn first(&self) -> u64 {
        self.top() - self.vt.grid().history_size() as u64
    }

    fn cursor(&self) -> At {
        let point = self.vt.grid().cursor.point;
        (self.top() + point.line.0 as u64, point.column.0)
    }

    fn cells(&self, row: u64) -> &Row<Glyph> {
        &self.vt.grid()[Line((row as i64 - self.top() as i64) as i32)]
    }

    fn wraps(&self, row: u64) -> bool {
        let grid = self.vt.grid();
        self.cells(row)[Column(grid.columns() - 1)]
            .flags
            .contains(F::WRAPLINE)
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
        let blank = |c: &Glyph| c.c == ' ' && c.extra.is_none();
        let last = (first..=bottom)
            .rev()
            .find(|row| !self.cells(*row)[..].iter().all(blank))
            .unwrap_or(first - 1);
        let cursor = self.cursor();
        Place {
            first,
            top,
            bottom,
            last,
            cursor,
            line: self.line_start(cursor.0),
            alternate: self.vt.mode().contains(M::ALT_SCREEN),
        }
    }

    /// Whether the shell marks its commands, and whether one runs.
    pub fn runs_command(&self) -> Option<bool> {
        self.info.phase.map(|phase| phase == 'C')
    }

    pub fn last_exit(&self) -> Option<i32> {
        self.marks.ended.1
    }

    pub fn reported_directory(&self) -> Option<&str> {
        self.info.directory.as_deref()
    }

    /// Rows that the view is scrolled up.
    pub fn scrolled(&self) -> usize {
        self.vt.grid().display_offset()
    }

    /// Whether text stands at the prompt that nobody has entered yet.
    pub fn typed(&self) -> bool {
        self.info.phase == Some('B') && self.marks.input.is_some_and(|at| at != self.cursor())
    }

    pub fn commands(&self) -> impl DoubleEndedIterator<Item = &Marked> {
        self.marks.commands.iter()
    }

    /// How many commands have started and ended.
    pub fn counts(&self) -> (u64, u64) {
        (self.marks.begun, self.marks.ended.0)
    }

    /// Remember a position from an answer until the caller uses it.
    pub fn give(&mut self, row: u64) -> u64 {
        let given = &mut self.marks.given;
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
        self.marks.waiting.retain(|cell| cell.strong_count() != 0);
        self.marks.waiting.push(Rc::downgrade(&cell));
        cell
    }

    /// The row after which text is new for somebody who knows everything up to
    /// `position`, and whether some of it is lost.
    pub fn after(&self, position: u64) -> (u64, bool) {
        let mut row = position;
        let mut lost = false;
        if row != 0 && row + 1 < self.marks.epoch {
            let given = self.marks.given.iter().rev();
            row = given
                .clone()
                .find(|(given, _)| *given == position)
                .map_or(0, |(_, now)| *now);
            lost = row == 0;
        }
        let place = self.cursor().0;
        // The program drew the screen again, so its rows are not the old ones.
        if self.vt.mode().contains(M::ALT_SCREEN) || self.line_start(place) < row {
            return (row.min(self.top() - 1), lost);
        }
        let first = self.first();
        (row.max(first - 1), lost || position != 0 && row + 1 < first)
    }

    /// Visit the lines of a range from top to bottom until `visit` says false.
    pub fn lines(&self, range: Range, mut visit: impl FnMut(Text) -> bool) {
        let cols = self.vt.grid().columns();
        let (mut row, mut skip) = range.from;
        if row < self.first() {
            (row, skip) = (self.first(), 0);
        }
        let to = range.to.min((self.bottom() + 1, 0));
        let mut line = Styled {
            ansi: range.ansi,
            ..Default::default()
        };
        let mut start = row;
        while (row, 0) < to {
            let end = if row == to.0 { to.1.min(cols) } else { cols };
            // A space in front of the cursor was printed. Others can be empty cells.
            line.keep = match self.cursor() {
                (at, col) if range.prompt && at == row => col,
                _ => 0,
            };
            line.push(self.cells(row), skip..end, cols);
            skip = 0;
            if range.wrapped || !self.wraps(row) || (row + 1, 0) >= to {
                let text = Text {
                    first: start,
                    last: row,
                    text: line.take(),
                };
                if !visit(text) {
                    return;
                }
                start = row + 1;
            }
            row += 1;
        }
    }

    pub(super) fn mark_prompt(&mut self) {
        // A nested shell shows its prompt while the outer command still runs.
        let at = self.cursor();
        self.marks.end(at, None);
        self.marks.input = None;
    }

    pub(super) fn mark_input(&mut self) {
        self.marks.input = Some(self.cursor());
    }

    pub(super) fn mark_start(&mut self) {
        let start = self.cursor();
        let marks = &mut self.marks;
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
        });
    }

    /// Returns whether a command ended. An empty line also reports an end.
    pub(super) fn mark_end(&mut self, exit: Option<i32>) -> bool {
        let at = self.cursor();
        self.marks.ended = (self.marks.ended.0 + 1, exit);
        self.marks.end(at, exit)
    }

    /// Clearing the history leaves the numbers of the other rows alone.
    pub(super) fn keep_numbers(&mut self, clear: impl FnOnce(&mut Self)) {
        let top = self.top();
        clear(self);
        self.marks.removed += top.saturating_sub(self.top());
    }

    /// Give all rows numbers that nobody has seen. One number stays free, so
    /// that the old last row differs from the position before the new first row.
    pub(super) fn renumber(&mut self, bottom: u64) {
        // The history can be hidden and have a new width too.
        let first = self.evicted + self.marks.removed + 1;
        self.marks.removed += (bottom + 2).saturating_sub(first);
        self.marks.epoch = bottom + 2;
    }

    /// Before a new width replaces every row, count the lines between the
    /// cursor and the rows that somebody still needs.
    pub(super) fn before_reflow(&mut self) -> Reflow {
        let mut rows = Vec::new();
        self.marks.rows(|row| rows.push(*row));
        let (first, bottom, cursor) = (self.first(), self.bottom(), self.cursor().0);
        let known = |row: &u64| *row >= first && !self.vt.mode().contains(M::ALT_SCREEN);
        let lowest = rows.iter().copied().filter(known).min().unwrap_or(cursor);
        // Starts of lines from the bottom up.
        let starts: Vec<u64> = (lowest..=cursor)
            .rev()
            .filter(|row| *row == first || !self.wraps(*row - 1))
            .collect();
        let counts = rows
            .iter()
            .map(|row| match row {
                row if !known(row) => i64::MIN,
                row if *row > cursor => cursor as i64 - *row as i64,
                row => starts.partition_point(|start| start > row) as i64,
            })
            .collect();
        Reflow { bottom, counts }
    }

    pub(super) fn after_reflow(&mut self, old: Reflow) {
        self.renumber(old.bottom);
        let (first, bottom, cursor) = (self.first(), self.bottom(), self.cursor().0);
        let most = old.counts.iter().copied().max().unwrap_or(0);
        let starts: Vec<u64> = if most < 0 {
            vec![]
        } else {
            (first..=cursor)
                .rev()
                .filter(|row| *row == first || !self.wraps(*row - 1))
                .take(most as usize + 1)
                .collect()
        };
        let mut counts = old.counts.into_iter();
        self.marks.rows(|row| {
            *row = match counts.next() {
                None | Some(i64::MIN) => 0,
                Some(below @ ..0) => (cursor + below.unsigned_abs()).min(bottom),
                Some(count) => starts.get(count as usize).copied().unwrap_or(0),
            }
        });
        // The rows behind a full-screen program are unknown. Whoever waits has
        // seen them, so go on at the screen instead of searching all again.
        if self.vt.mode().contains(M::ALT_SCREEN) {
            let seen = self.top() - 1;
            for cell in self.marks.waiting.iter().filter_map(Weak::upgrade) {
                cell.set(seen);
            }
        }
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
    style: Option<(Color, Color, F)>,
}

impl Styled {
    fn push(&mut self, row: &Row<Glyph>, columns: std::ops::Range<usize>, cols: usize) {
        for x in columns {
            let Some((ch, marks, _)) = glyph(row, x, cols) else {
                continue;
            };
            let mut visible = ch != ' ' || x < self.keep;
            if self.ansi {
                let cell = &row[Column(x)];
                let flags = cell.flags
                    & (F::BOLD
                        | F::ITALIC
                        | F::DIM
                        | F::INVERSE
                        | F::STRIKEOUT
                        | F::ALL_UNDERLINES);
                let plain = (
                    Color::Named(NamedColor::Foreground),
                    Color::Named(NamedColor::Background),
                    F::empty(),
                );
                let fg = if is_picture(cell.c) { plain.0 } else { cell.fg };
                let style = (fg, cell.bg, flags);
                visible |= cell.bg != plain.1
                    || flags.intersects(F::INVERSE | F::STRIKEOUT | F::ALL_UNDERLINES);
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

fn sgr(out: &mut String, (fg, bg, flags): (Color, Color, F)) {
    out.push_str("\x1b[0");
    for (flag, code) in [
        (F::BOLD, "1"),
        (F::DIM, "2"),
        (F::ITALIC, "3"),
        (F::UNDERLINE, "4"),
        (F::DOUBLE_UNDERLINE, "4:2"),
        (F::UNDERCURL, "4:3"),
        (F::DOTTED_UNDERLINE, "4:4"),
        (F::DASHED_UNDERLINE, "4:5"),
        (F::INVERSE, "7"),
        (F::STRIKEOUT, "9"),
    ] {
        if flags.contains(flag) {
            write!(out, ";{code}").unwrap();
        }
    }
    for (color, base) in [(fg, 30), (bg, 40)] {
        match color {
            Color::Spec(c) => write!(out, ";{};2;{};{};{}", base + 8, c.r, c.g, c.b).unwrap(),
            Color::Indexed(i) => write!(out, ";{};5;{i}", base + 8).unwrap(),
            Color::Named(name) => match name as usize {
                i @ 0..=7 => write!(out, ";{}", base + i).unwrap(),
                i @ 8..=15 => write!(out, ";{}", base + 52 + i).unwrap(),
                _ => {}
            },
        }
    }
    out.push('m');
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::{HISTORY_LIMIT, Replies, Screen, Size};

    fn open(cols: u16, rows: u16) -> Alacritty {
        let size = Size(cols, rows);
        Alacritty::new(
            size,
            Replies {
                size: Rc::new(Cell::new(size)),
                title: Default::default(),
                queue: Default::default(),
                overflow: Default::default(),
            },
        )
    }

    fn all(vt: &Alacritty, wrapped: bool, ansi: bool) -> Vec<(u64, String)> {
        let mut lines = Vec::new();
        let range = Range {
            from: (0, 0),
            to: (vt.place().last + 1, 0),
            wrapped,
            ansi,
            prompt: false,
        };
        vt.lines(range, |line| {
            lines.push((line.first, line.text));
            true
        });
        lines
    }

    fn row_of(vt: &Alacritty, text: &str) -> Option<u64> {
        let lines = all(vt, false, false);
        lines
            .iter()
            .find(|(_, line)| line == text)
            .map(|(row, _)| *row)
    }

    #[test]
    fn rows_keep_their_numbers_while_the_history_moves() {
        let mut vt = open(20, 4);
        vt.advance(b"one\r\ntwo\r\nthree\r\n");
        assert_eq!(row_of(&vt, "two"), Some(2));
        vt.advance(b"4\r\n5\r\n6\r\n");
        assert_eq!(row_of(&vt, "two"), Some(2));
        assert_eq!(vt.place().line, 7);
        // Clearing the history keeps the screen.
        vt.clear_scrollback().unwrap();
        assert_eq!(row_of(&vt, "two"), None);
        assert_eq!(row_of(&vt, "5"), Some(5));
        assert_eq!(vt.place().first, 4);
        // Eviction from a full history.
        vt.advance(&b"\r\n".repeat(HISTORY_LIMIT + 10));
        vt.advance(b"end");
        assert_eq!(row_of(&vt, "end"), Some(7 + HISTORY_LIMIT as u64 + 10));
        // Another height.
        for rows in [2, 9, 4] {
            vt.resize(Size(20, rows)).unwrap();
            assert_eq!(row_of(&vt, "end"), Some(7 + HISTORY_LIMIT as u64 + 10));
        }
    }

    #[test]
    fn clearing_the_screen_and_a_full_screen_program_never_repeat_numbers() {
        let mut vt = open(20, 4);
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

    #[test]
    fn positions_and_marks_survive_a_new_width() {
        let mut vt = open(10, 4);
        vt.advance(b"0123456789abcdef\r\n\x1b]133;A\x07$ \x1b]133;B\x07x\r\n\x1b]133;C\x07");
        vt.advance(b"out put is long\r\nsecond\r\n\x1b]133;D;3\x07");
        let start = vt.commands().next_back().unwrap().start;
        let second = row_of(&vt, "second").unwrap();
        vt.give(second);
        let waiting = vt.follow_position(second);
        for cols in [5, 30, 7, 10] {
            vt.resize(Size(cols, 4)).unwrap();
            let row = row_of(&vt, "second")
                .or_else(|| row_of(&vt, "secon"))
                .unwrap();
            assert_eq!(vt.after(second), (row, false), "{cols}");
            assert_eq!(waiting.get(), row);
            let command = *vt.commands().next_back().unwrap();
            let mut text = String::new();
            let range = Range {
                from: command.start,
                to: command.end.unwrap(),
                wrapped: false,
                ansi: false,
                prompt: false,
            };
            vt.lines(range, |line| {
                text += &line.text;
                text += "|";
                true
            });
            assert_eq!(text, "out put is long|second|", "{cols}");
            assert!(command.start.0 > start.0);
        }
        // Nobody got this number, so everything counts as new.
        assert_eq!(vt.after(1), (vt.place().first - 1, true));
    }

    #[test]
    fn the_last_row_and_a_hidden_history_survive_a_new_width() {
        let mut vt = open(10, 3);
        vt.advance(b"old\r\n1\r\n2\r\n3\r\nask?");
        let last = vt.place().bottom;
        vt.give(last);
        vt.resize(Size(20, 3)).unwrap();
        assert_eq!(vt.after(last), (row_of(&vt, "ask?").unwrap(), false));
        let waiting = vt.follow_position(vt.place().line);
        vt.advance(b"\x1b[?1049hmenu");
        vt.resize(Size(15, 3)).unwrap();
        vt.advance(b"\x1b[?1049l");
        assert!(vt.after(waiting.get()).0 > row_of(&vt, "old").unwrap());
    }

    #[test]
    fn a_program_that_draws_above_a_position_starts_over() {
        let mut vt = open(20, 6);
        vt.advance(b"a\r\nb\r\nc\r\nd");
        assert_eq!(vt.after(3), (3, false));
        vt.advance(b"\x1b[H\x1b[Jnew");
        assert_eq!(vt.after(3), (0, false));
    }

    #[test]
    fn commands_follow_the_marks_of_a_shell() {
        let mut vt = open(20, 4);
        assert_eq!(vt.runs_command(), None);
        vt.advance(b"\x1b]133;A\x07$ \x1b]133;B\x07");
        assert_eq!((vt.runs_command(), vt.typed()), (Some(false), false));
        vt.advance(b"ls");
        assert!(vt.typed());
        vt.advance(b"\r\n\x1b]133;C\x07");
        assert_eq!(vt.runs_command(), Some(true));
        // Output without a final line break ends inside its row.
        vt.advance(b"file\x1b]133;D;0\x07\x1b]133;A\x07$ \x1b]133;B\x07");
        let command = *vt.commands().next_back().unwrap();
        assert_eq!((command.start, command.end), ((2, 0), Some((2, 4))));
        assert_eq!((command.exit, vt.last_exit()), (Some(0), Some(0)));
        // An empty line has an end without a start.
        vt.advance(b"\r\n\x1b]133;D;0\x07\x1b]133;A\x07$ ");
        assert_eq!(vt.counts(), (1, 2));
        // A nested shell ends the command that started it, without a code.
        vt.advance(b"\r\n\x1b]133;C\x07\x1b]133;A\x07% ");
        let nested = *vt.commands().next_back().unwrap();
        assert!(nested.number == 2 && nested.end.is_some() && nested.exit.is_none());
    }

    #[test]
    fn lines_join_wraps_and_keep_styles_on_request() {
        let mut vt = open(6, 4);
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
        assert_eq!(vt.back(4, 2, 1), 1);
        assert_eq!(vt.back(4, 1, 1), 3);
    }

    #[test]
    fn a_search_sees_the_space_after_a_prompt() {
        let mut vt = open(20, 4);
        vt.advance(b"done \r\nPassword: ");
        let mut lines = Vec::new();
        let range = Range {
            from: (1, 0),
            to: (3, 0),
            wrapped: false,
            ansi: false,
            prompt: true,
        };
        vt.lines(range, |line| {
            lines.push(line.text);
            true
        });
        assert_eq!(lines, ["done", "Password: "]);
    }
}
