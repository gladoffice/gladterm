//! Pictures of Kitty, iTerm2 and SIXEL. Direct transfers only. A PTY must never
//! cause a host file or shared memory read. Nothing here decodes pixels: the
//! window does that on the thread that reads its frames.
mod animation;
pub(crate) mod cells;

use super::{
    Emulator, Size, output,
    protocol::STEP,
    vt::{Strip, Vt},
};
use crate::{
    sixel::{self, MAX_PIXELS, MAX_SIDE, WORK},
    terminal::{self, Placement, SIXEL, Terminal, View},
};
use animation::Motion;
use base64::prelude::*;
use cells::{Tile, Tiles};
use std::{collections::VecDeque, io::Read, rc::Rc};

/// All pictures of one terminal together, as sent to a window.
pub(super) const MAX_DATA: usize = 6 * 1024 * 1024;
const FILES: usize = 64;
/// Pictures on the screen at once, and those for Unicode placeholders.
const SPOTS: usize = 256;
const CELL: (u32, u32) = (terminal::CELL.0 as u32, terminal::CELL.1 as u32);

#[derive(Default)]
pub(super) struct Graphics {
    serial: u64,
    files: VecDeque<Picture>,
    shown: VecDeque<Spot>,
    /// Kitty calls these virtual placements. Text decides where they appear.
    patterns: VecDeque<Pattern>,
    /// A Kitty picture whose last part has not come.
    pub partial: Option<(String, Vec<u8>)>,
    /// An iTerm2 picture whose last part has not come.
    pub parts: Option<(String, Vec<u8>)>,
    /// DECSDM. SIXEL pictures start at the top left and never scroll.
    fixed: bool,
    /// Leave the cursor to the right of a SIXEL picture.
    beside: bool,
    /// The screen that was last searched for SIXEL pictures.
    swept: u64,
    /// This output already caused a search to make room.
    searched: bool,
    #[cfg(test)]
    searches: usize,
}

struct Picture {
    id: u32,
    number: u32,
    key: u64,
    format: u32,
    width: u32,
    height: u32,
    data: Rc<String>,
    /// Which screen the cells of a SIXEL picture are on.
    alt: bool,
    motion: Option<Box<Motion>>,
}

struct Spot {
    id: u32,
    placement: u32,
    alt: bool,
    view: Placement,
}

struct Pattern {
    id: u32,
    placement: u32,
    key: u64,
    cols: usize,
    rows: usize,
    z: i32,
}

struct Pixels {
    format: u32,
    width: u32,
    height: u32,
    data: Vec<u8>,
}

struct Args<'a>(&'a str);
impl<'a> Args<'a> {
    fn get(&self, key: &str) -> Option<&'a str> {
        self.0
            .split(',')
            .find_map(|s| s.strip_prefix(key)?.strip_prefix('='))
    }
    fn num(&self, key: &str) -> u32 {
        self.get(key)
            .and_then(|v| v.parse().ok())
            .unwrap_or_default()
    }
    fn int(&self, key: &str) -> i32 {
        self.get(key)
            .and_then(|v| v.parse().ok())
            .unwrap_or_default()
    }
    fn action(&self) -> &str {
        self.get("a").unwrap_or("t")
    }

    /// The keys of a feature query that we support with their values.
    fn supported(&self) -> String {
        let action = self.get("e").unwrap_or_default();
        let send = "fosv";
        let keys = match action {
            "t" => send.to_owned(),
            "T" => format!("{send}pxywhXYcrCUz"),
            "p" => "pxywhXYcrCUz".to_owned(),
            "f" => format!("{send}xycrzXY"),
            "a" => "srzcv".to_owned(),
            "c" => "crxywhXYC".to_owned(),
            "d" => "dpxyzr".to_owned(),
            "q" => "e".to_owned(),
            _ => return String::new(),
        };
        let mut out = format!(",e={action}");
        for (key, value) in self.0.split(',').filter_map(|s| s.split_once('=')) {
            let known = match (action, key) {
                (_, "e") => false,
                (_, "f") => matches!(value, "24" | "100"),
                (_, "o") => value == "z",
                ("a", "s") => matches!(value, "1" | "2" | "3"),
                (_, "C" | "U") | ("f", "X") => value == "1",
                (_, "d") => value.len() == 1 && "AcCfFnNiIpPqQrRxXyYzZ".contains(value),
                _ => value.parse::<i64>().is_ok_and(|n| n != 0),
            };
            if known && key.len() == 1 && keys.contains(key) {
                out.push_str(&format!(",{key}={value}"));
            }
        }
        out
    }
}

