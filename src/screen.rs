#[cfg(test)]
mod fuzz;
mod graphics;
pub mod notices;
mod output;
mod protocol;
mod reports;
mod scheme;
pub use output::{At, Range, Text};
pub use scheme::Colors;

use crate::{
    overview::State,
    resume::Programs,
    rules::Look,
    terminal::{CELL, Link, Terminal, underline},
};
use alacritty_terminal::{
    Term,
    event::{Event, EventListener, WindowSize},
    grid::{Dimensions, Grid, Row, Scroll},
    index::{Column, Line},
    term::{
        Config, Osc52, TermMode as M,
        cell::{Cell as Glyph, Flags as F},
    },
    vte::ansi::{ClearMode, Color, CursorShape, CursorStyle, Handler, Processor, Rgb},
};
use serde::Serialize;
use std::{
    cell::{Cell, RefCell},
    collections::{HashSet, VecDeque},
    io,
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub struct Size(pub u16, pub u16);

impl Size {
    pub fn check(self) -> io::Result<Self> {
        if (2..=400).contains(&self.0) && (1..=200).contains(&self.1) {
            Ok(self)
        } else {
            Err(io::Error::other("use 2–400 columns and 1–200 rows"))
        }
    }

    #[cfg(unix)]
    pub fn winsize(self) -> rustix_openpty::rustix::termios::Winsize {
        rustix_openpty::rustix::termios::Winsize {
            ws_row: self.1,
            ws_col: self.0,
            ws_xpixel: self.0 * CELL.0,
            ws_ypixel: self.1 * CELL.1,
        }
    }
}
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

#[derive(Clone)]
pub struct Replies {
    /// The window title, which agents use to show what they do.
    pub title: Rc<RefCell<String>>,
    pub queue: Rc<RefCell<VecDeque<u8>>>,
    pub size: Rc<Cell<Size>>,
    /// The colors of the window that controls the terminal, if it told them.
    pub colors: Rc<Cell<Option<Colors>>>,
}

impl EventListener for Replies {
    fn send_event(&self, event: Event) {
        let Size(num_cols, num_lines) = self.size.get();
        let data = match event {
            Event::PtyWrite(s) => s,
            Event::Title(title) => {
                self.title.replace(title);
                return;
            }
            Event::ResetTitle => return self.title.borrow_mut().clear(),
            Event::TextAreaSizeRequest(f) => f(WindowSize {
                num_cols,
                num_lines,
                cell_width: CELL.0,
                cell_height: CELL.1,
            }),
            Event::ColorRequest(i, f) => f(self.color(i)),
            _ => return,
        };
        self.push(data.as_bytes());
    }
}

impl Replies {
    /// Leave out a whole reply that does not fit. Printed data can ask for more
    /// than its program reads.
    pub fn push(&self, data: &[u8]) {
        let mut queue = self.queue.borrow_mut();
        if queue.len() + data.len() <= MAX_PENDING {
            queue.extend(data);
        }
    }

    /// Answer a question that programs can repeat without need. A full queue
    /// belongs to typed text and to the questions of VT.
    fn offer(&self, data: &[u8]) {
        if self.queue.borrow().len() + data.len() <= MAX_OFFERED {
            self.push(data)
        }
    }
}

pub const MAX_PENDING: usize = 256 * 1024;
const MAX_OFFERED: usize = 16 * 1024;
#[derive(Clone, Copy, Default)]
pub enum Engine {
    #[default]
    Alacritty,
    #[cfg(feature = "ghostty")]
    Ghostty,
}

impl Engine {
    pub fn open(self, size: Size) -> io::Result<(Box<dyn Screen>, Replies)> {
        let replies = Replies {
            size: Rc::new(Cell::new(size)),
            colors: Default::default(),
            title: Default::default(),
            queue: Default::default(),
        };
        let screen: Box<dyn Screen> = match self {
            Self::Alacritty => Box::new(Alacritty::new(size, replies.clone())),
            #[cfg(feature = "ghostty")]
            Self::Ghostty => Box::new(crate::ghostty::Ghostty::new(size, replies.clone())?),
        };
        Ok((screen, replies))
    }
}

#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct History {
    lines: Vec<(usize, String)>,
    // Logical line and UTF-8 start of each continuation row. Cell widths
    // belong to the emulator, not the font used in the search results.
    wraps: Vec<(usize, usize)>,
}

/// Text a program asked to copy with OSC 52. The desktop decides whether to
/// use it. Programs can never read a clipboard.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Copied {
    pub primary: bool,
    pub text: String,
}

/// What a program or shell reported, for `gladterm events`. A read can contain
/// several of them, so the latest state is not enough.
#[derive(Debug, PartialEq, Eq)]
pub enum Change {
    Started,
    Finished(Option<i32>),
    Directory(String),
    Notification(String),
    /// An OSC 99 notification for the window that controls the terminal.
    Notice(notices::Notice),
    /// The program took back the notification with this number.
    Withdrawn(u64),
    /// More than `CHANGES` came at once, and this many are missing.
    Dropped(u64),
}

/// A synchronized update can hold megabytes of marks and ends in one step.
const CHANGES: usize = 1024;

#[derive(Clone, Copy, Default)]
pub struct Reported {
    /// The status a program reported about itself.
    pub program: Option<State>,
    /// Whether a shell with OSC 133 runs a command.
    pub shell: Option<State>,
    pub notice: Option<(u64, State)>,
}

// One engine per PTY. Dispatch per read or viewport, never per cell.
pub trait Screen {
    /// Parse output for one turn and keep the rest. While `behind`, this only
    /// adds more, and a call without data takes the next turn.
    fn feed(&mut self, data: &[u8]);
    /// Whether output waits for another turn. Until then the screen can show
    /// the first part of an update.
    fn behind(&self) -> bool;
    #[cfg(test)]
    fn advance(&mut self, data: &[u8]) {
        self.feed(data);
        while self.behind() {
            self.feed(&[])
        }
    }
    fn activity(&self) -> Reported {
        Reported::default()
    }
    /// Text for the rules that recognize what an agent does.
    fn look(&self) -> Option<Look> {
        None
    }
    fn forget_title(&mut self) {}
    fn compact_if_idle(&mut self, _seq: u64) -> bool {
        false
    }
    fn sync_deadline(&self) -> Option<Instant>;
    /// End a synchronized update that is still open. Takes one turn like `feed`.
    fn flush(&mut self);
    fn resize(&mut self, size: Size) -> io::Result<()>;
    fn scroll(&mut self, delta: i32);
    fn clear_scrollback(&mut self) -> io::Result<()>;
    /// The latest copy request nobody has taken yet.
    fn take_copy(&mut self) -> Option<Copied> {
        None
    }
    /// Numbered rows and marked commands. Only the default backend has them.
    fn text(&mut self) -> Option<&mut Alacritty> {
        None
    }
    /// What happened since the last call.
    fn take_changes(&mut self) -> Vec<Change> {
        vec![]
    }
    /// Where programs report how to resume them.
    fn programs(&mut self) -> Option<&mut Programs> {
        None
    }
    fn offset(&self) -> usize;
    fn reports_focus(&self) -> bool;
    fn transcript(&self) -> io::Result<History> {
        Err(io::Error::other(
            "History search requires the Alacritty backend.",
        ))
    }
    fn frame(&mut self, seq: u64, exit: Option<String>) -> io::Result<Frame>;
    fn capture(&self, _seq: u64, _start: usize) -> io::Result<Frame> {
        Err(io::Error::other(
            "Scrollback screenshots require the Alacritty backend.",
        ))
    }
}

