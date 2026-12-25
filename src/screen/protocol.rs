use super::{
    Alacritty, CHANGES, Change, Column, Copied, Dimensions, Glyph, HISTORY_LIMIT, Line, M, Screen,
    Scroll, TURN, graphics, notices::Effect, reports,
};
use crate::{
    overview::State,
    sixel,
    terminal::{CELL, Terminal},
};
use base64::prelude::*;
use std::time::Instant;

const COPY: &[u8] = b"\x1b]52;";
/// The longest OSC 52 command, about 768 KiB of text.
const COPY_BYTES: usize = 1024 * 1024;
/// One more would panic in alacritty_terminal.
const KEYBOARD_MODES: usize = 4096;
const MAX_TITLE: usize = 512;
const END_UPDATE: &[u8] = b"\x1b[?2026l";
/// Written cells and read bytes between two looks at the clock.
/// Tests take a turn for every command, so they all check how parsing goes on.
pub(super) const STEP: usize = if cfg!(test) { 1 } else { 16 * 1024 };

// Keep ANSI processing in vte. Only retain a fragmented string or a CSI whose
// final byte has not arrived. Ordinary text is handed over in contiguous runs.
#[derive(Default)]
pub(super) struct Scanner {
    escape: Vec<u8>,
    discard: bool,
    st: bool,
}

// Feed redraws to vte in batches. Only include complete numeric CSI commands
// that need no side effects in csi(). Keep private modes and erases of the
// display on the tracked path, even between two ordinary text runs.
fn redraw_prefix(data: &[u8]) -> usize {
    let mut start = 0;
    while let Some(i) = memchr::memchr(27, &data[start..]) {
        start += i;
        let Some(params) = data[start..].strip_prefix(b"\x1b[") else {
            return start;
        };
        let Some(n) = params
            .iter()
            .take(255)
            .position(|b| !matches!(b, b'0'..=b'9' | b';' | b':'))
        else {
            return start;
        };
        if !matches!(params[n], b'm' | b'A'..=b'H' | b'K' | b'd' | b'f') {
            return start;
        }
        start += 3 + n;
    }
    data.len()
}

/// Ends a call of `feed` after `TURN`. A few bytes can change every cell, so
/// count the work and look at the clock only now and then.
#[derive(Default)]
pub(super) struct Turn {
    pub(super) work: usize,
    start: Option<Instant>,
    over: bool,
}

impl Turn {
    fn ends(&mut self) -> bool {
        if self.work >= STEP {
            self.work = 0;
            let start = *self.start.get_or_insert_with(Instant::now);
            self.over = start.elapsed() >= TURN;
        }
        self.over
    }
}

impl Alacritty {
    pub(super) fn shift(&mut self, delta: i32, history: usize) {
        let alt = self.vt.mode().contains(M::ALT_SCREEN);
        if !alt {
            self.info.prompts.retain_mut(|y| {
                *y -= delta;
                *y >= -(history as i32)
            });
        }
        self.graphics.scroll(alt, delta, history)
    }

    // Rows rotate in place when history is full. Identify one by its cell
    // allocation so wrapped output counts too.
    pub(super) fn row(&self, line: i32) -> *const Glyph {
        &self.vt.grid()[Line(line)][Column(0)]
    }

    // How far a row that was at this line has moved up.
    pub(super) fn risen(&self, row: *const Glyph, line: i32) -> i32 {
        let depth = self.vt.grid().history_size() as i32;
        (0..=line + depth)
            .find(|n| std::ptr::eq(row, self.row(line - n)))
            .unwrap_or_default()
    }

    // Rows that moved up without staying in the history have left it.
    pub(super) fn count_evicted(&mut self, history: usize, delta: i32) {
        let depth = self.vt.grid().history_size() as i32;
        self.evicted += (history as i32 + delta - depth).max(0) as u64;
    }

    // Move the marks of the primary screen after a resize. Its old top row
    // still exists unless a new width replaced every row.
    pub(super) fn follow(&mut self, history: usize, top: Option<*const Glyph>) {
        let grid = self.vt.grid();
        let depth = grid.history_size();
        let line = top.and_then(|top| {
            (-(depth as i32)..grid.screen_lines() as i32)
                .rev()
                .find(|line| std::ptr::eq(top, self.row(*line)))
        });
        let delta = line.map_or(depth as i32 - history as i32, |line| -line);
        self.count_evicted(history, delta);
        self.shift(delta, depth)
    }

    pub(super) fn ansi(&mut self, data: &[u8]) {
        // Finish a character that an earlier read cut on its own. With more text
        // behind it, vte can lose the next byte.
        let rest = data.iter().position(|b| !matches!(b, 0x80..=0xbf));
        let (end, rest) = data.split_at(rest.unwrap_or(data.len()));
        // Text scrolls at most one row per byte. The old top row must still
        // be in the history afterwards. The alternate screen has none, so
        // pictures there can only follow less than one screen at a time.
        let rows = if self.graphics.active() && self.vt.mode().contains(M::ALT_SCREEN) {
            (self.vt.grid().screen_lines() - 1).max(1)
        } else {
            HISTORY_LIMIT
        };
        for part in end.chunks(rows).chain(rest.chunks(rows)) {
            self.ansi_part(part)
        }
    }