impl Picture {
    fn frames(&self) -> usize {
        self.motion.as_ref().map_or(1, |m| m.frames())
    }

    fn bytes(&self) -> usize {
        let steps = self.motion.iter().flat_map(|m| &m.steps);
        self.data.len() + steps.map(|(_, data)| data.len()).sum::<usize>()
    }

    fn work(&self) -> usize {
        self.motion.as_ref().map_or(0, |m| m.work)
    }

    fn cells(&self) -> (usize, usize) {
        (
            self.width.div_ceil(CELL.0) as usize,
            self.height.div_ceil(CELL.1) as usize,
        )
    }
}

/// Check pixels as sent, without decoding a PNG.
fn load(args: &Args, data: &[u8]) -> Result<Pixels, &'static str> {
    let mut bytes = BASE64_STANDARD.decode(data).map_err(|_| "EINVAL:base64")?;
    if args.get("o") == Some("z") {
        let mut out = Vec::new();
        flate2::read::ZlibDecoder::new(bytes.as_slice())
            .take((MAX_DATA + 1) as u64)
            .read_to_end(&mut out)
            .map_err(|_| "EINVAL:zlib")?;
        bytes = out;
    }
    let format = match args.get("f") {
        None | Some("32") => 32,
        Some("24") => 24,
        Some("100") => 100,
        _ => return Err("EINVAL:format"),
    };
    let (w, h) = if format == 100 {
        if bytes.len() < 33 || !bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") {
            return Err("EINVAL:PNG");
        }
        (
            u32::from_be_bytes(bytes[16..20].try_into().unwrap()),
            u32::from_be_bytes(bytes[20..24].try_into().unwrap()),
        )
    } else {
        (args.num("s"), args.num("v"))
    };
    if w == 0
        || h == 0
        || w > MAX_SIDE
        || h > MAX_SIDE
        || w as usize * h as usize > MAX_PIXELS
        || bytes.len() > MAX_DATA * 3 / 4
    {
        return Err("E2BIG:image");
    }
    if format != 100 && bytes.len() != w as usize * h as usize * (format as usize / 8) {
        return Err("EINVAL:dimensions");
    }
    Ok(Pixels {
        format,
        width: w,
        height: h,
        data: bytes,
    })
}

/// How a picture lies in cells: where it goes and what part of it, in the
/// pixels that programs are told.
struct Fit {
    cols: usize,
    rows: usize,
    view: Option<View>,
}

