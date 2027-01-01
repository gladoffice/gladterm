use super::{Bounds, Cell, Frame, Grid, Pixels, Window, point, px, size};
use crate::{
    sixel::{self, MAX_PIXELS, MAX_SIDE, WORK},
    terminal::{Animation, Placement, SIXEL, Step, Terminal},
};
use base64::prelude::*;
use gpui::RenderImage;
use image::{ImageDecoder, RgbaImage};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};

pub(crate) type Pictures = Vec<(u64, Arc<Picture>)>;

/// All frames of one picture, decoded.
#[derive(Debug, PartialEq)]
pub(crate) struct Picture {
    frames: Vec<Arc<RenderImage>>,
    motion: Option<Motion>,
}

#[derive(Clone, Debug, PartialEq)]
struct Motion {
    /// `elapsed` is part of `since`, so that equal states are equal.
    state: Animation,
    since: Instant,
}

impl Picture {
    /// The frame to show now and when to look again.
    pub fn frame(&self, still: bool) -> (&Arc<RenderImage>, Option<Duration>) {
        let (index, next) = match &self.motion {
            None => (0, None),
            Some(m) if still => (m.state.frame, None),
            Some(m) => {
                let now = m.state.at(m.since.elapsed().as_millis() as u64);
                (now.frame, now.next)
            }
        };
        // `resolve` never keeps a picture without frames.
        let frame = self.frames.get(index).unwrap_or(&self.frames[0]);
        (frame, next.map(Duration::from_millis))
    }
}

/// The images of `old` that `new` no longer needs on the graphics card.
pub(crate) fn unused(old: &Pictures, new: &Pictures) -> Vec<Arc<RenderImage>> {
    let same = |picture| new.iter().any(|(_, p)| Arc::ptr_eq(p, picture));
    let old: Vec<_> = old.iter().filter(|(_, p)| !same(p)).collect();
    if old.is_empty() {
        return Vec::new();
    }
    let kept: HashSet<_> = new
        .iter()
        .flat_map(|(_, p)| p.frames.iter().map(Arc::as_ptr))
        .collect();
    old.iter()
        .flat_map(|(_, p)| &p.frames)
        .filter(|image| !kept.contains(&Arc::as_ptr(image)))
        .cloned()
        .collect()
}

fn render(mut image: RgbaImage) -> Arc<RenderImage> {
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2)
    }
    Arc::new(RenderImage::new(vec![image::Frame::new(image)]))
}

// Decode once on the frame reader. Never pass terminal-supplied paths or URLs
// to the platform's asset loader.
fn decode(format: u32, (w, h): (u32, u32), data: &str) -> Option<RgbaImage> {
    if format == SIXEL {
        let (shape, pixels) = sixel::decode(data.as_bytes())?;
        return RgbaImage::from_raw(w, h, pixels).filter(|_| (shape.width, shape.height) == (w, h));
    }
    let bytes = BASE64_STANDARD.decode(data).ok()?;
    Some(match format {
        24 => image::DynamicImage::ImageRgb8(image::RgbImage::from_raw(w, h, bytes)?).into_rgba8(),
        32 => RgbaImage::from_raw(w, h, bytes)?,
        100 => {
            let mut limits = image::Limits::default();
            limits.max_alloc = Some(64 * 1024 * 1024);
            limits.max_image_width = Some(w);
            limits.max_image_height = Some(h);
            let decoder =
                image::codecs::png::PngDecoder::with_limits(std::io::Cursor::new(bytes), limits)
                    .ok()?;
            if decoder.dimensions() != (w, h) {
                return None;
            }
            image::DynamicImage::from_decoder(decoder)
                .ok()?
                .into_rgba8()
        }
        _ => return None,
    })
}

/// Put a color on another one, both with straight alpha.
fn over(bottom: &mut [u8], top: &[u8], replace: bool) {
    let alpha = u32::from(top[3]);
    if replace || alpha == 255 {
        return bottom.copy_from_slice(top);
    }
    // Everything is multiplied by 255 until the end.
    let below = u32::from(bottom[3]) * (255 - alpha);
    let sum = alpha * 255 + below;
    if sum == 0 {
        return;
    }
    for i in 0..3 {
        let color = u32::from(top[i]) * alpha * 255 + u32::from(bottom[i]) * below;
        bottom[i] = ((color + sum / 2) / sum) as u8;
    }
    bottom[3] = ((sum + 127) / 255) as u8;
}

