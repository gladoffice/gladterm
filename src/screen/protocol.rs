use super::{
    CHANGES, Change, Copied, Emulator, HISTORY_LIMIT, Screen, Size, TURN, UPDATE, graphics,
    notices::Effect,
    output, reports,
    vt::{Vt, moves_down},
};
use crate::{
    overview::State,
    sixel,
    terminal::{CELL, Terminal},
};
use base64::prelude::*;
use std::time::Instant;
use unicode_width::UnicodeWidthChar;

const COPY: &[u8] = b"\x1b]52;";
/// The longest OSC 52 command, about 768 KiB of text.
const COPY_BYTES: usize = 1024 * 1024;
/// One more would panic in alacritty_terminal.
const KEYBOARD_MODES: usize = 4096;
const TITLES: usize = 256;
/// Combining marks on one character. Real text needs a few, and a program can
/// send them without end.
pub(super) const MARKS: usize = 32;
const MAX_TITLE: usize = 512;
const END_UPDATE: &[u8] = b"\x1b[?2026l";

/// Written cells and read bytes between two looks at the clock.
/// Tests take a turn for every command, so they all check how parsing goes on.
pub(super) const STEP: usize = if cfg!(test) { 1 } else { 16 * 1024 };

// Keep ANSI processing in the engine. Only retain a fragmented string or a CSI whose
// final byte has not arrived. Ordinary text is handed over in contiguous runs.
#[derive(Default)]
pub(super) struct Scanner {
    escape: Vec<u8>,
    discard: bool,
    st: bool,
}