impl Fit {
    fn new(args: &Args, picture: &Picture) -> Result<Self, &'static str> {
        let (cw, ch) = (f64::from(CELL.0), f64::from(CELL.1));
        let (x, y) = (args.num("x"), args.num("y"));
        if x >= picture.width || y >= picture.height {
            return Err("EINVAL:bounds");
        }
        let side = |key, left: u32| match args.num(key) {
            0 => left,
            n => n.min(left),
        };
        let (w, h) = (side("w", picture.width - x), side("h", picture.height - y));
        let (dx, dy) = (
            f64::from(args.num("X").min(CELL.0 - 1)),
            f64::from(args.num("Y").min(CELL.1 - 1)),
        );
        // Only iTerm2 gives pixels. They fill a part of their last cell.
        let length = |cells: &str, pixels: &str, cell: f64, start: f64| match args.num(pixels) {
            0 => {
                let count = args.num(cells).min(4096);
                (count, f64::from(count) * cell - start)
            }
            n => {
                let n = f64::from(n).min(4096. * cell);
                ((n / cell).ceil() as u32, n)
            }
        };
        let (cols, wide) = length("c", "cpx", cw, dx);
        let (rows, tall) = length("r", "rpx", ch, dy);
        let (sw, sh) = (f64::from(w), f64::from(h));
        let (aw, ah) = match (cols, rows) {
            (0, 0) => (sw, sh),
            (_, 0) => (wide, wide * sh / sw),
            (0, _) => (tall * sw / sh, tall),
            // iTerm2 does not stretch a picture unless a program asks for it.
            _ if args.num("keep") == 1 => {
                let scale = (wide / sw).min(tall / sh);
                (sw * scale, sh * scale)
            }
            _ => (wide, tall),
        };
        // Rounding errors must not add a row.
        let up = |cells: f64| (cells - 1e-9).ceil();
        // iTerm2 shrinks what is wider than the columns left on the line.
        let room = f64::from(args.num("room")) * cw;
        let full = if cols == 0 { aw } else { wide };
        let (cols, rows, aw, ah) = if room > 0. && full > room {
            let scale = room / full;
            (
                args.num("room"),
                up(tall * scale / ch) as u32,
                aw * scale,
                ah * scale,
            )
        } else {
            (cols, rows, aw, ah)
        };
        let cells = |given: u32, pixels: f64, cell: f64| match given {
            0 => (up(pixels / cell) as usize).clamp(1, 4096),
            n => n as usize,
        };
        let (cols, rows) = (cells(cols, dx + aw, cw), cells(rows, dy + ah, ch));
        let view = View {
            area: [dx / cw, dy / ch, aw / cw, ah / ch].map(|v| v as f32),
            part: [x, y, w, h].map(|v| v as f32),
        };
        let full = View {
            area: [0., 0., cols as f32, rows as f32],
            part: [0., 0., picture.width as f32, picture.height as f32],
        };
        Ok(Self {
            cols,
            rows,
            view: (view != full).then_some(view),
        })
    }
}

/// The part of a picture that some of its cells show. `area` is where the whole
/// picture lies in the pixels of all its cells.
fn cut(tile: &Tile, picture: &Picture, area: [f64; 4]) -> Option<View> {
    let axis = |first: u32, count: usize, cell: u32, start: f64, length: f64, pixels: u32| {
        let cell = f64::from(cell);
        let left = f64::from(first) * cell;
        let from = left.max(start);
        let to = (left + count as f64 * cell).min(start + length);
        let scale = f64::from(pixels) / length;
        (to > from).then(|| {
            let place = ((from - left) / cell, (to - from) / cell);
            (place, ((from - start) * scale, (to - from) * scale))
        })
    };
    let [x, y, w, h] = area;
    let across = axis(tile.mark.col, tile.cols, CELL.0, x, w, picture.width)?;
    let down = axis(tile.mark.row, tile.rows, CELL.1, y, h, picture.height)?;
    let join = |a: (f64, f64), b: (f64, f64)| [a.0, b.0, a.1, b.1].map(|v| v as f32);
    Some(View {
        area: join(across.0, down.0),
        part: join(across.1, down.1),
    })
}

impl Graphics {
    pub fn scroll(&mut self, alt: bool, shift: i32, history: usize, rows: i32) {
        self.shown.retain_mut(|p| {
            if p.alt != alt {
                return true;
            }
            p.view.y -= shift;
            p.view.y < rows && p.view.y + p.view.rows as i32 > -(history as i32)
        });
        self.collect();
    }

    pub fn spots(&self) -> impl Iterator<Item = (i32, usize)> {
        let shown = self.shown.iter().filter(|p| !p.alt);
        shown.map(|p| (p.view.y, p.view.x))
    }

    /// The new places of `spots`, in the same order.
    pub fn move_spots(&mut self, mut spots: impl Iterator<Item = Option<output::Moved>>) {
        self.shown.retain_mut(|p| {
            if p.alt {
                return true;
            }
            let Some((y, x)) = spots.next().flatten() else {
                return false;
            };
            p.view.y = y;
            p.view.x = x.unwrap_or(p.view.x);
            true
        });
        self.collect();
    }

    fn collect(&mut self) {
        let (shown, patterns) = (&self.shown, &self.patterns);
        self.files.retain(|pic| {
            pic.id != 0
                || pic.format == SIXEL
                || shown.iter().any(|p| p.view.key == pic.key)
                || patterns.iter().any(|p| p.key == pic.key)
        });
    }