pub const HISTORY_LIMIT: usize = 4000;
/// How long one terminal can parse before the others get their turn. Ordinary
/// reads take far less.
pub const TURN: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 10 });
const RESUME_ROWS: usize = 32;

/// vte keeps a whole OSC in memory. Without this limit, one that never ends
/// takes all the memory of the service that owns every session.
#[derive(Default)]
struct OscLimit {
    /// Bytes fed to an OSC that is still open.
    open: Option<usize>,
    /// ESC was the last byte to change the parser state.
    escape: bool,
}

impl OscLimit {
    const BYTES: usize = 64 * 1024;

    /// Returns what the parser should read. Only the rest of an oversized OSC is
    /// dropped. Its terminator and everything after it still get through.
    fn apply<'a>(&mut self, mut data: &'a [u8]) -> &'a [u8] {
        let ends = |b: &u8| matches!(b, 0x07 | 0x18 | 0x1a | 0x1b);
        if let Some(fed) = self.open {
            let end = data.iter().position(ends);
            if fed > Self::BYTES {
                data = &data[end.unwrap_or(data.len())..];
            }
            if end.is_none() {
                self.open = Some(fed + data.len());
                return data;
            }
            self.open = None;
        }
        // The last ESC decides the state at the end of this read.
        let rest = match memchr::memrchr(0x1b, data) {
            Some(i) => &data[i + 1..],
            None if self.escape => data,
            None => return data,
        };
        // After ESC the parser runs other controls and waits for a final byte.
        let last = rest
            .iter()
            .position(|b| matches!(b, 0x18 | 0x1a | 0x20..=0x7e));
        self.escape = last.is_none();
        if let Some(i) = last
            && rest[i] == b']'
            && !rest[i + 1..].iter().any(ends)
        {
            self.open = Some(rest.len() - i - 1);
        }
        data
    }
}

pub struct Alacritty {
    vt: Term<Replies>,
    parser: Processor,
    osc: OscLimit,
    scanner: protocol::Scanner,
    /// Bytes of a synchronized update that has not ended.
    held: Vec<u8>,
    /// An update that has ended, of which `released` bytes are parsed.
    update: Vec<u8>,
    released: usize,
    /// Output that waits for another turn, behind `update`.
    later: Vec<u8>,
    turn: protocol::Turn,
    info: Terminal,
    copy: Option<Copied>,
    replies: Replies,
    reports: reports::Reports,
    notices: notices::Notices,
    programs: Programs,
    changes: Vec<Change>,
    graphics: graphics::Graphics,
    /// The latest OSC 9;4 as sent. `info` keeps only valid percentages.
    progress: String,
    /// How many keyboard modes the primary and the alternate screen keep.
    keyboards: [usize; 2],
    /// History size and top row of the primary screen when the alternate
    /// screen opened. A new width replaces that row.
    primary: (usize, Option<*const Glyph>),
    /// SGR mouse reports in pixels, mode 1016. alacritty_terminal lacks it.
    pixel_mouse: bool,
    /// Mode 2031, which alacritty_terminal lacks too.
    scheme: Option<scheme::Listener>,
    evicted: u64,
    /// Set by a shell of GladTerm. Then only marks with this key count.
    mark_key: Option<Box<str>>,
    marks: output::Marks,
    sampled_seq: u64,
    compacted_lines: usize,
    history_reserve: usize,
}

impl Alacritty {
    fn new(size: Size, replies: Replies) -> Self {
        let config = Config {
            scrolling_history: HISTORY_LIMIT,
            default_cursor_style: CursorStyle {
                shape: CursorShape::HollowBlock,
                blinking: false,
            },
            osc52: Osc52::Disabled,
            kitty_keyboard: true,
            ..Default::default()
        };
        Self {
            vt: Term::new(config, &size, replies.clone()),
            replies,
            scanner: Default::default(),
            held: Default::default(),
            update: Default::default(),
            released: 0,
            later: Default::default(),
            turn: Default::default(),
            info: Default::default(),
            copy: None,
            reports: Default::default(),
            notices: Default::default(),
            programs: Default::default(),
            changes: vec![],
            graphics: Default::default(),
            progress: String::new(),
            keyboards: Default::default(),
            primary: Default::default(),
            pixel_mouse: false,
            scheme: None,
            evicted: 0,
            mark_key: None,
            marks: Default::default(),
            parser: Processor::new(),
            osc: OscLimit::default(),
            sampled_seq: 0,
            compacted_lines: size.1.into(),
            history_reserve: 0,
        }
    }

    fn color(&self, c: Color) -> FrameColor {
        let i = match c {
            Color::Spec(rgb) => return rgb.into(),
            Color::Named(n) => n as usize,
            Color::Indexed(i) => i as usize,
        };
        if let Some(rgb) = self.vt.colors()[i] {
            return rgb.into();
        }
        let mut color = FrameColor::from(palette(i));
        color.1 = match i {
            0..=15 => Some(i as u8),
            256 => Some(16),
            257 => Some(17),
            _ => None,
        };
        color
    }
}

fn is_flag_half(ch: char) -> bool {
    ('\u{1f1e6}'..='\u{1f1ff}').contains(&ch)
}

// Render and search must handle concealed text and wide-cell spacers identically.
fn glyph(row: &Row<Glyph>, x: usize, cols: usize) -> Option<(char, &[char], usize)> {
    let c = &row[Column(x)];
    let f = c.flags;
    // EL can erase exactly one half of a wide glyph. Preserve the
    // vacated cell: dropping it shifts every later ASCII run.
    if (x + 1 == cols && f.contains(F::LEADING_WIDE_CHAR_SPACER | F::WRAPLINE))
        || (f.contains(F::WIDE_CHAR_SPACER)
            && x > 0
            && row[Column(x - 1)].flags.contains(F::WIDE_CHAR))
    {
        return None;
    }
    let wide = f.contains(F::WIDE_CHAR)
        && x + 1 < cols
        && row[Column(x + 1)].flags.contains(F::WIDE_CHAR_SPACER);
    let blank = f.contains(F::HIDDEN)
        || c.c.is_control()
        || graphics::cells::is_picture(c.c)
        || (!wide
            && f.intersects(F::WIDE_CHAR | F::WIDE_CHAR_SPACER | F::LEADING_WIDE_CHAR_SPACER));

    let (ch, marks) = if blank {
        (' ', &[][..])
    } else {
        (c.c, c.zerowidth().unwrap_or_default())
    };
    Some((ch, marks, if wide { 2 } else { 1 }))
}

fn push_row(text: &mut String, row: &Row<Glyph>, cols: usize) {
    for x in 0..cols {
        if let Some((ch, marks, _)) = glyph(row, x, cols) {
            text.push(ch);
            text.extend(marks);
        }
    }
}

