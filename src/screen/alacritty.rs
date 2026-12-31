//! alacritty_terminal as an engine.
use super::{
    HISTORY_LIMIT, Replies, Size,
    graphics::cells::{self, is_picture},
    protocol::{MARKS, has_marks},
    vt::{Cell, Grid, Paint, Row, Shape, Strip, Vt, moves_down, style},
};
use crate::terminal::CELL;
use alacritty_terminal::{
    Term,
    event::{Event, EventListener, WindowSize},
    grid::{Dimensions, Grid as Cells, Scroll},
    index::{Column, Line},
    term::{
        Config, Osc52, TermMode as M,
        cell::{Cell as Glyph, Flags as F},
    },
    vte::ansi::{ClearMode, Color, CursorShape, CursorStyle, Handler, Processor, Rgb},
};
use std::{io, ops::Range};
use unicode_width::UnicodeWidthChar;

const RESUME_ROWS: usize = 32;

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.screen_lines()
    }
    fn screen_lines(&self) -> usize {
        self.1.into()
    }
    fn columns(&self) -> usize {
        self.0.into()
    }
}

impl EventListener for Replies {
    fn send_event(&self, event: Event) {
        let Size(num_cols, num_lines) = self.size.get();
        let data = match event {
            Event::PtyWrite(s) => s,
            Event::TextAreaSizeRequest(f) => f(WindowSize {
                num_cols,
                num_lines,
                cell_width: CELL.0,
                cell_height: CELL.1,
            }),
            Event::ColorRequest(i, f) => {
                let [r, g, b] = self.color(i);
                f(Rgb { r, g, b })
            }
            _ => return,
        };
        self.push(data.as_bytes());
    }
}

pub struct Alacritty {
    vt: Term<Replies>,
    parser: Processor,
    compacted_lines: usize,
    history_reserve: usize,
}

impl Alacritty {
    /// The cell that would take the next combining mark.
    fn marked(&mut self) -> &mut Glyph {
        let grid = self.vt.grid_mut();
        let (point, wraps) = (grid.cursor.point, grid.cursor.input_needs_wrap);
        let mut x = point.column.0.saturating_sub(usize::from(!wraps));
        let row = &mut grid[point.line];
        if row[Column(x)].flags.contains(F::WIDE_CHAR_SPACER) {
            x = x.saturating_sub(1)
        }
        &mut row[Column(x)]
    }

    fn marks(&mut self) -> usize {
        self.marked().zerowidth().map_or(0, <[char]>::len)
    }

    /// Clear a wide character on both sides of a column before a change ends there.
    /// The library would leave one half, and text over it erases the letter beside it.
    fn cut(&mut self, line: i32, column: usize) {
        let grid = self.vt.grid_mut();
        let row = &mut grid[Line(line)];
        if column < row.len() {
            row[Column(column)].flags.remove(F::WIDE_CHAR_SPACER)
        }
        if (1..=row.len()).contains(&column) && row[Column(column - 1)].flags.contains(F::WIDE_CHAR)
        {
            row[Column(column - 1)].clear_wide()
        }
        // The row above skipped its last cell for a wide character that began here.
        if column <= 1 && Line(line) > grid.topmost_line() {
            let last = grid.last_column();
            grid[Line(line - 1)][last]
                .flags
                .remove(F::LEADING_WIDE_CHAR_SPACER)
        }
    }

    /// Erasing to the right also leaves halves, but text replaces those safely.
    fn cut_for(&mut self, command: &[u8]) {
        let [27, b'[', count @ .., end] = command else {
            return;
        };
        if !count.iter().all(u8::is_ascii_digit) {
            return;
        }
        let given = str::from_utf8(count).unwrap().parse().unwrap_or(0);
        let count = given.max(1);
        let point = self.vt.grid().cursor.point;
        let (x, cols) = (point.column.0, self.vt.columns());
        let ends = match end {
            b'@' => [x, cols.saturating_sub(count).max(x)],
            b'P' | b'X' => [x, x.saturating_add(count).min(cols)],
            b'J' | b'K' if given == 1 => [0, x + 1],
            _ => return,
        };
        for column in ends {
            self.cut(point.line.0, column)
        }
    }

