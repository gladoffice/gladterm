//! Write tall PNG exports. Callers stream rows, so a picture never needs a
//! texture or a buffer of its full height.
use crate::platform::files;
use anyhow::Result;
use gpui::{
    FontId, Pixels, PlatformTextSystem, RenderGlyphParams, SUBPIXEL_VARIANTS_X, ShapedGlyph, point,
};
use image::{Rgb, RgbImage};
use std::{
    collections::{HashMap, hash_map::Entry},
    fs::File,
    ops::Range,
    path::PathBuf,
    sync::Arc,
};

/// A picture that appears in the screenshot folder only once it is complete.
pub(crate) struct Png {
    file: tempfile::NamedTempFile,
    path: PathBuf,
}

impl Png {
    pub fn create(folder: &str) -> Result<Self> {
        let (file, path) = files::new_screenshot(folder)?;
        Ok(Self { file, path })
    }

    pub fn writer(&mut self, width: u32, height: u32) -> Result<png::Writer<&mut File>> {
        let mut encoder = png::Encoder::new(self.file.as_file_mut(), width, height);
        encoder.set_color(png::ColorType::Rgb);
        // Trying every filter takes three times as long to save about a tenth.
        encoder.set_compression(png::Compression::Fastest);
        Ok(encoder.write_header()?)
    }

    pub fn save(self) -> Result<PathBuf> {
        self.file.persist_noclobber(&self.path)?;
        Ok(self.path)
    }
}

pub(crate) fn color(rgb: u32) -> Rgb<u8> {
    let [_, r, g, b] = rgb.to_be_bytes();
    Rgb([r, g, b])
}

pub(crate) fn blend(pixel: &mut Rgb<u8>, ink: Rgb<u8>, alpha: u8) {
    for (out, c) in pixel.0.iter_mut().zip(ink.0) {
        *out = ((u16::from(*out) * u16::from(255 - alpha) + u16::from(c) * u16::from(alpha) + 127)
            / 255) as u8;
    }
}

struct Bitmap {
    x: i32,
    y: i32,
    width: usize,
    color: bool,
    data: Vec<u8>,
}

impl Bitmap {
    fn paint(&self, picture: &mut RgbImage, clip: Range<u32>, x: i32, y: i32, ink: Rgb<u8>) {
        let (left, top) = (x + self.x, y + self.y);
        for (i, p) in self
            .data
            .chunks_exact(if self.color { 4 } else { 1 })
            .enumerate()
        {
            let x = (left + (i % self.width) as i32) as u32;
            let y = (top + (i / self.width) as i32) as u32;
            if clip.contains(&x) && y < picture.height() {
                let out = picture.get_pixel_mut(x, y);
                if let [b, g, r, a] = *p {
                    blend(out, Rgb([r, g, b]), a);
                } else {
                    blend(out, ink, p[0]);
                }
            }
        }
    }
}

/// Glyphs drawn by the platform rasterizer, independent of the window's GPU atlas.
pub(crate) struct Glyphs {
    raster: Arc<dyn PlatformTextSystem>,
    cache: HashMap<RenderGlyphParams, Bitmap>,
}

impl Glyphs {
    pub fn new(raster: Arc<dyn PlatformTextSystem>) -> Self {
        Self {
            raster,
            cache: HashMap::new(),
        }
    }

    /// Paint a shaped glyph with its origin at `x` on the baseline `y`, snapped
    /// to the same quarter pixels as in a window.
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &mut self,
        picture: &mut RgbImage,
        clip: Range<u32>,
        (x, y): (f32, f32),
        font_id: FontId,
        font_size: Pixels,
        glyph: &ShapedGlyph,
        ink: Rgb<u8>,
    ) -> Result<()> {
        // GPUI rounds halves toward zero.
        let round = |v: f32| (v.abs() - 0.5).ceil().copysign(v);
        let (x, variant) = if glyph.is_emoji {
            (round(x), 0)
        } else {
            let steps = f32::from(SUBPIXEL_VARIANTS_X);
            let x = round(x * steps) / steps;
            (x.trunc(), (x.fract() * steps) as u8)
        };
        let params = RenderGlyphParams {
            font_id,
            glyph_id: glyph.id,
            font_size,
            subpixel_variant: point(variant, 0),
            scale_factor: 1.,
            is_emoji: glyph.is_emoji,
            subpixel_rendering: false,
            dilation: 0,
        };
        let bitmap = match self.cache.entry(params) {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(e) => {
                let bitmap = rasterize(self.raster.as_ref(), e.key())?;
                e.insert(bitmap)
            }
        };
        bitmap.paint(picture, clip, x as i32, round(y) as i32, ink);
        Ok(())
    }
}

fn rasterize(raster: &dyn PlatformTextSystem, params: &RenderGlyphParams) -> Result<Bitmap> {
    let bounds = raster.glyph_raster_bounds(params)?;
    let data = if bounds.size.width.0 == 0 || bounds.size.height.0 == 0 {
        vec![]
    } else {
        raster.rasterize_glyph(params, bounds)?.1
    };
    Ok(Bitmap {
        x: bounds.origin.x.0,
        y: bounds.origin.y.0,
        width: bounds.size.width.0 as usize,
        color: data.len() == 4 * (bounds.size.width.0 * bounds.size.height.0) as usize,
        data,
    })
}