// Alacritty grows an empty ring by 1,000 rows on the first scroll. Shrink
// a blank grid to leave room for a shorter history, then move whole rows.
// Never resize or scroll the live terminal or its alternate screen.
fn reserve_history(grid: &mut Grid<Glyph>, capacity: usize) {
    let rows = grid.screen_lines();
    let mut next = Grid::new(rows + capacity, grid.columns(), HISTORY_LIMIT);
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

impl Screen for Alacritty {
    fn take_changes(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.changes)
    }

    fn programs(&mut self) -> Option<&mut Programs> {
        Some(&mut self.programs)
    }

    fn text(&mut self) -> Option<&mut Alacritty> {
        Some(self)
    }

    fn compact_if_idle(&mut self, seq: u64) -> bool {
        // Two matching samples mean a whole interval without changes.
        if std::mem::replace(&mut self.sampled_seq, seq) != seq {
            return false;
        }
        let freed = self.sweep_idle(seq);
        self.compact() || freed
    }

    fn reports_focus(&self) -> bool {
        self.vt.mode().contains(M::FOCUS_IN_OUT)
    }

    fn transcript(&self) -> io::Result<History> {
        // Snapshot only on demand. A line carries its distance above the live
        // viewport, so a client can navigate without altering any PTY input.
        let grid = self.vt.grid();
        let cols = grid.columns();
        let mut lines = Vec::new();
        let mut wraps = Vec::new();
        let mut text = String::new();
        let mut start = grid.history_size();
        let mut bytes = 0;
        for y in -(grid.history_size() as i32)..grid.screen_lines() as i32 {
            let row = &grid[Line(y)];
            push_row(&mut text, row, cols);
            if bytes + text.len() > 4 * 1024 * 1024 {
                return Err(io::Error::other(
                    "History exceeds 4 MiB. Clear scrollback before searching.",
                ));
            }
            if !row[Column(cols - 1)].flags.contains(F::WRAPLINE)
                || y + 1 == grid.screen_lines() as i32
            {
                text.truncate(text.trim_end_matches(' ').len());
                bytes += text.len();
                lines.push((start, std::mem::take(&mut text)));
                start = (-y - 1).max(0) as usize;
            } else {
                wraps.push((lines.len(), text.len()));
            }
        }
        Ok(History { lines, wraps })
    }

    fn resize(&mut self, size: Size) -> io::Result<()> {
        let history = self.vt.grid().history_size();
        let cols = self.vt.grid().columns();
        let reflow = cols != size.columns();
        if size.columns() < cols {
            self.crop(size.columns());
        }
        let top = (!reflow).then(|| self.row(0));
        if reflow {
            // Column reflow replaces the ring.
            self.history_reserve = 0;
        }
        let rows = reflow.then(|| self.before_reflow());
        self.vt.resize(size);
        if !self.vt.mode().contains(M::ALT_SCREEN) {
            self.follow(history, top)
        } else if reflow {
            self.primary.1 = None
        }
        if let Some(rows) = rows {
            self.after_reflow(rows)
        }
        Ok(())
    }
    fn scroll(&mut self, delta: i32) {
        self.vt.scroll_display(if delta == i32::MIN {
            Scroll::Bottom
        } else {
            Scroll::Delta(delta)
        });
    }
    fn take_copy(&mut self) -> Option<Copied> {
        self.copy.take()
    }

    fn clear_scrollback(&mut self) -> io::Result<()> {
        if self.vt.grid().history_size() > 0 {
            self.keep_numbers(|s| s.vt.clear_screen(ClearMode::Saved));
            self.info.prompts.retain(|y| *y >= 0);
            self.graphics.clear(false, true);
            self.sweep();
            let grid = self.vt.grid_mut();
            grid.truncate();
            self.compacted_lines = grid.total_lines();
            self.history_reserve = 0;
        }
        Ok(())
    }
    fn offset(&self) -> usize {
        self.vt.grid().display_offset()
    }
    fn behind(&self) -> bool {
        !self.update.is_empty() || !self.later.is_empty()
    }
    fn feed(&mut self, data: &[u8]) {
        if self.behind() {
            if !data.is_empty() {
                return self.later.extend_from_slice(data);
            }
            let later = std::mem::take(&mut self.later);
            return self.parse(&later);
        }
        self.graphics.begin();
        // This is only an allocation hint. Wraps, cursor motion and partial
        // escape sequences still go through the terminal's own scroll logic.
        if self.history_reserve < 1000 && !self.vt.mode().contains(M::ALT_SCREEN) {
            let grid = self.vt.grid();
            let history = grid.history_size();
            if history > self.history_reserve {
                // A wrap or resize already grew the ring.
                self.history_reserve = HISTORY_LIMIT;
            } else {
                let left = self.history_reserve - history + grid.screen_lines()
                    - grid.cursor.point.line.0 as usize;
                if data.len() >= left
                    && let count = memchr::memchr_iter(b'\n', data).count()
                    && count >= left
                {
                    let needed = self.history_reserve + count - left + 1;
                    self.history_reserve = match needed {
                        ..=64 => 64,
                        65..=256 => 256,
                        _ => 1000,
                    };
                    reserve_history(self.vt.grid_mut(), self.history_reserve);
                }
            }
        }
        self.parse(data);
    }
    fn activity(&self) -> Reported {
        Reported {
            program: self.info.report.as_ref().map(|r| r.state),
            shell: self.info.phase.map(|phase| {
                if phase == 'C' {
                    State::Working
                } else {
                    State::Ready
                }
            }),
            notice: self.reports.notice,
        }
    }

    fn look(&self) -> Option<Look> {
        // The live screen, even while the view shows earlier output.
        let grid = self.vt.grid();
        let mut text = String::new();
        for y in 0..grid.screen_lines() as i32 {
            push_row(&mut text, &grid[Line(y)], grid.columns());
            text.truncate(text.trim_end_matches(' ').len());
            text.push('\n');
        }
        text.truncate(text.trim_end_matches('\n').len());
        Some(Look {
            seq: 0,
            text,
            title: self.replies.title.borrow().clone(),
            progress: self.progress.clone(),
        })
    }

    fn forget_title(&mut self) {
        self.replies.title.borrow_mut().clear();
        self.progress.clear();
    }

    fn sync_deadline(&self) -> Option<Instant> {
        self.parser.sync_timeout().sync_timeout()
    }

    fn flush(&mut self) {
        if !self.behind() {
            self.graphics.begin();
            self.end_update();
            self.parse(&[])
        }
    }

    fn frame(&mut self, seq: u64, exit: Option<String>) -> io::Result<Frame> {
        let grid = self.vt.grid();
        self.render_rows(
            seq,
            exit,
            -(grid.display_offset() as i32),
            grid.screen_lines(),
        )
    }

    fn capture(&self, seq: u64, start: usize) -> io::Result<Frame> {
        let grid = self.vt.grid();
        if start >= grid.total_lines() {
            return Err(io::Error::other(
                "Screenshot row outside the retained history.",
            ));
        }
        // Keep individual requests small enough to yield to other PTYs.
        let top = start as i32 - grid.history_size() as i32;
        self.render_rows(seq, None, top, (grid.total_lines() - start).min(128))
    }
}