    pub fn clear(&mut self, alt: bool, history_only: bool) {
        self.shown.retain(|p| {
            p.alt != alt
                || if history_only {
                    p.view.y >= 0
                } else {
                    p.view.y + p.view.rows as i32 <= 0
                }
        });
        self.collect();
    }

    /// Entering the alternate screen clears it, so nothing there can return.
    pub fn leave_alternate(&mut self) {
        self.files.retain(|f| !f.alt);
        self.clear(true, false);
    }

    pub fn reset(&mut self) {
        // A key must never return. A window may still know it.
        *self = Self {
            serial: self.serial,
            ..Self::default()
        };
    }

    /// Add a part to `parts`, which can be as large as a picture in one piece.
    pub fn append(&mut self, part: &str) {
        if let Some((_, data)) = &mut self.parts {
            if data.len() + part.len() > MAX_DATA {
                self.parts = None;
                return;
            }
            data.extend(part.bytes().filter(|b| !b.is_ascii_whitespace()))
        }
    }

    pub fn active(&self) -> bool {
        !self.shown.is_empty()
    }

    pub fn has_sixel(&self) -> bool {
        self.files.iter().any(|f| f.format == SIXEL)
    }

    /// Set a private mode, or tell whether it is set.
    pub fn mode(&mut self, number: &str, set: Option<bool>) -> Option<bool> {
        let mode = match number {
            "80" => &mut self.fixed,
            "8452" => &mut self.beside,
            _ => return None,
        };
        if let Some(set) = set {
            *mode = set;
        }
        Some(*mode)
    }

    /// Add what is visible to `terminal` and return the data for it.
    pub fn visible(
        &self,
        alt: bool,
        offset: i32,
        rows: usize,
        tiles: Tiles,
        terminal: &mut Terminal,
    ) -> Vec<(u64, Rc<String>)> {
        let output = &mut terminal.images;
        for p in &self.shown {
            if p.alt != alt {
                continue;
            }
            let mut view = p.view.clone();
            view.y += offset;
            if view.y < rows as i32 && view.y + view.rows as i32 > 0 {
                output.push(view)
            }
        }
        output.extend(tiles.join().iter().filter_map(|tile| self.tile(tile)));
        output.sort_by_key(|p| p.z);
        output.truncate(SPOTS);
        let mut data = Vec::new();
        for file in &self.files {
            if !output.iter().any(|p| p.key == file.key) {
                continue;
            }
            data.push((file.key, file.data.clone()));
            if let Some(motion) = &file.motion {
                data.extend(motion.steps.iter().cloned());
                terminal.animations.push(motion.view());
            }
        }
        data
    }

    fn tile(&self, tile: &Tile) -> Option<Placement> {
        let mark = tile.mark;
        let (picture, area, z) = if mark.sixel {
            let picture = self
                .files
                .iter()
                .find(|f| f.format == SIXEL && cells::id(f.key) == mark.id)?;
            let area = [0., 0., picture.width.into(), picture.height.into()];
            (picture, area, 0)
        } else {
            let pattern = self.patterns.iter().find(|p| {
                p.id == mark.id && (mark.placement == 0 || p.placement == mark.placement)
            })?;
            let picture = self.files.iter().find(|f| f.key == pattern.key)?;
            // Keep the proportions and center the picture in its cells.
            let (w, h) = (f64::from(picture.width), f64::from(picture.height));
            let wide = pattern.cols as f64 * f64::from(CELL.0);
            let tall = pattern.rows as f64 * f64::from(CELL.1);
            let scale = (wide / w).min(tall / h);
            let (w, h) = (w * scale, h * scale);
            let area = [(wide - w) / 2., (tall - h) / 2., w, h];
            (picture, area, pattern.z)
        };
        Some(Placement {
            key: picture.key,
            x: tile.x,
            y: tile.y as i32,
            cols: tile.cols,
            rows: tile.rows,
            z,
            format: picture.format,
            width: picture.width,
            height: picture.height,
            view: Some(cut(tile, picture, area)?),
        })
    }

