//! libghostty-vt as an engine. One instance per PTY, pinned to its owning event
//! loop. The C side owns the iterator lifetimes. All values passed up are owned.
use crate::screen::{
    HISTORY_LIMIT, Replies, Size,
    graphics::cells::{self, is_picture},
    palette, sgr,
    vt::{Cell, Grid, Ink, Row, Shape, Strip, Vt, style},
};
use std::{
    cell::{Cell as Slot, RefCell},
    ffi::c_void,
    fmt::Write,
    io,
    ops::Range,
    ptr,
    rc::Rc,
    slice,
};

type Handle = *mut c_void;
type Color = [u8; 3];

// This record matches native/ghostty.c, not the underlying Zig layout.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Info {
    /// All rows that the library keeps, which can be more than `HISTORY_LIMIT`.
    history: usize,
    offset: usize,
    cols: u16,
    rows: u16,
    x: u16,
    y: u16,
    alternate: bool,
    wrap: bool,
}

const _: () = {
    use std::mem::offset_of;
    assert!(size_of::<Info>() == 32 && offset_of!(Info, history) == 0);
    assert!(offset_of!(Info, offset) == 8 && offset_of!(Info, cols) == 16);
    assert!(offset_of!(Info, rows) == 18 && offset_of!(Info, x) == 20);
    assert!(offset_of!(Info, y) == 22 && offset_of!(Info, alternate) == 24);
    assert!(offset_of!(Info, wrap) == 25);
};

unsafe extern "C" {
    fn gladtermvt_new(
        out: *mut Handle,
        cols: u16,
        rows: u16,
        colors: *const Color,
        context: *const c_void,
        reply: extern "C" fn(*const c_void, *const u8, usize),
    ) -> i32;
    fn gladtermvt_free(vt: Handle);
    fn gladtermvt_info(vt: Handle, out: *mut Info);
    fn gladtermvt_write(vt: Handle, data: *const u8, len: usize);
    fn gladtermvt_resize(vt: Handle, cols: u16, rows: u16) -> i32;
    fn gladtermvt_view(vt: Handle, offset: usize);
    fn gladtermvt_clear_history(vt: Handle) -> i32;
    fn gladtermvt_mode(vt: Handle, number: u16, ansi: bool) -> bool;
    fn gladtermvt_set_mode(vt: Handle, number: u16, ansi: bool, value: bool);
    fn gladtermvt_keyboard(vt: Handle) -> u8;
    fn gladtermvt_track(vt: Handle, y: u16) -> Handle;
    fn gladtermvt_track_again(vt: Handle, tracked: Handle, y: u16);
    fn gladtermvt_tracked(tracked: Handle) -> i64;
    fn gladtermvt_untrack(tracked: Handle);
    fn gladtermvt_wraps(vt: Handle, row: u32) -> bool;
    fn gladtermvt_read(vt: Handle) -> i32;
    fn gladtermvt_skip_row(vt: Handle) -> i32;
    fn gladtermvt_row(
        vt: Handle,
        cells: *mut Cell,
        cols: u16,
        wrap: *mut bool,
        marks: *mut *const u32,
        len: *mut usize,
    ) -> i32;
    fn gladtermvt_link(vt: Handle, x: u16, y: u16, out: *mut u8, len: usize) -> usize;
    fn gladtermvt_pen(vt: Handle, out: *mut Cell);
    fn gladtermvt_cursor(vt: Handle) -> i32;
    fn gladtermvt_colors(vt: Handle, defaults: *const Color, out: *mut Color, set: *mut bool);
    fn gladtermvt_compact(vt: Handle) -> bool;
}

struct Effects {
    replies: Replies,
    /// Collects an answer that is for this file and not for the program.
    own: RefCell<Option<Vec<u8>>>,
}

// SAFETY: libghostty invokes this synchronously with the pointer from open().
// The Rc outlives the terminal, and the callback only borrows its payload.
extern "C" fn reply(context: *const c_void, bytes: *const u8, len: usize) {
    let effects = unsafe { &*context.cast::<Effects>() };
    let bytes = unsafe { slice::from_raw_parts(bytes, len) };
    match &mut *effects.own.borrow_mut() {
        Some(own) => own.extend_from_slice(bytes),
        None => effects.replies.push(bytes),
    }
}