impl Alacritty {
    /// Return rows that an idle grid does not need.
    fn compact(&mut self) -> bool {
        let alt = self.vt.mode().contains(M::ALT_SCREEN);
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

    /// Remember which program sent a notification.
    pub fn notice_from(&mut self, number: u64, group: Option<u32>) {
        self.notices.sent_by(number, group)
    }

    /// What to tell the program after the user opened or removed one.
    pub fn answer_notice(&mut self, number: u64, opened: bool) -> Option<(Option<u32>, String)> {
        self.notices.answer(number, opened)
    }

    /// No window shows the notification. Mark the session like OSC 9 does.
    pub fn alert(&mut self) {
        self.reports.notify(State::Unknown)
    }

    fn render_rows(
        &self,
        seq: u64,
        exit: Option<String>,
        top: i32,
        rows: usize,
    ) -> io::Result<Frame> {
        let grid = self.vt.grid();
        let m = self.vt.mode();
        let mut modes: Vec<_> = [
            (M::APP_CURSOR, "app_cursor"),
            (M::ALT_SCREEN, "alt"),
            (M::BRACKETED_PASTE, "bracketed"),
            (M::MOUSE_REPORT_CLICK, "mouse_click"),
            (M::MOUSE_DRAG, "mouse_drag"),
            (M::MOUSE_MOTION, "mouse_motion"),
            (M::SGR_MOUSE, "sgr_mouse"),
            (M::UTF8_MOUSE, "utf8_mouse"),
            (M::FOCUS_IN_OUT, "focus"),
            (M::ALTERNATE_SCROLL, "alternate_scroll"),
        ]
        .into_iter()
        .filter_map(|(flag, name)| m.contains(flag).then_some(name))
        .collect();
        if self.pixel_mouse {
            modes.push("sgr_pixels");
        }
        let style = self.vt.cursor_style();
        if style.blinking {
            modes.push("cursor_blink");
        }
        match style.shape {
            CursorShape::Beam => modes.push("cursor_beam"),
            CursorShape::Underline => modes.push("cursor_underline"),
            CursorShape::Block => modes.push("cursor_block"),
            CursorShape::HollowBlock | CursorShape::Hidden => {}
        }
        let p = grid.cursor.point;
        let offset = (-top).max(0) as usize;
        let cols = grid.columns();
        let cursor = (m.contains(M::SHOW_CURSOR) && offset == 0).then_some((p.column.0, p.line.0));
        let mut wraps = vec![];
        let mut lines = Vec::with_capacity(rows);
        let mut terminal = self.info.clone();
        terminal.keyboard = self.keyboard();
        terminal.resumable = self.programs.reported();
        if m.contains(M::ALT_SCREEN) {
            terminal.prompts.clear();
        }
        for y in &mut terminal.prompts {
            *y -= top
        }
        let mut tiles = graphics::cells::Tiles::default();
        let plain = Glyph::default();
        let fg = self.color(plain.fg);
        let bg = self.color(plain.bg);
        // Check a long address once, not for every cell of its text.
        let (mut seen, mut refused) = (None, false);
        for y in 0..rows {
            let row = &grid[Line(top + y as i32)];
            if row[..].iter().all(|c| {
                c.flags.is_empty()
                    && c.extra.is_none()
                    && c.fg == plain.fg
                    && c.bg == plain.bg
                    && (' '..='~').contains(&c.c)
            }) {
                let end = if bg.1 == Some(17) {
                    row[..]
                        .iter()
                        .rposition(|c| c.c != ' ')
                        .map_or(0, |i| i + 1)
                } else {
                    cols
                };
                if end == 0 {
                    lines.push(Vec::new());
                } else {
                    let text = row[..].iter().take(end).map(|c| c.c).collect();
                    lines.push(vec![(0, text, fg, bg, 0, end)]);
                }
                continue;
            }
            if row[Column(cols - 1)].flags.contains(F::WRAPLINE) {
                wraps.push(y);
            }
            let mut line: Vec<Run> = vec![];
            let mut previous = None;
            for x in 0..cols {
                let c = &row[Column(x)];
                let f = c.flags;
                let Some((ch, marks, width)) = glyph(row, x, cols) else {
                    continue;
                };
                if !f.contains(F::HIDDEN)
                    && let Some(h) = c.hyperlink()
                {
                    let uri = h.uri();
                    let same = seen.as_ref() == Some(&h);
                    refused &= same;
                    let web = uri.starts_with("https://") || uri.starts_with("http://");
                    if let Some(last) = terminal.links.last_mut()
                        && last.row == y
                        && last.end == x
                        && (same || last.uri == uri)
                    {
                        last.end += width;
                    } else if web && uri.len() <= 4096 && terminal.links.len() < 256 && !refused {
                        refused = !reports::clean(uri);
                        if !refused {
                            terminal.links.push(Link {
                                row: y,
                                start: x,
                                end: x + width,
                                uri: uri.to_owned(),
                            });
                        }
                    }
                    seen = Some(h);
                }
                // The color of a picture cell is a number, not a color.
                let ink = if graphics::cells::is_picture(c.c) {
                    tiles.add(c, x, y);
                    plain.fg
                } else {
                    c.fg
                };
                let (fg, bg) = if f.contains(F::INVERSE) {
                    (c.bg, ink)
                } else {
                    (ink, c.bg)
                };
                let decoration = match f & F::ALL_UNDERLINES {
                    F::UNDERLINE => underline::SINGLE,
                    F::DOUBLE_UNDERLINE => underline::DOUBLE,
                    F::UNDERCURL => underline::CURLY,
                    F::DOTTED_UNDERLINE => underline::DOTTED,
                    F::DASHED_UNDERLINE => underline::DASHED,
                    _ => 0,
                };
                let style = u8::from(f.contains(F::BOLD))
                    + 2 * u8::from(f.contains(F::ITALIC))
                    + decoration
                    + 8 * u8::from(f.contains(F::STRIKEOUT))
                    + 16 * u8::from(f.contains(F::DIM));
                let key = (fg, bg, style);
                let simple = ch.is_ascii() && width == 1 && marks.is_empty();
                if is_flag_half(ch)
                    && let Some(last) = line.last_mut()
                    && last.0 + 1 == x
                    && last.5 == 1
                    && last.1.chars().all(is_flag_half)
                {
                    // Two regional indicators make one flag across two cells.
                    last.1.push(ch);
                    last.5 = 2;
                } else if simple && previous == Some(key) {
                    let last = line.last_mut().unwrap();
                    last.1.push(ch);
                    last.5 += 1;
                } else {
                    let mut text = ch.to_string();
                    text.extend(marks);
                    line.push((x, text, self.color(fg), self.color(bg), style, width));
                }
                previous = simple.then_some(key);
            }
            trim_line(&mut line, wraps.last() == Some(&y), Some(17));
            lines.push(line);
        }
        let alt = m.contains(M::ALT_SCREEN);
        let pictures = self.graphics.visible(alt, -top, rows, tiles, &mut terminal);
        Ok(Frame {
            terminal,
            pictures,
            seq,
            cols,
            rows,
            offset,
            history: grid.history_size(),
            evicted: self.evicted,
            cursor,
            modes,
            lines,
            wraps,
            exit,
        })
    }
}

pub fn trim_line(line: &mut Vec<Run>, wraps: bool, default_slot: Option<u8>) {
    if let Some((_, s, _, bg, 0, w)) = line.last_mut()
        && !wraps
        && bg.1 == default_slot
        && bg.0 == [0x10, 0x15, 0x1e]
        && s.is_ascii()
    {
        s.truncate(s.trim_end_matches(' ').len());
        *w = s.len();
        if s.is_empty() {
            line.pop();
        }
    }
}

// Keep the canonical RGB for every consumer. Only theme-aware renderers
// need the source slot (ANSI 0..15, default foreground 16, background 17).
// Explicit RGB and program overrides must keep their actual colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameColor(pub [u8; 3], pub Option<u8>);

impl From<Rgb> for FrameColor {
    fn from(c: Rgb) -> Self {
        Self([c.r, c.g, c.b], None)
    }
}

impl Serialize for FrameColor {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let [r, g, b] = self.0;
        serializer.collect_str(&format_args!("#{r:02x}{g:02x}{b:02x}"))
    }
}

