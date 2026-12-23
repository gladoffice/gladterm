use super::{Bounds, Frame, Grid, Pixels, Window, point, px, size};
use crate::{
    sixel::{self, MAX_PIXELS, MAX_SIDE},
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

/// Put a rectangle of one picture on another. The caller checks the bounds.
fn blend(
    canvas: &mut RgbaImage,
    at: (u32, u32),
    image: &RgbaImage,
    source: (u32, u32),
    (w, h): (u32, u32),
    replace: bool,
) {
    for y in 0..h {
        for x in 0..w {
            let top = image.get_pixel(source.0 + x, source.1 + y).0;
            let bottom = canvas.get_pixel_mut(at.0 + x, at.1 + y);
            over(&mut bottom.0, &top, replace);
        }
    }
}

/// Apply one step. The service checked it, but it may be faulty.
fn apply(frames: &mut Vec<Arc<RenderImage>>, step: Step, data: &str, size: (u32, u32)) {
    // These pixels are already in the order of the graphics card.
    let pixels = |frame: Option<&Arc<RenderImage>>| {
        RgbaImage::from_raw(size.0, size.1, frame?.as_bytes(0)?.to_vec())
    };
    let inside = |at: (u32, u32), part: (u32, u32)| {
        u64::from(at.0) + u64::from(part.0) <= size.0.into()
            && u64::from(at.1) + u64::from(part.1) <= size.1.into()
    };
    let image = |canvas| Arc::new(RenderImage::new(vec![image::Frame::new(canvas)]));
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
            let canvas = if frame < frames.len() {
                pixels(frames.get(frame))
            } else if let Some(base) = base {
                pixels(frames.get(base))
            } else {
                let [r, g, b, a] = color.to_be_bytes();
                Some(RgbaImage::from_pixel(
                    size.0,
                    size.1,
                    image::Rgba([b, g, r, a]),
                ))
            };
            let Some(mut canvas) = canvas else { return };
            if inside(at, part)
                && let Some(mut top) = decode(format, part, data)
            {
                for pixel in top.pixels_mut() {
                    pixel.0.swap(0, 2)
                }
                blend(&mut canvas, at, &top, (0, 0), part, replace);
            }
            // Keep a frame that cannot be decoded, or later numbers are wrong.
            match frames.get_mut(frame) {
                Some(old) => *old = image(canvas),
                None => frames.push(image(canvas)),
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
                && let Some(top) = pixels(frames.get(from))
                && let Some(mut canvas) = pixels(frames.get(to))
            {
                blend(&mut canvas, at, &top, source, part, replace);
                frames[to] = image(canvas);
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
            for key in state.steps.iter().skip(done) {
                if let Some((step, data)) = data.get(key).and_then(|text| text.split_once('\n'))
                    && let Ok(step) = serde_json::from_str(step)
                    && (frames.len() < most
                        || !matches!(step, Step::Draw { frame, .. } if frame >= frames.len()))
                {
                    apply(&mut frames, step, data, size);
                }
            }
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

impl Grid {
    /// Returns when a visible animation shows its next frame.
    pub(super) fn paint_pictures(
        &self,
        frame: &Frame,
        bounds: Bounds<Pixels>,
        below: bool,
        still: bool,
        w: &mut Window,
    ) -> anyhow::Result<Option<Duration>> {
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
            // A stretched single texel would sample its neighbors in the sprite atlas.
            if let Some(&[b, g, r, a]) = data.as_bytes(0) {
                let color = gpui::rgba(u32::from_be_bytes([r, g, b, a]));
                w.paint_quad(gpui::fill(area.intersect(&bounds), color));
                continue;
            }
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
            w.paint_image(clip, full, Default::default(), data.clone(), 0, false)?;
        }
        Ok(wake)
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
            (4, text(draw(2, None, 0x00ff_00ff, (0, 0), true), b"short")),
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
        let mut frames = vec![render(RgbaImage::new(2, 2))];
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