fn check(result: i32) -> io::Result<()> {
    match result {
        0 => Ok(()),
        code => Err(io::Error::other(format!("libghostty-vt error {code}"))),
    }
}

/// A row that the library follows. It can outlive the terminal.
pub struct Tracked(Handle);

impl Drop for Tracked {
    fn drop(&mut self) {
        unsafe { gladtermvt_untrack(self.0) }
    }
}

pub struct Ghostty {
    vt: Handle,
    effects: Rc<Effects>,
    info: Slot<Info>,
    defaults: Box<[Color; 258]>,
    /// Colors that programs replaced, or nothing if there are none.
    colors: Vec<Option<Color>>,
    /// The mark of the last write. The next one takes it if nobody kept it.
    tracked: Rc<Tracked>,
}

impl Drop for Ghostty {
    fn drop(&mut self) {
        unsafe { gladtermvt_free(self.vt) }
    }
}

/// How the UTF-8 of each regional indicator, U+1F1E6 to U+1F1FF, starts.
const FLAG: &[u8] = b"\xf0\x9f\x87";
/// Private characters that stand for them in the library.
const HALF: u32 = 0x10f000;

/// Only one of these modes applies, the one that a program set last.
const EXCLUSIVE: [&[u16]; 2] = [&[1000, 1002, 1003], &[1005, 1006]];

impl Ghostty {
    fn refresh(&self) {
        let mut info = Info::default();
        unsafe { gladtermvt_info(self.vt, &mut info) }
        if self.info.replace(info).offset > 0 && info.offset == 0 {
            // The view stood on a row that is on the screen now. Follow the
            // output again.
            unsafe { gladtermvt_view(self.vt, 0) }
        }
    }

    /// Print output of a program. A flag takes two cells, one for each half, but
    /// the library gives every half two. Print private characters instead, unless
    /// the program chose the widths of whole clusters.
    fn print(&self, data: &[u8]) {
        let string = matches!(data, [27, b']' | b'P' | b'_', ..]);
        let mut found = memchr::memmem::find_iter(data, FLAG).peekable();
        if string || found.peek().is_none() || self.mode(2027) {
            return self.feed(data);
        }
        let mut text = data.to_vec();
        for i in found {
            if let Some(last @ 0xa6..=0xbf) = text.get(i + FLAG.len()).copied() {
                let half = char::from_u32(HALF + u32::from(last - 0xa6)).unwrap();
                half.encode_utf8(&mut text[i..i + 4]);
            }
        }
        self.feed(&text)
    }

    fn feed(&self, data: &[u8]) {
        unsafe { gladtermvt_write(self.vt, data.as_ptr(), data.len()) }
    }

    fn set_mode(&self, number: u16, value: bool) {
        unsafe { gladtermvt_set_mode(self.vt, number, false, value) }
    }

    /// First and last line of the scroll region, or its columns for the setting
    /// `s`, which is DECSLRM. The setting `r` is DECSTBM.
    fn margins(&self, setting: char) -> (i32, i32) {
        self.effects.own.replace(Some(Vec::new()));
        // DECRQSS.
        self.feed(format!("\x1bP$q{setting}\x1b\\").as_bytes());
        let answer = self.effects.own.take().unwrap_or_default();
        let answer = String::from_utf8_lossy(&answer);
        let region = answer
            .strip_prefix("\x1bP1$r")
            .and_then(|s| s.split_once(setting))
            .and_then(|(region, _)| region.split_once(';'))
            .and_then(|(top, bottom)| Some((top.parse().ok()?, bottom.parse().ok()?)));
        let info = self.info.get();
        let all = if setting == 's' { info.cols } else { info.rows };
        let (first, last): (i32, i32) = region.unwrap_or((1, all.into()));
        (first - 1, last - 1)
    }

