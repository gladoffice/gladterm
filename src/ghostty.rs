//! One libghostty-vt instance per PTY, pinned to its owning event loop.
//! The C side owns the iterator lifetimes. All snapshots passed up are owned.
use crate::screen::{Frame, FrameColor, Replies, Run, Screen, Size, TURN, palette, trim_line};
use std::{
    cell::Cell,
    ffi::c_void,
    io, ptr,
    rc::Rc,
    slice, str,
    time::{Duration, Instant},
};

type Handle = *mut c_void;
type Color = [u8; 3];

// These two records match native/ghostty.c, not the underlying Zig layout.
#[repr(C)]
#[derive(Default)]
struct Meta {
    history: usize,
    offset: usize,
    cols: u16,
    rows: u16,
    x: u16,
    y: u16,
    cursor: bool,
    alternate: bool,
    modes: [bool; 9],
}

#[repr(C)]
#[derive(Default)]
struct Glyph {
    fg: Color,
    bg: Color,
    style: u8,
    width: u8,
    ptr: *const u8,
    len: usize,
}

unsafe extern "C" {
    fn gladtermvt_reports_focus(vt: Handle) -> bool;
    fn gladtermvt_new(
        out: *mut Handle,
        cols: u16,
        rows: u16,
        colors: *const Color,
        context: *const c_void,
        reply: extern "C" fn(*const c_void, *const u8, usize),
        hold: extern "C" fn(*const c_void, bool),
    ) -> i32;
    fn gladtermvt_free(vt: Handle);
    fn gladtermvt_write(vt: Handle, data: *const u8, len: usize);
    fn gladtermvt_flush(vt: Handle);
    fn gladtermvt_resize(vt: Handle, cols: u16, rows: u16) -> i32;
    fn gladtermvt_scroll(vt: Handle, delta: i32);
    fn gladtermvt_clear_scrollback(vt: Handle) -> i32;
    fn gladtermvt_offset(vt: Handle) -> usize;
    fn gladtermvt_frame(vt: Handle, held: bool, out: *mut Meta) -> i32;
    fn gladtermvt_row(vt: Handle, wrap: *mut bool) -> i32;
    fn gladtermvt_cell(vt: Handle, glyph: *mut Glyph) -> i32;
}

struct Effects {
    replies: Replies,
    deadline: Cell<Option<Instant>>,
}

// SAFETY: libghostty invokes these synchronously with the pointer from new().
// The Rc outlives the terminal, and the callback only borrows its payload.
extern "C" fn reply(context: *const c_void, bytes: *const u8, len: usize) {
    let effects = unsafe { &*context.cast::<Effects>() };
    effects
        .replies
        .push(unsafe { slice::from_raw_parts(bytes, len) });
}

extern "C" fn hold(context: *const c_void, held: bool) {
    let effects = unsafe { &*context.cast::<Effects>() };
    effects
        .deadline
        .set(held.then(|| Instant::now() + Duration::from_millis(150)));
}

fn check(result: i32) -> io::Result<()> {
    match result {
        0 => Ok(()),
        code => Err(io::Error::other(format!("libghostty-vt error {code}"))),
    }
}

pub struct Ghostty {
    vt: Handle,
    effects: Rc<Effects>,
    /// Output that waits for another turn.
    later: Vec<u8>,
}

/// How much to parse before a look at the clock. One command can repeat a
/// character 65535 times or fill the screen (DECALN). Stop behind everything
/// that could be the end of the first or the start of the second.
fn step(data: &[u8]) -> usize {
    let data = &data[..data.len().min(4096)];
    if memchr::memchr(27, data).is_none() {
        return data.len();
    }
    memchr::memchr2_iter(b'b', b'#', data)
        .find(|&i| i == 0 || !matches!(data[i - 1], b' '..=b'/' | b':'..=b'~'))
        .map_or(data.len(), |i| i + 1)
}

impl Drop for Ghostty {
    fn drop(&mut self) {
        unsafe { gladtermvt_free(self.vt) }
    }
}

impl Ghostty {
    pub fn new(size: Size, replies: Replies) -> io::Result<Self> {
        let effects = Rc::new(Effects {
            replies,
            deadline: Cell::new(None),
        });
        let colors: [Color; 258] = std::array::from_fn(|i| {
            let c = palette(i);
            [c.r, c.g, c.b]
        });
        let mut vt = ptr::null_mut();
        // SAFETY: new copies the colors and keeps only the stable context
        // pointer. On failure it frees any partially initialized handles.
        check(unsafe {
            gladtermvt_new(
                &mut vt,
                size.0,
                size.1,
                colors.as_ptr(),
                Rc::as_ptr(&effects).cast(),
                reply,
                hold,
            )
        })?;
        Ok(Self {
            vt,
            effects,
            later: Vec::new(),
        })
    }

