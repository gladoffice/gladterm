//! Join pictures of a scrolling area into one tall picture.
//!
//! Frames are compared as gray cells, eight pixels wide and one row high. A
//! new frame is placed only when one vertical shift explains it clearly better
//! than any other. A row is stored when it reaches the middle of the area, so
//! fixed headers, footers and lazily drawn rows near the edges do not repeat.
use anyhow::{Result, ensure};
use std::{
    fs::File,
    io::{BufReader, Read, Seek, Write},
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

/// Tall enough for long documents. Many viewers refuse taller pictures.
pub const MAX_HEIGHT: usize = 30_000;
pub const MIN_SIDE: usize = 64;
/// Unplaced frames in a row, about one second, that mean lost content.
const LOST: usize = 12;
const CELL: usize = 8;
const GROUPS: usize = 16;
const CANDIDATES: usize = 64;

/// One RGB picture without row padding, with the cells used to compare it.
pub struct Frame {
    width: usize,
    height: usize,
    rgb: Vec<u8>,
    sharp: Cells,
}

#[derive(Clone)]
struct Cells {
    cols: usize,
    // Differences up to this level are noise.
    noise: u8,
    gray: Vec<u8>,
}

/// Where the new frame sits, and the rows that no fixed element covers.
struct Placed {
    shift: isize,
    clear: Range<usize>,
}

struct Score {
    shift: isize,
    wrong: usize,
    detail: usize,
}

impl Score {
    fn ratio(&self) -> f32 {
        self.wrong as f32 / self.detail.max(1) as f32
    }
}

impl Frame {
    pub fn new(width: usize, height: usize, rgb: Vec<u8>) -> Self {
        assert_eq!(rgb.len(), width * height * 3);
        let cols = width.div_ceil(CELL);
        let mut gray = Vec::with_capacity(cols * height);
        for row in rgb.chunks_exact(width * 3) {
            let (cells, rest) = row.as_chunks::<{ CELL * 3 }>();
            let sum = |cell: &[u8]| cell.iter().map(|v| u32::from(*v)).sum::<u32>();
            gray.extend(cells.iter().map(|c| (sum(c) / (CELL as u32 * 3)) as u8));
            if !rest.is_empty() {
                gray.push((sum(rest) / rest.len() as u32) as u8);
            }
        }
        Self {
            width,
            height,
            rgb,
            sharp: Cells {
                cols,
                noise: 8,
                gray,
            },
        }
    }

    fn rows(&self, rows: Range<usize>) -> &[u8] {
        &self.rgb[rows.start * self.width * 3..rows.end * self.width * 3]
    }

    /// Find `self` in the coordinates of `old`. A positive shift means that
    /// the content moved up. None means no reliable answer.
    fn place(&self, old: &Self) -> Option<Placed> {
        if (self.width, self.height) != (old.width, old.height) {
            return None;
        }
        self.sharp.place(&old.sharp).or_else(|| {
            // Fractional display scales can move content by part of a pixel.
            self.sharp.soft().place(&old.sharp.soft())
        })
    }
}

impl Cells {
    fn height(&self) -> usize {
        self.gray.len() / self.cols
    }

    fn row(&self, y: usize) -> &[u8] {
        &self.gray[y * self.cols..][..self.cols]
    }

    fn soft(&self) -> Self {
        let last = self.height() - 1;
        let gray = (0..=last)
            .flat_map(|y| {
                let (a, b, c) = (
                    self.row(y.saturating_sub(1)),
                    self.row(y),
                    self.row((y + 1).min(last)),
                );
                (0..self.cols)
                    .map(move |x| ((u16::from(a[x]) + u16::from(b[x]) + u16::from(c[x])) / 3) as u8)
            })
            .collect();
        Self {
            cols: self.cols,
            noise: 24,
            gray,
        }
    }

    fn pick(&self, columns: &[usize]) -> Self {
        let rows = self.gray.chunks_exact(self.cols);
        Self {
            cols: columns.len(),
            noise: self.noise,
            gray: rows
                .flat_map(|row| columns.iter().map(|x| row[*x]))
                .collect(),
        }
    }

    /// Average neighbors into GROUPS columns. Unused ones stay zero.
    fn groups(&self) -> Self {
        let size = self.cols.div_ceil(GROUPS);
        let mut gray = Vec::with_capacity(GROUPS * self.height());
        for row in self.gray.chunks_exact(self.cols) {
            let mut out = [0; GROUPS];
            for (out, group) in out.iter_mut().zip(row.chunks(size)) {
                let sum: usize = group.iter().map(|v| usize::from(*v)).sum();
                *out = (sum / group.len()) as u8;
            }
            gray.extend(out);
        }
        Self {
            cols: GROUPS,
            noise: self.noise,
            gray,
        }
    }

    /// Mark cells that differ from the cell above or to the left.
    fn detail(&self) -> Vec<u8> {
        let differs = |a: &u8, b: &u8| u8::from(a.abs_diff(*b) > self.noise);
        let mut detail = vec![0; self.gray.len()];
        for (y, out) in detail.chunks_exact_mut(self.cols).enumerate() {
            let (row, above) = (self.row(y), self.row(y.saturating_sub(1)));
            for ((out, a), b) in out.iter_mut().zip(row).zip(above) {
                *out = differs(a, b);
            }
            for ((out, a), b) in out[1..].iter_mut().zip(&row[1..]).zip(row) {
                *out |= differs(a, b);
            }
        }
        detail
    }

    /// Compare every third row at one shift. Both have exactly GROUPS columns.
    fn rank(&self, detail: &[u8], old: &Self, rows: &Range<usize>, shift: isize) -> Score {
        let (from, to) = overlap(rows, shift);
        let (new, _) = self.gray.as_chunks::<GROUPS>();
        let (old, _) = old.gray.as_chunks::<GROUPS>();
        let (detail, _) = detail.as_chunks::<GROUPS>();
        let before = from.strict_add_signed(shift);
        let (mut wrong, mut informative) = (0, 0);
        for ((a, b), d) in new[from..to]
            .iter()
            .zip(&old[before..])
            .zip(&detail[from..to])
            .step_by(3)
        {
            let (w, i) = count(a, b, d, self.noise);
            wrong += w;
            informative += i;
        }
        Score {
            shift,
            wrong,
            detail: informative,
        }
    }

    /// Compare all cells inside `rows` of both pictures at one shift.
    fn score(&self, detail: &[u8], old: &Self, rows: &Range<usize>, shift: isize) -> Score {
        let (from, to) = overlap(rows, shift);
        let len = (to - from) * self.cols;
        let new = from * self.cols;
        let before = from.strict_add_signed(shift) * self.cols;
        let (a, a_rest) = self.gray[new..new + len].as_chunks::<128>();
        let (b, b_rest) = old.gray[before..before + len].as_chunks::<128>();
        let (d, d_rest) = detail[new..new + len].as_chunks::<128>();
        let pad = |rest: &[u8]| {
            let mut block = [0; 128];
            block[..rest.len()].copy_from_slice(rest);
            block
        };
        let (mut wrong, mut informative) =
            count(&pad(a_rest), &pad(b_rest), &pad(d_rest), self.noise);
        for ((a, b), d) in a.iter().zip(b).zip(d) {
            let (w, i) = count(a, b, d, self.noise);
            wrong += w;
            informative += i;
        }
        Score {
            shift,
            wrong,
            detail: informative,
        }
    }

    fn place(&self, old: &Self) -> Option<Placed> {
        let height = self.height();
        let whole = Placed {
            shift: 0,
            clear: 0..height,
        };
        let mut changed = vec![0; self.cols];
        for (a, b) in self
            .gray
            .chunks_exact(self.cols)
            .zip(old.gray.chunks_exact(self.cols))
        {
            for ((n, a), b) in changed.iter_mut().zip(a).zip(b) {
                *n += usize::from(a.abs_diff(*b) > self.noise);
            }
        }
        // A blinking caret or one changed digit does not make a column move.
        let active: Vec<_> = (0..self.cols)
            .filter(|x| changed[*x] > height / 64)
            .collect();
        if active.is_empty() {
            return Some(whole);
        }
        // Fixed bars can contain a clock or a progress line, so try more than
        // one guess of where they end. The best explanation wins.
        let (mut rows, mut scores) = (0..0, Vec::<Score>::new());
        for tolerance in [0, 10, 4] {
            let next = self.between_bars(old, &active, tolerance);
            let found = self.search(old, &active, &next);
            let ratio = |s: &[Score]| s.first().map_or(1., Score::ratio);
            if ratio(&found) < ratio(&scores) {
                (rows, scores) = (next, found);
            }
            if ratio(&scores) < 0.01 {
                break;
            }
        }
        let Some((best, others)) = scores.split_first() else {
            let detail: usize = self.detail().into_iter().map(usize::from).sum();
            let small = changed.iter().sum::<usize>() * 20 <= detail;
            return small.then_some(whole);
        };
        // Repeated rows can match at several shifts. Never guess between them.
        if others.iter().any(|s| {
            s.shift.abs_diff(best.shift) > 1
                && s.detail * 4 >= best.detail
                && s.wrong as f32 <= 2. * best.ratio() * s.detail as f32 + 8.
        }) {
            return None;
        }
        Some(Placed {
            shift: best.shift,
            clear: self.clear(old, &active, &rows, best.shift)?,
        })
    }

    /// Leave out rows at either end that did not change. With a tolerance of
    /// n, one cell in n and one row in five may differ.
    fn between_bars(&self, old: &Self, active: &[usize], tolerance: usize) -> Range<usize> {
        let height = self.height();
        let same = |y: usize| {
            let (new, old) = (self.row(y), old.row(y));
            let differs = |x: &&usize| new[**x].abs_diff(old[**x]) > self.noise;
            active.iter().filter(differs).count() * tolerance.max(1)
                <= active.len() * tolerance.min(1)
        };
        let bar = |rows: &mut dyn Iterator<Item = usize>| {
            let (mut bar, mut count) = (0, 0);
            for (i, y) in rows.take(height / 3).enumerate() {
                count += usize::from(same(y));
                if count * 5 >= (i + 1) * if tolerance == 0 { 5 } else { 4 } {
                    bar = i + 1;
                }
            }
            bar
        };
        bar(&mut (0..height))..height - bar(&mut (0..height).rev())
    }

    /// Every shift that explains the moving columns, best first.
    fn search(&self, old: &Self, active: &[usize], rows: &Range<usize>) -> Vec<Score> {
        let Some(reach) = rows.len().checked_sub((self.height() / 10).max(24)) else {
            return vec![];
        };
        let reach = reach as isize;
        // Rank every shift on a few wide groups, then compare all cells.
        let (new, before) = (self.pick(active), old.pick(active));
        let (coarse, coarse_old) = (new.groups(), before.groups());
        let detail = coarse.detail();
        let mut ranked: Vec<_> = (-reach..=reach)
            .map(|shift| coarse.rank(&detail, &coarse_old, rows, shift))
            .collect();
        let better = |a: &Score, b: &Score| {
            (a.ratio().total_cmp(&b.ratio())).then(a.shift.abs().cmp(&b.shift.abs()))
        };
        if ranked.len() > CANDIDATES {
            ranked.select_nth_unstable_by(CANDIDATES, better);
            ranked.truncate(CANDIDATES);
        }
        let detail = new.detail();
        let mut scores: Vec<_> = ranked
            .iter()
            .map(|s| new.score(&detail, &before, rows, s.shift))
            .filter(|s| s.detail >= 24 && s.ratio() <= 0.25)
            .collect();
        scores.sort_by(better);
        scores
    }

    /// The longest run of rows without elements that stay while others move.
    fn clear(
        &self,
        old: &Self,
        active: &[usize],
        rows: &Range<usize>,
        shift: isize,
    ) -> Option<Range<usize>> {
        let height = self.height();
        let (from, to) = overlap(rows, shift);
        let mut moving = vec![false; self.cols];
        for x in active {
            moving[*x] = true;
        }
        let detail = self.detail();
        let (mut still, mut moved) = (0, active.len());
        // An unchanged column belongs to a side bar unless it also fits the shift.
        for x in (0..self.cols).filter(|x| !active.contains(x)) {
            let at = |cells: &Self, y: usize| cells.gray[y * self.cols + x];
            let wrong = (from..to)
                .filter(|y| at(self, *y).abs_diff(at(old, y.strict_add_signed(shift))) > self.noise)
                .count();
            moving[x] = wrong <= (to - from) / 20;
            if !moving[x] {
                still += 1;
            } else if (from..to).any(|y| detail[y * self.cols + x] == 1) {
                moved += 1;
            }
        }
        // A small ticker inside a still page is not scrolling.
        if still > moved * 2 {
            return None;
        }
        let fixed = |a: &Self, b: &Self, y: usize, other: usize| {
            let cells = a.row(y).iter().zip(b.row(y)).zip(b.row(other)).zip(&moving);
            let count: usize = cells
                .map(|(((v, stayed), moved), moving)| {
                    let same = v.abs_diff(*stayed) <= self.noise;
                    usize::from(same & (v.abs_diff(*moved) > self.noise) & moving)
                })
                .sum();
            count >= (self.cols / 40).max(3)
        };
        let mut clear = 0..0;
        let mut start = 0;
        for y in 0..=height {
            // The row to compare with can itself lie under a bar. Only a row
            // that stayed according to both neighbors is covered.
            let after = y.checked_add_signed(shift).filter(|o| *o < height);
            let before = y.checked_add_signed(-shift).filter(|o| *o < height);
            let covered = y == height
                || shift != 0
                    && after.or(before).is_some()
                    && after.is_none_or(|o| fixed(self, old, y, o))
                    && before.is_none_or(|o| fixed(old, self, y, o));
            if covered {
                if y - start > clear.len() {
                    clear = start..y;
                }
                start = y + 1;
            }
        }
        (clear.len() > shift.unsigned_abs() + 8).then_some(clear)
    }
}

// Byte counters over a fixed length compile to vector code.
fn count<const N: usize>(a: &[u8; N], b: &[u8; N], detail: &[u8; N], noise: u8) -> (usize, usize) {
    let (mut wrong, mut informative) = (0, 0);
    for i in 0..N {
        let differs = u8::from(a[i].abs_diff(b[i]) > noise);
        wrong += differs;
        informative += differs | detail[i];
    }
    (usize::from(wrong), usize::from(informative))
}

// Rows of the new picture that also exist in the old one.
fn overlap(rows: &Range<usize>, shift: isize) -> (usize, usize) {
    let distance = shift.unsigned_abs();
    if shift > 0 {
        (rows.start, rows.end - distance)
    } else {
        (rows.start + distance, rows.end)
    }
}

/// A continuous picture. Rows above the middle of the lowest frame are in the
/// file and that frame holds the rest.
struct Strip {
    file: Option<File>,
    stored: usize,
    last: Arc<Frame>,
    at: isize,
    lowest: Arc<Frame>,
    grown: usize,
}

impl Strip {
    fn new(frame: Arc<Frame>) -> Self {
        Self {
            file: None,
            stored: 0,
            last: frame.clone(),
            at: 0,
            lowest: frame,
            grown: 0,
        }
    }

    fn push(&mut self, frame: &Arc<Frame>, dir: &Path) -> Result<bool> {
        let Some(Placed { shift, clear }) = frame.place(&self.last) else {
            return Ok(false);
        };
        self.at += shift;
        if self.grown == 0 && self.at < 0 {
            // Nothing is joined yet, so start from the higher position.
            *self = Self::new(frame.clone());
            return Ok(true);
        }
        self.last = frame.clone();
        let Some(at) = usize::try_from(self.at).ok().filter(|at| *at >= self.grown) else {
            return Ok(true);
        };
        if at > self.grown {
            let file = match &mut self.file {
                Some(file) => file,
                None => self.file.insert(tempfile::tempfile_in(dir)?),
            };
            let middle = clear.start.midpoint(clear.end);
            let end = at + middle;
            // The previous frame supplies the top of the picture, and rows
            // that a large step moved under a fixed header.
            let seam = (at + clear.start)
                .max(self.grown + middle)
                .clamp(self.stored, end.max(self.stored));
            file.write_all(
                self.lowest
                    .rows(self.stored - self.grown..seam - self.grown),
            )?;
            if end > seam {
                file.write_all(frame.rows(seam - at..end - at))?;
            }
            self.stored = end.max(self.stored);
            self.grown = at;
        }
        self.lowest = frame.clone();
        Ok(true)
    }
}

/// A finished picture and what the user should know about it.
#[derive(Debug)]
pub struct Picture {
    pub path: PathBuf,
    /// Some content went by without a reliable overlap.
    pub missing: bool,
    pub full: bool,
}

pub struct Stitcher {
    dir: PathBuf,
    main: Strip,
    // Frames that do not fit. They replace a shorter main picture, for example
    // when another window covered the area at first.
    spare: Option<Strip>,
    lost: usize,
    broken: bool,
}

impl Stitcher {
    pub fn new(first: Frame, dir: PathBuf) -> Self {
        Self {
            dir,
            main: Strip::new(first.into()),
            spare: None,
            lost: 0,
            broken: false,
        }
    }

    pub fn full(&self) -> bool {
        self.main.grown + self.main.lowest.height >= MAX_HEIGHT
    }

    /// `away` means that no GladTerm window has the keyboard. A GladTerm
    /// window over the area is expected before and after scrolling.
    pub fn push(&mut self, frame: Frame, away: bool) -> Result<()> {
        let frame = Arc::new(frame);
        if self.main.push(&frame, &self.dir)? {
            self.spare = None;
            self.lost = 0;
            return Ok(());
        }
        if !away && self.main.grown > 0 {
            return Ok(());
        }
        self.lost += usize::from(away);
        let fits = match &mut self.spare {
            Some(spare) => spare.push(&frame, &self.dir)?,
            None => false,
        };
        if !fits {
            self.spare = Some(Strip::new(frame));
        }
        if let Some(spare) = self.spare.take_if(|s| s.grown > self.main.grown) {
            self.broken |= self.main.grown > 0;
            self.main = spare;
            self.lost = 0;
        }
        Ok(())
    }

    pub fn save(self, path: PathBuf) -> Result<Picture> {
        let full = self.full();
        let missing = self.broken || self.lost >= LOST;
        let strip = self.main;
        ensure!(
            strip.grown > 0,
            "No scrolling was seen in the selected area. Start again and scroll down slowly."
        );
        let frame = &strip.lowest;
        let height = (strip.grown + frame.height).min(MAX_HEIGHT);
        let stored = strip.stored.min(height);
        let mut out = tempfile::NamedTempFile::new_in(&self.dir)?;
        let mut encoder = png::Encoder::new(out.as_file_mut(), frame.width as u32, height as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header()?;
        let mut stream = writer.stream_writer()?;
        if let Some(mut file) = strip.file {
            file.rewind()?;
            let bytes = (stored * frame.width * 3) as u64;
            std::io::copy(&mut BufReader::new(file).take(bytes), &mut stream)?;
        }
        stream.write_all(frame.rows(stored - strip.grown..height - strip.grown))?;
        stream.finish()?;
        writer.finish()?;
        out.persist_noclobber(&path)?;
        Ok(Picture {
            path,
            missing,
            full,
        })
    }
}

#[cfg(test)]
mod tests;
