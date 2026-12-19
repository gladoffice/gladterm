use super::{Bounds, Frame, Grid, Pixels, Window, point, px, size};
use crate::terminal::Placement;
use base64::prelude::*;
use gpui::RenderImage;
use image::{ImageDecoder, RgbaImage};
use std::sync::Arc;

pub(crate) type Pictures = Vec<(u64, Arc<RenderImage>)>;

// Decode once on the frame reader. Never pass terminal-supplied paths or URLs
// to the platform's asset loader.
fn decode(p: &Placement, data: &str) -> Option<Arc<RenderImage>> {
    let bytes = BASE64_STANDARD.decode(data).ok()?;
    let (w, h) = (p.width, p.height);
    let mut image = match p.format {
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
    };
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2)
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(image)])))
}

pub(crate) fn resolve(views: &[Placement], data: &[(u64, String)], base: &Pictures) -> Pictures {
    let mut out = Pictures::new();
    let mut remaining = 8 * 1024 * 1024u64;
    for p in views.iter().take(256) {
        if out.iter().any(|(key, _)| *key == p.key) {
            continue;
        }
        let pixels = u64::from(p.width) * u64::from(p.height);
        if pixels == 0 || pixels > remaining || p.width > 8192 || p.height > 8192 {
            continue;
        }
        remaining -= pixels;
        let image = if let Some((_, encoded)) = data.iter().find(|(key, _)| *key == p.key) {
            decode(p, encoded)
        } else {
            base.iter()
                .find(|(key, _)| *key == p.key)
                .map(|(_, img)| img.clone())
        };
        if let Some(img) = image {
            out.push((p.key, img))
        }
    }
    out
}

impl Grid {
    pub(super) fn paint_pictures(
        &self,
        frame: &Frame,
        bounds: Bounds<Pixels>,
        below: bool,
        w: &mut Window,
    ) -> anyhow::Result<()> {
        let m = self.metrics;
        for p in frame.terminal.images.iter().take(256) {
            if (p.z < 0) != below
                || p.x >= frame.cols
                || p.rows > 4096
                || p.cols > 4096
                || p.y < -4096
                || p.y >= frame.rows as i32
            {
                continue;
            }
            let Some((_, data)) = frame.pictures.iter().find(|(key, _)| *key == p.key) else {
                continue;
            };
            let image = Bounds::new(
                bounds.origin + point(px(p.x as f32 * m.cw), px(p.y as f32 * m.ch)),
                size(px(p.cols as f32 * m.cw), px(p.rows as f32 * m.ch)),
            );
            // A stretched single texel would sample its neighbors in the sprite atlas.
            if let Some(&[b, g, r, a]) = data.as_bytes(0) {
                let color = gpui::rgba(u32::from_be_bytes([r, g, b, a]));
                w.paint_quad(gpui::fill(image.intersect(&bounds), color));
            } else {
                w.paint_image(bounds, image, Default::default(), data.clone(), 0, false)?;
            }
        }
        Ok(())
    }
}
