mod alacritty;
#[cfg(test)]
mod fuzz;
pub(crate) mod graphics;
pub mod notices;
mod output;
mod protocol;
mod reports;
mod scheme;
pub(crate) mod vt;
#[cfg(feature = "ghostty")]
pub(crate) use output::sgr;
pub use output::{At, Range, Text, View};
pub use scheme::Colors;

use crate::{
    overview::State,
    resume::Programs,
    rules::Look,
    terminal::{Link, Terminal, underline},
};
use alacritty::Alacritty;
use output::Marks;
use serde::Serialize;
use std::{
    cell::{Cell, RefCell},
    collections::{HashSet, VecDeque},
    io,
    ops::Range as Lines,
    rc::Rc,
    time::{Duration, Instant},
};
use vt::{Ink, Paint, Row, Shape, Vt, style};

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
            ws_xpixel: self.0 * crate::terminal::CELL.0,
            ws_ypixel: self.1 * crate::terminal::CELL.1,
        }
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Engine {
    #[cfg_attr(not(feature = "ghostty"), default)]
    Alacritty,
    #[cfg(feature = "ghostty")]
    #[default]
    Ghostty,
}

impl Engine {
    /// The engine with this name in settings.json and after `--engine`. A build
    /// without libghostty uses Alacritty in its place.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "alacritty" => Some(Self::Alacritty),
            "libghostty" => Some(Self::default()),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Alacritty => "alacritty",
            #[cfg(feature = "ghostty")]
            Self::Ghostty => "libghostty",
        }
    }

    pub fn open(self, size: Size) -> io::Result<(Box<dyn Screen>, Replies)> {
        let replies = Replies {
            size: Rc::new(Cell::new(size)),
            colors: Default::default(),
            title: Default::default(),
            queue: Default::default(),
        };
        let screen: Box<dyn Screen> = match self {
            Self::Alacritty => Box::new(Emulator::<Alacritty>::open(size, replies.clone())?),
            #[cfg(feature = "ghostty")]
            Self::Ghostty => Box::new(Emulator::<crate::ghostty::Ghostty>::open(
                size,
                replies.clone(),
            )?),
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
    fn activity(&self) -> Reported;
    /// Text for the rules that recognize what an agent does.
    fn look(&self) -> Look;
    /// Hide the title so far from these rules. It stays the title.
    fn forget_title(&mut self);
    /// Another program reads the keys now. Drop what the last one asked for.
    fn forget_keyboard(&mut self);
    fn compact_if_idle(&mut self, seq: u64) -> bool;
    fn sync_deadline(&self) -> Option<Instant>;
    /// End a synchronized update that is still open. Takes one turn like `feed`.
    fn flush(&mut self);
    fn resize(&mut self, size: Size) -> io::Result<()>;
    /// The output comes from a console host of Windows. After a new size it
    /// draws its own screen again, which has no history.
    fn follow_console(&mut self);
    fn scroll(&mut self, delta: i32);
    fn clear_scrollback(&mut self) -> io::Result<()>;
    /// The latest copy request nobody has taken yet.
    fn take_copy(&mut self) -> Option<Copied>;
    /// Numbered rows and marked commands.
    fn text(&mut self) -> View<'_>;
    /// What happened since the last call.
    fn take_changes(&mut self) -> Vec<Change>;
    /// Where programs report how to resume them.
    fn programs(&mut self) -> &mut Programs;
    /// Remember which program follows the colors. `group` runs only for a new one.
    fn scheme_followed_by(&mut self, group: &dyn Fn() -> Option<u32>);
    /// What to tell the program in the foreground after new colors. Another
    /// program than the one that asked would read it as typed text. `foreground`
    /// runs only if there is something to tell. A suspended program misses this
    /// and learns the next change after it continues.
    fn scheme_notice(&self, foreground: &dyn Fn() -> Option<u32>) -> Option<&'static [u8]>;
    /// The program got the notice.
    fn scheme_told(&mut self);
    fn offset(&self) -> usize;
    fn reports_focus(&self) -> bool;
    fn brackets_pastes(&self) -> bool;
    /// How the program wants its keys.
    fn key_modes(&self) -> crate::input::Modes;
    fn transcript(&self) -> io::Result<History>;
    fn frame(&mut self, seq: u64, exit: Option<String>) -> io::Result<Frame>;
    /// Rows from the oldest one on, without moving the view.
    fn capture(&self, seq: u64, start: usize) -> io::Result<Frame>;
}

pub const HISTORY_LIMIT: usize = 4000;
/// How long one terminal can parse before the others get their turn. Ordinary
/// reads take far less.
pub const TURN: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 10 });
/// A program must end a synchronized update within this time.
const UPDATE: Duration = Duration::from_millis(150);

/// Private modes that windows know by name.
const MODES: [(u16, &str); 9] = [
    (1, "app_cursor"),
    (2004, "bracketed"),
    (1000, "mouse_click"),
    (1002, "mouse_drag"),
    (1003, "mouse_motion"),
    (1006, "sgr_mouse"),
    (1005, "utf8_mouse"),
    (1004, "focus"),
    (1007, "alternate_scroll"),
];

/// What the output reported besides its text, and where the rows are.
#[derive(Default)]
struct Facts {
    info: Terminal,
    reports: reports::Reports,
    notices: notices::Notices,
    marks: Marks,
    evicted: u64,
    /// Rows of the history behind a full-screen program.
    hidden: usize,
    /// Line and column where each prompt starts, the oldest first.
    prompts: Vec<(i32, usize)>,
    /// Those of the shell behind a full-screen program.
    hidden_prompts: Vec<(i32, usize)>,
}

impl Facts {
    /// Whether the shell marks its commands, and whether one runs.
    fn runs_command(&self) -> Option<bool> {
        self.info.phase.map(|phase| phase == 'C')
    }
}