/// Put a picture on another one. The caller checks the bounds.
fn blend(canvas: &mut RgbaImage, at: (u32, u32), image: &RgbaImage, replace: bool) {
    for (x, y, top) in image.enumerate_pixels() {
        let bottom = canvas.get_pixel_mut(at.0 + x, at.1 + y);
        over(&mut bottom.0, &top.0, replace);
    }
}

/// A frame while steps change it, with its pixels in the order of the graphics
/// card. The first change copies the pixels and all later ones use that copy.
enum Canvas {
    Ready(Arc<RenderImage>),
    Open(RgbaImage),
}

impl Canvas {
    fn bytes(&self) -> Option<&[u8]> {
        match self {
            Self::Ready(image) => image.as_bytes(0),
            Self::Open(image) => Some(image.as_raw()),
        }
    }

    fn copy(&self, (w, h): (u32, u32)) -> Option<RgbaImage> {
        RgbaImage::from_raw(w, h, self.bytes()?.to_vec())
    }

    /// The caller checks the bounds.
    fn part(&self, width: u32, at: (u32, u32), (w, h): (u32, u32)) -> Option<RgbaImage> {
        let bytes = self.bytes()?;
        let mut part = Vec::with_capacity(w as usize * h as usize * 4);
        for y in at.1..at.1 + h {
            let start = (y as usize * width as usize + at.0 as usize) * 4;
            part.extend_from_slice(bytes.get(start..start + w as usize * 4)?);
        }
        RgbaImage::from_raw(w, h, part)
    }

    fn open(&mut self, size: (u32, u32)) -> Option<&mut RgbaImage> {
        if let Self::Ready(_) = self {
            *self = Self::Open(self.copy(size)?);
        }
        match self {
            Self::Ready(_) => None,
            Self::Open(image) => Some(image),
        }
    }

    fn finish(self) -> Arc<RenderImage> {
        match self {
            Self::Ready(image) => image,
            Self::Open(image) => Arc::new(RenderImage::new(vec![image::Frame::new(image)])),
        }
    }
}

/// Apply one step. The service checked it, but it may be faulty.
fn apply(frames: &mut Vec<Canvas>, step: Step, data: &str, size: (u32, u32)) {
    let inside = |at: (u32, u32), part: (u32, u32)| {
        u64::from(at.0) + u64::from(part.0) <= size.0.into()
            && u64::from(at.1) + u64::from(part.1) <= size.1.into()
    };
    match step {
        Step::Draw {
            frame,
            base,
            color,
            at,
            format,
            size: part,
            replace,
        } => {
            // Keep a frame that cannot be decoded, or later numbers are wrong.
            if frame >= frames.len() {
                let new = if let Some(base) = base {
                    frames.get(base).and_then(|frame| frame.copy(size))
                } else {
                    let [r, g, b, a] = color.to_be_bytes();
                    let color = image::Rgba([b, g, r, a]);
                    Some(RgbaImage::from_pixel(size.0, size.1, color))
                };
                let Some(new) = new else { return };
                frames.push(Canvas::Open(new));
            }
            let last = frames.len() - 1;
            if inside(at, part)
                && let Some(mut top) = decode(format, part, data)
                && let Some(canvas) = frames[frame.min(last)].open(size)
            {
                for pixel in top.pixels_mut() {
                    pixel.0.swap(0, 2)
                }
                blend(canvas, at, &top, replace);
            }
        }
        Step::Copy {
            from,
            to,
            source,
            at,
            size: part,
            replace,
        } => {
            if inside(source, part)
                && inside(at, part)
                && let Some(top) = frames.get(from).and_then(|f| f.part(size.0, source, part))
                && let Some(canvas) = frames.get_mut(to).and_then(|f| f.open(size))
            {
                blend(canvas, at, &top, replace);
            }
        }
        Step::Remove { frame } => {
            if frames.len() > 1 && frame < frames.len() {
                frames.remove(frame);
            }
        }
    }
}