    /// The library never limits the marks of a cell. A program can go back to one
    /// again and again, so count those that are there.
    fn parse(&mut self, mut data: &[u8]) {
        if has_marks(data) {
            let mut start = 0;
            for part in data.utf8_chunks() {
                for ch in part.valid().chars() {
                    let end = start + ch.len_utf8();
                    if ch.width() == Some(0) {
                        self.parser.advance(&mut self.vt, &data[..start]);
                        let skip = if self.marks() < MARKS { start } else { end };
                        data = &data[skip..];
                        start = end - skip;
                    } else {
                        start = end;
                    }
                }
                start += part.invalid().len();
            }
        }
        self.parser.advance(&mut self.vt, data);
        // REP after a mark repeats the mark.
        if data.ends_with(b"b") && self.marks() > MARKS {
            let cell = self.marked();
            let full = std::mem::take(cell);
            (cell.c, cell.fg, cell.bg, cell.flags) = (full.c, full.fg, full.bg, full.flags);
            cell.set_underline_color(full.underline_color());
            cell.set_hyperlink(full.hyperlink());
            for mark in full.zerowidth().into_iter().flatten().take(MARKS) {
                cell.push_zerowidth(*mark)
            }
        }
    }
}

// Alacritty grows an empty ring by 1,000 rows on the first scroll. Shrink
// a blank grid to leave room for a shorter history, then move whole rows.
// Never resize or scroll the live terminal or its alternate screen.
fn reserve_history(grid: &mut Cells<Glyph>, capacity: usize) {
    let rows = grid.screen_lines();
    let mut next = Cells::new(rows + capacity, grid.columns(), HISTORY_LIMIT);
    next.resize(false, rows, grid.columns());
    for start in (0..grid.history_size()).step_by(rows) {
        next.scroll_up(
            &(Line(0)..Line(rows as i32)),
            rows.min(grid.history_size() - start),
        );
    }
    next.scroll_display(Scroll::Delta(grid.display_offset() as i32));
    for y in grid.topmost_line().0..rows as i32 {
        std::mem::swap(&mut next[Line(y)], &mut grid[Line(y)]);
    }
    next.cursor = std::mem::take(&mut grid.cursor);
    next.saved_cursor = std::mem::take(&mut grid.saved_cursor);
    *grid = next;
}

fn paint(color: Color) -> Paint {
    match color {
        Color::Spec(c) => Paint::rgb([c.r, c.g, c.b]),
        Color::Indexed(i) => Paint::index(i),
        Color::Named(name) => u8::try_from(name as usize)
            .map(Paint::index)
            .unwrap_or_default(),
    }
}

fn color(number: u32) -> Color {
    let [_, r, g, b] = number.to_be_bytes();
    Color::Spec(Rgb { r, g, b })
}

fn styles(f: F) -> u16 {
    let underline = match f & F::ALL_UNDERLINES {
        F::UNDERLINE => 1,
        F::DOUBLE_UNDERLINE => 2,
        F::UNDERCURL => 3,
        F::DOTTED_UNDERLINE => 4,
        F::DASHED_UNDERLINE => 5,
        _ => 0,
    };
    [
        (F::BOLD, style::BOLD),
        (F::ITALIC, style::ITALIC),
        (F::DIM, style::DIM),
        (F::INVERSE, style::INVERSE),
        (F::HIDDEN, style::HIDDEN),
        (F::STRIKEOUT, style::STRIKE),
    ]
    .into_iter()
    .filter(|(flag, _)| f.contains(*flag))
    .fold(underline << 8, |bits, (_, bit)| bits | bit)
}