    /// The picture that `i` or else `I` names. Numbers mean the newest one.
    fn find(&self, args: &Args) -> Option<usize> {
        let (id, number) = (args.num("i"), args.num("I"));
        self.files.iter().rposition(|f| {
            f.format != SIXEL
                && if id != 0 {
                    f.id == id
                } else if number != 0 {
                    f.number == number
                } else {
                    f.id == 0
                }
        })
    }

    fn forget(&mut self, key: u64) {
        self.files.retain(|f| f.key != key);
        self.shown.retain(|p| p.view.key != key);
        self.patterns.retain(|p| p.key != key);
    }

    fn remove(&mut self, args: &Args, alt: bool, cursor: (usize, i32)) {
        let mut kind = args.get("d").unwrap_or("a").chars();
        let (Some(kind), None) = (kind.next(), kind.next()) else {
            return;
        };
        let free = kind.is_ascii_uppercase();
        let kind = kind.to_ascii_lowercase();
        if kind == 'f' {
            return self.remove_frame(args, free);
        }
        let ids = match kind {
            'i' => args.num("i")..=args.num("i"),
            'n' => {
                let newest = |f: &&Picture| f.number == args.num("I") && f.number != 0;
                let id = self.files.iter().rev().find(newest).map_or(0, |f| f.id);
                id..=id
            }
            'r' => args.num("x").max(1)..=args.num("y"),
            _ => 0..=0,
        };
        let placement = args.num("p");
        let named = |id, own| ids.contains(&id) && (placement == 0 || placement == own);
        let at = match kind {
            'c' => cursor,
            _ => (
                args.num("x").saturating_sub(1) as usize,
                args.num("y").saturating_sub(1) as i32,
            ),
        };
        let mut removed = Vec::new();
        self.shown.retain(|s| {
            let v = &s.view;
            let across = (v.x..v.x + v.cols).contains(&at.0);
            let down = (v.y..v.y + v.rows as i32).contains(&at.1);
            let level = v.z == args.int("z");
            let matched = match kind {
                'i' | 'n' | 'r' => named(s.id, s.placement),
                _ if s.alt != alt => false,
                'a' => v.y + v.rows as i32 > 0,
                'c' | 'p' => across && down,
                'q' => across && down && level,
                'x' => across,
                'y' => down,
                'z' => level,
                _ => false,
            };
            if matched {
                removed.push(v.key)
            }
            !matched
        });
        if matches!(kind, 'i' | 'n' | 'r') {
            self.patterns.retain(|p| {
                let matched = named(p.id, p.placement);
                if matched {
                    removed.push(p.key)
                }
                !matched
            });
        }
        if free {
            let named = matches!(kind, 'i' | 'n' | 'r');
            let (shown, patterns) = (&self.shown, &self.patterns);
            self.files.retain(|f| {
                !(removed.contains(&f.key) || named && f.format != SIXEL && ids.contains(&f.id))
                    || shown.iter().any(|s| s.view.key == f.key)
                    || patterns.iter().any(|p| p.key == f.key)
            });
        }
        self.collect()
    }

    /// Store a picture and return its key and id.
    fn upload(&mut self, args: &Args, data: &[u8]) -> Result<(u64, u32), &'static str> {
        let pixels = load(args, data)?;
        let mut id = args.num("i");
        if args.action() == "q" {
            return Ok((0, id));
        }
        let number = args.num("I");
        if number > 0 && id == 0 {
            id = 1;
            while self.files.iter().any(|f| f.id == id) {
                id += 1;
            }
        }
        if id != 0 {
            self.files.retain(|f| f.id != id);
            self.shown.retain(|p| p.id != id);
            self.patterns.retain(|p| p.id != id);
        }
        let key = self.add(Picture {
            id,
            number,
            key: 0,
            format: pixels.format,
            width: pixels.width,
            height: pixels.height,
            data: Rc::new(BASE64_STANDARD.encode(pixels.data)),
            alt: false,
            motion: None,
        });
        Ok((key, id))
    }

    fn add(&mut self, picture: Picture) -> u64 {
        self.serial += 1;
        let key = self.serial;
        self.files.push_back(Picture { key, ..picture });
        key
    }

    fn full(&self) -> bool {
        self.files.len() > FILES
            || self.files.iter().map(Picture::bytes).sum::<usize>() > MAX_DATA
            || self
                .files
                .iter()
                .map(|p| p.width as usize * p.height as usize * p.frames())
                .sum::<usize>()
                > MAX_PIXELS
            || self.files.iter().map(Picture::work).sum::<usize>() > WORK
    }

    /// Make room for a picture that fits by itself. The oldest go first. A
    /// program can send pictures now and show them later.
    fn fit(&mut self, key: u64) {
        while self.full() {
            let Some(oldest) = self.files.iter().map(|f| f.key).find(|k| *k != key) else {
                return;
            };
            self.forget(oldest);
        }
    }

    /// New output may search the history once more to make room.
    pub(super) fn begin(&mut self) {
        self.searched = false;
    }
}