    fn ansi_part(&mut self, data: &[u8]) {
        let grid = self.vt.grid();
        let history = grid.history_size();
        let offset = grid.display_offset();
        let bottom = grid.screen_lines() as i32 - 1;
        let alt = self.vt.mode().contains(M::ALT_SCREEN);
        // Reverse index, insert line and scroll down carry the bottom row to
        // the top. They never change the history.
        let down = match data {
            [27, b'M'] => true,
            [27, b'[', params @ .., b'L' | b'T'] => !params.iter().any(u8::is_ascii_alphabetic),
            _ => false,
        };
        // Scrolling reuses the top row of the alternate screen.
        let line = if alt && !down { bottom } else { 0 };
        let row = self.row(line);
        self.parser.advance(&mut self.vt, self.osc.apply(data));
        if self.vt.mode().contains(M::ALT_SCREEN) != alt {
            if !alt {
                self.primary = (history, Some(row));
                return;
            }
            self.graphics.leave_alternate();
            let (history, top) = self.primary;
            if top.is_none() && self.vt.grid().history_size() == HISTORY_LIMIT {
                // A new width moved these by an unknown number of rows.
                self.info.prompts.clear();
                self.graphics.clear(false, false);
                self.graphics.clear(false, true);
            }
            self.follow(history, top);
            return;
        }
        let depth = self.vt.grid().history_size();
        let delta = if !down {
            self.risen(row, line)
        } else if alt {
            (0..=bottom)
                .find(|n| std::ptr::eq(row, self.row(*n)))
                .map_or(0, |n| -n)
        } else {
            0
        };
        if !alt && history <= depth {
            self.count_evicted(history, delta)
        }
        if delta != 0 || history > depth {
            self.shift(delta, depth)
        }
        // Rows that scroll below fixed ones never reach the history. The library
        // still moves a view of earlier output, even beyond the first row.
        let moved = self.vt.grid().display_offset() as i32;
        let view = (offset as i32 + delta).min(depth as i32);
        if offset > 0 && moved > view {
            self.vt.scroll_display(Scroll::Delta(view - moved))
        }
    }

    /// Parse until the turn is over, and keep the rest in `update` and `later`.
    pub(super) fn parse(&mut self, mut data: &[u8]) {
        self.turn = Turn::default();
        loop {
            self.release();
            if self.turn.over {
                break;
            }
            if data.is_empty() {
                return;
            }
            data = if self.sync_deadline().is_some() {
                self.hold(data)
            } else {
                self.scan(data, false)
            }
        }
        self.later.extend_from_slice(data)
    }