    /// Where a row goes when a command moves rows inside the scroll region. The
    /// library follows rows only while the whole screen scrolls.
    fn moved(&self, command: &[u8], line: i32) -> Option<i32> {
        let (op, params) = match command {
            [27, b'M'] => (b'R', &[][..]),
            [27, b'[', params @ .., op @ (b'L' | b'M' | b'S' | b'T')] => (*op, params),
            _ => return None,
        };
        let info = self.info.get();
        let y = i32::from(info.y);
        if !info.alternate && (op != b'M' || y > 0) {
            return None;
        }
        let count = str::from_utf8(params).ok()?;
        let count: i32 = if count.is_empty() {
            1
        } else {
            count.parse::<u16>().ok()?.max(1).into()
        };
        let (top, bottom) = self.margins('r');
        let inside = (top..=bottom).contains(&y);
        let (from, by): (i32, i32) = match op {
            b'R' if y == top => (top, 1),
            b'T' => (top, count),
            b'L' if inside => (y, count),
            b'S' => (top, -count),
            b'M' if inside => (y, -count),
            _ => return Some(line),
        };
        let kept = by.abs() <= bottom - from && (from..=bottom).contains(&line);
        Some(if kept && line + by <= bottom {
            line + by
        } else {
            line
        })
    }

    fn follow_modes(&self, command: &[u8]) {
        let [27, b'[', b'?', modes @ .., b'h'] = command else {
            return;
        };
        for mode in modes.split(|b| *b == b';') {
            let mode = str::from_utf8(mode).ok().and_then(|m| m.parse().ok());
            for group in EXCLUSIVE {
                if mode.is_some_and(|mode| group.contains(&mode)) {
                    for other in group.iter().filter(|other| Some(**other) != mode) {
                        self.set_mode(*other, false)
                    }
                }
            }
        }
    }

    fn fill(&self, line: u16, out: &mut Row) -> io::Result<()> {
        let info = self.info.get();
        out.clear();
        out.cells.resize(info.cols.into(), Cell::default());
        let (mut marks, mut len) = (ptr::null(), 0);
        check(unsafe {
            gladtermvt_row(
                self.vt,
                out.cells.as_mut_ptr(),
                info.cols,
                &mut out.wraps,
                &mut marks,
                &mut len,
            )
        })?;
        if len > 0 {
            // SAFETY: the C buffer lasts until the next row.
            let marks = unsafe { slice::from_raw_parts(marks, len) };
            let marks = marks
                .iter()
                .map(|c| char::from_u32(*c).unwrap_or('\u{fffd}'));
            out.marks.extend(marks);
        }
        for cell in &mut out.cells {
            if (HALF..HALF + 26).contains(&cell.ch) {
                cell.ch = cell.ch - HALF + 0x1f1e6;
            }
        }
        let mut uri = Vec::new();
        let mut before = false;
        for (x, cell) in out.cells.iter_mut().enumerate() {
            if cell.link == 0 {
                before = false;
                continue;
            }
            let read = |uri: &mut Vec<u8>| unsafe {
                gladtermvt_link(self.vt, x as u16, line, uri.as_mut_ptr(), uri.len())
            };
            if uri.is_empty() {
                uri.resize(256, 0)
            }
            let mut len = read(&mut uri);
            if len > uri.len() {
                uri.resize(len, 0);
                len = read(&mut uri);
            }
            let text = String::from_utf8_lossy(&uri[..len]);
            if !before || out.links.last().is_none_or(|last| *last != text) {
                out.links.push(text.into_owned());
            }
            before = true;
            cell.link = out.links.len() as u16;
        }
        Ok(())
    }
}

impl Grid for Ghostty {
    fn size(&self) -> Size {
        let info = self.info.get();
        Size(info.cols, info.rows)
    }
    fn history(&self) -> usize {
        self.info.get().history.min(HISTORY_LIMIT)
    }
    fn offset(&self) -> usize {
        self.info.get().offset.min(HISTORY_LIMIT)
    }
    fn cursor(&self) -> (usize, i32) {
        let info = self.info.get();
        (info.x.into(), info.y.into())
    }
    fn wrap_pending(&self) -> bool {
        self.info.get().wrap
    }
    fn alternate(&self) -> bool {
        self.info.get().alternate
    }
    fn wraps(&self, line: i32) -> bool {
        let row = self.info.get().history as i64 + i64::from(line);
        unsafe { gladtermvt_wraps(self.vt, row as u32) }
    }