/// One terminal: an engine for the text and everything that all engines share.
struct Emulator<V: Vt> {
    vt: V,
    scanner: protocol::Scanner,
    /// The start of a character that a read cut.
    cut: Vec<u8>,
    osc: protocol::OscLimit,
    /// Combining marks since the last other character.
    piled: usize,
    /// When an open synchronized update ends without its program.
    deadline: Option<Instant>,
    /// Bytes of a synchronized update that has not ended.
    held: Vec<u8>,
    /// An update that has ended, of which `released` bytes are parsed.
    update: Vec<u8>,
    released: usize,
    /// Output that waits for another turn, behind `update`.
    later: Vec<u8>,
    turn: protocol::Turn,
    facts: Facts,
    copy: Option<Copied>,
    replies: Replies,
    /// Saved titles with their `old_title`.
    titles: VecDeque<(String, bool)>,
    /// Whether the title is from before the program that runs now.
    old_title: bool,
    programs: Programs,
    changes: Vec<Change>,
    graphics: graphics::Graphics,
    /// The latest OSC 9;4 as sent. `info` keeps only valid percentages.
    progress: String,
    /// How many keyboard modes the primary and the alternate screen keep.
    keyboards: [usize; 2],
    /// Top row of the primary screen when the alternate screen opened. A new
    /// width replaces that row.
    primary: Option<V::Mark>,
    /// How a console finds that row in a new width, see `console_top`.
    primary_lines: Option<(usize, u16)>,
    /// See `Screen::follow_console`.
    console: bool,
    /// SGR mouse reports in pixels, mode 1016.
    pixel_mouse: bool,
    /// Mode 40, which programs set before they switch between 80 and 132 columns.
    may_switch_columns: bool,
    /// Mode 2031.
    scheme: Option<scheme::Listener>,
    /// Set by a shell of GladTerm. Then only marks with this key count.
    mark_key: Option<Box<str>>,
    sampled_seq: u64,
}

fn is_flag_half(ch: char) -> bool {
    ('\u{1f1e6}'..='\u{1f1ff}').contains(&ch)
}

impl Row {
    /// What a cell shows. Render and search must handle concealed text and wide
    /// characters identically.
    fn glyph(&self, x: usize) -> Option<(char, &[char], usize)> {
        let cell = &self.cells[x];
        let ch = cell.ch();
        if cell.width == 0 {
            return None;
        }
        let blank = cell.has(style::HIDDEN) || ch.is_control() || graphics::cells::is_picture(ch);
        let (ch, marks) = if blank {
            (' ', &[][..])
        } else {
            (ch, self.marks(cell))
        };
        Some((ch, marks, cell.width.into()))
    }

    fn push_to(&self, text: &mut String) {
        for x in 0..self.cells.len() {
            if let Some((ch, marks, _)) = self.glyph(x) {
                text.push(ch);
                text.extend(marks);
            }
        }
    }
}