    fn line(&mut self, cols: u16, wrap: bool) -> io::Result<Vec<Run>> {
        let mut line: Vec<Run> = Vec::new();
        let mut previous = None;
        for x in 0..cols {
            let mut glyph = Glyph::default();
            check(unsafe { gladtermvt_cell(self.vt, &mut glyph) })?;
            if glyph.width == 0 {
                continue;
            }
            let text = if glyph.len == 0 {
                " "
            } else {
                // SAFETY: the C scratch buffer lasts until the next cell.
                // Copy it into the run before advancing the iterator.
                let bytes = unsafe { slice::from_raw_parts(glyph.ptr, glyph.len) };
                let s = str::from_utf8(bytes).map_err(io::Error::other)?;
                if s.starts_with(char::is_control) {
                    " "
                } else {
                    s
                }
            };
            let key = (glyph.fg, glyph.bg, glyph.style);
            let simple = glyph.width == 1 && text.len() == 1;
            if simple && previous == Some(key) {
                let last = line.last_mut().unwrap();
                last.1.push_str(text);
                last.5 += 1;
            } else {
                line.push((
                    x.into(),
                    text.to_owned(),
                    FrameColor(glyph.fg, None),
                    FrameColor(glyph.bg, None),
                    glyph.style,
                    glyph.width.into(),
                ));
            }
            previous = simple.then_some(key);
        }
        trim_line(&mut line, wrap, None);
        Ok(line)
    }
}

impl Screen for Ghostty {
    fn reports_focus(&self) -> bool {
        unsafe { gladtermvt_reports_focus(self.vt) }
    }

    fn behind(&self) -> bool {
        !self.later.is_empty()
    }

    fn feed(&mut self, data: &[u8]) {
        if self.behind() && !data.is_empty() {
            return self.later.extend_from_slice(data);
        }
        let start = Instant::now();
        let later = std::mem::take(&mut self.later);
        let mut rest = if later.is_empty() { data } else { &later };
        while !rest.is_empty() {
            let (part, next) = rest.split_at(step(rest));
            unsafe { gladtermvt_write(self.vt, part.as_ptr(), part.len()) }
            rest = next;
            if !rest.is_empty() && start.elapsed() >= TURN {
                break;
            }
        }
        self.later.extend_from_slice(rest)
    }

    fn sync_deadline(&self) -> Option<Instant> {
        self.effects.deadline.get()
    }

    fn flush(&mut self) {
        if self.effects.deadline.take().is_some() {
            // Set the mode directly. Injecting an escape sequence would
            // corrupt an in-progress UTF-8 character or control string.
            unsafe { gladtermvt_flush(self.vt) }
        }
    }

    fn resize(&mut self, size: Size) -> io::Result<()> {
        check(unsafe { gladtermvt_resize(self.vt, size.0, size.1) })
    }

    fn scroll(&mut self, delta: i32) {
        unsafe { gladtermvt_scroll(self.vt, delta) }
    }

    fn clear_scrollback(&mut self) -> io::Result<()> {
        check(unsafe { gladtermvt_clear_scrollback(self.vt) })
    }

    fn offset(&self) -> usize {
        unsafe { gladtermvt_offset(self.vt) }
    }