    // The library reads fast only what is in view. Move the view over the rows
    // and put it back. No output can come in between.
    fn rows(&self, lines: Range<i32>, visit: &mut dyn FnMut(i32, &Row) -> bool) {
        let info = self.info.get();
        let mut row = Row::default();
        let mut top = -(info.offset as i32);
        let mut line = lines.start;
        'all: while line < lines.end {
            if !(top..top + i32::from(info.rows)).contains(&line) {
                top = line.min(0);
                unsafe { gladtermvt_view(self.vt, -top as usize) }
            }
            let mut failed = unsafe { gladtermvt_read(self.vt) } != 0;
            for y in 0..info.rows {
                let at = top + i32::from(y);
                if at >= lines.end {
                    break 'all;
                }
                if at < line {
                    failed = failed || unsafe { gladtermvt_skip_row(self.vt) } != 0;
                    continue;
                }
                failed = failed || self.fill(y, &mut row).is_err();
                if failed {
                    // Without memory the rest looks empty. Callers count on
                    // every row.
                    let blank = Cell {
                        width: 1,
                        ..Cell::default()
                    };
                    row.clear();
                    row.cells.resize(info.cols.into(), blank);
                }
                if !visit(at, &row) {
                    break 'all;
                }
            }
            line = top + i32::from(info.rows);
        }
        if top != -(info.offset as i32) {
            unsafe { gladtermvt_view(self.vt, info.offset) }
        }
    }
}

impl Vt for Ghostty {
    type Mark = Rc<Tracked>;
    /// `CSI 2 J` alone would erase the text, but it also colors the ground.
    const CLEAR: &[u8] = b"\x1b[22J\x1b[2J";

    fn open(size: Size, replies: Replies) -> io::Result<Self> {
        let effects = Rc::new(Effects {
            replies,
            own: RefCell::new(None),
        });
        let defaults = Box::new(std::array::from_fn(palette));
        let mut vt = ptr::null_mut();
        // SAFETY: new copies the colors and keeps only the stable context
        // pointer. On failure it frees any partially initialized handles.
        check(unsafe {
            gladtermvt_new(
                &mut vt,
                size.0,
                size.1,
                defaults.as_ptr(),
                Rc::as_ptr(&effects).cast(),
                reply,
            )
        })?;
        let vt = Self {
            tracked: Rc::new(Tracked(unsafe { gladtermvt_track(vt, 0) })),
            vt,
            effects,
            info: Slot::default(),
            defaults,
            colors: Vec::new(),
        };
        vt.refresh();
        Ok(vt)
    }

    fn mark(&mut self, line: i32) -> Self::Mark {
        if Rc::strong_count(&self.tracked) == 1 {
            unsafe { gladtermvt_track_again(self.vt, self.tracked.0, line as u16) }
        } else {
            self.tracked = Rc::new(Tracked(unsafe { gladtermvt_track(self.vt, line as u16) }));
        }
        self.tracked.clone()
    }

    fn find(&self, mark: &Self::Mark, _from: i32) -> Option<i32> {
        let row = unsafe { gladtermvt_tracked(mark.0) };
        (row >= 0).then(|| (row - self.info.get().history as i64) as i32)
    }

    fn write(&mut self, data: &[u8], line: i32) -> (Self::Mark, Option<i32>) {
        let mark = self.mark(line);
        let alternate = self.alternate();
        let moved = self.moved(data, line);
        self.print(data);
        self.follow_modes(data);
        self.refresh();
        if self.alternate() != alternate {
            return (mark, None);
        }
        let now = moved.or_else(|| self.find(&mark, line));
        // A view of rows that no longer count moves on with the history.
        if self.info.get().offset > HISTORY_LIMIT {
            self.scroll(0)
        }
        (mark, now)
    }