impl<V: Vt> Screen for Emulator<V> {
    fn take_changes(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.changes)
    }

    fn programs(&mut self) -> &mut Programs {
        &mut self.programs
    }

    fn scheme_followed_by(&mut self, group: &dyn Fn() -> Option<u32>) {
        self.followed_by(group)
    }

    fn scheme_notice(&self, foreground: &dyn Fn() -> Option<u32>) -> Option<&'static [u8]> {
        self.notice(foreground)
    }

    fn scheme_told(&mut self) {
        self.told()
    }

    fn text(&mut self) -> View<'_> {
        View {
            grid: &self.vt,
            facts: &mut self.facts,
        }
    }

    fn compact_if_idle(&mut self, seq: u64) -> bool {
        // Two matching samples mean a whole interval without changes.
        if std::mem::replace(&mut self.sampled_seq, seq) != seq {
            return false;
        }
        // A program that ended in between never sends the rest of a picture.
        let parts = self.graphics.parts.take().is_some() | self.graphics.partial.take().is_some();
        let freed = parts | self.sweep_idle(seq);
        self.vt.compact() || freed
    }

    fn reports_focus(&self) -> bool {
        self.vt.mode(1004)
    }

    fn brackets_pastes(&self) -> bool {
        self.vt.mode(2004)
    }

    fn key_modes(&self) -> crate::input::Modes {
        crate::input::Modes {
            app_cursor: self.vt.mode(1),
            keyboard: self.vt.keyboard(),
            modify_keys: self.facts.info.modify_keys,
        }
    }

    fn transcript(&self) -> io::Result<History> {
        // Snapshot only on demand. A line carries its distance above the live
        // viewport, so a client can navigate without altering any PTY input.
        let (history, rows) = (self.vt.history(), i32::from(self.vt.size().1));
        let mut lines = Vec::new();
        let mut wraps = Vec::new();
        let mut text = String::new();
        let mut start = history;
        let mut bytes = 0;
        let mut large = false;
        self.vt.rows(-(history as i32)..rows, &mut |y, row| {
            row.push_to(&mut text);
            large = bytes + text.len() > 4 * 1024 * 1024;
            if !row.wraps || y + 1 == rows {
                text.truncate(text.trim_end_matches(' ').len());
                bytes += text.len();
                lines.push((start, std::mem::take(&mut text)));
                start = (-y - 1).max(0) as usize;
            } else {
                wraps.push((lines.len(), text.len()));
            }
            !large
        });
        if large {
            return Err(io::Error::other(
                "History exceeds 4 MiB. Clear scrollback before searching.",
            ));
        }
        Ok(History { lines, wraps })
    }

    fn resize(&mut self, size: Size) -> io::Result<()> {
        let Size(cols, rows) = self.vt.size();
        let reflow = cols != size.0;
        let alt = self.vt.alternate();
        let lines = (self.console && !alt && reflow).then(|| self.lines_to_cursor());
        if reflow && !alt && rows != size.1 {
            // A shorter screen drops rows below the cursor. A new width counts
            // lines from the last one, so that one must stay.
            self.resize(Size(cols, size.1))?;
        }
        let mut history = self.vt.history();
        if size.0 < cols && !alt && self.graphics.has_sixel() {
            // A narrower screen wraps long rows. Cut pictures at the edge instead.
            self.vt.crop(size.0.into());
        }
        let mut top = (!reflow).then(|| self.vt.mark(0));
        let rows = reflow.then(|| {
            let spots = if alt { Vec::new() } else { self.spots() };
            self.text().before_reflow(&spots)
        });
        let cursor = self.vt.cursor().1;
        self.vt.resize(size)?;
        if let Some(rows) = rows {
            let spots = self.text().after_reflow(rows);
            if alt {
                self.primary = None
            } else {
                self.move_spots(spots);
                // From here on the rows only scroll.
                (history, top) = (self.vt.history(), Some(self.vt.mark(0)));
            }
        }
        if alt {
            // Rows at the top go only as far as the cursor needs it.
            self.shift(cursor - self.vt.cursor().1, 0);
            return Ok(());
        }
        if self.console {
            let line = match lines {
                Some(lines) => self.console_top(lines, cols),
                None => {
                    let bottom = i32::from(size.1) - 1;
                    top.as_ref().and_then(|top| self.vt.find(top, bottom))
                }
            };
            self.keep_top(line.unwrap_or(0))?;
        }
        self.follow(history, top);
        Ok(())
    }
    fn follow_console(&mut self) {
        self.console = true
    }
    fn scroll(&mut self, delta: i32) {
        self.vt.scroll(delta)
    }
    fn take_copy(&mut self) -> Option<Copied> {
        self.copy.take()
    }

    fn clear_scrollback(&mut self) -> io::Result<()> {
        if self.vt.history() > 0 {
            let top = self.text().top();
            self.vt.clear_history()?;
            self.text().keep_numbers(top);
            self.facts.prompts.retain(|(y, _)| *y >= 0);
            self.graphics.clear(false, true);
            self.sweep();
        }
        Ok(())
    }
    fn offset(&self) -> usize {
        self.vt.offset()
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
        self.vt.reserve(data);
        self.parse(data);
    }
    fn activity(&self) -> Reported {
        let info = &self.facts.info;
        Reported {
            program: info.report.as_ref().map(|r| r.state),
            shell: info.phase.map(|phase| {
                if phase == 'C' {
                    State::Working
                } else {
                    State::Ready
                }
            }),
            notice: self.facts.reports.notice,
        }
    }

    fn look(&self) -> Look {
        // The live screen, even while the view shows earlier output.
        let mut text = String::new();
        self.vt.rows(0..self.vt.size().1.into(), &mut |_, row| {
            row.push_to(&mut text);
            text.truncate(text.trim_end_matches(' ').len());
            text.push('\n');
            true
        });
        text.truncate(text.trim_end_matches('\n').len());
        Look {
            seq: 0,
            text,
            title: match self.old_title {
                true => String::new(),
                false => self.replies.title.borrow().clone(),
            },
            progress: self.progress.clone(),
        }
    }

    fn forget_title(&mut self) {
        self.old_title = true;
        self.titles.iter_mut().for_each(|(_, old)| *old = true);
        self.progress.clear();
    }

    fn forget_keyboard(&mut self) {
        self.keyboards = Default::default();
        self.vt.forget_keyboard()
    }

    fn sync_deadline(&self) -> Option<Instant> {
        self.deadline
    }

    fn flush(&mut self) {
        if !self.behind() {
            self.graphics.begin();
            self.end_update();
            self.parse(&[])
        }
    }

    fn frame(&mut self, seq: u64, exit: Option<String>) -> io::Result<Frame> {
        let top = -(self.vt.offset() as i32);
        Ok(self.render(seq, exit, top..top + i32::from(self.vt.size().1)))
    }

    fn capture(&self, seq: u64, start: usize) -> io::Result<Frame> {
        let (history, rows) = (self.vt.history(), usize::from(self.vt.size().1));
        if start >= history + rows {
            return Err(io::Error::other(
                "Screenshot row outside the retained history.",
            ));
        }
        // Keep individual requests small enough to yield to other PTYs.
        let count = (history + rows - start).min(128);
        let top = start as i32 - history as i32;
        Ok(self.render(seq, None, top..top + count as i32))
    }
}

impl<V: Vt> Emulator<V> {
    fn open(size: Size, replies: Replies) -> io::Result<Self> {
        Ok(Self {
            vt: V::open(size, replies.clone())?,
            replies,
            scanner: Default::default(),
            cut: Default::default(),
            osc: Default::default(),
            piled: 0,
            deadline: None,
            held: Default::default(),
            update: Default::default(),
            released: 0,
            later: Default::default(),
            turn: Default::default(),
            facts: Default::default(),
            copy: None,
            titles: Default::default(),
            old_title: false,
            programs: Default::default(),
            changes: vec![],
            graphics: Default::default(),
            progress: String::new(),
            keyboards: Default::default(),
            primary: None,
            primary_lines: None,
            console: false,
            pixel_mouse: false,
            may_switch_columns: false,
            scheme: None,
            mark_key: None,
            sampled_seq: 0,
        })
    }

    fn starts_line(&self, row: i32) -> bool {
        row <= -(self.vt.history() as i32) || !self.vt.wraps(row - 1)
    }

    /// How many lines start on the screen down to the cursor.
    fn lines_to_cursor(&self) -> usize {
        let rows = 0..=self.vt.cursor().1;
        rows.filter(|&row| self.starts_line(row)).count()
    }

    /// The top row of a console after a new width. `lines` is what
    /// `lines_to_cursor` counted when the screen had `cols` columns.
    fn console_top(&self, lines: usize, cols: u16) -> Option<i32> {
        if lines == 0 && self.vt.size().0 > cols {
            // The console has only the end of this line and draws it at the
            // top. A wider row there would also hold what came before.
            return Some(self.line_below_cursor());
        }
        self.line_above_cursor(lines)
    }

    /// Where the first of so many lines up to the cursor starts.
    fn line_above_cursor(&self, lines: usize) -> Option<i32> {
        (-(self.vt.history() as i32)..=self.vt.cursor().1)
            .rev()
            .filter(|&row| self.starts_line(row))
            .nth(lines.checked_sub(1)?)
    }