impl<V: Vt> Emulator<V> {
    /// Drop SIXEL pictures that no cell shows any more. This reads the whole
    /// history, so do it only for an idle terminal or to make room.
    pub(super) fn sweep(&mut self) -> bool {
        if !self.graphics.has_sixel() {
            return false;
        }
        #[cfg(test)]
        {
            self.graphics.searches += 1;
        }
        let alt = self.vt.alternate();
        let mut found: Vec<u32> = Vec::new();
        let lines = -(self.vt.history() as i32)..self.vt.size().1.into();
        self.vt.rows(lines, &mut |_, row| {
            for cell in &row.cells {
                if let Some(id) = cells::sixel_id(cell)
                    && !found.contains(&id)
                {
                    found.push(id);
                }
            }
            found.len() <= FILES
        });
        if found.len() > FILES {
            return false;
        }
        let files = &mut self.graphics.files;
        let count = files.len();
        files.retain(|f| {
            // The history behind a full-screen program is out of reach.
            f.format != SIXEL || alt && !f.alt || found.contains(&cells::id(f.key))
        });
        files.len() != count
    }

    /// Look for unused pictures once after each change of the screen.
    pub(super) fn sweep_idle(&mut self, seq: u64) -> bool {
        std::mem::replace(&mut self.graphics.swept, seq) != seq && self.sweep()
    }

    /// Show the SIXEL picture in `P1;P2;P3q…`. Like text, it lives in cells.
    pub(super) fn sixel(&mut self, data: &[u8]) {
        self.turn.work += STEP;
        let Some(shape) = sixel::measure(data) else {
            return;
        };
        let alt = self.vt.alternate();
        let fixed = self.graphics.fixed;
        // Line breaks inside the data mean nothing.
        let text = data
            .iter()
            .filter(|b| b.is_ascii_graphic())
            .map(|b| char::from(*b))
            .collect();
        let picture = Picture {
            id: 0,
            number: 0,
            key: 0,
            format: SIXEL,
            width: shape.width,
            height: shape.height,
            data: Rc::new(text),
            alt,
            motion: None,
        };
        let (cols, rows) = picture.cells();
        let Size(columns, screen) = self.vt.size();
        let (x, mut y) = if fixed {
            (0, 0)
        } else {
            if self.vt.wrap_pending() {
                // This move ends at the edge, where the cursor already is.
                self.ansi(b"\x1b[C");
            }
            self.vt.cursor()
        };
        let cols_seen = cols.min(usize::from(columns) - x);
        if cols > 0 && rows > 0 {
            // A video draws each picture over the one before. Free that now.
            let mut first = None;
            self.vt.rows(y..y + 1, &mut |_, row| {
                first = cells::read(&row.cells[x], row.marks(&row.cells[x]), None);
                false
            });
            let covered = first.filter(|m| m.sixel && (m.row, m.col) == (0, 0));
            if let Some(mark) = covered {
                self.graphics.files.retain(|f| {
                    let (w, h) = f.cells();
                    f.format != SIXEL || cells::id(f.key) != mark.id || w > cols || h > rows
                });
            }
            let key = self.graphics.add(picture);
            if self.graphics.full() {
                self.sweep_for(key);
            }
            let keep = sixel::transparent(data);
            for row in 0..rows {
                if row > 0 && fixed {
                    y += 1;
                    if y == i32::from(screen) {
                        break;
                    }
                } else if row > 0 {
                    self.ansi(b"\x1bD");
                    y = self.vt.cursor().1;
                }
                self.vt.draw(Strip {
                    line: y,
                    x,
                    cols: cols_seen,
                    id: cells::id(key),
                    row: row as u32,
                    keep,
                });
            }
        }
        if fixed {
            return;
        }
        // The cursor goes to the row where the last band starts.
        let row = (shape.band / CELL.1) as usize;
        let drawn = rows.saturating_sub(1);
        for _ in drawn..row {
            self.ansi(b"\x1bD");
        }
        if row < drawn {
            self.ansi(format!("\x1b[{}A", drawn - row).as_bytes());
        }
        if self.graphics.beside {
            self.ansi(format!("\x1b[{}C", cols.max(1)).as_bytes());
        }
    }