    fn resize(&mut self, size: Size) -> io::Result<()> {
        let info = self.info.get();
        let (x, y) = self.cursor();
        // The library decides by the cursor which rows come or go. Moving the
        // cursor would forget a pending wrap.
        if info.y + 1 >= info.rows || info.alternate || info.wrap {
        } else if size.1 < info.rows {
            // It would keep text below the cursor, such as a menu, and move the
            // prompt above it to the history. Cut the rows at the bottom.
            let first = size.1.max(info.y + 1);
            self.erase(&format!("\x1b[{};1H\x1b[J", first + 1));
            if info.offset == 0 {
                // It also keeps the row where the view stood last, even an empty
                // one below the cursor. Leave that in the history.
                self.scroll(1);
                self.scroll(-1);
            }
        } else if size.1 > info.rows {
            // It fills a taller screen from the history only while the cursor is
            // on the last row.
            self.move_to((x, i32::from(info.rows) - 1));
            let result = self.change_size(info.cols, size.1);
            let back = info.history.saturating_sub(self.info.get().history);
            self.move_to((x, y + back as i32));
            result?
        }
        self.change_size(size.0, size.1)
    }

    fn raise(&mut self, rows: u16) {
        let (x, y) = self.cursor();
        let feeds = "\n".repeat(rows.into());
        // A new size has removed the margins.
        self.erase(&format!("\x1b[{};1H{feeds}", self.size().1));
        self.move_to((x, (y - i32::from(rows)).max(0)));
    }

    fn scroll(&mut self, delta: i32) {
        let offset = (self.offset() as i64 + i64::from(delta)).clamp(0, self.history() as i64);
        unsafe { gladtermvt_view(self.vt, offset as usize) }
        self.refresh()
    }

    fn clear_history(&mut self) -> io::Result<()> {
        let result = check(unsafe { gladtermvt_clear_history(self.vt) });
        self.refresh();
        result
    }

    fn compact(&mut self) -> bool {
        unsafe { gladtermvt_compact(self.vt) }
    }

    fn mode(&self, number: u16) -> bool {
        unsafe { gladtermvt_mode(self.vt, number, false) }
    }

    fn inserts(&self) -> bool {
        unsafe { gladtermvt_mode(self.vt, 4, true) }
    }

    fn forget_keyboard(&mut self) {
        // Mode 47 shows the other screen for a moment and clears nothing.
        let (there, back) = if self.alternate() {
            ('l', 'h')
        } else {
            ('h', 'l')
        };
        self.feed(format!("\x1b[<99u\x1b[?47{there}\x1b[<99u\x1b[?47{back}").as_bytes());
        self.refresh();
    }

    fn keyboard(&self) -> u8 {
        unsafe { gladtermvt_keyboard(self.vt) }
    }

    fn cursor_style(&self) -> (Option<Shape>, bool) {
        // The numbers of GhosttyCursorStyle.
        let shape = match unsafe { gladtermvt_cursor(self.vt) } {
            0 => Some(Shape::Beam),
            1 => Some(Shape::Block),
            2 => Some(Shape::Underline),
            _ => None,
        };
        (shape, self.mode(12))
    }

    fn color(&self, index: usize) -> Option<Color> {
        self.colors.get(index).copied().flatten()
    }

    fn recolored(&mut self) {
        let (mut colors, mut set) = ([Color::default(); 259], [false; 259]);
        unsafe {
            gladtermvt_colors(
                self.vt,
                self.defaults.as_ptr(),
                colors.as_mut_ptr(),
                set.as_mut_ptr(),
            )
        }
        self.colors.clear();
        if set.contains(&true) {
            let colors = colors.iter().zip(set);
            self.colors
                .extend(colors.map(|(color, set)| set.then_some(*color)));
        }
    }

    fn move_to(&mut self, (x, y): (usize, i32)) {
        self.plainly(&format!("\x1b[{};{}H", y + 1, x + 1))
    }