/// How many columns the text of a cell takes, and whether it has any.
fn width(row: &[Glyph], x: usize) -> (u8, bool) {
    let f = row[x].flags;
    // EL can erase exactly one half of a wide glyph. Preserve the
    // vacated cell: dropping it shifts every later ASCII run.
    if (x + 1 == row.len() && f.contains(F::LEADING_WIDE_CHAR_SPACER | F::WRAPLINE))
        || (f.contains(F::WIDE_CHAR_SPACER) && x > 0 && row[x - 1].flags.contains(F::WIDE_CHAR))
    {
        return (0, false);
    }
    let wide = f.contains(F::WIDE_CHAR)
        && row
            .get(x + 1)
            .is_some_and(|c| c.flags.contains(F::WIDE_CHAR_SPACER));
    let half = F::WIDE_CHAR | F::WIDE_CHAR_SPACER | F::LEADING_WIDE_CHAR_SPACER;
    if wide {
        (2, true)
    } else {
        (1, !f.intersects(half))
    }
}

impl Alacritty {
    // Rows rotate in place when history is full. Identify one by its cell
    // allocation so wrapped output counts too.
    fn row(&self, line: i32) -> *const Glyph {
        &self.vt.grid()[Line(line)][Column(0)]
    }

    fn fill(&self, line: i32, out: &mut Row) {
        out.clear();
        let row = &self.vt.grid()[Line(line)][..];
        let mut link = None;
        for (x, c) in row.iter().enumerate() {
            let mut cell = Cell {
                ch: c.c as u32,
                fg: paint(c.fg),
                bg: paint(c.bg),
                width: 1,
                ..Cell::default()
            };
            if !c.flags.is_empty() {
                let text;
                (cell.width, text) = width(row, x);
                cell.style = styles(c.flags);
                if !text {
                    cell.ch = 0;
                }
            }
            if c.extra.is_some() {
                if let Some(marks) = c.zerowidth().filter(|_| cell.ch != 0) {
                    cell.mark = out.marks.len() as u32;
                    out.marks.extend(marks.iter().take(u16::MAX.into()));
                    cell.marks = (out.marks.len() - cell.mark as usize) as u16;
                }
                cell.under = c.underline_color().map_or(Paint::default(), paint);
                let next = c.hyperlink();
                if let Some(next) = &next {
                    if link.as_ref() != Some(next) {
                        out.links.push(next.uri().to_owned());
                    }
                    cell.link = out.links.len() as u16;
                }
                link = next;
            } else {
                link = None;
            }
            out.cells.push(cell);
        }
        out.wraps = row
            .last()
            .is_some_and(|cell| cell.flags.contains(F::WRAPLINE));
    }
}

impl Grid for Alacritty {
    fn size(&self) -> Size {
        let grid = self.vt.grid();
        Size(grid.columns() as u16, grid.screen_lines() as u16)
    }
    fn history(&self) -> usize {
        self.vt.grid().history_size()
    }
    fn offset(&self) -> usize {
        self.vt.grid().display_offset()
    }
    fn cursor(&self) -> (usize, i32) {
        let point = self.vt.grid().cursor.point;
        (point.column.0, point.line.0)
    }
    fn wrap_pending(&self) -> bool {
        self.vt.grid().cursor.input_needs_wrap
    }
    fn alternate(&self) -> bool {
        self.vt.mode().contains(M::ALT_SCREEN)
    }
    fn wraps(&self, line: i32) -> bool {
        let grid = self.vt.grid();
        grid[Line(line)][Column(grid.columns() - 1)]
            .flags
            .contains(F::WRAPLINE)
    }
    fn rows(&self, lines: Range<i32>, visit: &mut dyn FnMut(i32, &Row) -> bool) {
        let mut row = Row::default();
        for line in lines {
            self.fill(line, &mut row);
            if !visit(line, &row) {
                return;
            }
        }
    }
}

fn config(kitty_keyboard: bool) -> Config {
    Config {
        scrolling_history: HISTORY_LIMIT,
        default_cursor_style: CursorStyle {
            shape: CursorShape::HollowBlock,
            blinking: false,
        },
        osc52: Osc52::Disabled,
        kitty_keyboard,
        ..Default::default()
    }
}