    /// Make room for a new picture, whose cells may not exist yet. Search for
    /// unused ones only once for each piece of output.
    fn sweep_for(&mut self, key: u64) {
        if !std::mem::replace(&mut self.graphics.searched, true) {
            let new = self.graphics.files.iter().position(|f| f.key == key);
            let new = new.and_then(|index| self.graphics.files.remove(index));
            self.sweep();
            self.graphics.files.extend(new);
        }
        self.graphics.fit(key);
    }

    /// Answer XTSMGRAPHICS. The limits are fixed, so setting another fails.
    pub(super) fn graphics_limits(&mut self, query: &str) {
        let mut fields = query.split(';').map(|v| v.parse::<u32>().unwrap_or(0));
        let (item, action, value) = (
            fields.next().unwrap_or(0),
            fields.next().unwrap_or(0),
            fields.next().unwrap_or(0),
        );
        let colors = sixel::COLORS as u32;
        let reply = match (item, action) {
            (1 | 2, 0 | 5..) => format!("{item};2"),
            (1, 3) if value != colors => "1;3".into(),
            (1, _) => format!("1;0;{colors}"),
            (2, 1) => {
                let Size(cols, rows) = self.replies.size.get();
                let (w, h) = (u32::from(cols) * CELL.0, u32::from(rows) * CELL.1);
                format!("2;0;{w};{h}")
            }
            (2, 3) => "2;3".into(),
            (2, _) => {
                let side = MAX_PIXELS.isqrt();
                format!("2;0;{side};{side}")
            }
            _ => format!("{item};1"),
        };
        self.replies.push(format!("\x1b[?{reply}S").as_bytes());
    }

    pub(super) fn graphic(&mut self, header: &str, data: &[u8]) {
        self.turn.work += STEP;
        let mut args = Args(header);
        // Asking what is supported touches nothing, not even an upload.
        if args.action() == "q" && args.get("e").is_some() {
            let id = args.num("i");
            if id != 0 && args.num("q") == 0 {
                let reply = format!("\x1b_Gi={id}{};OK\x1b\\", args.supported());
                self.replies.push(reply.as_bytes());
            }
            return;
        }
        let mut partial = None;
        // A header that describes data begins a picture. Whoever sent the last one
        // did not finish it.
        let begins = ["f", "s", "v"].iter().any(|key| args.get(key).is_some());
        if let Some((head, mut buf)) = self.graphics.partial.take()
            && matches!(args.action(), "t" | "T" | "f")
            && !begins
        {
            if buf.len() + data.len() > MAX_DATA {
                return;
            }
            buf.extend_from_slice(data);
            if args.num("m") == 1 {
                self.graphics.partial = Some((head, buf));
                return;
            }
            partial = Some((head, buf));
        } else if args.num("m") == 1 {
            if header.len() <= 1024 {
                self.graphics.partial = Some((header.into(), data.to_vec()))
            }
            return;
        }
        let data = if let Some((head, buf)) = &partial {
            args = Args(head);
            buf.as_slice()
        } else {
            data
        };
        let alt = self.vt.alternate();
        if args.action() == "d" {
            self.graphics.remove(&args, alt, self.vt.cursor());
            return;
        }
        let result = self.transfer(&args, data, alt);
        let id = result.map_or_else(|_| args.num("i"), |done| done.0);
        let number = args.num("I");
        // Controlling an animation has no answer unless it fails.
        let quiet = args.num("q") > 0 || args.action() == "a";
        if (id != 0 || number != 0) && args.num("q") < 2 && (result.is_err() || !quiet) {
            let mut reply = format!("\x1b_Gi={id}");
            if number != 0 {
                reply.push_str(&format!(",I={number}"))
            }
            if let Some(p) = args.get("p").and_then(|v| v.parse::<u32>().ok()) {
                reply.push_str(&format!(",p={p}"))
            }
            if let Ok((_, Some(frame))) = result {
                reply.push_str(&format!(",r={frame}"))
            }
            let status = result.err().unwrap_or("OK");
            self.replies
                .push(format!("{reply};{status}\x1b\\").as_bytes());
        }
    }

