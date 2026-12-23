//! Direct transfers only. A PTY must never cause a host file or shared memory read.
use super::{Alacritty, Dimensions, Handler, M, Size};
use crate::terminal::{CELL, Placement};
use base64::prelude::*;
use std::{collections::VecDeque, io::Read, rc::Rc};

pub(super) const MAX_DATA: usize = 6 * 1024 * 1024;
const PIXELS: usize = 8 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Graphics {
    serial: u64,
    files: VecDeque<Picture>,
    shown: VecDeque<Spot>,
    partial: Option<(String, Vec<u8>)>,
}

struct Picture {
    id: u32,
    number: u32,
    key: u64,
    format: u32,
    width: u32,
    height: u32,
    data: Rc<String>,
}

struct Spot {
    id: u32,
    placement: u32,
    alt: bool,
    view: Placement,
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
    fn action(&self) -> &str {
        self.get("a").unwrap_or("t")
    }
}
impl Graphics {
    pub fn scroll(&mut self, alt: bool, shift: i32, history: usize) {
        self.shown.retain_mut(|p| {
            if p.alt != alt {
                return true;
            }
            p.view.y -= shift;
            p.view.y + p.view.rows as i32 > -(history as i32)
        });
        self.collect();
    }
    fn collect(&mut self) {
        self.files
            .retain(|pic| pic.id != 0 || self.shown.iter().any(|p| p.view.key == pic.key));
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
    pub fn reset(&mut self) {
        self.files.clear();
        self.shown.clear();
        self.partial = None;
    }
    pub fn active(&self) -> bool {
        !self.shown.is_empty()
    }
    pub fn visible(
        &self,
        alt: bool,
        offset: i32,
        rows: usize,
        output: &mut Vec<Placement>,
    ) -> Vec<(u64, Rc<String>)> {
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
        output.sort_by_key(|p| p.z);
        self.files
            .iter()
            .filter(|f| output.iter().any(|p| p.key == f.key))
            .map(|f| (f.key, f.data.clone()))
            .collect()
    }
    fn remove(&mut self, args: &Args, alt: bool) {
        let kind = args.get("d").unwrap_or("a");
        let (id, placement) = (args.num("i"), args.num("p"));
        let mut removed = Vec::new();
        self.shown.retain(|s| {
            let matched = match kind {
                "a" | "A" => s.alt == alt && s.view.y + s.view.rows as i32 > 0,
                "i" | "I" => s.id == id && (placement == 0 || placement == s.placement),
                "p" | "P" => {
                    s.alt == alt
                        && (s.view.x..s.view.x + s.view.cols)
                            .contains(&(args.num("x").saturating_sub(1) as usize))
                        && (s.view.y..s.view.y + s.view.rows as i32)
                            .contains(&(args.num("y").saturating_sub(1) as i32))
                }
                _ => false,
            };
            if matched {
                removed.push(s.view.key)
            }
            !matched
        });
        if matches!(kind, "A" | "I" | "P") {
            self.files.retain(|f| {
                !(removed.contains(&f.key) || kind == "I" && f.id == id)
                    || self.shown.iter().any(|s| s.view.key == f.key)
            });
        }
        self.collect()
    }

    fn upload(&mut self, args: &Args, data: &[u8]) -> Result<u32, &'static str> {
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
            || w > 8192
            || h > 8192
            || w as usize * h as usize > PIXELS
            || bytes.len() > MAX_DATA * 3 / 4
        {
            return Err("E2BIG:image");
        }
        if format != 100 && bytes.len() != w as usize * h as usize * (format as usize / 8) {
            return Err("EINVAL:dimensions");
        }
        let mut id = args.num("i");
        if args.action() == "q" {
            return Ok(id);
        }
        self.serial += 1;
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
        }
        self.files.push_back(Picture {
            id,
            number,
            key: self.serial,
            format,
            width: w,
            height: h,
            data: Rc::new(BASE64_STANDARD.encode(bytes)),
        });
        while self.files.len() > 64
            || self.files.iter().map(|p| p.data.len()).sum::<usize>() > MAX_DATA
            || self
                .files
                .iter()
                .map(|p| p.width as usize * p.height as usize)
                .sum::<usize>()
                > PIXELS
        {
            let key = self.files.pop_front().unwrap().key;
            self.shown.retain(|p| p.view.key != key);
        }
        Ok(id)
    }
}