impl Vt for Alacritty {
    type Mark = *const Glyph;
    const CLEAR: &[u8] = b"\x1b[2J";

    fn open(size: Size, replies: Replies) -> io::Result<Self> {
        Ok(Self {
            vt: Term::new(config(true), &size, replies),
            parser: Processor::new(),
            compacted_lines: size.1.into(),
            history_reserve: 0,
        })
    }

    // Wraps, cursor motion and partial escape sequences still go through the
    // terminal's own scroll logic.
    fn reserve(&mut self, data: &[u8]) {
        if self.history_reserve >= 1000 || self.alternate() {
            return;
        }
        let grid = self.vt.grid();
        let history = grid.history_size();
        if history > self.history_reserve {
            // A wrap or resize already grew the ring.
            self.history_reserve = HISTORY_LIMIT;
            return;
        }
        let left = self.history_reserve - history + grid.screen_lines()
            - grid.cursor.point.line.0 as usize;
        if data.len() >= left
            && let count = memchr::memchr_iter(b'\n', data).count()
            && count >= left
        {
            self.history_reserve = match self.history_reserve + count - left + 1 {
                ..=64 => 64,
                65..=256 => 256,
                _ => 1000,
            };
            reserve_history(self.vt.grid_mut(), self.history_reserve);
        }
    }

    fn mark(&mut self, line: i32) -> Self::Mark {
        self.row(line)
    }

    fn find(&self, mark: &Self::Mark, from: i32) -> Option<i32> {
        (-(self.history() as i32)..=from)
            .rev()
            .find(|line| std::ptr::eq(*mark, self.row(*line)))
    }

    fn write(&mut self, data: &[u8], line: i32) -> (Self::Mark, Option<i32>) {
        let mark = self.mark(line);
        let (alt, offset) = (self.alternate(), self.offset());
        self.cut_for(data);
        self.parse(data);
        // The code above holds updates itself. An unusual way to write the
        // command must not start one here, where nothing would end it.
        if self.parser.sync_timeout().sync_timeout().is_some() {
            self.parser.stop_sync(&mut self.vt);
        }
        if self.alternate() != alt {
            return (mark, None);
        }
        let now = if moves_down(data) {
            (line..self.size().1.into()).find(|y| std::ptr::eq(mark, self.row(*y)))
        } else {
            self.find(&mark, line)
        };
        // Rows that scroll below fixed ones never reach the history. The library
        // still moves a view of earlier output, even beyond the first row.
        let moved = self.offset() as i32;
        let up = now.map_or(0, |now| (line - now).max(0));
        let view = (offset as i32 + up).min(self.history() as i32);
        if offset > 0 && moved > view {
            self.vt.scroll_display(Scroll::Delta(view - moved))
        }
        (mark, now)
    }

    fn resize(&mut self, size: Size) -> io::Result<()> {
        if size.columns() != self.vt.grid().columns() {
            // Column reflow replaces the ring.
            self.history_reserve = 0;
        }
        if self.alternate() {
            // This screen does not wrap again, so the new edge can cut.
            for line in 0..self.vt.screen_lines() as i32 {
                self.cut(line, size.0.into())
            }
        }
        self.vt.resize(size);
        Ok(())
    }

    fn raise(&mut self, rows: u16) {
        let grid = self.vt.grid_mut();
        // The new rows do not take the background of the next text.
        let template = std::mem::take(&mut grid.cursor.template);
        let all = Line(0)..Line(grid.screen_lines() as i32);
        grid.scroll_up(&all, rows.into());
        grid.cursor.template = template;
        for cursor in [&mut grid.cursor, &mut grid.saved_cursor] {
            cursor.point.line = Line((cursor.point.line.0 - i32::from(rows)).max(0));
        }
    }

    fn scroll(&mut self, delta: i32) {
        self.vt.scroll_display(if delta == i32::MIN {
            Scroll::Bottom
        } else {
            Scroll::Delta(delta)
        });
    }