    /// The row after the line with the cursor, which can be below the screen.
    fn line_below_cursor(&self) -> i32 {
        let rows = i32::from(self.vt.size().1);
        let mut rest = self.vt.cursor().1..rows;
        rest.find(|&row| !self.vt.wraps(row))
            .map_or(rows, |row| row + 1)
    }

    /// The console host leaves its top row in place and has empty rows below.
    /// Engines fill a taller screen from the history instead. The console host
    /// would then draw over those rows, and they would be lost. `line` is where
    /// its top row is now.
    fn keep_top(&mut self, line: i32) -> io::Result<()> {
        let Size(cols, rows) = self.vt.size();
        let cursor = self.vt.cursor().1;
        if line > 0 {
            self.vt.raise(line as u16);
        } else {
            let below = i32::from(rows) - 1 - cursor;
            let back = (-line).min(below) as u16;
            if back > 0 {
                // This cuts empty rows at the bottom and takes others back.
                self.vt.resize(Size(cols, rows - back))?;
                self.vt.resize(Size(cols, rows))?;
            }
        }
        Ok(())
    }

    /// `plain` is the slot of the default color: 16 for text, 17 for the ground.
    fn color(&self, (paint, plain): (Paint, u8)) -> FrameColor {
        let (index, slot) = match paint.ink() {
            Ink::Rgb(rgb) => return FrameColor(rgb, None),
            Ink::Index(i) => (i.into(), (i < 16).then_some(i)),
            Ink::Default => (240 + usize::from(plain), Some(plain)),
        };
        match self.vt.color(index) {
            Some(rgb) => FrameColor(rgb, None),
            None => FrameColor(palette(index), slot),
        }
    }

    fn modes(&self) -> Vec<&'static str> {
        let set = MODES.iter().filter(|(number, _)| self.vt.mode(*number));
        let mut modes: Vec<_> = set.map(|(_, name)| *name).collect();
        if self.vt.alternate() {
            modes.push("alt");
        }
        if self.pixel_mouse {
            modes.push("sgr_pixels");
        }
        let (shape, blinks) = self.vt.cursor_style();
        if blinks {
            modes.push("cursor_blink");
        }
        modes.extend(shape.map(|shape| match shape {
            Shape::Beam => "cursor_beam",
            Shape::Underline => "cursor_underline",
            Shape::Block => "cursor_block",
        }));
        modes
    }

    fn render(&self, seq: u64, exit: Option<String>, range: Lines<i32>) -> Frame {
        let alt = self.vt.alternate();
        let Size(cols, _) = self.vt.size();
        let (top, rows) = (range.start, range.len());
        let offset = (-top).max(0) as usize;
        let cursor = (self.vt.mode(25) && offset == 0).then(|| self.vt.cursor());
        let mut wraps = vec![];
        let mut lines = Vec::with_capacity(rows);
        let mut terminal = self.facts.info.clone();
        terminal.keyboard = self.vt.keyboard();
        terminal.resumable = self.programs.reported();
        terminal.prompts = self.facts.prompts.iter().map(|(y, _)| y - top).collect();
        let mut tiles = graphics::cells::Tiles::default();
        let fg = self.color((Paint::default(), 16));
        let bg = self.color((Paint::default(), 17));
        // Check a long address once, not for every cell of its text.
        let (mut seen, mut refused) = (String::new(), false);
        self.vt.rows(range, &mut |line, row| {
            let y = (line - top) as usize;
            lines.push(match self.plain(row, bg) {
                Some(text) if text.is_empty() => vec![],
                Some(text) => {
                    let width = text.len();
                    vec![(0, text, fg, bg, 0, width)]
                }
                None => {
                    if row.wraps {
                        wraps.push(y);
                    }
                    for (x, cell) in row.cells.iter().enumerate() {
                        if graphics::cells::is_picture(cell.ch()) {
                            tiles.add(cell, row.marks(cell), x, y);
                        }
                        // Only Ghostty gives the cells of a SIXEL picture a link.
                        let hidden =
                            cell.has(style::HIDDEN) || graphics::cells::sixel_id(cell).is_some();
                        if cell.link == 0 || cell.width == 0 || hidden {
                            continue;
                        }
                        let uri = &row.links[usize::from(cell.link) - 1];
                        let same = seen == *uri;
                        let end = x + usize::from(cell.width);
                        if let Some(last) = terminal.links.last_mut()
                            && (last.row, last.end) == (y, x)
                            && last.uri == *uri
                        {
                            last.end = end;
                            continue;
                        }
                        if !same {
                            let known = ["https://", "http://", "file://"];
                            let known = known.iter().any(|scheme| uri.starts_with(scheme));
                            refused = !known || uri.len() > 4096 || !reports::clean(uri);
                            seen.clone_from(uri);
                        }
                        if !refused && terminal.links.len() < 256 {
                            terminal.links.push(Link {
                                row: y,
                                start: x,
                                end,
                                uri: uri.clone(),
                            });
                        }
                    }
                    self.runs(row)
                }
            });
            true
        });
        let pictures = self.graphics.visible(alt, -top, rows, tiles, &mut terminal);
        Frame {
            terminal,
            pictures,
            seq,
            cols: cols.into(),
            rows,
            offset,
            history: self.vt.history(),
            evicted: self.facts.evicted,
            cursor,
            modes: self.modes(),
            lines,
            wraps,
            exit,
        }
    }

    /// The text of a row that has only ASCII and no style.
    fn plain(&self, row: &Row, bg: FrameColor) -> Option<String> {
        let plain = vt::Cell {
            width: 1,
            ..Default::default()
        };
        if row.wraps
            || !row
                .cells
                .iter()
                .all(|c| matches!(c.ch, 0 | 0x20..0x7f) && vt::Cell { ch: 0, ..*c } == plain)
        {
            return None;
        }
        let end = if bg.1 == Some(17) {
            let last = row.cells.iter().rposition(|c| c.ch > 32);
            last.map_or(0, |i| i + 1)
        } else {
            row.cells.len()
        };
        Some(row.cells[..end].iter().map(vt::Cell::ch).collect())
    }

    fn runs(&self, row: &Row) -> Vec<Run> {
        let mut line: Vec<Run> = vec![];
        let mut previous = None;
        for (x, cell) in row.cells.iter().enumerate() {
            let Some((ch, marks, width)) = row.glyph(x) else {
                continue;
            };
            // The color of a picture cell is a number, not a color.
            let ink = if graphics::cells::is_picture(cell.ch()) {
                Paint::default()
            } else {
                cell.fg
            };
            let (mut fg, mut bg) = ((ink, 16), (cell.bg, 17));
            if cell.has(style::INVERSE) {
                std::mem::swap(&mut fg, &mut bg);
            }
            let decoration = match (cell.style & style::UNDERLINE) >> 8 {
                0 => 0,
                2 => underline::DOUBLE,
                3 => underline::CURLY,
                4 => underline::DOTTED,
                5 => underline::DASHED,
                _ => underline::SINGLE,
            };
            let flags = u8::from(cell.has(style::BOLD))
                + 2 * u8::from(cell.has(style::ITALIC))
                + decoration
                + 8 * u8::from(cell.has(style::STRIKE))
                + 16 * u8::from(cell.has(style::DIM));
            let key = (fg, bg, flags);
            let simple = ch.is_ascii() && width == 1 && marks.is_empty();
            if is_flag_half(ch)
                && width == 1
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
                line.push((x, text, self.color(fg), self.color(bg), flags, width));
            }
            previous = simple.then_some(key);
        }
        trim_line(&mut line, row.wraps);
        line
    }
}

