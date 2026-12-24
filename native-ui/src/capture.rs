//! Write tall PNG exports. Callers stream rows, so a picture never needs a
//! texture or a buffer of its full height.
use crate::platform::files::{NewPicture, Place};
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

// A viewer needs up to four bytes per pixel, here 640 MB. Common decoders
// refuse much larger pictures. Exporting itself needs only a few rows.
const MAX_PIXELS: u64 = 160_000_000;

pub(crate) fn fits((width, height): (u32, u32)) -> bool {
    u64::from(width) * u64::from(height) <= MAX_PIXELS
}

/// Pixels per unit of the layout, at least 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Scale(f32);

impl Scale {
    /// The factor of the window that shows the content.
    pub fn new(factor: f32) -> Self {
        Self(factor.max(1.))
    }

    pub fn factor(self) -> f32 {
        self.0
    }

    /// Whole pixels, so that cells, rows and strokes repeat without gaps.
    pub fn pixels(self, length: f32) -> u32 {
        (length * self.0).round() as u32
    }

    /// The length closest to this one that has whole pixels.
    pub fn snap(self, length: f32) -> f32 {
        self.pixels(length) as f32 / self.0
    }

    /// Reduce the factor in quarters, down to 1, until the picture fits.
    pub fn fit(mut self, size: impl Fn(Self) -> (u32, u32)) -> Self {
        while self.0 > 1. && !fits(size(self)) {
            self = Self::new(self.0 - 0.25);
        }
        self
    }
}

/// Encode a new picture row by row.
pub(crate) struct Png(NewPicture);

impl Png {
    pub fn create(place: &Place) -> Result<Self> {
        NewPicture::create(place).map(Self)
    }

    pub fn writer(&mut self, width: u32, height: u32) -> Result<png::Writer<&mut File>> {
        let mut encoder = png::Encoder::new(self.0.file.as_file_mut(), width, height);
        encoder.set_color(png::ColorType::Rgb);
        // Trying every filter takes three times as long to save about a tenth.
        encoder.set_compression(png::Compression::Fastest);
        Ok(encoder.write_header()?)
    }

    pub fn save(self) -> Result<PathBuf> {
        self.0.save()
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
    pub scale: Scale,
    cache: HashMap<RenderGlyphParams, Bitmap>,
}

impl Glyphs {
    pub fn new(raster: Arc<dyn PlatformTextSystem>, scale: Scale) -> Self {
        Self {
            raster,
            scale,
            cache: HashMap::new(),
        }
    }

    /// Paint a shaped glyph with its origin at pixel `x` on the baseline `y`, snapped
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
            scale_factor: self.scale.0,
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
    // macOS makes the bitmap a pixel wider than the bounds between two pixels.
    let (size, data) = if bounds.size.width.0 == 0 || bounds.size.height.0 == 0 {
        (bounds.size, vec![])
    } else {
        raster.rasterize_glyph(params, bounds)?
    };
    Ok(Bitmap {
        x: bounds.origin.x.0,
        y: bounds.origin.y.0,
        width: size.width.0 as usize,
        color: data.len() == 4 * (size.width.0 * size.height.0) as usize,
        data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TextRun, TextSystem, WindowTextSystem, black, px};

    #[test]
    fn cells_have_whole_pixels_at_every_factor() {
        for factor in [1., 1.25, 1.5, 1.75, 2., 3.] {
            let scale = Scale::new(factor);
            for length in 6..=40 {
                let length = length as f32;
                let cell = scale.pixels(length);
                assert!((cell as f32 - length * factor).abs() <= 0.5);
                // The last of 400 cells still starts at its pixel.
                let at = 399. * scale.snap(length) * factor;
                assert!((at - (399 * cell) as f32).abs() < 0.01, "{factor} {length}");
            }
            assert!((1..=3).contains(&scale.pixels(1.)));
        }
        assert_eq!(Scale::new(1.).snap(17.), 17.);
        assert_eq!(Scale::new(0.5), Scale(1.));
    }

    #[test]
    fn a_picture_that_is_too_large_gets_a_smaller_factor() {
        let size = |rows| move |s: Scale| (120 * s.pixels(8.), rows * s.pixels(18.));
        assert_eq!(Scale(2.).fit(size(1000)), Scale(2.));
        assert_eq!(Scale(2.).fit(size(4050)), Scale(1.5));
        assert_eq!(Scale(1.1).fit(size(40_000)), Scale(1.));
        assert_eq!(Scale(1.).fit(size(40_000)), Scale(1.));
    }

    #[test]
    fn a_bar_between_two_pixels_stays_upright() {
        let raster = crate::platform::text::rasterizer();
        let text = Arc::new(TextSystem::new(raster.clone()));
        crate::fonts::register(&text).unwrap();
        let run = TextRun {
            len: 1,
            font: crate::fonts::Face::Terminal.font(&Default::default()),
            color: black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = WindowTextSystem::new(text).layout_line("|", px(32.), &[run], None);
        let run = &line.runs[0];
        for step in 0..SUBPIXEL_VARIANTS_X {
            let x = 8. + f32::from(step) / f32::from(SUBPIXEL_VARIANTS_X);
            let mut picture = RgbImage::new(48, 64);
            Glyphs::new(raster.clone(), Scale(1.))
                .paint(
                    &mut picture,
                    0..48,
                    (x, 40.),
                    run.font_id,
                    line.font_size,
                    &run.glyphs[0],
                    Rgb([255; 3]),
                )
                .unwrap();
            let inked = picture.enumerate_pixels().filter(|(.., p)| p.0[0] > 0);
            let (left, right) = inked.fold((48, 0), |(l, r), (x, ..)| (l.min(x), r.max(x)));
            assert!(
                left <= right && right - left < 8,
                "{step}: {left}..={right}"
            );
        }
    }
}
