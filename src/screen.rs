use alacritty_terminal::{
    Term,
    event::{Event, EventListener, WindowSize},
    grid::Dimensions,
    index::{Column, Line},
    term::{Config, Osc52, TermMode as M, cell::Flags as F},
    vte::ansi::{Color, Processor, Rgb},
};
use serde::Serialize;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    io,
    rc::Rc,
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

    pub fn winsize(self) -> rustix_openpty::rustix::termios::Winsize {
        rustix_openpty::rustix::termios::Winsize {
            ws_row: self.1,
            ws_col: self.0,
            ws_xpixel: self.0 * 9,
            ws_ypixel: self.1 * 19,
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
    pub queue: Rc<RefCell<VecDeque<u8>>>,
    pub size: Rc<Cell<Size>>,
    pub overflow: Rc<Cell<bool>>,
}

impl EventListener for Replies {
    fn send_event(&self, event: Event) {
        let Size(num_cols, num_lines) = self.size.get();
        let data = match event {
            Event::PtyWrite(s) => s,
            Event::TextAreaSizeRequest(f) => f(WindowSize {
                num_cols,
                num_lines,
                cell_width: 9,
                cell_height: 19,
            }),
            Event::ColorRequest(i, f) => f(palette(i)),
            _ => return,
        };
        let mut queue = self.queue.borrow_mut();
        if queue.len() + data.len() > MAX_PENDING {
            self.overflow.set(true);
        } else {
            queue.extend(data.as_bytes());
        }
    }
}

pub const MAX_PENDING: usize = 256 * 1024;
pub struct Screen {
    pub vt: Term<Replies>,
    parser: Processor,
}

impl Screen {
    pub fn new(size: Size) -> (Self, Replies) {
        let replies = Replies {
            size: Rc::new(Cell::new(size)),
            queue: Default::default(),
            overflow: Default::default(),
        };
        let config = Config {
            scrolling_history: 1000,
            osc52: Osc52::Disabled,
            ..Default::default()
        };
        let vt = Term::new(config, &size, replies.clone());
        (
            Self {
                vt,
                parser: Processor::new(),
            },
            replies,
        )
    }

    pub fn advance(&mut self, data: &[u8]) {
        self.parser.advance(&mut self.vt, data);
    }

    pub fn sync_deadline(&self) -> Option<std::time::Instant> {
        self.parser.sync_timeout().sync_timeout()
    }

    pub fn flush(&mut self) {
        self.parser.stop_sync(&mut self.vt);
    }

    fn color(&self, c: Color) -> Rgb {
        let i = match c {
            Color::Spec(rgb) => return rgb,
            Color::Named(n) => n as usize,
            Color::Indexed(i) => i as usize,
        };
        self.vt.colors()[i].unwrap_or_else(|| palette(i))
    }

    pub fn frame(&self, seq: u64, exit: Option<String>) -> Frame {
        let grid = self.vt.grid();
        let m = self.vt.mode();
        let modes = [
            (M::APP_CURSOR, "app_cursor"),
            (M::ALT_SCREEN, "alt"),
            (M::BRACKETED_PASTE, "bracketed"),
            (M::MOUSE_REPORT_CLICK, "mouse_click"),
            (M::MOUSE_DRAG, "mouse_drag"),
            (M::MOUSE_MOTION, "mouse_motion"),
            (M::SGR_MOUSE, "sgr_mouse"),
            (M::FOCUS_IN_OUT, "focus"),
            (M::ALTERNATE_SCROLL, "alternate_scroll"),
        ]
        .into_iter()
        .filter_map(|(flag, name)| m.contains(flag).then_some(name))
        .collect();
        let p = grid.cursor.point;
        let offset = grid.display_offset();
        let cols = grid.columns();
        let rows = grid.screen_lines();
        let cursor = (m.contains(M::SHOW_CURSOR) && offset == 0).then_some((p.column.0, p.line.0));
        let mut wraps = vec![];
        let mut lines = Vec::with_capacity(rows);
        for y in 0..rows {
            let row = &grid[Line(y as i32 - offset as i32)];
            if row[Column(cols - 1)].flags.contains(F::WRAPLINE) {
                wraps.push(y);
            }
            let mut line: Vec<Run> = vec![];
            let mut previous = None;
            for x in 0..cols {
                let c = &row[Column(x)];
                let f = c.flags;
                if f.intersects(F::WIDE_CHAR_SPACER | F::LEADING_WIDE_CHAR_SPACER) {
                    continue;
                }
                let (fg, bg) = if f.contains(F::INVERSE) {
                    (c.bg, c.fg)
                } else {
                    (c.fg, c.bg)
                };
                let style = u8::from(f.contains(F::BOLD))
                    + 2 * u8::from(f.contains(F::ITALIC))
                    + 4 * u8::from(f.intersects(F::ALL_UNDERLINES))
                    + 8 * u8::from(f.contains(F::STRIKEOUT));
                let width = if f.contains(F::WIDE_CHAR) { 2 } else { 1 };
                let key = (fg, bg, style);
                let ch = if f.contains(F::HIDDEN) || c.c.is_control() {
                    ' '
                } else {
                    c.c
                };
                let simple = ch.is_ascii() && width == 1 && c.zerowidth().is_none();
                if simple && previous == Some(key) {
                    let last = line.last_mut().unwrap();
                    last.1.push(ch);
                    last.5 += 1;
                } else {
                    let mut text = ch.to_string();
                    if !f.contains(F::HIDDEN)
                        && let Some(chars) = c.zerowidth()
                    {
                        text.extend(chars);
                    }
                    line.push((
                        x,
                        text,
                        hex(self.color(fg)),
                        hex(self.color(bg)),
                        style,
                        width,
                    ));
                }
                previous = simple.then_some(key);
            }
            if let Some((_, s, _, bg, 0, w)) = line.last_mut()
                && !row[Column(cols - 1)].flags.contains(F::WRAPLINE)
                && bg == "#10151e"
                && s.is_ascii()
            {
                s.truncate(s.trim_end_matches(' ').len());
                *w = s.len();
                if s.is_empty() {
                    line.pop();
                }
            }
            lines.push(line);
        }
        Frame {
            seq,
            cols,
            rows,
            offset,
            history: grid.history_size(),
            cursor,
            modes,
            lines,
            wraps,
            exit,
        }
    }
}

type Run = (usize, String, String, String, u8, usize);
#[derive(Serialize)]
pub struct Frame {
    seq: u64,
    cols: usize,
    rows: usize,
    offset: usize,
    history: usize,
    cursor: Option<(usize, i32)>,
    modes: Vec<&'static str>,
    lines: Vec<Vec<Run>>,
    wraps: Vec<usize>,
    exit: Option<String>,
}

fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}
fn palette(i: usize) -> Rgb {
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

    #[test]
    fn cursor_and_display_are_independent_of_read_boundaries() {
        let data = "中e\u{301}\x1b[34m!\x1b[0m\x1b[6n".as_bytes();
        for split in 0..=data.len() {
            let (mut screen, replies) = Screen::new(Size(8, 2));
            screen.advance(&data[..split]);
            screen.advance(&data[split..]);
            let frame = screen.frame(1, None);
            assert_eq!(frame.cursor, Some((4, 0)));
            assert_eq!(frame.lines[0][1].1, "e\u{301}");
            assert_eq!(frame.lines[0][2].2, "#82aaff");
            assert_eq!(replies.queue.borrow().as_slices().0, b"\x1b[1;5R");
        }
    }

    #[test]
    fn space_before_wrapped_wide_character_is_not_a_spacer() {
        for first in ["hello", "hello "] {
            let (mut screen, _) = Screen::new(Size(6, 2));
            screen.advance(format!("{first}中").as_bytes());
            let frame = screen.frame(1, None);
            assert_eq!(frame.wraps, [0]);
            assert_eq!(frame.lines[0][0].1, first);
            assert_eq!(frame.lines[1][0].1, "中");
        }
    }

    #[test]
    fn concealed_text_and_clipboard_queries_are_not_exported() {
        let (mut screen, replies) = Screen::new(Size(20, 2));
        screen.advance(b"\x1b[8msecret\x1b[0m!\x1b]52;c;?\x07");
        let frame = screen.frame(1, None);
        assert_eq!(frame.lines[0][0].1, "      !");
        assert!(replies.queue.borrow().is_empty());
    }
}