impl Alacritty {
    pub(super) fn graphic(&mut self, header: &str, data: &[u8]) {
        let mut args = Args(header);
        let mut partial = None;
        if let Some((head, mut buf)) = self.graphics.partial.take()
            && matches!(args.action(), "t" | "T")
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
        let alt = self.vt.mode().contains(M::ALT_SCREEN);
        if args.action() == "d" {
            self.graphics.remove(&args, alt);
            return;
        }
        let result = self.transfer(&args, data, alt);
        let id = result.unwrap_or_else(|_| args.num("i"));
        let number = args.num("I");
        if (id != 0 || number != 0) && args.num("q") < 2 && (result.is_err() || args.num("q") == 0)
        {
            let mut reply = format!("\x1b_Gi={id}");
            if number != 0 {
                reply.push_str(&format!(",I={number}"))
            }
            if let Some(p) = args.get("p").and_then(|v| v.parse::<u32>().ok()) {
                reply.push_str(&format!(",p={p}"))
            }
            let status = result.err().unwrap_or("OK");
            self.replies
                .push(format!("{reply};{status}\x1b\\").as_bytes());
        }
    }

    fn transfer(&mut self, args: &Args, data: &[u8], alt: bool) -> Result<u32, &'static str> {
        if !matches!(args.get("t"), None | Some("d"))
            || args.num("U") != 0
            || args.get("e").is_some()
            || ["x", "y", "w", "h", "X", "Y"]
                .iter()
                .any(|k| args.num(k) != 0)
        {
            return Err("ENOTSUP:placement");
        }
        let id = match args.action() {
            "q" | "t" => {
                if args.action() == "t" && args.num("i") == 0 && args.num("I") == 0 {
                    return Err("EINVAL:id");
                }
                return self.graphics.upload(args, data);
            }
            "T" => self.graphics.upload(args, data)?,
            "p" => args.num("i"),
            _ => return Err("ENOTSUP:action"),
        };
        let number = args.num("I");
        let picture = self
            .graphics
            .files
            .iter()
            .rev()
            .find(|f| {
                if id != 0 {
                    f.id == id
                } else if number != 0 {
                    f.number == number
                } else {
                    f.id == 0
                }
            })
            .ok_or("ENOENT:image")?;
        let (w, h) = (picture.width as usize, picture.height as usize);
        let (cw, ch) = (usize::from(CELL.0), usize::from(CELL.1));
        let mut cols = args.num("c") as usize;
        let mut rows = args.num("r") as usize;
        if cols == 0 {
            cols = if rows == 0 {
                w.div_ceil(cw)
            } else {
                (w * rows.min(4096) * ch).div_ceil(h * cw)
            }
        }
        if rows == 0 {
            rows = if args.num("c") == 0 {
                h.div_ceil(ch)
            } else {
                (h * cols.min(4096) * cw).div_ceil(w * ch)
            }
        }
        let Size(ncols, nrows) = self.replies.size.get();
        let cursor = self.vt.grid().cursor.point;
        let id = picture.id;
        let placement = args.num("p");
        let view = Placement {
            key: picture.key,
            x: cursor.column.0,
            y: cursor.line.0,
            cols: cols.clamp(1, 4096),
            rows: rows.clamp(1, 4096),
            z: args.get("z").and_then(|s| s.parse().ok()).unwrap_or(0),
            format: picture.format,
            width: picture.width,
            height: picture.height,
        };
        if placement != 0 {
            self.graphics
                .shown
                .retain(|p| p.id != id || p.placement != placement)
        }
        if self.graphics.shown.len() == 256 {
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
            let before = self.vt.grid().cursor.point.line.0;
            let history = self.vt.grid().history_size();
            let top = self.row(0);
            for _ in 0..down {
                self.vt.linefeed()
            }
            if !alt {
                let risen = self.risen(top, 0);
                self.count_evicted(history, risen)
            }
            let shift = down as i32 + before - self.vt.grid().cursor.point.line.0;
            self.shift(shift, self.vt.grid().history_size());
            self.vt.move_forward(cols.min(ncols as usize));
        }
        Ok(id)
    }
}