pub type Run = (usize, String, FrameColor, FrameColor, u8, usize);
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Frame {
    pub terminal: Terminal,
    #[serde(skip)]
    pub pictures: Vec<(u64, Rc<String>)>,
    pub seq: u64,
    pub cols: usize,
    pub rows: usize,
    pub offset: usize,
    pub history: usize,
    /// Rows a full history has dropped since the session started. Rows
    /// removed by clearing the history do not count.
    pub evicted: u64,
    pub cursor: Option<(usize, i32)>,
    pub modes: Vec<&'static str>,
    #[serde(skip)]
    pub lines: Vec<Vec<Run>>,
    pub wraps: Vec<usize>,
    pub exit: Option<String>,
}

#[derive(Serialize)]
pub struct Inline<'a> {
    pub events: &'a str,
    pub reader: &'a str,
    pub directory: &'a str,
}

impl Frame {
    // Limit what one slow subscriber can retain. Larger views still work:
    // they receive a complete refresh on the next change.
    pub fn cacheable(&self) -> bool {
        self.lines.iter().map(Vec::len).sum::<usize>() <= 4096
            && self
                .lines
                .iter()
                .flatten()
                .map(|run| run.1.capacity())
                .sum::<usize>()
                <= 256 * 1024
    }

    // Predict the source row for a scroll. Once history is full, the first
    // changed row can still tell us how far a burst of output moved the grid.
    // This is only a hint: encoding checks every candidate against the base.
    fn scroll_hint(&self, base: &Self, i: usize) -> isize {
        let shift = (self.history as isize - self.offset as isize)
            - (base.history as isize - base.offset as isize);
        if shift != 0 {
            return shift;
        }
        if !self.lines[i].is_empty()
            && let Some(n) = base.lines[i + 1..]
                .iter()
                .position(|row| row == &self.lines[i])
        {
            return (n + 1) as isize;
        }
        if !base.lines[i].is_empty()
            && let Some(n) = self.lines[i + 1..]
                .iter()
                .position(|row| row == &base.lines[i])
        {
            return -((n + 1) as isize);
        }
        0
    }

    // Metadata is absolute. null reuses the same row, a number references a
    // different row of the previous frame, and [] erases one.
    pub fn encode(
        &self,
        base: Option<&Self>,
        row_refs: bool,
        palette: bool,
        graphics: bool,
        inline: Option<Inline<'_>>,
    ) -> serde_json::Result<Vec<u8>> {
        struct WireRow<'a>(&'a [Run], bool);
        #[derive(Serialize)]
        #[serde(untagged)]
        enum Delta<'a> {
            Previous(usize),
            Updated(WireRow<'a>),
        }
        impl Serialize for WireRow<'_> {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                if !self.1 {
                    return self.0.serialize(serializer);
                }
                serializer.collect_seq(self.0.iter().map(|(x, text, fg, bg, flags, width)| {
                    (x, text, fg, bg, flags, width, [fg.1, bg.1])
                }))
            }
        }

        #[derive(Serialize)]
        struct Snapshot<'a> {
            #[serde(flatten)]
            frame: &'a Frame,
            #[serde(skip_serializing_if = "Option::is_none")]
            inline: Option<Inline<'a>>,
            lines: Vec<Option<Delta<'a>>>,
            #[serde(skip_serializing_if = "Vec::is_empty")]
            pictures: Vec<(u64, &'a str)>,
        }
        let base = base.filter(|f| f.cols == self.cols && f.rows == self.rows);
        // The data for a key never changes.
        let known: HashSet<u64> = base
            .iter()
            .flat_map(|prev| prev.pictures.iter().map(|(key, _)| *key))
            .collect();
        let mut shift = (!row_refs).then_some(0);
        let lines = self
            .lines
            .iter()
            .enumerate()
            .map(|(i, row)| {
                if let Some(base) = base {
                    if &base.lines[i] == row {
                        return None;
                    }
                    let delta = *shift.get_or_insert_with(|| self.scroll_hint(base, i));
                    if delta != 0
                        && !row.is_empty()
                        && let Some(source) = i.checked_add_signed(delta)
                        && base.lines.get(source) == Some(row)
                    {
                        return Some(Delta::Previous(source));
                    }
                }
                Some(Delta::Updated(WireRow(row, palette)))
            })
            .collect();
        serde_json::to_vec(&Snapshot {
            frame: self,
            pictures: self
                .pictures
                .iter()
                .filter(|(key, _)| graphics && !known.contains(key))
                .map(|(key, v)| (*key, v.as_str()))
                .collect(),
            lines,
            inline,
        })
    }
}