fn trim_line(line: &mut Vec<Run>, wraps: bool) {
    if let Some((_, s, _, bg, 0, w)) = line.last_mut()
        && !wraps
        && bg.1 == Some(17)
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

pub fn palette(i: usize) -> [u8; 3] {
    let val = match i {
        0..=15 => [
            0x1e2634, 0xf77d87, 0x68d5a5, 0xf2c57c, 0x82aaff, 0xca9bf8, 0x68d4de, 0xd9e2ef,
            0x7d8ba1, 0xff929f, 0x99e2b4, 0xffdb9c, 0x99befd, 0xe2befd, 0x90eeed, 0xffffff,
        ][i],
        16..=231 => {
            let n = i - 16;
            let v = |index: usize| [0, 95, 135, 175, 215, 255][index % 6];
            return [v(n / 36), v(n / 6), v(n)];
        }
        232..=255 => (8 + (i - 232) * 10) * 0x10101,
        257 => 0x10151e,
        _ => 0xd9e2ef,
    };
    [(val >> 16) as u8, (val >> 8) as u8, val as u8]
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub const ENGINES: &[Engine] = &[
        Engine::Alacritty,
        #[cfg(feature = "ghostty")]
        Engine::Ghostty,
    ];

    #[test]
    fn a_title_from_before_a_program_is_hidden_from_its_rules_only() {
        for &engine in ENGINES {
            let (mut screen, replies) = engine.open(Size(20, 4)).unwrap();
            screen.advance(b"\x1b]2;Build\x07");
            assert_eq!(screen.look().title, "Build");
            screen.forget_title();
            assert_eq!(screen.look().title, "");
            assert_eq!(*replies.title.borrow(), "Build");
            screen.advance(b"\x1b]2;Agent\x07");
            assert_eq!(screen.look().title, "Agent");
            // The agent puts back what the shell had, for the user only.
            screen.advance(b"\x1b]2;Build\x07");
            screen.forget_title();
            screen.advance(b"\x1b[22;2t\x1b]2;Agent\x07\x1b[23;2t");
            assert_eq!(screen.look().title, "");
            assert_eq!(*replies.title.borrow(), "Build");
            // Or what the one before it saved.
            screen.advance(b"\x1b]2;Before\x07\x1b[22;2t");
            screen.forget_title();
            screen.advance(b"\x1b]2;Agent\x07\x1b[23;2t");
            assert_eq!(screen.look().title, "");
            assert_eq!(*replies.title.borrow(), "Before");
        }
    }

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
        for &engine in ENGINES {
            const READ: usize = 16 * 1024;
            let mut screen = engine.open(Size(12, 2)).unwrap().0;
            screen.advance(b"\x1b]0;");
            for _ in 0..8 {
                screen.advance(&[b'x'; READ]);
            }
            screen.advance(b"\x1b\\done");
            let frame = screen.frame(1, None).unwrap();
            assert_eq!(frame.lines[0][0].1, "done");
        }
    }

    #[test]
    fn short_history_grows_without_losing_scrolled_text_or_saved_cursor() {
        for &engine in ENGINES {
            let open = || engine.open(Size(10, 3)).unwrap().0;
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
    }

    #[test]
    fn idle_compaction_preserves_scrollback_reflow_and_pending_input() {
        for &engine in ENGINES {
            let open = || engine.open(Size(8, 3)).unwrap().0;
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
    }

    #[cfg(feature = "ghostty")]
    #[test]
    fn an_idle_full_screen_program_frees_the_copy_of_its_screen_again() {
        let mut screen = Engine::Ghostty.open(Size(8, 3)).unwrap().0;
        screen.advance(b"\x1b[?1049h");
        for seq in 1..4 {
            screen.advance(b"\x1b[Hredrawn");
            screen.frame(1, None).unwrap();
            assert!(!screen.compact_if_idle(seq));
            assert!(screen.compact_if_idle(seq), "{seq}");
            assert!(!screen.compact_if_idle(seq));
        }
    }

    #[test]
    fn resumed_output_keeps_saved_cursor_and_deferred_wrap() {
        for &engine in ENGINES {
            for rows in [1, 4] {
                let open = || engine.open(Size(8, rows)).unwrap().0;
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
                    &b"\r\nmore".repeat(33),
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
    fn prompts_do_not_slow_a_full_screen_program() {
        for &engine in ENGINES {
            let (mut screen, _) = engine.open(Size(20, 4)).unwrap();
            screen.advance(&b"\x1b]133;A\x07$\r\n".repeat(100));
            let shell = screen.frame(1, None).unwrap().terminal.prompts;
            assert_eq!(shell.len(), 100);
            screen.advance(b"\x1b[?1049h");
            // Outside a batch, every command takes a turn in tests.
            screen.feed(&b"\x1b[H\x1b[32mready\x1b[m".repeat(100));
            assert!(!screen.behind());
            assert!(screen.frame(2, None).unwrap().terminal.prompts.is_empty());
            screen.advance(b"\x1b[?1049l");
            assert_eq!(screen.frame(3, None).unwrap().terminal.prompts, shell);
        }
    }

    #[test]
    fn scroll_reuses_exact_rows_until_resize_and_never_reuses_edits() {
        for &engine in ENGINES {
            let (mut screen, _) = engine.open(Size(20, 4)).unwrap();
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
    }

    #[test]
    fn a_full_history_keeps_its_rows_at_every_width() {
        for &engine in ENGINES {
            for cols in [2, 7, 80, 400] {
                let (mut screen, _) = engine.open(Size(cols, 5)).unwrap();
                let colors: String = (0..cols / 2)
                    .map(|x| format!("\x1b[38;2;{};{};{x}m中", x % 251, x % 7))
                    .collect();
                for line in 0..60 {
                    let mut text = format!("\r\n{colors}\x1b[m");
                    text += &"\r\n12".repeat(149);
                    screen.advance(text.as_bytes());
                    let history = screen.frame(1, None).unwrap().history;
                    assert_eq!(history, (150 * (line + 1) - 4).min(HISTORY_LIMIT));
                }
                let frame = screen.frame(1, None).unwrap();
                assert_eq!(frame.evicted, 9000 - 4 - 4000);
                screen.scroll(i32::MAX);
                assert_eq!(screen.offset(), HISTORY_LIMIT);
                // Another width and back.
                screen.resize(Size(cols + 1, 5)).unwrap();
                screen.resize(Size(cols, 5)).unwrap();
                screen.advance(&b"\r\n34".repeat(5000));
                assert_eq!(screen.frame(1, None).unwrap().history, HISTORY_LIMIT);
            }
        }
    }

    #[test]
    fn a_narrower_screen_keeps_a_full_history() {
        for &engine in ENGINES {
            for (wide, narrow) in [(80, 79), (80, 40), (80, 10), (120, 2), (400, 5)] {
                let (mut screen, _) = engine.open(Size(wide, 24)).unwrap();
                let line = |n: usize| format!("{n:04}{}\r\n", "x".repeat(usize::from(wide) - 4));
                screen.advance((0..6000).map(line).collect::<String>().as_bytes());
                screen.resize(Size(narrow, 24)).unwrap();
                let history = screen.frame(1, None).unwrap().history;
                assert_eq!(history, HISTORY_LIMIT, "{engine:?}: {wide} to {narrow}");
                let text = screen.transcript().unwrap().lines;
                let kept = HISTORY_LIMIT / usize::from(wide.div_ceil(narrow));
                let last: String = text.iter().map(|(_, line)| &line[..]).collect();
                let last = last.trim_end();
                assert!(last.len() >= (kept - 1) * usize::from(wide));
                for n in 6000 - kept.min(100) + 1..6000 {
                    assert!(last.contains(line(n).trim_end()), "{engine:?}: {n}");
                }
            }
        }
    }

    #[test]
    fn a_taller_screen_brings_rows_back_and_keeps_the_cursor() {
        for &engine in ENGINES {
            // Another width changes nothing here, because all rows are short.
            for cols in [20, 30, 15] {
                let (mut screen, _) = engine.open(Size(20, 4)).unwrap();
                screen.advance(b"1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\x1b[2;2r\x1b[?6h\x1b[2;3H");
                for (rows, history, y) in [(6, 1, 3), (10, 0, 4)] {
                    screen.resize(Size(cols, rows)).unwrap();
                    let frame = screen.frame(1, None).unwrap();
                    assert_eq!((frame.history, frame.cursor), (history, Some((2, y))));
                }
                assert_eq!(screen.look().text, "1\n2\n3\n4\n5\n6\n7");
                screen.advance(b"!");
                assert_eq!(screen.look().text, "1\n2\n3\n4\n5 !\n6\n7");
            }
        }
    }

    /// What a console host with these rows writes after a new size.
    fn drawn(rows: &[String], height: usize) -> Vec<u8> {
        let mut text = String::from("\x1b[?25l\x1b[H");
        for y in 0..height {
            let row = rows.get(y).map_or("", |row| row.trim_end());
            let next = if y == 0 { "" } else { "\r\n" };
            text += &format!("{next}{row}\x1b[K");
        }
        text += &format!("\x1b[{};3H\x1b[?25h", rows.len());
        text.into_bytes()
    }

    #[test]
    fn a_console_host_draws_a_new_size_without_loss_or_copies() {
        for &engine in ENGINES {
            for count in [5, 40] {
                for full_screen in [false, true] {
                    // The last size wraps no row and has room for all of them.
                    for (cols, height) in [(20, 14), (20, 6), (30, 10), (15, 10), (30, 16)] {
                        let what = format!("{engine:?} {count} {full_screen} {cols}x{height}");
                        let (mut screen, _) = engine.open(Size(20, 10)).unwrap();
                        screen.follow_console();
                        let mut rows: Vec<_> = (1..=count).map(|i| format!("row {i}")).collect();
                        rows.push("$ ".into());
                        screen.advance(rows.join("\r\n").as_bytes());
                        let top = rows.len().saturating_sub(10);
                        if full_screen {
                            screen.advance(b"\x1b[?1049h\x1b[HTUI");
                        }
                        screen.resize(Size(cols, height)).unwrap();
                        if full_screen {
                            screen.advance(b"\x1b[?1049l");
                        }
                        let top = top.max(rows.len().saturating_sub(height.into()));
                        screen.advance(&drawn(&rows[top..], height.into()));
                        screen.advance(b"next\r\n$ ");
                        let all: Vec<_> = screen.transcript().unwrap().lines;
                        let all: Vec<_> = all.iter().map(|(_, text)| text.trim_end()).collect();
                        let shown = all.join("\n");
                        *rows.last_mut().unwrap() = "$ next".into();
                        rows.push("$".into());
                        assert_eq!(shown.trim_end(), rows.join("\n"), "{what}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_console_host_keeps_long_lines_above_a_full_screen_program() {
        for &engine in ENGINES {
            for (cols, height) in [(10, 16), (10, 6), (40, 10), (40, 16)] {
                let what = format!("{engine:?} {cols}x{height}");
                let (mut screen, _) = engine.open(Size(20, 10)).unwrap();
                screen.follow_console();
                let mut rows: Vec<_> = (1..=8).map(|i| format!("{i} {}", "x".repeat(28))).collect();
                rows.extend((1..=9).map(|i| format!("row {i}")));
                rows.push("$ ".into());
                screen.advance(rows.join("\r\n").as_bytes());
                screen.advance(b"\x1b[?1049h\x1b[HTUI");
                screen.resize(Size(cols, height)).unwrap();
                screen.advance(b"\x1b[?1049l");
                // Only the last ten rows are in the console.
                let top = rows.len() - usize::from(height).min(10);
                screen.advance(&drawn(&rows[top..], height.into()));
                let all = screen.transcript().unwrap().lines;
                let all: Vec<_> = all.iter().map(|(_, text)| text.trim_end()).collect();
                assert_eq!(
                    all.join("\n").trim_end(),
                    rows.join("\n").trim_end(),
                    "{what}"
                );
            }
        }
    }

    #[test]
    fn a_console_host_wraps_its_rows_again() {
        // The rows of a console: the number of the line and the part in the row.
        fn wrapped(lines: &[String], cols: usize) -> Vec<(usize, String)> {
            let mut rows = vec![];
            for (i, line) in lines.iter().enumerate() {
                let chars: Vec<_> = line.chars().collect();
                rows.extend(chars.chunks(cols).map(|part| (i, part.iter().collect())));
            }
            rows
        }
        for &engine in ENGINES {
            for count in [5, 40] {
                for (cols, height) in [(12, 10), (40, 10), (40, 16), (12, 16), (12, 7)] {
                    let (mut screen, _) = engine.open(Size(20, 10)).unwrap();
                    screen.follow_console();
                    let line = |i| match i % 5 {
                        4 => format!("row {i} and much more words"),
                        _ => format!("row {i}"),
                    };
                    let mut lines: Vec<_> = (1..=count).map(line).collect();
                    lines.push("$ ".into());
                    screen.advance(lines.join("\r\n").as_bytes());
                    let old = wrapped(&lines, 20);
                    let first = old[old.len().saturating_sub(10)].0;
                    let rows = wrapped(&lines[first..], cols);
                    let rows = &rows[rows.len().saturating_sub(height)..];
                    let mut text = String::from("\x1b[H");
                    for (y, (i, part)) in rows.iter().enumerate() {
                        let same = y > 0 && rows[y - 1].0 == *i;
                        text += if y > 0 && !same { "\x1b[K\r\n" } else { "" };
                        text += part;
                    }
                    text += &format!("\x1b[K{}", "\r\n\x1b[K".repeat(height - rows.len()));
                    text += &format!("\x1b[{};3H", rows.len());
                    screen.resize(Size(cols as u16, height as u16)).unwrap();
                    screen.advance(text.as_bytes());
                    let all = screen.transcript().unwrap().lines;
                    let all: Vec<_> = all.iter().map(|(_, text)| text.trim_end()).collect();
                    assert_eq!(
                        all.join("\n").trim_end(),
                        lines.join("\n").trim_end(),
                        "{engine:?} {count} {cols}x{height}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_console_host_keeps_what_is_above_a_line_that_fills_the_screen() {
        let sizes = [(40, 2), (40, 5), (15, 2), (30, 1)];
        let engines = ENGINES
            .iter()
            .flat_map(|&engine| [(engine, false), (engine, true)]);
        for (engine, full_screen) in engines {
            for (cols, height) in sizes {
                let what = format!("{engine:?} {full_screen} {cols}x{height}");
                let (mut screen, _) = engine.open(Size(10, 2)).unwrap();
                screen.follow_console();
                let line = "0123456789abcdefghijklmnopqrs";
                screen.advance(format!("\x1b]133;A\x07previous\r\n{line}").as_bytes());
                screen.text().give(1);
                // The console has only the last two rows, and joins them.
                let rest = &line[10..];
                if full_screen {
                    screen.advance(b"\x1b[?1049h\x1b[Hmenu");
                }
                screen.resize(Size(cols, height)).unwrap();
                if full_screen {
                    screen.advance(b"\x1b[?1049l");
                }
                let position = screen.text().after(1);
                let end = rest.len() as u16;
                let (y, x) = (end / cols + 1, end % cols + 1);
                let empty = "\r\n\x1b[K".repeat((height - y).into());
                let drawn = format!("\x1b[H{rest}\x1b[K{empty}\x1b[{y};{x}H!");
                screen.advance(drawn.as_bytes());
                let all = screen.transcript().unwrap().lines;
                let all: Vec<_> = all.iter().map(|(_, text)| text.trim_end()).collect();
                let shown = all.join("\n");
                let expected = format!("previous\n{line}\n{rest}!");
                assert_eq!(shown.trim_end(), expected, "{what}");
                if full_screen {
                    // A new width behind such a program forgets the marks.
                    continue;
                }
                // Marks and positions go with their rows.
                let frame = screen.frame(1, None).unwrap();
                let history = frame.history as i32;
                assert_eq!(frame.terminal.prompts, [-history], "{what}");
                assert_eq!(position, (screen.text().place().first, false), "{what}");
            }
        }
    }

    #[test]
    fn a_shorter_screen_keeps_the_prompt_and_cuts_a_menu_below_it() {
        for &engine in ENGINES {
            // The row of the prompt, and what stays on the screen of four rows.
            for (y, rest, history) in [
                (1, "one\n$ ls\nmenu 2\nmenu 3", 0),
                (3, "one\n1\n2\n$ ls", 0),
                (5, "2\n3\n4\n$ ls", 2),
                (7, "4\n5\n6\n$ ls", 4),
            ] {
                let (mut screen, _) = engine.open(Size(20, 8)).unwrap();
                screen.advance(b"one");
                for i in 1..8 {
                    let row = match i {
                        i if i < y => i.to_string(),
                        i if i == y => "$ ls".into(),
                        _ => format!("\x1b[44mmenu {i}\x1b[K"),
                    };
                    screen.advance(format!("\r\n{row}").as_bytes());
                }
                screen.advance(format!("\x1b[{};5H", y + 1).as_bytes());
                screen.resize(Size(20, 4)).unwrap();
                let frame = screen.frame(1, None).unwrap();
                assert_eq!(screen.look().text, rest, "{engine:?}");
                assert_eq!(
                    (frame.history, frame.cursor),
                    (history, Some((4, y.min(3))))
                );
                screen.advance(b"!");
                let frame = screen.frame(2, None).unwrap();
                let ground = frame.lines[y.min(3) as usize].last().unwrap().3.0;
                // The next text keeps its background.
                assert_eq!(ground != frame.lines[0][0].3.0, y < 7, "{engine:?}");
            }
        }
    }

    #[test]
    fn scrolling_with_saturated_history_still_reuses_visible_rows() {
        for &engine in ENGINES {
            let (mut screen, _) = engine.open(Size(24, 4)).unwrap();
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
    }

    #[test]
    fn only_theme_clients_get_colour_sources_and_only_for_recolourable_slots() {
        for &engine in ENGINES {
            let (mut screen, _) = engine.open(Size(20, 2)).unwrap();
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
    }

    #[test]
    fn dim_placeholder_and_user_input_stay_distinct() {
        for &engine in ENGINES {
            let (mut screen, _) = engine.open(Size(20, 2)).unwrap();
            screen.advance(b"\x1b[2mHint\x1b[22mHint");
            let f = screen.frame(1, None).unwrap();
            let runs = &f.lines[0];
            assert_eq!(runs[0].1, runs[1].1);
            assert_eq!(runs[0].4, 16);
            assert_eq!(runs[1].4, 0);
        }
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
        for &engine in ENGINES {
            let data = "п д é中\n".as_bytes();
            for split in 0..data.len() {
                let (mut screen, _) = engine.open(Size(12, 2)).unwrap();
                screen.advance(&data[..split]);
                screen.advance(&data[split..]);
                let frame = screen.frame(1, None).unwrap();
                let text: String = frame.lines[0].iter().map(|run| &*run.1).collect();
                assert_eq!((text.as_str(), frame.cursor), ("п д é中", Some((7, 1))));
            }
        }
    }

    #[test]
    fn scrolling_below_fixed_rows_keeps_an_earlier_view() {
        for &engine in ENGINES {
            let (mut screen, _) = engine.open(Size(8, 4)).unwrap();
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
    }

    #[test]
    fn regional_indicators_pair_into_flags() {
        for &engine in ENGINES {
            let (mut screen, _) = engine.open(Size(12, 2)).unwrap();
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
    }

    #[cfg(feature = "ghostty")]
    #[test]
    fn whole_clusters_take_two_columns_in_mode_2027() {
        let (mut screen, _) = Engine::Ghostty.open(Size(12, 2)).unwrap();
        for mode in ["", "\x1b[?2027h"] {
            let text = format!("\x1bc{mode}\u{1f1e8}\u{1f1f3}\x1b[2b|\u{1f1fa}");
            screen.advance(text.as_bytes());
            let line = &screen.frame(1, None).unwrap().lines[0];
            assert_eq!((line[0].1.as_str(), line[0].5), ("\u{1f1e8}\u{1f1f3}", 2));
        }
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
        for &engine in ENGINES {
            let (mut screen, replies) = engine.open(Size(20, 4)).unwrap();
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
    }

    #[test]
    fn terminal_mouse_encoding_and_cursor_blink_follow_private_modes_and_reset() {
        for &engine in ENGINES {
            let (mut screen, _) = engine.open(Size(20, 2)).unwrap();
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
    }

    #[test]
    fn sgr_underline_variants_split_runs_without_losing_other_styles() {
        for &engine in ENGINES {
            let (mut screen, _) = engine.open(Size(20, 2)).unwrap();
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
    }

    #[test]
    fn cursor_shape_follows_the_program_and_resets_to_the_default() {
        for &engine in ENGINES {
            let (mut screen, _) = engine.open(Size(20, 2)).unwrap();
            let defaults = screen.frame(0, None).unwrap().modes;
            for (id, mode) in [
                (2, "cursor_block"),
                (3, "cursor_underline"),
                (6, "cursor_beam"),
            ] {
                screen.advance(format!("\x1b[{id} q").as_bytes());
                assert!(screen.frame(1, None).unwrap().modes.contains(&mode));
            }
            for (id, mode) in [
                (0, "cursor_block"),
                (1, "cursor_beam"),
                (2, "cursor_underline"),
            ] {
                screen.advance(format!("\x1b]50;CursorShape={id}\x07").as_bytes());
                assert!(screen.frame(1, None).unwrap().modes.contains(&mode));
            }
            screen.advance(b"\x1b[0 q");
            assert_eq!(screen.frame(1, None).unwrap().modes, defaults);
        }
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
        for &engine in ENGINES {
            let (mut s, _) = engine.open(Size(6, 2)).unwrap();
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