/// Decode what is new and keep the rest of `base`. The animations move from the
/// terminal into the pictures.
pub(crate) fn resolve(
    terminal: &mut Terminal,
    data: &[(u64, String)],
    base: &Pictures,
) -> Pictures {
    let mut out = Pictures::new();
    let mut remaining = MAX_PIXELS;
    let mut work = 0usize;
    let mut animations = std::mem::take(&mut terminal.animations);
    if terminal.images.is_empty() {
        return out;
    }
    let data: HashMap<u64, &str> = data.iter().map(|(key, v)| (*key, v.as_str())).collect();
    for p in terminal.images.iter().take(256) {
        if out.iter().any(|(key, _)| *key == p.key) {
            continue;
        }
        let known = base.iter().find(|(key, _)| *key == p.key).map(|(_, p)| p);
        let state = animations
            .iter_mut()
            .find(|a| a.key == p.key)
            .map(std::mem::take)
            .filter(|state| !state.gaps.is_empty());
        let side = p.width as usize * p.height as usize;
        let most = remaining / side.max(1);
        if side == 0 || most == 0 || p.width > MAX_SIDE || p.height > MAX_SIDE {
            continue;
        }
        if state.is_none()
            && let Some(known) = known.filter(|known| known.motion.is_none())
        {
            remaining -= side;
            out.push((p.key, known.clone()));
            continue;
        }
        let size = (p.width, p.height);
        // The service only adds steps, so those already applied stay valid.
        let done = |known: &&Arc<Picture>| known.motion.as_ref().map_or(0, |m| m.state.steps.len());
        let mut frames = match known {
            Some(known) => known.frames.clone(),
            None => {
                let image = data
                    .get(&p.key)
                    .and_then(|text| decode(p.format, size, text));
                let Some(image) = image else { continue };
                vec![render(image)]
            }
        };
        let motion = state.map(|mut state| {
            let done = known.as_ref().map_or(0, done);
            let mut canvases: Vec<_> = frames.drain(..).map(Canvas::Ready).collect();
            for key in state.steps.iter().skip(done) {
                if let Some((step, data)) = data.get(key).and_then(|text| text.split_once('\n'))
                    && let Ok(step) = serde_json::from_str::<Step>(step)
                    && (canvases.len() < most
                        || !matches!(step, Step::Draw { frame, .. } if frame >= canvases.len()))
                {
                    // The service has the same limit for all steps together.
                    work = work.saturating_add(step.work(side, canvases.len()));
                    if work > WORK {
                        break;
                    }
                    apply(&mut canvases, step, data, size);
                }
            }
            frames.extend(canvases.into_iter().map(Canvas::finish));
            let elapsed = Duration::from_millis(std::mem::take(&mut state.elapsed));
            let old = known.and_then(|known| known.motion.as_ref());
            // Keep the clock while the program changes nothing.
            match old.filter(|old| old.state.version == state.version) {
                Some(old) => old.clone(),
                None => Motion {
                    state,
                    since: Instant::now()
                        .checked_sub(elapsed)
                        .unwrap_or_else(Instant::now),
                },
            }
        });
        remaining -= side * frames.len().min(most);
        let picture = Picture { frames, motion };
        let picture = match known.filter(|known| known.as_ref() == &picture) {
            Some(known) => known.clone(),
            None => Arc::new(picture),
        };
        out.push((p.key, picture));
    }
    out
}

/// Whether this placement can be drawn on a grid of this size.
pub(super) fn valid(p: &Placement, frame: &Frame) -> bool {
    let view = p.view();
    p.x < frame.cols
        && p.rows <= 4096
        && p.cols <= 4096
        && p.y >= -4096
        && p.y < frame.rows as i32
        && view.area[2] > 0.
        && view.area[3] > 0.
        && view.part[2] > 0.
        && view.part[3] > 0.
}

/// Whether a picture lies on these cells.
fn covers(p: &Placement, frame: &Frame, row: usize, start: usize, width: usize) -> bool {
    let [x, y, w, h] = p.view().area;
    let (left, top) = (p.x as f32 + x, p.y as f32 + y);
    valid(p, frame)
        && left < (start + width) as f32
        && left + w > start as f32
        && top < (row + 1) as f32
        && top + h > row as f32
}

/// Whether a picture lies below these cells, so that their background is not
/// the one of the theme.
pub(super) fn behind(frame: &Frame, row: usize, start: usize, width: usize) -> bool {
    let mut images = frame.terminal.images.iter();
    images.any(|p| p.z < 0 && covers(p, frame, row, start, width))
}

/// The whole picture that is uppermost in this cell, with the frame it shows now.
pub(super) fn under(frame: &Frame, (row, col): Cell, still: bool) -> Option<Arc<RenderImage>> {
    let images = frame.terminal.images.iter().take(256);
    let (_, picture) = images
        .filter(|p| covers(p, frame, row, col, 1))
        .filter_map(|p| Some((p, &frame.pictures.iter().find(|(key, _)| *key == p.key)?.1)))
        // Later ones are painted over earlier ones, but those below the text first.
        .max_by_key(|(p, _)| p.z >= 0)?;
    Some(picture.frame(still).0.clone())
}