    fn clear_history(&mut self) -> io::Result<()> {
        self.vt.clear_screen(ClearMode::Saved);
        let grid = self.vt.grid_mut();
        grid.truncate();
        self.compacted_lines = grid.total_lines();
        self.history_reserve = 0;
        Ok(())
    }

    fn compact(&mut self) -> bool {
        let alt = self.alternate();
        let grid = self.vt.grid_mut();
        if alt || grid.total_lines() == self.compacted_lines {
            return false;
        }
        let history = grid.history_size();
        let rows = grid.screen_lines();
        if history == HISTORY_LIMIT {
            // A full grid rotates without growing.
            grid.truncate();
        } else if history <= rows {
            self.history_reserve = history + RESUME_ROWS;
            reserve_history(grid, self.history_reserve);
        } else {
            return false;
        }
        self.compacted_lines = grid.total_lines();
        true
    }

    fn mode(&self, number: u16) -> bool {
        self.vt.mode().contains(match number {
            1 => M::APP_CURSOR,
            7 => M::LINE_WRAP,
            25 => M::SHOW_CURSOR,
            1000 => M::MOUSE_REPORT_CLICK,
            1002 => M::MOUSE_DRAG,
            1003 => M::MOUSE_MOTION,
            1004 => M::FOCUS_IN_OUT,
            1005 => M::UTF8_MOUSE,
            1006 => M::SGR_MOUSE,
            1007 => M::ALTERNATE_SCROLL,
            2004 => M::BRACKETED_PASTE,
            _ => return false,
        })
    }

    fn inserts(&self) -> bool {
        self.vt.mode().contains(M::INSERT)
    }

    fn forget_keyboard(&mut self) {
        // The library drops the modes of both screens when they are turned off.
        self.vt.set_options(config(false));
        self.vt.set_options(config(true));
    }

    fn keyboard(&self) -> u8 {
        [
            M::DISAMBIGUATE_ESC_CODES,
            M::REPORT_EVENT_TYPES,
            M::REPORT_ALTERNATE_KEYS,
            M::REPORT_ALL_KEYS_AS_ESC,
            M::REPORT_ASSOCIATED_TEXT,
        ]
        .iter()
        .enumerate()
        .fold(0, |bits, (i, m)| {
            bits | ((self.vt.mode().contains(*m) as u8) << i)
        })
    }

    fn cursor_style(&self) -> (Option<Shape>, bool) {
        let style = self.vt.cursor_style();
        let shape = match style.shape {
            CursorShape::Beam => Some(Shape::Beam),
            CursorShape::Underline => Some(Shape::Underline),
            CursorShape::Block => Some(Shape::Block),
            CursorShape::HollowBlock | CursorShape::Hidden => None,
        };
        (shape, style.blinking)
    }

    fn color(&self, index: usize) -> Option<[u8; 3]> {
        self.vt.colors()[index].map(|c| [c.r, c.g, c.b])
    }

    fn draw(&mut self, strip: Strip) {
        self.cut(strip.line, strip.x);
        self.cut(strip.line, strip.x + strip.cols);
        let grid = self.vt.grid_mut();
        let mut cell = Glyph {
            fg: color(strip.id),
            bg: grid.cursor.template.bg,
            ..Default::default()
        };
        // All cells of a row share one allocation for the number of the row.
        cell.set_underline_color(Some(color(strip.row)));
        let line = &mut grid[Line(strip.line)];
        for col in 0..strip.cols {
            let place = &mut line[Column(strip.x + col)];
            let mut cell = cell.clone();
            cell.c = cells::sixel(col as u32);
            if strip.keep {
                cell.bg = place.bg;
            }
            *place = cell;
        }
    }

    fn crop(&mut self, cols: usize) {
        let grid = self.vt.grid_mut();
        for y in -(grid.history_size() as i32)..grid.screen_lines() as i32 {
            for cell in &mut grid[Line(y)][Column(cols)..] {
                if is_picture(cell.c) && cell.c != cells::PLACEHOLDER {
                    *cell = Glyph::default();
                }
            }
        }
    }
}