// Feed redraws to the engine in batches. Only include complete numeric CSI commands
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
        // An erase to the left can cut a wide character.
        let left = params[n] == b'K' && params[..n].contains(&b'1');
        if left || !matches!(params[n], b'm' | b'A'..=b'H' | b'K' | b'd' | b'f') {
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

/// Engines keep a whole OSC in memory. Without this limit, one that never ends
/// takes all the memory of the service that owns every session.
#[derive(Default)]
pub(super) struct OscLimit {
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

/// Whether text has a character without a width. Runs for all output, so skip
/// what cannot be one by its first byte: Latin, Chinese and Korean.
pub(super) fn has_marks(mut data: &[u8]) -> bool {
    while let Some(start) = data.iter().position(|b| !b.is_ascii()) {
        data = &data[start..];
        let skip = match data[0] {
            0xc3..=0xcb => 2,
            0xe4..=0xe9 | 0xeb | 0xec => 3,
            _ => {
                let first = data[..data.len().min(4)].utf8_chunks().next();
                match first.and_then(|part| part.valid().chars().next()) {
                    Some(ch) if ch.width() == Some(0) => return true,
                    Some(ch) => ch.len_utf8(),
                    None => 1,
                }
            }
        };
        data = data.get(skip..).unwrap_or_default();
    }
    false
}

/// Private modes that no engine gets. A program and its window must work together
/// for them, and no window of GladTerm does its part. An engine that knows 2033 or
/// 2048 would also write to a shell long after the program that set them is gone.
const FOREIGN: [&[u8]; 5] = [b"1015", b"2033", b"2048", b"5522", b"9001"];

/// Base64 without its line breaks. The `base64` command of Linux adds one every
/// 76 characters, and scripts print its output as it is.
fn one_line(data: &str) -> String {
    data.split_ascii_whitespace().collect()
}

/// What an iTerm2 picture asks for, in the words of Kitty. Other files are
/// downloads. Sizes are in cells, pixels or percent of the screen.
fn inline_file(header: &str, Size(cols, rows): Size) -> Option<String> {
    let mut args = "a=T,f=100,q=2".to_owned();
    let mut inline = false;
    let mut keep = true;
    for option in header.split(';') {
        let (name, value) = option.split_once('=').unwrap_or_default();
        let (key, all) = match name {
            "inline" => {
                inline = value == "1";
                continue;
            }
            "preserveAspectRatio" => {
                keep = value != "0";
                continue;
            }
            "width" => ("c", cols),
            "height" => ("r", rows),
            _ => continue,
        };
        let (value, pixels) = match value.strip_suffix("px") {
            Some(value) => (value, "px"),
            None => (value, ""),
        };
        let count = match value.strip_suffix('%') {
            Some(percent) => percent
                .parse()
                .map(|n: u32| (n.min(100) * u32::from(all)).div_ceil(100)),
            None => value.parse(),
        };
        if let Ok(count) = count {
            args.push_str(&format!(",{key}{pixels}={count}"))
        }
    }
    if keep {
        args.push_str(",keep=1")
    }
    inline.then_some(args)
}

/// How many bytes at the end belong to a character that is not complete.
fn cut_character(data: &[u8]) -> usize {
    let tail = &data[data.len().saturating_sub(3)..];
    let start = tail.iter().rposition(|b| *b >= 0xc0);
    start.map_or(0, |start| match std::str::from_utf8(&tail[start..]) {
        Err(e) if e.error_len().is_none() => tail.len() - start,
        _ => 0,
    })
}

impl<V: Vt> Emulator<V> {
    /// Move the marks and pictures of this screen up. Those without a row are gone.
    pub(super) fn shift(&mut self, delta: i32, history: usize) {
        let alt = self.vt.alternate();
        let rows = i32::from(self.vt.size().1);
        if !alt {
            self.facts.prompts.retain_mut(|(y, _)| {
                *y -= delta;
                (-(history as i32)..rows).contains(y)
            });
        }
        self.graphics.scroll(alt, delta, history, rows)
    }

    // Rows that moved up without staying in the history have left it. An engine
    // that keeps more than `HISTORY_LIMIT` can bring some back in a taller window.
    fn count_evicted(&mut self, history: usize, delta: i32) {
        let depth = self.vt.history() as i32;
        let left = i64::from(history as i32 + delta - depth);
        self.facts.evicted = self.facts.evicted.saturating_add_signed(left);
    }

    /// Line and column of the prompts and pictures on the primary screen.
    pub(super) fn spots(&self) -> Vec<(i32, usize)> {
        let prompts = self.facts.prompts.iter().copied();
        prompts.chain(self.graphics.spots()).collect()
    }

    /// Put them where they are in a new width. Those without a row are gone.
    pub(super) fn move_spots(&mut self, spots: Vec<Option<output::Moved>>) {
        let mut spots = spots.into_iter();
        let prompts = &mut self.facts.prompts;
        prompts.retain_mut(|(y, x)| {
            let Some((row, column)) = spots.next().flatten() else {
                return false;
            };
            (*y, *x) = (row, column.unwrap_or(*x));
            true
        });
        // Two can meet in one row of a wider screen.
        prompts.dedup_by_key(|(y, _)| *y);
        self.graphics.move_spots(spots)
    }

    // Move the marks of the primary screen after a new size or a full-screen
    // program. The row `top` still exists unless the width changed behind one.
    pub(super) fn follow(&mut self, history: usize, top: Option<V::Mark>) {
        let depth = self.vt.history();
        let bottom = i32::from(self.vt.size().1) - 1;
        let line = top.and_then(|top| self.vt.find(&top, bottom));
        let delta = line.map_or(depth as i32 - history as i32, |line| -line);
        self.count_evicted(history, delta);
        self.shift(delta, depth)
    }

    /// Hand text or a complete command to the engine, but only whole characters.
    pub(super) fn ansi(&mut self, mut data: &[u8]) {
        if !self.cut.is_empty() {
            let more = data.iter().take(4 - self.cut.len());
            let more = more.take_while(|b| matches!(b, 0x80..=0xbf)).count();
            self.cut.extend_from_slice(&data[..more]);
            data = &data[more..];
            if data.is_empty() && cut_character(&self.cut) > 0 {
                return;
            }
            let whole = std::mem::take(&mut self.cut);
            self.write(&whole);
        }
        let (whole, cut) = data.split_at(data.len() - cut_character(data));
        self.cut.extend_from_slice(cut);
        self.write(whole)
    }

    fn write(&mut self, data: &[u8]) {
        // Text scrolls at most one row per byte. The old top row must still
        // be in the history afterwards. The alternate screen has none, so
        // pictures there can only follow less than one screen at a time.
        // One command stays whole.
        let command = match data {
            [27, b'[', params @ .., _] => params.iter().all(|b| matches!(b, 0x20..0x40)),
            [27, _] => true,
            _ => false,
        };
        let rows = if self.graphics.active() && self.vt.alternate() && !command {
            usize::from(self.vt.size().1 - 1).max(1)
        } else {
            HISTORY_LIMIT
        };
        let text = self.limit_marks(data);
        let mut rest = text.as_deref().unwrap_or(data);
        while !rest.is_empty() {
            let mut end = rest.len().min(rows);
            // A character moves at most one row, like a byte.
            let most = rest.len().min(rows + 3);
            while end < most && matches!(rest[end], 0x80..=0xbf) {
                end += 1
            }
            self.write_part(&rest[..end]);
            rest = &rest[end..];
        }
    }

    /// The same text without the marks beyond `MARKS`, if it has any.
    fn limit_marks(&mut self, data: &[u8]) -> Option<Vec<u8>> {
        if self.piled == 0 && !has_marks(data) {
            return None;
        }
        let mut kept: Option<Vec<u8>> = None;
        let mut command = false;
        for part in data.utf8_chunks() {
            for (i, ch) in part.valid().char_indices() {
                let mut drop = false;
                if command {
                    command = matches!(ch, '[' | '0'..='?');
                } else if ch == '\x1b' {
                    command = true;
                } else if !ch.is_control() {
                    if ch.width() == Some(0) {
                        self.piled += 1;
                        drop = self.piled > MARKS;
                    } else {
                        self.piled = 0;
                    }
                }
                let text = &part.valid().as_bytes()[i..i + ch.len_utf8()];
                if drop && kept.is_none() {
                    let start = text.as_ptr() as usize - data.as_ptr() as usize;
                    kept = Some(data[..start].to_vec());
                } else if !drop && let Some(kept) = &mut kept {
                    kept.extend_from_slice(text);
                }
            }
            if !part.invalid().is_empty() {
                self.piled = 0;
                if let Some(kept) = &mut kept {
                    kept.extend_from_slice(part.invalid());
                }
            }
        }
        kept
    }

    fn write_part(&mut self, data: &[u8]) {
        let history = self.vt.history();
        let alt = self.vt.alternate();
        let data = self.osc.apply(data);
        let down = moves_down(data);
        // Scrolling reuses the top row of the alternate screen.
        let line = if alt && !down {
            i32::from(self.vt.size().1) - 1
        } else {
            0
        };
        let (row, now) = self.vt.write(data, line);
        if self.vt.alternate() != alt {
            if !alt {
                self.facts.hidden = history;
                // They would slow every redraw of the program.
                self.facts.hidden_prompts = std::mem::take(&mut self.facts.prompts);
                self.primary = Some(row);
                return;
            }
            self.graphics.leave_alternate();
            self.facts.prompts = std::mem::take(&mut self.facts.hidden_prompts);
            let (history, top) = (self.facts.hidden, self.primary.take());
            if self.console {
                let back = history as i32 - self.vt.history() as i32;
                let bottom = i32::from(self.vt.size().1) - 1;
                let lines = self.primary_lines.take();
                let line = match &top {
                    Some(top) => self.vt.find(top, bottom),
                    None => lines.and_then(|(lines, cols)| self.console_top(lines, cols)),
                };
                let back = back.clamp(0, self.vt.cursor().1);
                // Without memory only the rows from the history are too many.
                let _ = self.keep_top(line.unwrap_or(back));
            }
            if top.is_none() {
                // A new width moved these by an unknown number of rows.
                self.facts.prompts.clear();
                self.graphics.clear(false, false);
                self.graphics.clear(false, true);
            }
            self.follow(history, top);
            return;
        }
        let depth = self.vt.history();
        let delta = match line - now.unwrap_or(line) {
            _ if down && !alt => 0,
            delta if down => delta.min(0),
            delta => delta.max(0),
        };
        if !alt && history <= depth {
            self.count_evicted(history, delta)
        }
        if delta != 0 || history > depth {
            self.shift(delta, depth)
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
            data = if self.deadline.is_some() {
                self.hold(data)
            } else {
                self.scan(data, false)
            }
        }
        self.later.extend_from_slice(data)
    }

    // Keep a synchronized update as raw bytes until it ends, so images and
    // marks meet the same screen as the text around them. Returns what follows
    // the update.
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
        self.deadline = None;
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
        self.deadline = None;
    }

    // Returns the rest once an update starts or the turn is over. While
    // releasing an update, ignore a second start inside it.
    fn scan<'a>(&mut self, mut data: &'a [u8], releasing: bool) -> &'a [u8] {
        let mut scanner = std::mem::take(&mut self.scanner);
        let mut rest: &[u8] = &[];
        while let Some(&first) = data.first() {
            if self.deadline.is_some() {
                if !releasing {
                    rest = data;
                    break;
                }
                self.deadline = None;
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
                let n = if self.facts.prompts.is_empty() && !self.graphics.active() {
                    redraw_prefix(run)
                } else {
                    memchr::memchr(27, run).unwrap_or(run.len())
                };
                self.ansi(&run[..n]);
                // In insert mode every character moves the rest of its row.
                let each = if self.vt.inserts() { self.columns() } else { 1 };
                self.turn.work += n * each + self.facts.prompts.len();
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
                // Engines run or ignore these and still wait for the command.
                if matches!(first, 0x00..=0x17 | 0x19 | 0x1c..=0x1f | 0x7f..) {
                    if first < 0x20 {
                        self.ansi(&data[..1]);
                        self.turn.work += self.columns();
                    }
                    data = &data[1..];
                    continue;
                }
                buf.push(first);
                data = &data[1..];
                if !matches!(first, b'[' | b']' | b'_' | b'P') {
                    let bottom = (first == b'c').then(|| self.text().bottom());
                    if first == b'c' {
                        self.facts.info = Terminal {
                            copies: self.facts.info.copies,
                            ..Terminal::default()
                        };
                        self.graphics.reset();
                        self.facts.reports.reset();
                        self.facts.notices.reset();
                        self.facts.hidden = 0;
                        self.facts.prompts.clear();
                        self.facts.hidden_prompts.clear();
                        self.pixel_mouse = false;
                        self.may_switch_columns = false;
                        self.scheme = None;
                        self.progress.clear();
                        self.titles.clear();
                        self.keyboards = Default::default();
                        self.primary = None;
                    }
                    self.ansi(buf);
                    self.turn.work += match first {
                        b'c' | b'#' => self.area(),
                        _ => self.columns(),
                    };
                    if let Some(bottom) = bottom {
                        self.vt.recolored();
                        self.text().renumber(bottom)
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
                } else if buf.len() + count > 65536 && reports::starts(buf, data) {
                    scanner.discard = !reports::append(buf, &data[..count], 65536)
                } else {
                    buf.extend_from_slice(&data[..count]);
                    if buf.len() > 65536
                        && !buf.starts_with(b"\x1b]1337;File=")
                        && !buf.starts_with(b"\x1b]1337;FilePart=")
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
                            _ => self.columns(),
                        }
                    }
                    b']' => {
                        // Searching the marks of all prompts can cost the most.
                        self.turn.work += 64 + buf.len() + self.facts.prompts.len();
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
        if !data[2..].iter().all(|b| matches!(b, 0x20..0x7f)) {
            // Controls inside a command run before it. Other bytes mean nothing.
            for byte in data[2..].iter().filter(|b| **b < 0x20) {
                self.ansi(&[*byte]);
            }
            let mut command = b"\x1b[".to_vec();
            command.extend(data[2..].iter().filter(|b| matches!(b, 0x20..0x7f)));
            return self.csi(&command);
        }
        let text = String::from_utf8_lossy(&data[2..]);
        match &data[2..] {
            b">4;1m" => self.facts.info.modify_keys = 1,
            b">4;2m" => self.facts.info.modify_keys = 2,
            b">4m" | b">4;m" | b">4;0m" | b">4n" => self.facts.info.modify_keys = 0,
            b"?4m" => self
                .replies
                .push(format!("\x1b[>4;{}m", self.facts.info.modify_keys).as_bytes()),
            b"?u" => self
                .replies
                .push(format!("\x1b[?{}u", self.vt.keyboard()).as_bytes()),
            b"2J" | b"3J" => {
                let alt = self.vt.alternate();
                let history = data[2] == b'3';
                self.graphics.clear(alt, history);
                if history {
                    if !alt {
                        self.facts.prompts.retain(|(y, _)| *y >= 0)
                    }
                    let top = self.text().top();
                    self.ansi(data);
                    self.text().keep_numbers(top);
                    self.sweep();
                } else if alt {
                    self.ansi(data)
                } else {
                    let cursor = self.vt.cursor();
                    // Prompts move to the history with their text.
                    self.ansi(V::CLEAR);
                    self.facts.prompts.retain(|(y, _)| *y < 0);
                    if self.vt.cursor() != cursor {
                        self.vt.move_to(cursor)
                    }
                }
            }
            // A VT220 with SIXEL and ANSI colors.
            b"c" | b"0c" => self.replies.push(b"\x1b[?62;4;22c"),
            // Emacs asks for the background color only from version 242 on, and
            // Ghostty would say 0. This is what Alacritty says.
            b">c" | b">0c" => self.replies.push(b"\x1b[>0;2600;1c"),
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
            // No engine names itself. Programs would take GladTerm for another
            // terminal.
            b">q" | b">0q" => {}
            [b'?', mode @ .., b'$', b'p'] if FOREIGN.contains(&mode) => {
                let mode = String::from_utf8_lossy(mode);
                self.replies.push(format!("\x1b[?{mode};0$y").as_bytes())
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
            [b'?', .., b'h' | b'l'] => self.private_modes(&text[1..]),
            [.., b't'] if self.title_stack(&text) => {}
            [.., b'b'] => self.repeat(&text),
            [.., b'u'] if !self.count_keyboard_modes(&text) => {}
            // Zero means one here, but not for Ghostty.
            [b'0', end @ (b'@' | b'L' | b'M' | b'P' | b'S' | b'T' | b'X')] => {
                self.ansi(&[27, b'[', *end])
            }
            // Alacritty would also clear text left of the cursor.
            [count @ .., b'P'] if count.iter().all(u8::is_ascii_digit) => {
                let room = self.columns() - self.vt.cursor().0;
                let count = text[..count.len()].parse().unwrap_or(1).min(room);
                self.ansi(format!("\x1b[{count}P").as_bytes())
            }
            _ => self.ansi(data),
        }
    }

    fn private_modes(&mut self, text: &str) {
        let (modes, set) = (&text[..text.len() - 1], text.ends_with('h'));
        let mut columns = false;
        let mut others = Vec::new();
        for mode in modes.split(';') {
            let mode = mode.trim_start_matches('0');
            self.graphics.mode(mode, Some(set));
            match mode {
                "2026" => self.deadline = set.then(|| Instant::now() + UPDATE),
                "3" => columns |= self.may_switch_columns,
                "40" => self.may_switch_columns = set,
                _ if FOREIGN.contains(&mode.as_bytes()) => {}
                "2031" => self.follow_scheme(set),
                _ => others.push(mode),
            }
        }
        if self.console && set && others.contains(&"1049") && !self.vt.alternate() {
            self.primary_lines = Some((self.lines_to_cursor(), self.vt.size().0));
        }
        let pixels = self.choose_pixels(&others, set);
        if others.len() == modes.split(';').count() {
            self.ansi(format!("\x1b[?{text}").as_bytes())
        } else if !others.is_empty() {
            let end = if set { 'h' } else { 'l' };
            self.ansi(format!("\x1b[?{}{end}", others.join(";")).as_bytes())
        }
        if columns {
            // DECCOLM. The window decides about the width, but a program that
            // switched also expects a clear screen. Without mode 40 this does
            // nothing, as in xterm: `tput init` always sends it.
            self.ansi(b"\x1b[r\x1b[H\x1b[J")
        }
        if pixels {
            self.ansi(b"\x1b[?1005;1006l")
        }
    }

    fn inline_picture(&mut self, args: &str, data: &[u8]) {
        // A Kitty picture that a program left unfinished must not take this data.
        self.graphics.partial = None;
        let room = self.columns() - self.vt.cursor().0;
        self.graphic(&format!("{args},room={room}"), data)
    }

    /// Programs save the title before they set their own. Returns whether this
    /// was such a command.
    fn title_stack(&mut self, text: &str) -> bool {
        match text.trim_end_matches('t').split(';').next() {
            Some("22") => {
                if self.titles.len() == TITLES {
                    self.titles.pop_front();
                }
                let title = self.replies.title.borrow().clone();
                self.titles.push_back((title, self.old_title))
            }
            Some("23") => {
                if let Some((title, old)) = self.titles.pop_back() {
                    self.replies.title.replace(title);
                    self.old_title = old;
                }
            }
            _ => return false,
        }
        true
    }

    // One encoding of the mouse replaces another, and the last one counts.
    // Returns whether this command chose pixels.
    fn choose_pixels(&mut self, modes: &[&str], set: bool) -> bool {
        let mut chosen = false;
        for mode in modes {
            match *mode {
                "1016" => chosen = set,
                "1005" | "1006" if set => chosen = false,
                _ => continue,
            }
            self.pixel_mouse = chosen;
        }
        chosen
    }

    fn columns(&self) -> usize {
        self.vt.size().0.into()
    }

    fn area(&self) -> usize {
        let Size(cols, rows) = self.vt.size();
        usize::from(cols) * usize::from(rows)
    }

    // A few bytes can ask for 65535 repetitions. More than a full screen adds
    // nothing, and marks without a width would pile up in one cell.
    fn repeat(&mut self, command: &str) {
        let digits = command.trim_end_matches('b');
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return;
        }
        if self.piled > MARKS {
            return;
        }
        let count = digits.parse().unwrap_or(1).clamp(1, self.area());
        let cursor = |s: &Self| (s.vt.cursor(), s.vt.wrap_pending());
        let before = cursor(self);
        self.ansi(b"\x1b[b");
        // Alacritty repeats a mark, Ghostty the letter below it.
        let moved = cursor(self) != before;
        self.piled = if moved || self.piled == 0 {
            0
        } else {
            self.piled + 1
        };
        if count == 1 || !moved {
            return;
        }
        let mut left = count - 1;
        // A row filled to its end looks the same without moving its old cells
        // for every character. Only the last row can keep some of them.
        let columns = self.columns();
        if left > columns && self.vt.inserts() {
            self.ansi(format!("\x1b[4l\x1b[{}b\x1b[4h", left - columns).as_bytes());
            left = columns
        }
        self.ansi(format!("\x1b[{left}b").as_bytes())
    }

    // Follow the depth of the stack of this screen. Returns false for a push
    // that no longer fits.
    fn count_keyboard_modes(&mut self, text: &str) -> bool {
        let depth = &mut self.keyboards[usize::from(self.vt.alternate())];
        if text.starts_with('>') {
            if *depth == KEYBOARD_MODES {
                return false;
            }
            *depth += 1
        } else if let Some(count) = text.strip_prefix('<') {
            // Never count more than the engine removes.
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
                let [r, g, b] = self.reported(index);
                self.replies.push(
                    format!("\x1b]{prefix};rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}{term}")
                        .as_bytes(),
                );
            } else {
                self.ansi(format!("\x1b]{prefix};{color}\x07").as_bytes());
                self.vt.recolored();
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
        if let Ok(bytes) = BASE64_STANDARD.decode(one_line(data))
            && let Ok(text) = String::from_utf8(bytes)
            && !text.is_empty()
        {
            self.copy = Some(Copied { primary, text });
            self.facts.info.copies += 1;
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
                if let Some(dir)=&directory && directory!=self.facts.info.directory{
                    self.changed(Change::Directory(dir.clone()));
                }
                self.facts.info.directory=directory;
            }
            "133"=>{
                if self.vt.alternate(){return}
                let mut fields=value.split(';');
                let kind=fields.next();
                let key=fields.clone().find_map(|field|field.strip_prefix("gladterm="));
                if self.mark_key.is_none(){self.mark_key=key.filter(|key|key.len()<=64).map(Into::into)}
                // Jumps between prompts also find those of other shells.
                if kind==Some("A"){
                    let (column,row)=self.vt.cursor();
                    let column=column+usize::from(self.vt.wrap_pending());
                    let prompts=&mut self.facts.prompts;
                    match prompts.binary_search_by_key(&row,|(y,_)|*y){
                        Ok(index)=>prompts[index].1=column,
                        Err(index)=>prompts.insert(index,(row,column)),
                    }
                }
                // The output of a command must not pass for the end of it. The
                // place where typing starts is safe right after our prompt.
                let own=self.mark_key.as_deref()==key || kind==Some("B") && self.facts.info.phase==Some('A');
                if !own{return}
                match kind{
                    Some("A")=>{
                        self.facts.reports.prompt(&mut self.facts.info);
                        self.facts.info.phase=Some('A');
                        self.text().mark_prompt();
                    }
                    Some("B")=>{
                        self.facts.info.phase=Some('B');
                        self.text().mark_input();
                        self.turn.work+=self.area();
                    }
                    Some("C")=>{
                        self.facts.reports.command(&mut self.facts.info);
                        self.facts.info.phase=Some('C');
                        self.facts.info.command_exit=None;
                        self.text().mark_start();
                        self.changed(Change::Started);
                    }
                    Some("D")=>{
                        self.facts.info.command_exit=fields.next().and_then(|v|v.parse().ok());
                        self.facts.info.phase=Some('D');
                        let exit=self.facts.info.command_exit;
                        if self.text().mark_end(exit){self.changed(Change::Finished(exit))}
                    }
                    // Our shell has lost its hooks and will not mark an end.
                    Some("X") if key.is_some()=>{
                        self.mark_key=None;
                        self.facts.info.phase=None;
                        self.facts.info.command_exit=None;
                        self.text().mark_prompt();
                    }
                    _=>{}
                }
            }
            "7501" if value=="?"=>self.replies.push(b"\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x1b\\"),
            "7501"=>{self.facts.reports.update(value,&mut self.facts.info);}
            "7577"=>self.programs.report(value),
            "9" if value.starts_with("4;")=>{
                self.progress.clear();
                self.progress.extend(value.chars().take(32));
                let mut fields=value[2..].split(';');
                let state=fields.next().and_then(|v|v.parse::<u8>().ok()).unwrap_or_default();
                let progress=fields.next().and_then(|v|v.parse::<u8>().ok()).unwrap_or_default().min(100);
                self.facts.info.progress=(1..=4).contains(&state).then_some((state,progress));
            }
            "9"|"777"=>{
                let text=if key=="777"{
                    let Some(msg)=value.strip_prefix("notify;") else{return};
                    msg.replacen(';'," · ",1)
                }else{value.to_owned()};
                if !text.is_empty() && text.len()<=1024 && reports::clean(&text){
                    self.changed(Change::Notification(text.clone()));
                    self.facts.info.message=Some(text);
                    self.facts.reports.notify(State::Unknown);
                }
            }
            "99"=>{
                for effect in self.facts.notices.accept(value,std::time::Instant::now()){
                    match effect{
                        Effect::Show(notice)=>{
                            self.facts.info.message=Some(notice.line());
                            self.changed(Change::Notice(notice));
                        }
                        Effect::Withdraw(number)=>self.changed(Change::Withdrawn(number)),
                        Effect::Reply(reply)=>self.replies.offer(reply.as_bytes()),
                    }
                }
            }
            "1337" if value.starts_with("File=")=>{
                let Some((header,data))=value[5..].split_once(':') else{return};
                let Some(args)=inline_file(header,self.vt.size()) else{return};
                self.inline_picture(&args,one_line(data).as_bytes());
            }
            // The same in pieces that fit through tmux.
            "1337" if value.starts_with("MultipartFile=")=>{
                self.graphics.parts=inline_file(&value[14..],self.vt.size()).map(|args|(args,Vec::new()))
            }
            "1337" if value.starts_with("FilePart=")=>self.graphics.append(&value[9..]),
            "1337" if value=="FileEnd"=>{
                if let Some((args,data))=self.graphics.parts.take(){self.inline_picture(&args,&data)}
            }
            "52"=>self.copy_request(value),
            // A program can save many copies of its title.
            "0"|"2" if body.contains(';')=>{
                let title=&value[..value.floor_char_boundary(MAX_TITLE)];
                let title:String=title.chars().filter(|c|*c>='\x20').collect();
                self.replies.title.replace(title.trim().to_owned());
                self.old_title = false;
            }
            // The library knows only its own colors, so it must not answer.
            "21" if value.contains('?')=>{
                let fields:Vec<_>=value.split(';').filter(|field|!field.contains('?')).collect();
                self.ansi(format!("\x1b]21;{}\x07",fields.join(";")).as_bytes());
                self.vt.recolored()
            }
            "8" if value.len()>4096=>self.ansi(b"\x1b]8;;\x07"),
            "50" if value.starts_with("CursorShape=")=>{
                // Konsole's older way to choose the cursor.
                let shape=match &value[12..] {"0"=>1,"1"=>5,"2"=>3,_=>return};
                let steady=u8::from(!self.vt.cursor_style().1);
                self.ansi(format!("\x1b[{} q",shape+steady).as_bytes());
            }
            _=>{
                self.ansi(buf);
                self.ansi(b"\x07");
                if matches!(key,"4"|"5"|"10"|"11"|"12"|"21"|"104"|"105"|"110"|"111"|"112"){self.vt.recolored()}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Engine, Size, tests::ENGINES};
    use super::OscLimit;
    use super::State;

    #[test]
    fn repainting_with_cursor_moves_matches_fragmented_output() {
        for &engine in ENGINES {
            let open = || engine.open(Size(20, 4)).unwrap().0;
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
    }

    #[test]
    fn a_shell_with_a_key_is_the_only_one_that_ends_its_commands() {
        for &engine in ENGINES {
            use super::Change::*;
            let (mut screen, _) = engine.open(Size(20, 4)).unwrap();
            let mut read = |bytes: &[u8]| {
                screen.advance(bytes);
                let changes = screen.take_changes();
                (screen.text().runs_command(), changes)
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
    }

    #[test]
    fn repeated_questions_never_fill_the_reply_queue() {
        for &engine in ENGINES {
            let (mut screen, replies) = engine.open(Size(20, 4)).unwrap();
            let shown: String = (0..10)
                .map(|i| format!("\x1b]99;i={i:0128};x\x07"))
                .collect();
            let asked = "\x1b]99;p=alive;\x07\x1b]99;p=?;\x07".repeat(4000);
            screen.advance(format!("\x1b[?2026h{shown}{asked}\x1b[?2026l").as_bytes());
            let length = replies.queue.borrow().len();
            assert!((1024..=16 * 1024).contains(&length), "{length}");
        }
    }

    #[test]
    fn marks_keep_every_command_of_one_read() {
        for &engine in ENGINES {
            use super::Change::*;
            let (mut screen, _) = engine.open(Size(20, 4)).unwrap();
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
    }

    #[test]
    fn copy_requests_keep_the_latest_text_and_ignore_queries() {
        for &engine in ENGINES {
            use super::{COPY_BYTES, Copied};
            use base64::prelude::{BASE64_STANDARD, Engine as _};
            let (mut screen, replies) = engine.open(Size(20, 4)).unwrap();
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
    }

    #[test]
    fn base64_can_have_line_breaks() {
        use base64::prelude::{BASE64_STANDARD, Engine as _};
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01".to_vec();
        png.resize(64, 0);
        let png = BASE64_STANDARD.encode(png);
        let (start, end) = png.split_at(76);
        for &engine in ENGINES {
            let (mut screen, _) = engine.open(Size(20, 4)).unwrap();
            screen.advance(b"\x1b]52;c;aGVs\r\nbG8=\r\n\x07");
            assert_eq!(screen.take_copy().unwrap().text, "hello");
            let picture = format!("\x1b]1337;File=inline=1:{start}\r\n{end}\r\n\x07");
            screen.advance(picture.as_bytes());
            assert_eq!(screen.frame(1, None).unwrap().terminal.images.len(), 1);
        }
    }

    #[test]
    fn a_full_stack_of_keyboard_modes_stays_usable() {
        for &engine in ENGINES {
            let (mut screen, _) = engine.open(Size(20, 4)).unwrap();
            let keyboard =
                |s: &mut Box<dyn super::Screen>| s.frame(1, None).unwrap().terminal.keyboard;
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
    }

    #[test]
    fn another_program_never_gets_the_keyboard_modes_of_the_last_one() {
        for &engine in ENGINES {
            for alternate in [false, true] {
                let (mut screen, _) = engine.open(Size(20, 4)).unwrap();
                let push = "\x1b[=1u\x1b[>5u".repeat(99);
                screen.advance(format!("shell{push}\x1b[?1049hagent{push}").as_bytes());
                if !alternate {
                    screen.advance(b"\x1b[?1049l")
                }
                let mut before = screen.frame(1, None).unwrap();
                assert_eq!(before.terminal.keyboard, 5);
                screen.forget_keyboard();
                before.terminal.keyboard = 0;
                assert_eq!(screen.frame(1, None).unwrap(), before, "{engine:?}");
                // Neither screen brings them back, and there is room for new ones.
                for step in ["\x1b[?1049h", "\x1b[?1049l", "\x1b[>1u\x1b[<u"] {
                    screen.advance(step.as_bytes());
                    let frame = screen.frame(1, None).unwrap();
                    assert_eq!(frame.terminal.keyboard, 0, "{engine:?}: {step:?}");
                }
                assert_eq!(screen.look().text, "shell");
                screen.advance(b"\x1b[>1u");
                assert_eq!(screen.frame(1, None).unwrap().terminal.keyboard, 1);
            }
        }
    }

    #[test]
    fn repeats_stay_on_the_screen_and_never_pile_up_marks() {
        for &engine in ENGINES {
            let (mut screen, _) = engine.open(Size(20, 4)).unwrap();
            let text = |s: &dyn super::Screen| s.look().text;
            screen.advance(b"a\x1b[3b\x1b[b");
            assert_eq!(text(&*screen), "aaaaa");
            screen.advance("\r\ne\u{301}\x1b[65535bz".as_bytes());
            let repeated: String = match engine {
                Engine::Alacritty => "aaaaa\ne\u{301}\u{301}z".into(),
                #[cfg(feature = "ghostty")]
                Engine::Ghostty => ("e".repeat(20) + "\n").repeat(3) + "ez",
            };
            assert_eq!(text(&*screen), repeated);
            screen.advance(("\x1b[2J\x1b[He\u{301}".to_owned() + &"\x1b[b".repeat(9)).as_bytes());
            let marks = text(&*screen).matches('\u{301}').count();
            assert!(marks <= 10, "{marks}");
            screen.advance(b"\x1b[2J\x1b[Hb\x1b[65535b");
            assert_eq!(
                text(&*screen),
                format!("{}b", ("b".repeat(20) + "\n").repeat(3))
            );
        }
    }

    #[test]
    fn repeating_in_insert_mode_matches_typing() {
        for &engine in ENGINES {
            for (count, wrap, letter) in [
                (3, true, "x"),
                (45, true, "x"),
                (76, true, "中"),
                (45, false, "x"),
                (200, true, "x"),
            ] {
                for start in ["\x1b[2;4H", "\x1b[1;20H", "\x1b[4;18H"] {
                    let run = |repeat: &str| {
                        let (mut screen, _) = engine.open(Size(20, 4)).unwrap();
                        let rows = ["0123456789abcdefghij"; 4].join("\r\n");
                        let mode = if wrap { "" } else { "\x1b[?7l" };
                        screen.advance(
                            format!("{rows}{mode}\x1b[4h{start}{letter}{repeat}").as_bytes(),
                        );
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
    }

    #[test]
    fn a_long_update_takes_turns_and_stays_whole() {
        for &engine in ENGINES {
            for end in [&b"\x1b[?2026l"[..], b""] {
                let (mut screen, replies) = engine.open(Size(20, 4)).unwrap();
                screen.advance(b"old\x1b[?2026h");
                screen.advance(&b"\x1b#8\x1b[1;4H\x1b[6n".repeat(100));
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
                assert_eq!(screen.look().text, "later!");
                let answers = "\x1b[1;4R".repeat(100) + "\x1b[?62;4;22c";
                assert_eq!(
                    replies.queue.borrow_mut().make_contiguous(),
                    answers.as_bytes()
                );
            }
        }
    }

    #[test]
    fn a_long_title_is_cut_between_characters() {
        for &engine in ENGINES {
            let (mut screen, _) = engine.open(Size(20, 4)).unwrap();
            screen.advance(format!("\x1b]2;{}\x07ok", "好".repeat(9000)).as_bytes());
            let look = screen.look();
            assert_eq!((look.title, look.text), ("好".repeat(170), "ok".into()));
        }
    }

    #[test]
    fn color_queries_see_overrides_in_order_across_reads() {
        for &engine in ENGINES {
            let (mut screen, replies) = engine.open(Size(20, 4)).unwrap();
            for b in
            b"\x1b]11;#abcdef\x07\x1b]11;?\x1b\\\x1b]111\x07\x1b]11;?\x07\x1b]4;5;#123456;5;?\x07"
        {
            screen.advance(&[*b]);
        }
            assert_eq!(replies.queue.borrow_mut().make_contiguous(), b"\x1b]11;rgb:abab/cdcd/efef\x1b\\\x1b]11;rgb:1010/1515/1e1e\x07\x1b]4;5;rgb:1212/3434/5656\x07");
        }
    }

    #[test]
    fn fragmented_keyboard_queries_and_graphics() {
        for &engine in ENGINES {
            let (mut screen, replies) = engine.open(Size(20, 4)).unwrap();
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
    }

    #[test]
    fn both_engines_report_the_same_version() {
        for &engine in ENGINES {
            let (mut screen, replies) = engine.open(Size(20, 4)).unwrap();
            screen.advance(b"\x1b[>c\x1b[>0c");
            let answers = Vec::from(replies.queue.take());
            assert_eq!(answers, b"\x1b[>0;2600;1c".repeat(2), "{engine:?}");
        }
    }

    #[test]
    fn every_way_to_turn_off_modify_other_keys_counts() {
        for &engine in ENGINES {
            // Vim leaves out the zero.
            for off in ["\x1b[>4;m", "\x1b[>4;0m", "\x1b[>4m", "\x1b[>4n"] {
                let (mut screen, _) = engine.open(Size(20, 4)).unwrap();
                let mut level = |bytes: &str| {
                    screen.advance(bytes.as_bytes());
                    screen.frame(1, None).unwrap().terminal.modify_keys
                };
                assert_eq!(level("\x1b[>4;2m"), 2);
                assert_eq!(level(off), 0, "{engine:?} {off:?}");
            }
        }
    }

    #[test]
    fn program_reports_and_wrapped_links_follow_output() {
        for &engine in ENGINES {
            let (mut screen, _) = engine.open(Size(6, 3)).unwrap();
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
            // Copilot does not take back its last report when it ends.
            screen.advance(b"\x1b]7501;state=idle\x07\x1b]133;D;0\x07\x1b]133;A\x07");
            assert!(screen.activity().program.is_none());
            // A result stays until the next command.
            screen.advance(b"\x1b]7501;state=done\x07\x1b]133;D;0\x07\x1b]133;A\x07");
            assert_eq!(screen.activity().program, Some(State::Completed));
            screen.advance(b"\x1b]133;C\x07");
            assert!(screen.activity().program.is_none());
        }
    }

    #[test]
    fn a_report_counts_whatever_its_texts_hold() {
        use base64::prelude::*;
        let long = "中".repeat(900);
        for (text, label) in [
            ("Done 👩\u{200d}💻\u{200f} ok", "Done 👩💻 ok"),
            ("echo one\necho two", "echo one echo two"),
            (&long, &long[..192]),
        ] {
            let (mut screen, _) = ENGINES[0].open(Size(20, 3)).unwrap();
            let text = BASE64_STANDARD.encode(text);
            screen.advance(b"\x1b]7501;state=working\x07");
            screen.advance(format!("\x1b]7501;state=done:title={text}\x07").as_bytes());
            let report = screen.frame(1, None).unwrap().terminal.report.unwrap();
            assert_eq!((report.state, &*report.label), (State::Completed, label));
        }
        let (mut screen, _) = ENGINES[0].open(Size(20, 3)).unwrap();
        screen.advance(b"\x1b]7501;state=blocked:kind=permission:msg=A\x07");
        let report = screen.frame(1, None).unwrap().terminal.report.unwrap();
        assert_eq!((report.state, &*report.label), (State::Approval, ""));
    }

    #[test]
    fn the_state_counts_before_and_after_a_text_of_any_length() {
        use base64::prelude::*;
        for length in [3072, 200_000] {
            let text = BASE64_STANDARD.encode("x".repeat(length));
            for report in [
                format!("state=done:msg={text}"),
                format!("msg={text}:title={text}:state=done"),
            ] {
                let (mut screen, _) = ENGINES[0].open(Size(20, 3)).unwrap();
                screen.advance(b"\x1b]7501;state=working\x07");
                screen.advance(format!("\x1b]7501;{report}\x07").as_bytes());
                let shown = screen.frame(1, None).unwrap().terminal.report.unwrap();
                assert_eq!(shown.state, State::Completed, "{length}");
                assert!(shown.label.ends_with(&"x".repeat(2048)));
            }
        }
    }

    #[test]
    fn a_synchronized_update_places_images_and_marks_like_plain_output() {
        for &engine in ENGINES {
            let output = b"\x1b[?1049h\x1b[10;20H\x1b_Ga=T,f=24,s=1,v=1,C=1;AAAA\x1b\\";
            for sync in [false, true] {
                for split in [false, true] {
                    let (mut screen, _) = engine.open(Size(40, 24)).unwrap();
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
            let (mut screen, _) = engine.open(Size(20, 3)).unwrap();
            screen.advance(b"\x1b]133;A\x07$ \x1b[?2026h\n\n\x1b[?2026h\n\nend");
            assert_eq!(screen.frame(1, None).unwrap().terminal.prompts, [0]);
            screen.flush();
            assert!(screen.sync_deadline().is_none());
            screen.advance(b"");
            assert_eq!(screen.frame(1, None).unwrap().terminal.prompts, [-2]);
        }
    }

    #[test]
    fn a_cleared_screen_keeps_its_prompts_in_the_history() {
        for &engine in ENGINES {
            let (mut screen, _) = engine.open(Size(20, 10)).unwrap();
            for i in 0..3 {
                screen.advance(format!("\x1b]133;A\x07$ {i}\r\nout\r\n").as_bytes());
            }
            // Ctrl+L in Bash.
            screen.advance(b"\x1b[H\x1b[2J\x1b]133;A\x07$ new");
            assert_eq!(
                screen.frame(1, None).unwrap().terminal.prompts.last(),
                Some(&0)
            );
            screen.scroll(i32::MAX);
            let frame = screen.frame(1, None).unwrap();
            let shown = |y: &i32| frame.lines[*y as usize][0].1.clone();
            let prompts: Vec<_> = frame.terminal.prompts.iter().map(shown).collect();
            assert_eq!(prompts, ["$ 0", "$ 1", "$ 2", "$ new"], "{engine:?}");
            screen.advance(b"\x1b[3J");
            assert_eq!(screen.frame(1, None).unwrap().terminal.prompts, [0]);
        }
    }

    #[test]
    fn scrolling_down_never_throws_images_off_the_screen() {
        for &engine in ENGINES {
            for command in ["\x1bM", "\x1b[L", "\x1b[T"] {
                let (mut screen, _) = engine.open(Size(20, 24)).unwrap();
                screen.advance(b"\x1b[?1049h\x1b[6H\x1b_Ga=T,f=24,s=1,v=1,C=1;AAAA\x1b\\\x1b[H");
                screen.advance(command.as_bytes());
                assert_eq!(screen.frame(1, None).unwrap().terminal.images[0].y, 6);
                screen.advance(b"\x1b[24H\n\n");
                assert_eq!(screen.frame(1, None).unwrap().terminal.images[0].y, 4);
            }
            // With a full history, marks on the primary screen stay in place.
            let (mut screen, _) = engine.open(Size(20, 24)).unwrap();
            screen.advance(&[b'\n'; 4100]);
            screen.advance(b"\x1b[6H\x1b]133;A\x07\x1b[H\x1bM");
            assert_eq!(screen.frame(1, None).unwrap().terminal.prompts, [5]);
        }
    }

    #[test]
    fn resizing_under_a_full_screen_program_keeps_prompt_marks_on_their_rows() {
        for &engine in ENGINES {
            for full in [false, true] {
                let run = |alt: bool, sizes: &[Size]| {
                    let (mut screen, _) = engine.open(Size(20, 24)).unwrap();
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
                // A new width leaves no way to find the hidden rows again.
                let frame = run(true, &[Size(30, 24)]);
                assert!(frame.terminal.prompts.is_empty());
            }
        }
    }

    #[test]
    fn a_reset_never_repeats_a_notice_number() {
        for &engine in ENGINES {
            let (mut screen, _) = engine.open(Size(20, 4)).unwrap();
            screen.advance(b"\x1b]9;a\x07");
            let first = screen.activity().notice.unwrap();
            screen.advance(b"\x1bc");
            assert!(screen.activity().notice.is_none());
            screen.advance(b"\x1b]9;a\x07");
            assert_ne!(screen.activity().notice.unwrap(), first);
        }
    }

    #[test]
    fn a_flush_never_leaves_another_update_open() {
        for &engine in ENGINES {
            let (mut screen, _) = engine.open(Size(12, 2)).unwrap();
            screen.advance(b"\x1b[?2026hlast\x1b[?2026h");
            screen.flush();
            assert!(screen.sync_deadline().is_none());
        }
    }

    #[test]
    fn evicted_counts_every_row_a_full_history_drops() {
        for &engine in ENGINES {
            let (mut screen, _) = engine.open(Size(20, 4)).unwrap();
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

    #[test]
    fn a_command_without_an_end_takes_a_limited_amount_of_memory() {
        use super::super::{Alacritty, Emulator, Screen, graphics::MAX_DATA};
        let size = Size(12, 2);
        // Both engines sit behind this scanner.
        let (_, replies) = Engine::Alacritty.open(size).unwrap();
        let mut screen = Emulator::<Alacritty>::open(size, replies).unwrap();
        let data = [b'1'; 8192];
        for (start, limit) in [
            ("\x1b[", 256),
            ("\x1b]8;;", 65536),
            ("\x1b]7501;state=done:msg=", 65536),
            ("\x1b]52;c;", super::COPY_BYTES),
            ("\x1b_G", 65536),
            ("\x1bPq", MAX_DATA + 2048),
            ("\x1b]1337;File=", MAX_DATA + 2048),
            ("\x1b]1337;FilePart=", MAX_DATA + 2048),
        ] {
            screen.advance(start.as_bytes());
            for _ in 0..2 * limit / data.len() + 8 {
                screen.advance(&data);
                let taken = screen.scanner.escape.capacity();
                assert!(taken <= 2 * (limit + data.len()), "{start:?}: {taken}");
            }
            // Older text must not pass for this one.
            let text = format!("OK {limit}");
            screen.advance(format!("\x18\x1b[2J\r{text}").as_bytes());
            assert!(screen.scanner.escape.capacity() <= 65536, "{start:?}");
            assert_eq!(screen.look().text, text, "{start:?}");
        }
    }

    #[test]
    fn only_the_rest_of_an_endless_osc_is_dropped() {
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
    }

    #[test]
    fn one_cell_keeps_a_limited_number_of_marks() {
        for &engine in ENGINES {
            let marks = "\u{301}".repeat(5000);
            let text = format!("a{marks}b\x1b[31m{marks}c\u{302}");
            for step in [1, 7, text.len()] {
                let (mut screen, _) = engine.open(Size(20, 4)).unwrap();
                for part in text.as_bytes().chunks(step) {
                    screen.advance(part)
                }
                let few = "\u{301}".repeat(super::MARKS);
                assert_eq!(screen.look().text, format!("a{few}b{few}c\u{302}"));
                let (mut screen, _) = engine.open(Size(20, 4)).unwrap();
                let repeats = "\x1b[b".repeat(500);
                screen.advance(format!("a\u{301}{repeats}").as_bytes());
                let most = screen.look().text.chars().count();
                assert!(most <= 84, "{most}");
            }
        }
    }

    #[test]
    fn a_program_that_returns_to_a_character_cannot_add_marks_forever() {
        let marks = "\u{301}".repeat(super::MARKS);
        for &engine in ENGINES {
            for letter in ["a", "中"] {
                for again in [
                    "b\x08",
                    "\x1b[mb\x08",
                    "\x1b]2;t\x07",
                    "\x1b[b\x1b[b",
                    "x\x08\x1b[b",
                ] {
                    let (mut screen, _) = engine.open(Size(20, 4)).unwrap();
                    screen.advance(letter.as_bytes());
                    for _ in 0..50 {
                        screen.advance(format!("{again}{marks}\x1b[?25h").as_bytes());
                    }
                    let text = screen.look().text;
                    let most = text
                        .split(|c| c != '\u{301}')
                        .map(|m| m.chars().count())
                        .max();
                    // Ghostty has its own limit for one character.
                    let limit = if engine == Engine::Alacritty {
                        super::MARKS
                    } else {
                        64
                    };
                    assert!(most.unwrap() <= limit, "{engine:?} {again:?}: {most:?}");
                }
            }
            // Styles and links stay.
            let (mut screen, _) = engine.open(Size(20, 4)).unwrap();
            screen
                .advance(format!("\x1b]8;;http://a.b\x07\x1b[31ma{marks}\x1b[b\x1b[b").as_bytes());
            let frame = screen.frame(1, None).unwrap();
            assert_eq!(frame.terminal.links[0].uri, "http://a.b");
            assert!(frame.lines[0][0].1.starts_with(&format!("a{marks}")));
        }
    }

    #[test]
    fn only_web_and_file_addresses_become_links() {
        for &engine in ENGINES {
            let (mut screen, _) = engine.open(Size(20, 4)).unwrap();
            for uri in [
                "file:///a%20b",
                "other-app://run",
                "/etc/hosts",
                "http://a.b",
            ] {
                screen.advance(format!("\x1b]8;;{uri}\x07x\x1b]8;;\x07 ").as_bytes());
            }
            let links = screen.frame(1, None).unwrap().terminal.links;
            let links: Vec<_> = links.iter().map(|link| &*link.uri).collect();
            assert_eq!(links, ["file:///a%20b", "http://a.b"], "{engine:?}");
        }
    }

    #[test]
    fn a_resize_never_types_into_the_shell() {
        for &engine in ENGINES {
            for set in [
                "\x1b[?2048h",
                "\x1b[?25;02048h",
                "\x1b[?2048:1h",
                "\x1b[?1;2048s\x1b[?2048r",
            ] {
                let (mut screen, replies) = engine.open(Size(20, 4)).unwrap();
                screen.advance(set.as_bytes());
                screen.advance(b"\x1b[?2033h\x1b[?1004h\x1b[?1003h\x1b[?5522h\x1b[?9001h");
                screen.resize(Size(30, 5)).unwrap();
                screen.resize(Size(30, 9)).unwrap();
                assert_eq!(replies.queue.borrow().len(), 0, "{engine:?} {set:?}");
                screen.advance(b"\x1b[?2048$p\x1b[?2033$p");
                let answers = Vec::from(replies.queue.take());
                assert_eq!(answers, b"\x1b[?2048;0$y\x1b[?2033;0$y");
            }
        }
    }

    #[test]
    fn no_engine_answers_with_its_own_colors() {
        for &engine in ENGINES {
            let (mut screen, replies) = engine.open(Size(20, 4)).unwrap();
            let asked = "\x1b]21;foreground=?\x07\x1b]21;1= ? ;cursor=?\x1b\\";
            screen.advance(asked.as_bytes());
            screen.advance(b"\x1b]21;background=#ffffff;2=?\x07");
            assert_eq!(replies.queue.borrow().len(), 0, "{engine:?}");
            screen.advance(b"\x1b]11;?\x07");
            let white = b"\x1b]11;rgb:ffff/ffff/ffff\x07";
            let answer = Vec::from(replies.queue.take());
            // Only Ghostty can set colors with this command.
            assert_eq!(answer == white, engine != Engine::Alacritty);
        }
    }

    #[test]
    fn malformed_color_queries_do_nothing() {
        for &engine in ENGINES {
            let long = "a=1?;=;".repeat(5000);
            for colors in [
                "a=1?",
                "?",
                "a=b?;c=?",
                ";;=;?=;",
                "",
                "=?",
                "1=?;;2=??",
                &long,
            ] {
                for end in ["\x07", "\x1b\\"] {
                    let (mut screen, replies) = engine.open(Size(20, 4)).unwrap();
                    screen.advance(format!("a\x1b]21;{colors}{end}b").as_bytes());
                    assert_eq!(screen.look().text, "ab", "{engine:?}");
                    screen.advance(b"\x1b]11;?\x07");
                    let answer = Vec::from(replies.queue.take());
                    assert_eq!(answer, b"\x1b]11;rgb:1010/1515/1e1e\x07");
                }
            }
        }
    }

    #[test]
    fn programs_cannot_change_the_width() {
        for &engine in ENGINES {
            for enable in ["", "\x1b[?40h", "\x1b\x7f[?0040\x00h", "\x1b[?7;40;25h"] {
                for switch in ["\x1b[?3h", "\x1b[?003l", "\x1b[?3;40h", "\x1b[\r?7;3;40l"] {
                    let (mut screen, replies) = engine.open(Size(30, 4)).unwrap();
                    screen.advance(b"old\r\ntext\x1b[2;3r");
                    screen.advance(enable.as_bytes());
                    for byte in switch.bytes() {
                        screen.advance(&[byte]);
                    }
                    screen.advance(b"\x1b[18t\x1b[999C\x1b[6n\x1b[Hnew");
                    let frame = screen.frame(1, None).unwrap();
                    assert_eq!((frame.cols, frame.rows), (30, 4));
                    let kept = if enable.is_empty() {
                        "new\ntext"
                    } else {
                        "new"
                    };
                    assert_eq!(screen.look().text, kept, "{enable:?} {switch:?}");
                    let answers = replies.queue.borrow_mut().split_off(0);
                    let answers = Vec::from(answers);
                    assert_eq!(answers, b"\x1b[8;4;30t\x1b[1;30R");
                }
            }
        }
    }

    #[test]
    fn no_mark_is_overlooked() {
        use unicode_width::UnicodeWidthChar;
        for ch in '\u{80}'..=char::MAX {
            let text = format!("a{ch}b");
            assert_eq!(
                super::has_marks(text.as_bytes()),
                ch.width() == Some(0),
                "{ch:?}"
            );
        }
        assert!(super::has_marks(b"\xff\xc3\xe4\xe4\xe4\xe4 e\xcc\x81"));
    }
}