impl Grid {
    /// Returns when a visible animation shows its next frame.
    pub(super) fn paint_pictures(
        &self,
        frame: &Frame,
        bounds: Bounds<Pixels>,
        below: bool,
        still: bool,
        budget: &mut usize,
        w: &mut Window,
    ) -> Option<Duration> {
        let m = self.metrics;
        let mask = w.content_mask().bounds;
        let mut wake: Option<Duration> = None;
        for p in frame.terminal.images.iter().take(256) {
            if (p.z < 0) != below || !valid(p, frame) {
                continue;
            }
            let Some((_, picture)) = frame.pictures.iter().find(|(key, _)| *key == p.key) else {
                continue;
            };
            let view = p.view();
            let [x, y, width, height] = view.area;
            let area = Bounds::new(
                bounds.origin + point(px((p.x as f32 + x) * m.cw), px((p.y as f32 + y) * m.ch)),
                size(px(width * m.cw), px(height * m.ch)),
            );
            let shown = area.intersect(&bounds).intersect(&mask);
            if shown.is_empty() {
                continue;
            }
            let (data, next) = picture.frame(still);
            wake = [wake, next].into_iter().flatten().min();
            let [left, top, w_part, h_part] = view.part;
            let whole = view.part == [0., 0., p.width as f32, p.height as f32];
            let (clip, full) = if whole {
                (bounds, area)
            } else {
                // Place the whole picture so that this part lands in its area.
                let (sx, sy) = (area.size.width / w_part, area.size.height / h_part);
                let full = Bounds::new(
                    area.origin - point(sx * left, sy * top),
                    size(sx * p.width as f32, sy * p.height as f32),
                );
                (area.intersect(&bounds), full)
            };
            // The graphics chip blends enlarged pixels with each other and with the
            // neighbors in the sprite atlas. Draw those of a tiny picture one by one.
            let (cols, rows, scale) = (p.width as usize, p.height as usize, w.scale_factor());
            let side = (full.size.width / cols as f32).min(full.size.height / rows as f32);
            let count = cols * rows;
            if (count == 1 || count <= 256.min(*budget) && side * scale >= px(2.))
                && let Some(bytes) = data.as_bytes(0)
            {
                let edge = |x: usize, y: usize| {
                    let at = |from: Pixels, size: Pixels, i: usize, n: usize| {
                        ((from + size * (i as f32 / n as f32)) * scale).round() / scale
                    };
                    point(
                        at(full.origin.x, full.size.width, x, cols),
                        at(full.origin.y, full.size.height, y, rows),
                    )
                };
                for (i, &[b, g, r, a]) in bytes.as_chunks().0.iter().enumerate() {
                    let (x, y) = (i % cols, i / cols);
                    let cell = Bounds::from_corners(edge(x, y), edge(x + 1, y + 1));
                    let color = gpui::rgba(u32::from_be_bytes([r, g, b, a]));
                    w.paint_quad(gpui::fill(cell.intersect(&clip), color));
                }
                *budget -= count.min(*budget);
                continue;
            }
            // The graphics chip can refuse a long side. The text, the links and the
            // cursor are still to be drawn, so leave only this picture out.
            let _ = w.paint_image(clip, full, Default::default(), data.clone(), 0, false);
        }
        wake
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::Play;

    const RED: [u8; 4] = [0, 0, 255, 255];
    const BLUE: [u8; 4] = [255, 0, 0, 255];

    fn placement(format: u32, width: u32, height: u32) -> Placement {
        Placement {
            key: 1,
            x: 0,
            y: 0,
            cols: 1,
            rows: 1,
            z: 0,
            format,
            width,
            height,
            view: None,
        }
    }

    fn text(step: Step, data: &[u8]) -> String {
        serde_json::to_string(&step).unwrap() + "\n" + &BASE64_STANDARD.encode(data)
    }

    fn pixels(picture: &Picture, frame: usize) -> Vec<[u8; 4]> {
        picture.frames[frame]
            .as_bytes(0)
            .unwrap()
            .as_chunks()
            .0
            .to_vec()
    }

    #[test]
    fn steps_build_frames_once_and_keep_the_clock() {
        let draw = |frame, base, color, at, replace| Step::Draw {
            frame,
            base,
            color,
            at,
            format: 32,
            size: (1, 1),
            replace,
        };
        let mut terminal = Terminal {
            images: vec![placement(24, 2, 1)],
            ..Default::default()
        };
        let mut data = vec![(1, BASE64_STANDARD.encode([255, 0, 0, 255, 0, 0]))];
        let still = resolve(&mut terminal, &data, &Vec::new());
        assert_eq!(pixels(&still[0].1, 0), [RED, RED]);
        assert!(Arc::ptr_eq(
            &resolve(&mut terminal, &[], &still)[0].1,
            &still[0].1
        ));

        data = vec![
            (
                2,
                text(draw(1, Some(0), 0, (1, 0), false), &[0, 0, 255, 255]),
            ),
            // Half of blue over red, then a broken frame on a green ground.
            (3, text(draw(0, None, 0, (0, 0), false), &[0, 0, 255, 128])),
            (4, text(draw(2, None, 0x00ff_00ff, (0, 0), true), b"abc")),
        ];
        let state = Animation {
            key: 1,
            steps: vec![2, 3, 4],
            gaps: vec![0, 60_000, 60_000],
            play: Play::Looping,
            elapsed: 61_000,
            version: 7,
            ..Default::default()
        };
        terminal.animations = vec![state.clone()];
        let moving = resolve(&mut terminal, &data, &still);
        let picture = &moving[0].1;
        assert_eq!(picture.frames.len(), 3);
        assert_eq!(pixels(picture, 1), [RED, BLUE]);
        assert_eq!(pixels(picture, 0), [[128, 0, 127, 255], RED]);
        assert_eq!(pixels(picture, 2), [[0, 255, 0, 255]; 2]);
        let (shown, next) = picture.frame(false);
        assert!(Arc::ptr_eq(shown, &picture.frames[2]) && next.is_some());
        let (shown, next) = picture.frame(true);
        assert!(Arc::ptr_eq(shown, &picture.frames[0]) && next.is_none());
        let mut frame = crate::grid::tests::frame();
        frame.pictures = moving.clone();
        frame.terminal.images = terminal.images.clone();
        let clicked = |still| under(&frame, (0, 0), still).unwrap();
        assert!(Arc::ptr_eq(&clicked(false), &picture.frames[2]));
        assert!(Arc::ptr_eq(&clicked(true), &picture.frames[0]));
        // Only the changed first frame is left over.
        assert_eq!(unused(&still, &moving).len(), 1);

        terminal.animations = vec![Animation {
            elapsed: 90_000,
            ..state
        }];
        let again = resolve(&mut terminal, &[], &moving);
        assert!(Arc::ptr_eq(&again[0].1, picture));
        assert!(unused(&moving, &again).is_empty());
        assert_eq!(unused(&moving, &Vec::new()).len(), 3);
    }

    #[test]
    fn a_cell_gives_the_uppermost_picture_in_full() {
        let mut frame = crate::grid::tests::frame();
        (frame.rows, frame.cols) = (4, 8);
        let mut add = |key, x, y, z, color: [u8; 4], view| {
            let pixels = RgbaImage::from_pixel(5, 3, image::Rgba(color));
            let picture = Picture {
                frames: vec![render(pixels)],
                motion: None,
            };
            let place = Placement {
                key,
                x,
                y,
                z,
                cols: 2,
                rows: 2,
                view,
                ..placement(32, 5, 3)
            };
            frame.terminal.images.push(place);
            frame.pictures.push((key, Arc::new(picture)));
        };
        add(1, 0, -1, 0, RED, None);
        add(2, 1, 0, -1, BLUE, None);
        // Only the first column of this one is there, in half a cell.
        let view = crate::terminal::View {
            area: [0., 0., 0.5, 1.],
            part: [0., 0., 1., 3.],
        };
        add(3, 5, 2, 0, BLUE, Some(view));
        // Its data never came.
        frame.terminal.images.push(Placement {
            key: 4,
            x: 7,
            ..placement(32, 5, 3)
        });
        let key = |cell| {
            let found = under(&frame, cell, false)?;
            assert_eq!((found.size(0).width.0, found.size(0).height.0), (5, 3));
            let same = |(_, p): &&(u64, Arc<Picture>)| Arc::ptr_eq(&p.frames[0], &found);
            frame.pictures.iter().find(same).map(|(key, _)| *key)
        };
        for (cell, expected) in [
            ((0, 0), Some(1)),
            // The text and the other picture are above this one.
            ((0, 1), Some(1)),
            ((0, 2), Some(2)),
            ((1, 1), Some(2)),
            ((1, 0), None),
            ((2, 5), Some(3)),
            ((2, 6), None),
            ((3, 5), None),
            ((0, 7), None),
        ] {
            assert_eq!(key(cell), expected, "{cell:?}");
        }
    }

    #[test]
    fn faulty_pictures_and_steps_are_ignored() {
        for (format, size, data) in [
            (SIXEL, (1, 1), "q\"1;1;2;2~"),
            (SIXEL, (9000, 1), "q"),
            (24, (2, 1), "AAAA"),
            (100, (1, 1), "AAAA"),
            (7, (1, 1), "AAAA"),
        ] {
            let mut terminal = Terminal {
                images: vec![placement(format, size.0, size.1)],
                ..Default::default()
            };
            assert!(resolve(&mut terminal, &[(1, data.into())], &Vec::new()).is_empty());
        }
        let mut frames = vec![Canvas::Ready(render(RgbaImage::new(2, 2)))];
        for step in [
            Step::Remove { frame: 0 },
            Step::Remove { frame: 9 },
            Step::Copy {
                from: 0,
                to: 9,
                source: (0, 0),
                at: (0, 0),
                size: (1, 1),
                replace: true,
            },
            Step::Copy {
                from: 0,
                to: 0,
                source: (u32::MAX, 0),
                at: (0, 0),
                size: (2, 2),
                replace: true,
            },
        ] {
            apply(&mut frames, step, "", (2, 2));
            assert_eq!(frames.len(), 1);
        }
    }

    #[test]
    fn steps_on_one_frame_share_a_copy_and_stay_in_order() {
        let copy = |from, to, source, at, size| Step::Copy {
            from,
            to,
            source: (source, 0),
            at: (at, 0),
            size: (size, 1),
            replace: true,
        };
        let start = render(RgbaImage::from_raw(3, 1, (1..13).collect()).unwrap());
        let mut frames = vec![Canvas::Ready(start.clone()), Canvas::Ready(start.clone())];
        apply(&mut frames, copy(0, 0, 0, 1, 1), "", (3, 1));
        let first = frames[0].bytes().unwrap().as_ptr();
        // The second step reads what the first one wrote.
        apply(&mut frames, copy(0, 0, 1, 2, 1), "", (3, 1));
        apply(&mut frames, copy(1, 1, 0, 2, 1), "", (3, 1));
        apply(&mut frames, copy(1, 0, 1, 0, 1), "", (3, 1));
        assert_eq!(frames[0].bytes().unwrap().as_ptr(), first);
        let frames: Vec<_> = frames.into_iter().map(Canvas::finish).collect();
        let row = |image: &RenderImage| image.as_bytes(0).unwrap().to_vec();
        assert_eq!(row(&frames[0]), [7, 6, 5, 8, 3, 2, 1, 4, 3, 2, 1, 4]);
        assert_eq!(row(&frames[1]), [3, 2, 1, 4, 7, 6, 5, 8, 3, 2, 1, 4]);
        assert_eq!(row(&start), [3, 2, 1, 4, 7, 6, 5, 8, 11, 10, 9, 12]);

        // A faulty service cannot send more work than the limit.
        let resolved = |size| {
            let mut terminal = Terminal {
                images: vec![placement(24, 3, 1)],
                animations: vec![Animation {
                    key: 1,
                    steps: vec![2, 3],
                    gaps: vec![0],
                    ..Default::default()
                }],
                ..Default::default()
            };
            let data = [
                (1, BASE64_STANDARD.encode([255, 0, 0, 0, 0, 255, 0, 0, 255])),
                (2, text(copy(0, 0, 0, 0, size), &[])),
                (3, text(copy(0, 0, 1, 0, 1), &[])),
            ];
            let out = resolve(&mut terminal, &data, &Vec::new());
            pixels(&out[0].1, 0)[0]
        };
        assert_eq!(resolved(4), BLUE);
        assert_eq!(resolved(u32::MAX), RED);
    }

    #[test]
    fn translucent_colors_mix_with_straight_alpha() {
        let mut bottom = [0, 0, 0, 0];
        over(&mut bottom, &[10, 20, 30, 128], false);
        assert_eq!(bottom, [10, 20, 30, 128]);
        over(&mut bottom, &[0; 4], false);
        assert_eq!(bottom, [10, 20, 30, 128]);
        over(&mut bottom, &[0; 4], true);
        assert_eq!(bottom, [0; 4]);
    }
}