    // Only output can change cells, so print the characters of the picture and
    // restore everything that this uses.
    fn draw(&mut self, strip: Strip) {
        let info = self.info.get();
        let mut pen = Cell::default();
        unsafe { gladtermvt_pen(self.vt, &mut pen) }
        let mut cols = strip.cols;
        if self.mode(69) {
            // Text that starts left of the right margin wraps there.
            let room = self.margins('s').1 + 1 - strip.x as i32;
            if room > 0 {
                cols = cols.min(room as usize)
            }
        }
        let mut grounds = vec![pen.bg; cols];
        if strip.keep {
            self.rows(strip.line..strip.line + 1, &mut |_, row| {
                let cells = row.cells[strip.x..].iter();
                grounds = cells.map(|cell| cell.bg).take(cols).collect();
                false
            });
        }
        let rgb = |n: u32| {
            let [_, r, g, b] = n.to_be_bytes();
            (r, g, b)
        };
        let mut text = format!("\x1b[{};{}H", strip.line + 1, strip.x + 1);
        let mut last = None;
        for (col, bg) in grounds.into_iter().enumerate() {
            if last != Some(bg) {
                sgr(
                    &mut text,
                    (crate::screen::vt::Paint::rgb(rgb(strip.id).into()), bg, 0),
                );
                let (r, g, b) = rgb(strip.row);
                write!(text, "\x1b[58;2;{r};{g};{b}m").unwrap();
                last = Some(bg);
            }
            text.push(cells::sixel(col as u32));
        }
        sgr(&mut text, (pen.fg, pen.bg, pen.style));
        for (bit, code) in [(8, 5), (style::HIDDEN, 8), (128, 53)] {
            if pen.has(bit) {
                write!(text, "\x1b[{code}m").unwrap();
            }
        }
        match pen.under.ink() {
            Ink::Default => {}
            Ink::Index(i) => write!(text, "\x1b[58;5;{i}m").unwrap(),
            Ink::Rgb([r, g, b]) => write!(text, "\x1b[58;2;{r};{g};{b}m").unwrap(),
        }
        write!(text, "\x1b[{};{}H", info.y + 1, info.x + 1).unwrap();
        self.plainly(&text);
    }

    // Rows of the history cannot change, so pictures there wrap with their rows.
    fn crop(&mut self, cols: usize) {
        let info = self.info.get();
        let mut text = String::new();
        self.rows(0..info.rows.into(), &mut |y, row| {
            let sixel = |cell: &Cell| is_picture(cell.ch()) && cell.ch() != cells::PLACEHOLDER;
            for (x, cell) in row.cells.iter().enumerate().skip(cols) {
                if sixel(cell) {
                    write!(text, "\x1b[{};{}H\x1b[X", y + 1, x + 1).unwrap();
                }
            }
            true
        });
        if !text.is_empty() {
            self.erase(&text)
        }
    }
}

impl Ghostty {
    fn change_size(&self, cols: u16, rows: u16) -> io::Result<()> {
        let result = check(unsafe { gladtermvt_resize(self.vt, cols, rows) });
        self.refresh();
        result
    }

    /// Run commands that erase cells, without the background of the next text.
    fn erase(&self, commands: &str) {
        let info = self.info.get();
        let mut pen = Cell::default();
        unsafe { gladtermvt_pen(self.vt, &mut pen) }
        let mut text = format!("\x1b[49m{commands}");
        match pen.bg.ink() {
            Ink::Default => {}
            Ink::Index(i) => write!(text, "\x1b[48;5;{i}m").unwrap(),
            Ink::Rgb([r, g, b]) => write!(text, "\x1b[48;2;{r};{g};{b}m").unwrap(),
        }
        write!(text, "\x1b[{};{}H", info.y + 1, info.x + 1).unwrap();
        self.plainly(&text);
    }

    /// Write with absolute positions and without inserting.
    fn plainly(&self, text: &str) {
        let (origin, inserts) = (self.mode(6), self.inserts());
        self.set_mode(6, false);
        unsafe { gladtermvt_set_mode(self.vt, 4, true, false) }
        self.feed(text.as_bytes());
        self.set_mode(6, origin);
        unsafe { gladtermvt_set_mode(self.vt, 4, true, inserts) }
        self.refresh();
    }
}