    fn frame(&mut self, seq: u64, exit: Option<String>) -> io::Result<Frame> {
        let mut meta = Meta::default();
        check(unsafe { gladtermvt_frame(self.vt, self.sync_deadline().is_some(), &mut meta) })?;
        let mut lines = Vec::with_capacity(meta.rows.into());
        let mut wraps = Vec::new();
        for y in 0..meta.rows {
            let mut wrap = false;
            check(unsafe { gladtermvt_row(self.vt, &mut wrap) })?;
            if wrap {
                wraps.push(y.into());
            }
            lines.push(self.line(meta.cols, wrap)?);
        }
        let mut modes: Vec<_> = [
            "app_cursor",
            "bracketed",
            "mouse_click",
            "mouse_drag",
            "mouse_motion",
            "sgr_mouse",
            "focus",
            "alternate_scroll",
            "sgr_pixels",
        ]
        .into_iter()
        .zip(meta.modes)
        .filter_map(|(name, set)| set.then_some(name))
        .collect();
        if meta.alternate {
            modes.push("alt");
        }
        Ok(Frame {
            terminal: Default::default(),
            pictures: Vec::new(),
            seq,
            cols: meta.cols.into(),
            rows: meta.rows.into(),
            offset: meta.offset,
            history: meta.history,
            evicted: 0,
            cursor: meta.cursor.then_some((meta.x.into(), meta.y.into())),
            modes,
            lines,
            wraps,
            exit,
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::screen::{Engine, Size};

    #[test]
    fn held_frame_is_exact_even_when_menu_and_prompt_are_in_one_read() {
        let (mut screen, _) = Engine::Ghostty.open(Size(20, 3)).unwrap();
        screen.advance(b"Compose\x1b[?2026h\x1b[?1049h\x1b[?2004h\x1b[HChoose");
        let held = screen.frame(1, None).unwrap();
        assert_eq!(held.lines[0][0].1, "Compose");
        assert_eq!(held.cursor, Some((7, 0)));
        assert!(!held.modes.contains(&"bracketed"));
        assert!(!held.modes.contains(&"alt"));
        let deadline = screen.sync_deadline().unwrap();
        screen.advance(b"\x1b[?2026h 1/2");
        assert_eq!(screen.sync_deadline(), Some(deadline));
        assert_eq!(screen.frame(1, None).unwrap(), held);
        screen.advance(b"\x1b[?2026l");
        let next = screen.frame(2, None).unwrap();
        assert_eq!(next.lines[0][0].1, "Choose 1/2");
        assert!(next.modes.contains(&"bracketed"));
        assert!(next.modes.contains(&"alt"));
        assert_eq!(screen.sync_deadline(), None);
    }

    #[test]
    fn timeout_does_not_inject_bytes_into_split_text() {
        let (mut screen, replies) = Engine::Ghostty.open(Size(20, 3)).unwrap();
        screen.advance(b"\x1b[?2026hA\xe4\xb8");
        screen.flush();
        screen.advance(b"\xad\x1b[6n\x1b[18t");
        let next = screen.frame(1, None).unwrap();
        assert_eq!(next.lines[0][1].1, "中");
        assert_eq!(next.cursor, Some((3, 0)));
        assert_eq!(
            replies.queue.borrow_mut().make_contiguous(),
            b"\x1b[1;4R\x1b[8;3;20t"
        );
        screen.advance(b"\x1b[?2026hB");
        screen.resize(Size(24, 4)).unwrap();
        assert_eq!(screen.sync_deadline(), None);
        assert_eq!(screen.frame(2, None).unwrap().lines[0][2].1, "B");
    }

    #[test]
    fn deccolm_uses_the_engine_grid_after_a_program_changes_width() {
        let (mut screen, _) = Engine::Ghostty.open(Size(20, 3)).unwrap();
        screen.advance(b"\x1b[?40h\x1b[?3h\x1b[1;132H!");
        let wide = screen.frame(1, None).unwrap();
        assert_eq!(wide.cols, 132);
        assert!(wide.lines[0][0].1.ends_with("!"));
        screen.advance(b"\x1b[?3lX");
        let narrow = screen.frame(2, None).unwrap();
        assert_eq!(narrow.cols, 80);
        assert_eq!(narrow.lines[0][0].1, "X");
    }

    #[test]
    fn viewport_is_limited_even_between_whole_page_evictions() {
        let (mut screen, _) = Engine::Ghostty.open(Size(80, 5)).unwrap();
        for n in 0..4200 {
            screen.advance(format!("row-{n:04}\r\n").as_bytes());
        }
        screen.scroll(4200);
        let oldest = screen.frame(1, None).unwrap();
        assert_eq!((oldest.history, oldest.offset), (4000, 4000));
        assert_eq!(oldest.lines[0][0].1, "row-0196");
        assert!(oldest.cursor.is_none());
        screen.advance(b"live\r\n");
        assert_eq!(screen.frame(2, None).unwrap().lines[0][0].1, "row-0197");
        screen.advance(b"more\r\n\x1b[?2026hpartial");
        let held = screen.frame(3, None).unwrap();
        assert_eq!((held.history, held.offset), (4000, 4000));
        assert_eq!(held.lines[0][0].1, "row-0198");
        screen.advance(b"\x1b[?2026l");
        screen.scroll(i32::MIN);
        let live = screen.frame(4, None).unwrap();
        assert_eq!(live.lines[2][0].1, "live");
        assert_eq!(live.offset, 0);
    }
}