    // Keep a synchronized update as raw bytes until it ends, so images and
    // marks meet the same screen as the text around them. vte only keeps the
    // deadline. Returns what follows the update.
    fn hold<'a>(&mut self, data: &'a [u8]) -> &'a [u8] {
        let old = self.held.len();
        self.held.extend_from_slice(data);
        let from = old.saturating_sub(END_UPDATE.len() - 1);
        let end = memchr::memmem::find(&self.held[from..], END_UPDATE)
            .map(|i| from + i + END_UPDATE.len());
        if end.is_none() && self.held.len() <= graphics::MAX_DATA {
            return &[];
        }
        let end = end.unwrap_or(self.held.len());
        self.held.truncate(end);
        self.end_update();
        &data[end - old..]
    }

    pub(super) fn end_update(&mut self) {
        self.parser.stop_sync(&mut self.vt);
        self.update = std::mem::take(&mut self.held)
    }

    fn release(&mut self) {
        if self.update.is_empty() {
            return;
        }
        let update = std::mem::take(&mut self.update);
        let rest = self.scan(&update[self.released..], true).len();
        if rest > 0 {
            self.released = update.len() - rest;
            self.update = update;
            return;
        }
        self.released = 0;
        // The held bytes can end by starting another update, which has no timer.
        self.parser.stop_sync(&mut self.vt);
    }

    // Returns the rest once an update starts or the turn is over. While
    // releasing an update, ignore a second start inside it.
    fn scan<'a>(&mut self, mut data: &'a [u8], releasing: bool) -> &'a [u8] {
        let mut scanner = std::mem::take(&mut self.scanner);
        let mut rest: &[u8] = &[];
        while let Some(&first) = data.first() {
            if self.sync_deadline().is_some() {
                if !releasing {
                    rest = data;
                    break;
                }
                self.parser.stop_sync(&mut self.vt);
            }
            if self.turn.ends() {
                rest = data;
                break;
            }
            if scanner.st {
                scanner.st = false;
                if first == b'\\' {
                    data = &data[1..];
                    continue;
                }
                scanner.escape.push(27);
            }
            if scanner.escape.is_empty() {
                let run = &data[..data.len().min(HISTORY_LIMIT)];
                let n = if self.info.prompts.is_empty() && !self.graphics.active() {
                    redraw_prefix(run)
                } else {
                    memchr::memchr(27, run).unwrap_or(run.len())
                };
                self.ansi(&run[..n]);
                // In insert mode every character moves the rest of its row.
                let each = if self.vt.mode().contains(M::INSERT) {
                    self.vt.grid().columns()
                } else {
                    1
                };
                self.turn.work += n * each + self.info.prompts.len();
                if n == run.len() {
                    data = &data[n..];
                    continue;
                }
                scanner.escape.push(27);
                data = &data[n + 1..];
                continue;
            }
            let buf = &mut scanner.escape;
            if buf.len() == 1 {
                if first == 27 {
                    data = &data[1..];
                    continue;
                }
                // vte runs or ignores these and still waits for the command.
                if matches!(first, 0x00..=0x17 | 0x19 | 0x1c..=0x1f | 0x7f..) {
                    if first < 0x20 {
                        self.ansi(&data[..1]);
                        self.turn.work += self.vt.grid().columns();
                    }
                    data = &data[1..];
                    continue;
                }
                buf.push(first);
                data = &data[1..];
                if !matches!(first, b'[' | b']' | b'_' | b'P') {
                    let bottom = (first == b'c').then(|| self.bottom());
                    if first == b'c' {
                        self.info = Terminal {
                            copies: self.info.copies,
                            ..Terminal::default()
                        };
                        self.graphics.reset();
                        self.reports.reset();
                        self.notices.reset();
                        self.pixel_mouse = false;
                        self.scheme = None;
                        self.progress.clear();
                        self.keyboards = Default::default();
                        self.primary = Default::default();
                    }
                    self.ansi(buf);
                    self.turn.work += match first {
                        b'c' | b'#' => self.area(),
                        _ => self.vt.grid().columns(),
                    };
                    if let Some(bottom) = bottom {
                        self.renumber(bottom)
                    }
                    buf.clear();
                }
                continue;
            }
            let csi = buf[1] == b'[';
            let n = if csi {
                data.iter()
                    .position(|c| matches!(c, 0x18 | 0x1a | 0x1b | 0x40..=0x7e))
            } else if buf[1] == b'P' {
                data.iter().position(|c| matches!(c, 0x18 | 0x1a | 0x1b))
            } else {
                data.iter()
                    .position(|c| matches!(c, 7 | 0x18 | 0x1a | 0x1b))
            };
            let count = n.unwrap_or(data.len());
            if !scanner.discard {
                let limit = if csi {
                    256
                } else if matches!(buf[1], b']' | b'P') && buf.len() + count > 65536 {
                    graphics::MAX_DATA + 2048
                } else {
                    65536
                };
                if buf.len() + count > limit {
                    scanner.discard = true
                } else {
                    buf.extend_from_slice(&data[..count]);
                    if buf.len() > 65536
                        && !buf.starts_with(b"\x1b]1337;File=")
                        && !(buf.starts_with(COPY) && buf.len() <= COPY_BYTES)
                        && !(buf[1] == b'P' && sixel::starts(&buf[2..]))
                    {
                        scanner.discard = true
                    }
                }
            }
            self.turn.work += count;
            data = &data[count..];
            let Some((&end, rest)) = data.split_first() else {
                break;
            };
            data = rest;
            if end == 27 {
                scanner.st = true
            }
            if !scanner.discard && !matches!(end, 0x18 | 0x1a) {
                match buf[1] {
                    b'[' if end != 27 => {
                        buf.push(end);
                        self.csi(buf);
                        self.turn.work += match end {
                            b'J' | b'L' | b'M' | b'S' | b'T' | b'b' | b'h' | b'l' | b'I' | b'Z' => {
                                self.area()
                            }
                            _ => self.vt.grid().columns(),
                        }
                    }
                    b']' => {
                        // Searching the marks of all prompts can cost the most.
                        self.turn.work += 64 + buf.len() + self.info.prompts.len();
                        self.osc_command(buf, end)
                    }
                    b'P' if end == 27 && sixel::starts(&buf[2..]) => self.sixel(&buf[2..]),
                    b'_' if end == 27 && buf.get(2) == Some(&b'G') => {
                        let body = &buf[3..];
                        let k = memchr::memchr(b';', body).unwrap_or(body.len());
                        if k <= 1024
                            && let Ok(head) = std::str::from_utf8(&body[..k])
                        {
                            self.graphic(head, body.get(k + 1..).unwrap_or_default())
                        }
                    }
                    _ => {}
                }
            }
            if buf.capacity() > 65536 {
                *buf = Vec::new()
            } else {
                buf.clear()
            }
            scanner.discard = false;
        }
        self.scanner = scanner;
        rest
    }

    fn csi(&mut self, data: &[u8]) {
        match &data[2..] {
            b">4;1m" => self.info.modify_keys = 1,
            b">4;2m" => self.info.modify_keys = 2,
            b">4m" | b">4;0m" | b">4n" => self.info.modify_keys = 0,
            b"?4m" => self
                .replies
                .push(format!("\x1b[>4;{}m", self.info.modify_keys).as_bytes()),
            b"?u" => self
                .replies
                .push(format!("\x1b[?{}u", self.keyboard()).as_bytes()),
            b"2J" | b"3J" => {
                let alt = self.vt.mode().contains(M::ALT_SCREEN);
                let history = data[2] == b'3';
                self.graphics.clear(alt, history);
                if !alt {
                    self.info.prompts.retain(|y| (*y >= 0) == history)
                }
                if history {
                    self.keep_numbers(|s| s.ansi(data));
                    self.sweep();
                } else {
                    self.ansi(data)
                }
            }
            // A VT220 with SIXEL and ANSI colors.
            b"c" | b"0c" => self.replies.push(b"\x1b[?62;4;22c"),
            b"16t" => self
                .replies
                .push(format!("\x1b[6;{};{}t", CELL.1, CELL.0).as_bytes()),
            // Every SIXEL picture has its own colors.
            b"?1070$p" => self.replies.push(b"\x1b[?1070;3$y"),
            [b'?', query @ .., b'S'] => {
                if let Ok(query) = std::str::from_utf8(query) {
                    self.graphics_limits(query)
                }
            }
            b"?80$p" | b"?8452$p" => {
                let mode = if data.len() == 7 { "80" } else { "8452" };
                let state = if self.graphics.mode(mode, None) == Some(true) {
                    1
                } else {
                    2
                };
                self.replies
                    .push(format!("\x1b[?{mode};{state}$y").as_bytes());
            }
            b"?1016$p" => {
                let state = if self.pixel_mouse { 1 } else { 2 };
                self.replies
                    .push(format!("\x1b[?1016;{state}$y").as_bytes())
            }
            b"?996n" => self.answer_scheme(),
            b"?2031$p" => {
                let state = if self.scheme.is_some() { 1 } else { 2 };
                self.replies
                    .push(format!("\x1b[?2031;{state}$y").as_bytes())
            }
            [b'?', modes @ .., end @ (b'h' | b'l')] => {
                let set = *end == b'h';
                for mode in modes.split(|b| *b == b';') {
                    let mode = std::str::from_utf8(mode).unwrap_or_default();
                    self.graphics.mode(mode, Some(set));
                    if mode == "2031" {
                        self.follow_scheme(set)
                    }
                }
                let pixels = self.choose_pixels(modes, set);
                self.ansi(data);
                if pixels {
                    self.ansi(b"\x1b[?1005;1006l")
                }
            }
            [.., b'b'] => self.repeat(&data[2..]),
            [.., b'u'] if !self.count_keyboard_modes(&data[2..]) => {}
            _ => self.ansi(data),
        }
    }

    // One encoding of the mouse replaces another, and the last one counts.
    // Returns whether this command chose pixels.
    fn choose_pixels(&mut self, modes: &[u8], set: bool) -> bool {
        let mut chosen = false;
        for mode in modes.split(|b| *b == b';') {
            match mode {
                b"1016" => chosen = set,
                b"1005" | b"1006" if set => chosen = false,
                _ => continue,
            }
            self.pixel_mouse = chosen;
        }
        chosen
    }

    fn area(&self) -> usize {
        self.vt.grid().columns() * self.vt.grid().screen_lines()
    }

    // A few bytes can ask for 65535 repetitions. More than a full screen adds
    // nothing, and marks without a width would pile up in one cell.
    fn repeat(&mut self, data: &[u8]) {
        let Ok(digits) = std::str::from_utf8(&data[..data.len() - 1]) else {
            return;
        };
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return;
        }
        let count = digits.parse().unwrap_or(1).clamp(1, self.area());
        let cursor = |s: &Self| {
            let cursor = &s.vt.grid().cursor;
            (cursor.point, cursor.input_needs_wrap)
        };
        let before = cursor(self);
        self.ansi(b"\x1b[b");
        if count == 1 || cursor(self) == before {
            return;
        }
        let mut left = count - 1;
        // A row filled to its end looks the same without moving its old cells
        // for every character. Only the last row can keep some of them.
        let columns = self.vt.grid().columns();
        if left > columns && self.vt.mode().contains(M::INSERT) {
            self.ansi(format!("\x1b[4l\x1b[{}b\x1b[4h", left - columns).as_bytes());
            left = columns
        }
        self.ansi(format!("\x1b[{left}b").as_bytes())
    }

    // Follow the depth of the stack of this screen. Returns false for a push
    // that no longer fits.
    fn count_keyboard_modes(&mut self, data: &[u8]) -> bool {
        let depth = &mut self.keyboards[usize::from(self.vt.mode().contains(M::ALT_SCREEN))];
        // vte runs or ignores other bytes inside a command.
        let text: String = data
            .iter()
            .filter(|b| (0x20..0x7f).contains(*b))
            .map(|b| char::from(*b))
            .collect();
        if text.starts_with('>') {
            if *depth == KEYBOARD_MODES {
                return false;
            }
            *depth += 1
        } else if let Some(count) = text.strip_prefix('<') {
            // Never count more than vte removes.
            *depth = depth.saturating_sub(match count.trim_end_matches('u') {
                "" => 1,
                count if count.bytes().all(|b| b.is_ascii_digit()) => {
                    count.parse::<u16>().unwrap_or(u16::MAX).max(1).into()
                }
                _ => 0,
            })
        }
        true
    }

    pub(super) fn keyboard(&self) -> u8 {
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

    // ColorRequest callbacks cannot borrow Term during parser.advance.
    // Read overrides between commands, before a later OSC can reset them.
    fn query_colors(&mut self, key: &str, value: &str, end: u8) {
        let term = if end == 7 { "\x07" } else { "\x1b\\" };
        let mut fields = value.split(';');
        let mut code = key.parse::<usize>().unwrap();
        while let Some(field) = fields.next() {
            let (index, prefix, color) = if key == "4" {
                let Some(i) = field.parse::<u8>().ok() else {
                    break;
                };
                let Some(color) = fields.next() else { break };
                (usize::from(i), format!("4;{i}"), color)
            } else {
                if code > 12 {
                    break;
                }
                let index = 256 + code - 10;
                let prefix = code.to_string();
                code += 1;
                (index, prefix, field)
            };
            if color == "?" {
                let c = self.reported(index);
                self.replies.push(
                    format!(
                        "\x1b]{prefix};rgb:{0:02x}{0:02x}/{1:02x}{1:02x}/{2:02x}{2:02x}{term}",
                        c.r, c.g, c.b
                    )
                    .as_bytes(),
                );
            } else {
                self.ansi(format!("\x1b]{prefix};{color}\x07").as_bytes());
            }
        }
    }

    fn copy_request(&mut self, value: &str) {
        let Some((target, data)) = value.split_once(';') else {
            return;
        };
        // An empty target means the clipboard. A query is not valid Base64.
        let primary = !target.is_empty() && !target.contains('c');
        if primary && !target.contains(['p', 's']) {
            return;
        }
        if let Ok(bytes) = BASE64_STANDARD.decode(data)
            && let Ok(text) = String::from_utf8(bytes)
            && !text.is_empty()
        {
            self.copy = Some(Copied { primary, text });
            self.info.copies += 1;
        }
    }

    fn changed(&mut self, change: Change) {
        let full = self.changes.len() == CHANGES;
        if let Some(Change::Dropped(count)) = self.changes.last_mut() {
            *count += 1;
        } else {
            let change = if full { Change::Dropped(1) } else { change };
            self.changes.push(change);
        }
    }

    fn osc_command(&mut self, buf: &[u8], end: u8) {
        let Ok(body) = std::str::from_utf8(&buf[2..]) else {
            return;
        };
        let (key, value) = body.split_once(';').unwrap_or((body, ""));
        match key{
            "4"|"10"|"11"|"12" if value.split(';').any(|p| p == "?") => self.query_colors(key, value, end),
            "7"=>{
                let directory=reports::cwd(value);
                if let Some(dir)=&directory && directory!=self.info.directory{
                    self.changed(Change::Directory(dir.clone()));
                }
                self.info.directory=directory;
            }
            "133"=>{
                if self.vt.mode().contains(M::ALT_SCREEN){return}
                let mut fields=value.split(';');
                let kind=fields.next();
                let key=fields.clone().find_map(|field|field.strip_prefix("gladterm="));
                if self.mark_key.is_none(){self.mark_key=key.filter(|key|key.len()<=64).map(Into::into)}
                // Jumps between prompts also find those of other shells.
                if kind==Some("A"){
                    let row=self.vt.grid().cursor.point.line.0;
                    if let Err(index)=self.info.prompts.binary_search(&row){self.info.prompts.insert(index,row)}
                }
                // The output of a command must not pass for the end of it. The
                // place where typing starts is safe right after our prompt.
                let own=self.mark_key.as_deref()==key || kind==Some("B") && self.info.phase==Some('A');
                if !own{return}
                match kind{
                    Some("A")=>{
                        self.reports.prompt(&mut self.info);
                        self.info.phase=Some('A');
                        self.mark_prompt();
                    }
                    Some("B")=>{self.info.phase=Some('B');self.mark_input();}
                    Some("C")=>{
                        self.info.phase=Some('C');
                        self.info.command_exit=None;
                        self.mark_start();
                        self.changed(Change::Started);
                    }
                    Some("D")=>{
                        self.info.command_exit=fields.next().and_then(|v|v.parse().ok());
                        self.info.phase=Some('D');
                        if self.mark_end(self.info.command_exit){
                            self.changed(Change::Finished(self.info.command_exit));
                        }
                    }
                    // Our shell has lost its hooks and will not mark an end.
                    Some("X") if key.is_some()=>{
                        self.mark_key=None;
                        self.info.phase=None;
                        self.info.command_exit=None;
                        self.mark_prompt();
                    }
                    _=>{}
                }
            }
            "7501" if value=="?"=>self.replies.push(b"\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x1b\\"),
            "7501"=>{self.reports.update(value,&mut self.info);}
            "7577"=>self.programs.report(value),
            "9" if value.starts_with("4;")=>{
                self.progress.clear();
                self.progress.extend(value.chars().take(32));
                let mut fields=value[2..].split(';');
                let state=fields.next().and_then(|v|v.parse::<u8>().ok()).unwrap_or_default();
                let progress=fields.next().and_then(|v|v.parse::<u8>().ok()).unwrap_or_default().min(100);
                self.info.progress=(1..=4).contains(&state).then_some((state,progress));
            }
            "9"|"777"=>{
                let text=if key=="777"{
                    let Some(msg)=value.strip_prefix("notify;") else{return};
                    msg.replacen(';'," · ",1)
                }else{value.to_owned()};
                if !text.is_empty() && text.len()<=1024 && reports::clean(&text){
                    self.changed(Change::Notification(text.clone()));
                    self.info.message=Some(text);
                    self.reports.notify(State::Unknown);
                }
            }
            "99"=>{
                for effect in self.notices.accept(value,std::time::Instant::now()){
                    match effect{
                        Effect::Show(notice)=>{
                            self.info.message=Some(notice.line());
                            self.changed(Change::Notice(notice));
                        }
                        Effect::Withdraw(number)=>self.changed(Change::Withdrawn(number)),
                        Effect::Reply(reply)=>self.replies.offer(reply.as_bytes()),
                    }
                }
            }
            "1337" if value.starts_with("File=")=>{
                let Some((header,data))=value[5..].split_once(':') else{return};
                let mut args="a=T,f=100,q=2".to_owned();
                if !header.split(';').any(|kv|kv=="inline=1"){return}
                for opt in header.split(';'){
                    if let Some((name,n))=opt.split_once('=') && let Ok(n)=n.parse::<u32>(){
                        match name {"width"=>args.push_str(&format!(",c={n}")),"height"=>args.push_str(&format!(",r={n}")),_=>{}}
                    }
                }
                self.graphic(&args,data.as_bytes());
            }
            "52"=>self.copy_request(value),
            // A program can save thousands of copies of its title.
            "0"|"2" if value.len()>MAX_TITLE=>{
                let title=&value[..value.floor_char_boundary(MAX_TITLE)];
                self.ansi(format!("\x1b]{key};{title}\x07").as_bytes());
            }
            "8" if value.len()>4096=>self.ansi(b"\x1b]8;;\x07"),
            _=>{self.ansi(buf);self.ansi(b"\x07");}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Engine, Size};
    use super::State;

    #[test]
    fn repainting_with_cursor_moves_matches_fragmented_output() {
        let open = || Engine::Alacritty.open(Size(20, 4)).unwrap().0;
        let (mut batch, mut split) = (open(), open());
        let redraw = "\x1b[2;1H\x1b[32m任务 009\x1b[K\x1b[1A\x1b[1Gtop\x1b[0m";
        assert_eq!(super::redraw_prefix(redraw.as_bytes()), redraw.len());
        for data in [redraw, "\x1b[>4;2m\x1b[3;2fok\x1b[1", "D!\x1b[2J\x1b[Hdone"] {
            batch.advance(data.as_bytes());
            for byte in data.as_bytes() {
                split.advance(&[*byte]);
            }
            assert_eq!(batch.frame(1, None).unwrap(), split.frame(1, None).unwrap());
        }
    }

    #[test]
    fn a_shell_with_a_key_is_the_only_one_that_ends_its_commands() {
        use super::Change::*;
        let (mut screen, _) = Engine::Alacritty.open(Size(20, 4)).unwrap();
        let mut read = |bytes: &[u8]| {
            screen.advance(bytes);
            let changes = screen.take_changes();
            (screen.text().unwrap().runs_command(), changes)
        };
        read(b"\x1b]133;D;0;gladterm=1a\x07\x1b]133;A;gladterm=1a\x07$ \x1b]133;B\x07");
        let started = (Some(true), vec![Started]);
        assert_eq!(read(b"\x1b]133;C;gladterm=1a\x07"), started);
        for mark in [
            "D;0",
            "A",
            "B",
            "C",
            "X",
            "D;0;gladterm=2b",
            "X;gladterm=2b",
        ] {
            let command = format!("\x1b]133;{mark}\x07");
            assert_eq!(read(command.as_bytes()), (Some(true), vec![]), "{mark}");
        }
        assert_eq!(read(b"\x1bc\x1b]133;D;0\x07").1, []);
        let ended = (Some(false), vec![Finished(Some(3))]);
        assert_eq!(read(b"\x1b]133;D;3;gladterm=1a\x07"), ended);
        // After the shell gives up its marks, those of others count again.
        read(b"\x1b]133;C;gladterm=1a\x07");
        assert_eq!(read(b"\x1b]133;X;gladterm=1a\x07"), (None, vec![]));
        assert_eq!(read(b"\x1b]133;C\x07"), started);
    }

    #[test]
    fn repeated_questions_never_fill_the_reply_queue() {
        let (mut screen, replies) = Engine::Alacritty.open(Size(20, 4)).unwrap();
        let shown: String = (0..10)
            .map(|i| format!("\x1b]99;i={i:0128};x\x07"))
            .collect();
        let asked = "\x1b]99;p=alive;\x07\x1b]99;p=?;\x07".repeat(4000);
        screen.advance(format!("\x1b[?2026h{shown}{asked}\x1b[?2026l").as_bytes());
        let length = replies.queue.borrow().len();
        assert!((1024..=16 * 1024).contains(&length), "{length}");
    }

    #[test]
    fn marks_keep_every_command_of_one_read() {
        use super::Change::*;
        let (mut screen, _) = Engine::Alacritty.open(Size(20, 4)).unwrap();
        screen.advance(b"\x1b]133;D;1\x07\x1b]133;A\x07\x1b]133;C\x07a\r\n\x1b]133;D;0\x07");
        screen.advance(b"\x1b]133;C\x07\x1b]133;D\x07\x1b]777;notify;build;ok\x07");
        screen.advance(b"\x1b]7;file:///c/tmp\x07\x1b]7;file:///c/tmp\x07");
        let changes = [
            Started,
            Finished(Some(0)),
            Started,
            Finished(None),
            Notification("build · ok".into()),
            Directory(if cfg!(windows) { "C:\\tmp" } else { "/c/tmp" }.into()),
        ];
        assert_eq!(screen.take_changes(), changes);
        assert_eq!(screen.take_changes(), []);
        // A command can reset the terminal before it ends.
        screen.advance(b"\x1b]133;C\x07\x1bc\x1b]133;D;2\x07");
        assert_eq!(screen.take_changes(), [Started, Finished(Some(2))]);
        // A long synchronized update cannot fill the memory.
        let marks = b"\x1b]133;C\x07".repeat(super::CHANGES + 5);
        screen.advance(&[b"\x1b[?2026h", &marks[..], b"\x1b[?2026l"].concat());
        let changes = screen.take_changes();
        assert_eq!(changes.len(), super::CHANGES + 1);
        assert_eq!(changes.last(), Some(&Dropped(5)));
    }

    #[test]
    fn copy_requests_keep_the_latest_text_and_ignore_queries() {
        use super::{COPY_BYTES, Copied};
        use base64::prelude::{BASE64_STANDARD, Engine as _};
        let (mut screen, replies) = Engine::Alacritty.open(Size(20, 4)).unwrap();
        let copies = |s: &mut Box<dyn super::Screen>| s.frame(1, None).unwrap().terminal.copies;
        let copy = |target: &str, text: &str| {
            format!("\x1b]52;{target};{}\x07", BASE64_STANDARD.encode(text))
        };
        for byte in copy("c", "你好\nworld").bytes() {
            screen.advance(&[byte]);
        }
        assert_eq!(copies(&mut screen), 1);
        // A reset must not repeat an earlier counter value.
        screen.advance(b"\x1bc\x1b]52;c;?\x07\x1b]52;c;!\x07\x1b]52;c;\x07\x1b]52;q;aGk=\x07");
        assert_eq!(copies(&mut screen), 1);
        assert!(replies.queue.borrow().is_empty());
        let text = "你好\nworld".to_owned();
        assert_eq!(
            screen.take_copy(),
            Some(Copied {
                primary: false,
                text
            })
        );
        assert_eq!(screen.take_copy(), None);

        let long = "x".repeat(300_000);
        screen.advance(copy("", &long).as_bytes());
        assert_eq!(screen.take_copy().unwrap().text, long);
        screen.advance(copy("c", &"x".repeat(COPY_BYTES)).as_bytes());
        assert_eq!(screen.take_copy(), None);
        screen.advance((copy("c", "first") + &copy("p", "second") + "ok").as_bytes());
        let latest = screen.take_copy().unwrap();
        assert!(latest.primary && latest.text == "second");
        assert_eq!(copies(&mut screen), 4);
    }

    #[test]
    fn a_full_stack_of_keyboard_modes_stays_usable() {
        let (mut screen, _) = Engine::Alacritty.open(Size(20, 4)).unwrap();
        let keyboard = |s: &mut Box<dyn super::Screen>| s.frame(1, None).unwrap().terminal.keyboard;
        // Controls inside a sequence do not hide it.
        for push in ["\x1b[>1u", "\x1b\n[>1u", "\x1b[\n>1u", "\x1b\x7f[>\x7f1u"] {
            screen.advance(push.repeat(5000).as_bytes());
            assert_eq!(keyboard(&mut screen), 1);
            screen.advance(b"\x1b[?1049h");
            screen.advance(push.repeat(5000).as_bytes());
            screen.advance(b"\x1b[<u\x1b[>3u");
            assert_eq!(keyboard(&mut screen), 3);
            screen.advance(b"\x1b[?1049l\x1b[<9999u");
            assert_eq!(keyboard(&mut screen), 0);
            screen.advance(b"\x1b[>5u");
            assert_eq!(keyboard(&mut screen), 5);
            screen.advance(b"\x1bc");
        }
    }

    #[test]
    fn repeats_stay_on_the_screen_and_never_pile_up_marks() {
        let (mut screen, _) = Engine::Alacritty.open(Size(20, 4)).unwrap();
        let text = |s: &dyn super::Screen| s.look().unwrap().text;
        screen.advance(b"a\x1b[3b\x1b[b");
        assert_eq!(text(&*screen), "aaaaa");
        screen.advance("\r\ne\u{301}\x1b[65535bz".as_bytes());
        assert_eq!(text(&*screen), "aaaaa\ne\u{301}\u{301}z");
        screen.advance(b"\x1b[2J\x1b[Hb\x1b[65535b");
        assert_eq!(
            text(&*screen),
            format!("{}b", ("b".repeat(20) + "\n").repeat(3))
        );
    }

    #[test]
    fn repeating_in_insert_mode_matches_typing() {
        for (count, wrap, letter) in [
            (3, true, "x"),
            (45, true, "x"),
            (76, true, "中"),
            (45, false, "x"),
            (200, true, "x"),
        ] {
            for start in ["\x1b[2;4H", "\x1b[1;20H", "\x1b[4;18H"] {
                let run = |repeat: &str| {
                    let (mut screen, _) = Engine::Alacritty.open(Size(20, 4)).unwrap();
                    let rows = ["0123456789abcdefghij"; 4].join("\r\n");
                    let mode = if wrap { "" } else { "\x1b[?7l" };
                    screen
                        .advance(format!("{rows}{mode}\x1b[4h{start}{letter}{repeat}").as_bytes());
                    (screen.frame(1, None).unwrap(), screen.transcript().unwrap())
                };
                // More than a full screen adds nothing.
                let typed = letter.repeat(count.min(80));
                assert_eq!(
                    run(&format!("\x1b[{count}b")),
                    run(&typed),
                    "{count} {start}"
                );
            }
        }
    }

    #[test]
    fn a_long_update_takes_turns_and_stays_whole() {
        for end in [&b"\x1b[?2026l"[..], b""] {
            let (mut screen, replies) = Engine::Alacritty.open(Size(20, 4)).unwrap();
            screen.advance(b"old\x1b[?2026h");
            screen.advance(&b"\x1b#8\x1b[6n".repeat(100));
            screen.feed(end);
            if end.is_empty() {
                screen.flush();
            }
            let mut turns = 0;
            while screen.behind() {
                assert!(screen.sync_deadline().is_none());
                if turns == 0 {
                    screen.feed(b"\x1b[2J\x1b[Hlater\x1b[c");
                }
                screen.feed(&[]);
                turns += 1;
            }
            assert!(turns > 100, "{turns}");
            screen.advance(b"!");
            assert_eq!(screen.look().unwrap().text, "later!");
            let answers = "\x1b[1;4R".repeat(100) + "\x1b[?62;4;22c";
            assert_eq!(
                replies.queue.borrow_mut().make_contiguous(),
                answers.as_bytes()
            );
        }
    }

    #[test]
    fn a_long_title_is_cut_between_characters() {
        let (mut screen, _) = Engine::Alacritty.open(Size(20, 4)).unwrap();
        screen.advance(format!("\x1b]2;{}\x07ok", "好".repeat(9000)).as_bytes());
        let look = screen.look().unwrap();
        assert_eq!((look.title, look.text), ("好".repeat(170), "ok".into()));
    }

    #[test]
    fn color_queries_see_overrides_in_order_across_reads() {
        let (mut screen, replies) = Engine::Alacritty.open(Size(20, 4)).unwrap();
        for b in
            b"\x1b]11;#abcdef\x07\x1b]11;?\x1b\\\x1b]111\x07\x1b]11;?\x07\x1b]4;5;#123456;5;?\x07"
        {
            screen.advance(&[*b]);
        }
        assert_eq!(replies.queue.borrow_mut().make_contiguous(), b"\x1b]11;rgb:abab/cdcd/efef\x1b\\\x1b]11;rgb:1010/1515/1e1e\x07\x1b]4;5;rgb:1212/3434/5656\x07");
    }

    #[test]
    fn fragmented_keyboard_queries_and_graphics() {
        let (mut screen, replies) = Engine::Alacritty.open(Size(20, 4)).unwrap();
        for b in b"\x1b[>1u\x1b[?u\x1b[<u\x1b[?u\x1b[>4;2m\x1b[?4m\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b_Ga=T,f=24,i=2,s=1,v=1,C=1,m=1;/w\x1b\\\x1b_Gm=0;AA\x1b\\" {
            screen.advance(&[*b]);
        }
        let frame = screen.frame(1, None).unwrap();
        assert_eq!(frame.terminal.images.len(), 1);
        assert_eq!(frame.pictures.len(), 1);
        assert!(
            replies
                .queue
                .borrow()
                .iter()
                .copied()
                .collect::<Vec<_>>()
                .starts_with(b"\x1b[?1u\x1b[?0u\x1b[>4;2m\x1b_Gi=31;OK\x1b\\")
        );
        screen.advance(b"\x1b_Ga=d,d=I,i=2\x1b\\");
        assert!(screen.frame(2, None).unwrap().terminal.images.is_empty());
    }

    #[test]
    fn program_reports_and_wrapped_links_follow_output() {
        let (mut screen, _) = Engine::Alacritty.open(Size(6, 3)).unwrap();
        screen.advance(b"\x1b]133;A\x07\x1b]8;;https://example.org\x1b\\12345678\x1b]8;;\x07\x1b]7501;id=job:state=working\x07\x1b]7501;id=job/sub:state=blocked:kind=permission\x07");
        let t = screen.frame(1, None).unwrap().terminal;
        assert_eq!(t.links.len(), 2);
        assert_eq!(t.report.unwrap().state, State::Approval);
        screen.advance(b"\x1b]7501;id=job/sub:state=clear\x07\x1b]9;4;1;30\x07\x1b]777;notify;build;ok\x07\r\n\r\n\x1b]133;D;2\x07");
        let t = screen.frame(2, None).unwrap().terminal;
        assert_eq!(t.prompts, vec![-1]);
        assert_eq!(t.command_exit, Some(2));
        assert_eq!(t.progress, Some((1, 30)));
        assert_eq!(t.message.unwrap(), "build · ok");
        assert_eq!(t.report.unwrap().state, State::Working);
        screen.advance(b"\x1b]133;A\x07");
        assert!(screen.frame(3, None).unwrap().terminal.report.is_none());
    }

    #[test]
    fn a_synchronized_update_places_images_and_marks_like_plain_output() {
        let output = b"\x1b[?1049h\x1b[10;20H\x1b_Ga=T,f=24,s=1,v=1,C=1;AAAA\x1b\\";
        for sync in [false, true] {
            for split in [false, true] {
                let (mut screen, _) = Engine::Alacritty.open(Size(40, 24)).unwrap();
                let mut feed = |data: &[u8]| {
                    for part in data.chunks(if split { 1 } else { data.len() }) {
                        screen.advance(part)
                    }
                };
                if sync {
                    feed(b"\x1b[?2026h")
                }
                feed(output);
                if sync {
                    assert!(screen.sync_deadline().is_some());
                    let held = screen.frame(1, None).unwrap();
                    assert!(held.terminal.images.is_empty() && !held.modes.contains(&"alt"));
                    // The end of the update and later output share one read.
                    screen.advance(b"\x1b[?2026l\x1b[Hafter");
                }
                assert!(screen.sync_deadline().is_none());
                let frame = screen.frame(1, None).unwrap();
                let image = &frame.terminal.images[0];
                assert_eq!((image.x, image.y), (19, 9));
                assert_eq!(frame.lines[0].is_empty(), !sync);
                screen.advance(b"\x1b[?1049l");
                assert!(screen.frame(1, None).unwrap().terminal.images.is_empty());
            }
        }

        // A timed-out update still moves earlier marks with its text.
        let (mut screen, _) = Engine::Alacritty.open(Size(20, 3)).unwrap();
        screen.advance(b"\x1b]133;A\x07$ \x1b[?2026h\n\n\x1b[?2026h\n\nend");
        assert_eq!(screen.frame(1, None).unwrap().terminal.prompts, [0]);
        screen.flush();
        assert!(screen.sync_deadline().is_none());
        screen.advance(b"");
        assert_eq!(screen.frame(1, None).unwrap().terminal.prompts, [-2]);
    }

    #[test]
    fn scrolling_down_never_throws_images_off_the_screen() {
        for command in ["\x1bM", "\x1b[L", "\x1b[T"] {
            let (mut screen, _) = Engine::Alacritty.open(Size(20, 24)).unwrap();
            screen.advance(b"\x1b[?1049h\x1b[6H\x1b_Ga=T,f=24,s=1,v=1,C=1;AAAA\x1b\\\x1b[H");
            screen.advance(command.as_bytes());
            assert_eq!(screen.frame(1, None).unwrap().terminal.images[0].y, 6);
            screen.advance(b"\x1b[24H\n\n");
            assert_eq!(screen.frame(1, None).unwrap().terminal.images[0].y, 4);
        }
        // With a full history, marks on the primary screen stay in place.
        let (mut screen, _) = Engine::Alacritty.open(Size(20, 24)).unwrap();
        screen.advance(&[b'\n'; 4100]);
        screen.advance(b"\x1b[6H\x1b]133;A\x07\x1b[H\x1bM");
        assert_eq!(screen.frame(1, None).unwrap().terminal.prompts, [5]);
    }

    #[test]
    fn resizing_under_a_full_screen_program_keeps_prompt_marks_on_their_rows() {
        for full in [false, true] {
            let run = |alt: bool, sizes: &[Size]| {
                let (mut screen, _) = Engine::Alacritty.open(Size(20, 24)).unwrap();
                if full {
                    screen.advance(&[b'\n'; 4100]);
                }
                for i in 0..30 {
                    screen.advance(format!("\x1b]133;A\x07$ {i}\r\n").as_bytes());
                }
                if alt {
                    screen.advance(b"\x1b[?1049h");
                }
                for &size in sizes {
                    screen.resize(size).unwrap();
                }
                if alt {
                    screen.advance(b"\x1b[?1049l");
                }
                screen.frame(1, None).unwrap()
            };
            for sizes in [&[Size(20, 12)][..], &[Size(20, 12), Size(20, 24)]] {
                let frame = run(true, sizes);
                let plain = run(false, sizes);
                assert_eq!(frame.terminal.prompts, plain.terminal.prompts);
                assert_eq!(frame.evicted, plain.evicted);
                let marked: Vec<_> = (0..frame.rows)
                    .filter(|y| frame.terminal.prompts.contains(&(*y as i32)))
                    .collect();
                let prompts: Vec<_> = (0..frame.rows)
                    .filter(|&y| frame.lines[y].first().is_some_and(|r| r.1.starts_with('$')))
                    .collect();
                assert!(!marked.is_empty());
                assert_eq!(marked, prompts);
            }
            // Reflowing a full history leaves no way to find the rows again.
            let frame = run(true, &[Size(30, 24)]);
            assert_eq!(frame.terminal.prompts.is_empty(), full);
        }
    }

    #[test]
    fn a_reset_never_repeats_a_notice_number() {
        let (mut screen, _) = Engine::Alacritty.open(Size(20, 4)).unwrap();
        screen.advance(b"\x1b]9;a\x07");
        let first = screen.activity().notice.unwrap();
        screen.advance(b"\x1bc");
        assert!(screen.activity().notice.is_none());
        screen.advance(b"\x1b]9;a\x07");
        assert_ne!(screen.activity().notice.unwrap(), first);
    }

    #[test]
    fn a_flush_never_leaves_another_update_open() {
        let (mut screen, _) = Engine::Alacritty.open(Size(12, 2)).unwrap();
        screen.advance(b"\x1b[?2026hlast\x1b[?2026h");
        screen.flush();
        assert!(screen.sync_deadline().is_none());
    }

    #[test]
    fn evicted_counts_every_row_a_full_history_drops() {
        let (mut screen, _) = Engine::Alacritty.open(Size(20, 4)).unwrap();
        let mut evicted = |data: &[u8]| {
            screen.advance(data);
            screen.frame(1, None).unwrap().evicted
        };
        assert_eq!(evicted(&[b'\n'; 4003]), 0);
        assert_eq!(evicted(&[b'\n'; 10]), 10);
        // Rows above a fixed status line still enter the history.
        assert_eq!(evicted(b"\x1b[1;3r\x1b[3H\n\n\n\n\n"), 15);
        assert_eq!(evicted(b"\x1b[H\x1bM\x1b[L"), 15);
        assert_eq!(evicted(b"\x1b[r\x1b[4H"), 15);
        assert_eq!(evicted(&[b'\n'; 10_000]), 10_015);
        assert_eq!(
            evicted(b"\x1b_Ga=T,f=24,s=1,v=1,c=1,r=3;AAAA\x1b\\"),
            10_017
        );
        assert_eq!(evicted(b"\x1b[?1049h\x1b[4H\n\n\x1b[?1049l"), 10_017);
        assert_eq!(evicted(b"\x1b[3J"), 10_017);
    }
}