pub fn palette(i: usize) -> Rgb {
    let val = match i {
        0..=15 => [
            0x1e2634, 0xf77d87, 0x68d5a5, 0xf2c57c, 0x82aaff, 0xca9bf8, 0x68d4de, 0xd9e2ef,
            0x7d8ba1, 0xff929f, 0x99e2b4, 0xffdb9c, 0x99befd, 0xe2befd, 0x90eeed, 0xffffff,
        ][i],
        16..=231 => {
            let n = i - 16;
            let v = |index: usize| [0, 95, 135, 175, 215, 255][index % 6];
            return Rgb {
                r: v(n / 36),
                g: v(n / 6),
                b: v(n),
            };
        }
        232..=255 => (8 + (i - 232) * 10) * 0x10101,
        257 => 0x10151e,
        _ => 0xd9e2ef,
    };
    Rgb {
        r: (val >> 16) as u8,
        g: (val >> 8) as u8,
        b: val as u8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENGINES: &[Engine] = &[
        Engine::Alacritty,
        #[cfg(feature = "ghostty")]
        Engine::Ghostty,
    ];

    #[test]
    fn clear_scrollback_keeps_the_live_grid_and_unfinished_escape_sequence() {
        for &engine in ENGINES {
            let (mut screen, replies) = engine.open(Size(12, 3)).unwrap();
            screen.advance("old\r\n中\r\nnext\r\nlast".as_bytes());
            let mut live = screen.frame(1, None).unwrap();
            assert_eq!(live.history, 1);
            screen.advance(b"\x1b[?1049hTUI");
            screen.clear_scrollback().unwrap();
            screen.advance(b"\x1b[?1049l");
            assert_eq!(screen.frame(1, None).unwrap(), live);
            screen.scroll(1);
            assert_eq!(screen.offset(), 1);
            screen.advance(b"\x1b[3");
            screen.clear_scrollback().unwrap();
            live.history = 0;
            assert_eq!(screen.frame(1, None).unwrap(), live);
            screen.advance(b"1mX");
            assert_eq!(screen.frame(1, None).unwrap().cursor, Some((5, 2)));
            screen.advance(b"\r\n");
            assert_eq!(screen.frame(1, None).unwrap().history, 1);
            assert!(replies.queue.borrow().is_empty());
        }
    }

    #[test]
    fn an_endless_osc_is_bounded_and_later_output_survives() {
        const READ: usize = 16 * 1024;
        for end in ["\x07", "\x1b\\", "\x18"] {
            let mut limit = OscLimit::default();
            assert_eq!(limit.apply(b"a\x1b"), b"a\x1b");
            let mut fed = limit.apply(b"]0;").len();
            for _ in 0..64 {
                fed += limit.apply(&[b'x'; READ]).len();
            }
            assert!(fed <= OscLimit::BYTES + READ + 3);
            let tail = format!("xx{end}visible");
            assert_eq!(limit.apply(tail.as_bytes()), &tail.as_bytes()[2..]);
            // Plain text never counts as part of a finished OSC.
            for _ in 0..8 {
                assert_eq!(limit.apply(&[b'y'; READ]).len(), READ);
            }
        }

        // Splitting the input anywhere must not change what the parser reads.
        let input = b"a\x1b]0;title\x07b\x1b]8;;http://x\x1b\\c\x1b[1m\x1b\r]2;t\x1b[0md";
        for at in 0..input.len() {
            let mut limit = OscLimit::default();
            let (a, b) = input.split_at(at);
            assert_eq!([limit.apply(a), limit.apply(b)].concat(), input);
            assert!(limit.open.is_none() && !limit.escape);
        }

        let mut screen = Engine::Alacritty.open(Size(12, 2)).unwrap().0;
        screen.advance(b"\x1b]0;");
        for _ in 0..8 {
            screen.advance(&[b'x'; READ]);
        }
        screen.advance(b"\x1b\\done");
        let frame = screen.frame(1, None).unwrap();
        assert_eq!(frame.lines[0][0].1, "done");
    }

    #[test]
    fn short_history_grows_without_losing_scrolled_text_or_saved_cursor() {
        let open = || Engine::Alacritty.open(Size(10, 3)).unwrap().0;
        let (mut lines, mut batch) = (open(), open());
        for screen in [&mut lines, &mut batch] {
            screen.advance(b"abc\x1b7\r\nnext\r\nlast");
        }
        for i in [3, 60, 12, 190, 800] {
            let data = "中e\u{301}\x1b[1;32mtext\x1b[0m\r\n".repeat(i);
            batch.advance(data.as_bytes());
            for byte in data.as_bytes() {
                lines.advance(&[*byte]);
            }
            lines.scroll(2);
            batch.scroll(2);
            assert_eq!(lines.frame(1, None).unwrap(), batch.frame(1, None).unwrap());
            assert_eq!(lines.transcript().unwrap(), batch.transcript().unwrap());
        }
        for screen in [&mut lines, &mut batch] {
            screen.scroll(i32::MIN);
            screen.advance(b"\x1b8!");
            assert_eq!(screen.frame(1, None).unwrap().cursor, Some((4, 0)));
        }
    }

    #[test]
    fn idle_compaction_preserves_scrollback_reflow_and_pending_input() {
        let open = || Engine::Alacritty.open(Size(8, 3)).unwrap().0;
        let (mut original, mut compact) = (open(), open());
        for screen in [&mut original, &mut compact] {
            screen.advance("中e\u{301}1234567\r\nnext\r\nlast\r\n\x1b[3".as_bytes());
            screen.scroll(2);
        }
        assert_eq!(compact.offset(), 2);
        assert!(!compact.compact_if_idle(1));
        assert!(!compact.compact_if_idle(2));
        assert!(compact.compact_if_idle(2));
        assert!(!compact.compact_if_idle(2));
        let mut compare = |step: fn(&mut dyn Screen)| {
            step(&mut *original);
            step(&mut *compact);
            assert_eq!(
                compact.frame(1, None).unwrap(),
                original.frame(1, None).unwrap()
            );
            assert_eq!(
                compact.transcript().unwrap(),
                original.transcript().unwrap()
            );
        };
        compare(|_| {});
        compare(|s| s.advance(b"1mred\r\n"));
        compare(|s| s.resize(Size(6, 4)).unwrap());
        compare(|s| s.scroll(i32::MIN));
    }

    #[test]
    fn resumed_output_keeps_saved_cursor_and_deferred_wrap() {
        for rows in [1, 4] {
            let open = || Engine::Alacritty.open(Size(8, rows)).unwrap().0;
            let (mut original, mut compact) = (open(), open());
            for screen in [&mut original, &mut compact] {
                for i in 1..2 * rows {
                    screen.advance(format!("line {i}\r\n").as_bytes());
                }
                // Save a styled cursor, then stop on the right margin with wrap pending.
                screen.advance(b"\x1b[32mab\x1b7\x1b[0m123456");
                screen.scroll(i32::MAX);
            }
            assert_eq!(compact.offset(), usize::from(rows));
            assert!(!compact.compact_if_idle(1));
            assert!(compact.compact_if_idle(1));
            for data in [
                b"X".as_slice(),
                b"\x1b8R",
                b"\x1b[?1049hTUI\x1b[?1049l",
                &b"\r\nmore".repeat(RESUME_ROWS + 1),
            ] {
                for screen in [&mut original, &mut compact] {
                    screen.advance(data);
                    screen.scroll(i32::MIN);
                }
                assert_eq!(
                    compact.frame(1, None).unwrap(),
                    original.frame(1, None).unwrap()
                );
                assert_eq!(
                    compact.transcript().unwrap(),
                    original.transcript().unwrap()
                );
            }
        }
    }

    #[test]
    fn idle_compaction_skips_alternate_and_nearly_full_grids() {
        let (mut screen, _) = Engine::Alacritty.open(Size(10, 2)).unwrap();
        screen.advance(b"top\r\nnext\r\nlast\x1b[?1049h");
        assert!(!screen.compact_if_idle(1));
        assert!(!screen.compact_if_idle(1));
        screen.advance(b"\x1b[?1049l");
        assert!(!screen.compact_if_idle(2));
        assert!(screen.compact_if_idle(2));
        screen.advance(&vec![b'\n'; HISTORY_LIMIT - 2]);
        assert!(!screen.compact_if_idle(3));
        assert!(!screen.compact_if_idle(3));
        screen.advance(b"\n");
        assert!(!screen.compact_if_idle(4));
        assert!(screen.compact_if_idle(4));
        screen.scroll(i32::MAX);
        assert_eq!(screen.offset(), HISTORY_LIMIT);
    }

    #[test]
    fn scroll_reuses_exact_rows_until_resize_and_never_reuses_edits() {
        let (mut screen, _) = Engine::Alacritty.open(Size(20, 4)).unwrap();
        screen.advance("one\r\n\x1b[31m二\x1b[m\r\nthree\r\nfour".as_bytes());
        let first = screen.frame(1, None).unwrap();
        screen.advance(b"\r\nfive\x1b[2;1H!");
        let second = screen.frame(2, None).unwrap();
        let rows = |frame: &Frame, base: &Frame, refs| {
            let bytes = frame.encode(Some(base), refs, true, false, None).unwrap();
            let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            value["lines"].take()
        };
        let moved = rows(&second, &first, true);
        assert_eq!(moved[0], 1);
        assert_eq!(moved[1][0][1], "!hree");
        assert_eq!(moved[2], 3);
        assert_eq!(moved[3][0][1], "five");
        assert_eq!(rows(&second, &first, false)[0][0][1], "二");
        screen.scroll(1);
        let third = screen.frame(3, None).unwrap();
        assert_eq!(rows(&third, &second, true)[1], 0);
        screen.resize(Size(12, 4)).unwrap();
        let resized = screen.frame(4, None).unwrap();
        assert!(
            rows(&resized, &third, true)
                .as_array()
                .unwrap()
                .iter()
                .all(serde_json::Value::is_array)
        );
    }

    #[test]
    fn scrolling_with_saturated_history_still_reuses_visible_rows() {
        let (mut screen, _) = Engine::Alacritty.open(Size(24, 4)).unwrap();
        screen.advance(&vec![b'\n'; HISTORY_LIMIT + 4]);
        screen.advance(b"one\r\ntwo\r\nthree\r\nfour");
        let first = screen.frame(1, None).unwrap();
        screen.advance(b"\r\nfive\r\nsix");
        let next = screen.frame(2, None).unwrap();
        assert_eq!(next.history, first.history);
        let bytes = next.encode(Some(&first), true, false, false, None).unwrap();
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(value["lines"][0], 2);
        assert_eq!(value["lines"][1], 3);
        assert_eq!(value["lines"][2][0][1], "five");
    }

    #[test]
    fn only_theme_clients_get_colour_sources_and_only_for_recolourable_slots() {
        let (mut screen, _) = Engine::Alacritty.open(Size(20, 2)).unwrap();
        screen.advance(b"X\x1b[31mA\x1b[38;2;247;125;135mB\x1b[0;7mC\x1b[0;48;2;16;21;30m  ");
        let f = screen.frame(1, None).unwrap();
        let encode = |palette| {
            serde_json::from_slice::<serde_json::Value>(
                &f.encode(None, false, palette, false, None).unwrap(),
            )
            .unwrap()
        };
        let plain = encode(false);
        assert_eq!(plain["lines"][0][0].as_array().unwrap().len(), 6);
        let themed = encode(true);
        let line = &themed["lines"][0];
        assert_eq!(line[0][6], serde_json::json!([16, 17]));
        assert_eq!(line[1][2], line[2][2]);
        assert_eq!(line[1][6], serde_json::json!([1, 17]));
        assert_eq!(line[2][6], serde_json::json!([null, 17]));
        assert_eq!(line[3][6], serde_json::json!([17, 16]));
        assert_eq!(line[4][1], "  ");
        assert_eq!(line[4][6], serde_json::json!([16, null]));
        screen.advance(b"\x1b]4;1;#f77d87\x07");
        let f = screen.frame(2, None).unwrap();
        assert_eq!(f.lines[0][1].2.1, None);
    }

    #[test]
    fn dim_placeholder_and_user_input_stay_distinct() {
        let (mut screen, _) = Engine::Alacritty.open(Size(20, 2)).unwrap();
        screen.advance(b"\x1b[2mHint\x1b[22mHint");
        let f = screen.frame(1, None).unwrap();
        let runs = &f.lines[0];
        assert_eq!(runs[0].1, runs[1].1);
        assert_eq!(runs[0].4, 16);
        assert_eq!(runs[1].4, 0);
    }

    #[test]
    fn deleted_column_moves_a_wrap_spacer_into_the_middle() {
        for &engine in ENGINES {
            let (mut screen, _) = engine.open(Size(6, 4)).unwrap();
            screen.advance("abcde中\x1b[1;1H\x1b[P\x1b[1;6HX".as_bytes());
            let frame = screen.frame(1, None).unwrap();
            assert_eq!(frame.lines[0][0].1, "bcde X");
            assert_eq!(frame.cursor, Some((5, 0)));
        }
    }

    #[test]
    fn erasing_half_a_wide_glyph_keeps_later_columns_in_place() {
        for &engine in ENGINES {
            for (control, expected) in [("4G\x1b[0K", "AB X"), ("3G\x1b[1K", "  X DE")] {
                let (mut screen, _) = engine.open(Size(8, 4)).unwrap();
                screen.advance(format!("AB橋DE\x1b[{control}X").as_bytes());
                let frame = screen.frame(1, None).unwrap();
                let mut visible = String::new();
                for run in &frame.lines[0] {
                    assert_eq!(visible.len(), run.0);
                    visible.push_str(&run.1);
                }
                assert_eq!(visible, expected);
            }
        }
    }

    #[test]
    fn cursor_and_display_are_independent_of_read_boundaries() {
        for &engine in ENGINES {
            let data = "中e\u{301}\x1b[34m!\x1b[0m\x1b[6n".as_bytes();
            for split in 0..=data.len() {
                let (mut screen, replies) = engine.open(Size(8, 2)).unwrap();
                screen.advance(&data[..split]);
                screen.advance(&data[split..]);
                let frame = screen.frame(1, None).unwrap();
                assert_eq!(frame.cursor, Some((4, 0)));
                assert_eq!(frame.lines[0][1].1, "e\u{301}");
                assert_eq!(
                    serde_json::to_value(frame.lines[0][2].2).unwrap(),
                    "#82aaff"
                );
                assert_eq!(replies.queue.borrow().as_slices().0, b"\x1b[1;5R");
            }
        }
    }
    #[test]
    fn a_character_cut_by_a_read_keeps_the_text_after_it() {
        let data = "п д é中\n".as_bytes();
        for split in 0..data.len() {
            let (mut screen, _) = Engine::Alacritty.open(Size(12, 2)).unwrap();
            screen.advance(&data[..split]);
            screen.advance(&data[split..]);
            let frame = screen.frame(1, None).unwrap();
            let text: String = frame.lines[0].iter().map(|run| &*run.1).collect();
            assert_eq!((text.as_str(), frame.cursor), ("п д é中", Some((7, 1))));
        }
    }

    #[test]
    fn scrolling_below_fixed_rows_keeps_an_earlier_view() {
        let (mut screen, _) = Engine::Alacritty.open(Size(8, 4)).unwrap();
        screen.advance(b"1\r\n2\r\n3\r\n4\r\n5\r\n6");
        screen.scroll(1);
        let view = screen.frame(1, None).unwrap().lines;
        screen.advance(b"\x1b[2;4r\x1b[4;1H");
        screen.advance(&b"\n".repeat(9000));
        assert_eq!(screen.offset(), 1);
        assert_eq!(screen.frame(1, None).unwrap().lines[0], view[0]);
        screen.advance(b"\x1b[r\x1b[4;1H\n");
        assert_eq!(screen.offset(), 2);
        assert_eq!(screen.frame(1, None).unwrap().lines[0], view[0]);
    }

    #[test]
    fn regional_indicators_pair_into_flags() {
        let (mut screen, _) = Engine::Alacritty.open(Size(12, 2)).unwrap();
        screen.advance("\u{1f1e8}\u{1f1f3}\u{1f1fa}\u{1f1f8}\u{1f1ef}|".as_bytes());
        let frame = screen.frame(1, None).unwrap();
        let runs: Vec<_> = frame.lines[0]
            .iter()
            .map(|run| (run.0, run.1.as_str(), run.5))
            .collect();
        assert_eq!(
            runs,
            [
                (0, "\u{1f1e8}\u{1f1f3}", 2),
                (2, "\u{1f1fa}\u{1f1f8}", 2),
                (4, "\u{1f1ef}", 1),
                (5, "|", 1),
            ]
        );
    }

    #[test]
    fn space_before_wrapped_wide_character_is_not_a_spacer() {
        for &engine in ENGINES {
            for first in ["hello", "hello "] {
                let (mut screen, _) = engine.open(Size(6, 2)).unwrap();
                screen.advance(format!("{first}中").as_bytes());
                let frame = screen.frame(1, None).unwrap();
                assert_eq!(frame.wraps, [0]);
                assert_eq!(frame.lines[0][0].1, first);
                assert_eq!(frame.lines[1][0].1, "中");
            }
        }
    }
    #[test]
    fn pixel_mouse_replaces_the_other_encodings_and_answers_queries() {
        let (mut screen, replies) = Engine::Alacritty.open(Size(20, 4)).unwrap();
        let mut read = |bytes: &[u8]| {
            screen.advance(bytes);
            let modes = screen.frame(1, None).unwrap().modes;
            let encodings = ["utf8_mouse", "sgr_mouse", "sgr_pixels"];
            encodings
                .into_iter()
                .filter(|m| modes.contains(m))
                .collect::<Vec<_>>()
        };
        assert_eq!(read(b"\x1b[?1003;1006;1016h"), ["sgr_pixels"]);
        assert_eq!(read(b"\x1b[?1016$p\x1b[?1006$p"), ["sgr_pixels"]);
        assert_eq!(read(b"\x1b[?1006l\x1b[?25l"), ["sgr_pixels"]);
        assert_eq!(read(b"\x1b[?1006h\x1b[?1016$p"), ["sgr_mouse"]);
        assert_eq!(read(b"\x1b[?1016l"), ["sgr_mouse"]);
        assert_eq!(read(b"\x1b[?1016h\x1b[?1005h"), ["utf8_mouse"]);
        assert_eq!(read(b"\x1b[?1016h\x1b[?1016l"), [""; 0]);
        assert_eq!(read(b"\x1b[?1016;1006h"), ["sgr_mouse"]);
        assert_eq!(read(b"\x1b[?1016h\x1bc"), [""; 0]);
        // Programs divide the size in pixels by the cells of the grid.
        read(b"\x1b[14t");
        assert_eq!(
            replies.queue.borrow_mut().make_contiguous(),
            b"\x1b[?1016;1$y\x1b[?1006;2$y\x1b[?1016;2$y\x1b[4;76;180t"
        );
    }

    #[test]
    fn terminal_mouse_encoding_and_cursor_blink_follow_private_modes_and_reset() {
        let (mut screen, _) = Engine::Alacritty.open(Size(20, 2)).unwrap();
        let mut read = |s: &[u8]| {
            screen.advance(s);
            screen.frame(1, None).unwrap().modes
        };
        let modes = read(b"\x1b[?1002h\x1b[?1005h\x1b[5 q");
        for mode in ["mouse_drag", "utf8_mouse", "cursor_beam", "cursor_blink"] {
            assert!(modes.contains(&mode));
        }
        let modes = read(b"\x1b[?1006h\x1b[?12l");
        assert!(modes.contains(&"sgr_mouse"));
        assert!(modes.contains(&"cursor_beam"));
        assert!(!modes.contains(&"utf8_mouse"));
        assert!(!modes.contains(&"cursor_blink"));
        assert!(read(b"\x1b[?12h").contains(&"cursor_blink"));
        let modes = read(b"\x1bc");
        assert!(!modes.contains(&"cursor_blink"));
        assert!(!modes.contains(&"sgr_mouse"));
    }

    #[test]
    fn sgr_underline_variants_split_runs_without_losing_other_styles() {
        let (mut screen, _) = Engine::Alacritty.open(Size(20, 2)).unwrap();
        screen.advance(b"\x1b[1;4mA\x1b[4:2mB\x1b[4:3mC\x1b[4:4mD\x1b[4:5mE\x1b[24mF\x1b[m");
        let frame = screen.frame(1, None).unwrap();
        let runs = frame.lines[0]
            .iter()
            .map(|r| (r.1.as_str(), r.4))
            .collect::<Vec<_>>();
        assert_eq!(
            runs,
            [
                ("A", 5),
                ("B", 37),
                ("C", 69),
                ("D", 101),
                ("E", 133),
                ("F", 1)
            ]
        );
    }

    #[test]
    fn cursor_shape_follows_the_program_and_resets_to_the_default() {
        let (mut screen, _) = Engine::Alacritty.open(Size(20, 2)).unwrap();
        let defaults = screen.frame(0, None).unwrap().modes;
        for (id, mode) in [
            (2, "cursor_block"),
            (3, "cursor_underline"),
            (6, "cursor_beam"),
        ] {
            screen.advance(format!("\x1b[{id} q").as_bytes());
            assert!(screen.frame(1, None).unwrap().modes.contains(&mode));
        }
        screen.advance(b"\x1b[0 q");
        assert_eq!(screen.frame(1, None).unwrap().modes, defaults);
    }

    #[test]
    fn disabled_focus_reporting_takes_effect_before_publishing_a_frame() {
        for &engine in ENGINES {
            let (mut screen, _) = engine.open(Size(10, 4)).unwrap();
            screen.advance(b"\x1b[?1004h");
            assert!(screen.reports_focus());
            screen.advance(b"\x1b[?1004l");
            assert!(!screen.reports_focus());
        }
    }

    #[test]
    fn history_joins_soft_wraps_and_never_moves_the_view_or_reveals_hidden_text() {
        let (mut s, _) = Engine::Alacritty.open(Size(6, 2)).unwrap();
        s.advance("abcde中e\u{301}f\r\n\x1b[8msecret\x1b[0m\r\nbottom".as_bytes());
        let before = s.frame(1, None).unwrap();
        let history = s.transcript().unwrap();
        assert_eq!(history.wraps, [(0, 5)]);
        assert_eq!(
            history.lines,
            [
                (2, "abcde中e\u{301}f".into()),
                (0, String::new()),
                (0, "bottom".into())
            ]
        );
        assert_eq!(before, s.frame(1, None).unwrap());
    }

    #[test]
    fn concealed_text_and_clipboard_queries_are_not_exported() {
        for &engine in ENGINES {
            let (mut screen, replies) = engine.open(Size(20, 2)).unwrap();
            screen.advance(b"\x1b[8msecret\x1b[0m!\x1b]52;c;?\x07");
            let frame = screen.frame(1, None).unwrap();
            assert_eq!(frame.lines[0][0].1, "      !");
            assert!(replies.queue.borrow().is_empty());
        }
    }
}