    /// Returns the id of the picture and the number of a new or changed frame.
    fn transfer(
        &mut self,
        args: &Args,
        data: &[u8],
        alt: bool,
    ) -> Result<(u32, Option<u32>), &'static str> {
        if !matches!(args.get("t"), None | Some("d"))
            || args.get("e").is_some()
            || args.num("P") != 0
        {
            return Err("ENOTSUP:placement");
        }
        match args.action() {
            "q" | "t" => {
                if args.action() == "t" && args.num("i") == 0 && args.num("I") == 0 {
                    return Err("EINVAL:id");
                }
            }
            "f" | "a" | "c" => {
                if args.num("i") == 0 && args.num("I") == 0 {
                    return Err("EINVAL:id");
                }
                let index = self.graphics.find(args).ok_or("ENOENT:image")?;
                let id = self.graphics.files[index].id;
                let frame = match args.action() {
                    "f" => Some(self.graphics.frame(args, data)?),
                    "a" => self.graphics.control(args).map(|()| None)?,
                    _ => self.graphics.compose(args).map(|()| None)?,
                };
                return Ok((id, frame));
            }
            "T" | "p" => {}
            _ => return Err("ENOTSUP:action"),
        }
        let index = if args.action() == "p" {
            self.graphics.find(args).ok_or("ENOENT:image")?
        } else {
            let (key, id) = self.graphics.upload(args, data)?;
            if self.graphics.full() {
                self.sweep_for(key);
            }
            if args.action() != "T" {
                return Ok((id, None));
            }
            self.graphics.files.len() - 1
        };
        let picture = &self.graphics.files[index];
        let (key, id) = (picture.key, picture.id);
        let placement = args.num("p");
        let fit = Fit::new(args, picture);
        let Ok(Fit { cols, rows, view }) = fit else {
            self.graphics.collect();
            return Err("EINVAL:bounds");
        };
        if args.num("U") == 1 {
            let patterns = &mut self.graphics.patterns;
            patterns.retain(|p| p.id != id || p.placement != placement);
            if patterns.len() == SPOTS {
                patterns.pop_front();
            }
            patterns.push_back(Pattern {
                id,
                placement,
                key,
                cols,
                rows,
                z: args.int("z"),
            });
            return Ok((id, None));
        }
        let Size(ncols, nrows) = self.replies.size.get();
        let (x, y) = self.vt.cursor();
        let view = Placement {
            key,
            x,
            y,
            cols,
            rows,
            z: args.int("z"),
            format: picture.format,
            width: picture.width,
            height: picture.height,
            view,
        };
        if placement != 0 {
            self.graphics
                .shown
                .retain(|p| p.id != id || p.placement != placement)
        }
        if self.graphics.shown.len() == SPOTS {
            self.graphics.shown.pop_front();
        }
        self.graphics.shown.push_back(Spot {
            id,
            placement,
            alt,
            view,
        });
        self.graphics.collect();
        if args.num("C") == 0 {
            let down = rows.min(nrows as usize).saturating_sub(1);
            for _ in 0..down {
                self.ansi(b"\x1bD")
            }
            self.ansi(format!("\x1b[{}C", cols.min(ncols.into())).as_bytes());
        }
        Ok((id, None))
    }
}

#[cfg(test)]
mod tests;
