//! Export terminal cells directly. Never scroll the PTY, read other windows,
//! or allocate a texture as tall as the scrollback.
use super::{Client, Frame, Metrics, Preferences, Run, blocks::Symbol, layout};
use crate::{
    i18n::msg,
    platform::{files, text::Rasterizer},
    theme::library::Terminal,
    wire::Capture,
};
use anyhow::{Result, ensure};
use gpui::{
    AppContext, Bounds, Context, Font, PlatformTextSystem, RenderGlyphParams, TextSystem,
    WindowTextSystem, point, px, size,
};
use image::{Rgb, RgbImage};
use std::{collections::HashMap, io::Write, path::PathBuf, sync::Arc, time::SystemTime};

impl Client {
    pub(crate) fn save_screen(&mut self, all: bool, cx: &mut Context<Self>) {
        if self.grid.saving {
            return;
        }
        let prefs = cx.global::<Preferences>();
        let style = Style {
            metrics: self.grid.metrics,
            theme: prefs.terminal(),
            face: crate::fonts::Face::Terminal.font(prefs),
            text: cx.text_system().clone(),
            raster: cx.global::<Rasterizer>().0.clone(),
        };
        let frame = (*self.frame).clone();
        let id = self.view.id;
        let instance = self.view.instance.clone();
        let socket = self.route.path().to_owned();
        self.grid.saving = true;
        self.status("Saving screenshot…", cx);
        let job = cx.background_spawn(async move {
            let history = if all && frame.history > 0 {
                Some(Capture::open(&socket, instance, id, frame.seq).await?)
            } else {
                None
            };
            style.save(frame, history).await
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |page, cx| {
                page.grid.saving = false;
                let message = match result {
                    Ok(path) => msg("Screenshot saved to {}", &[&path.display()]),
                    Err(e) => {
                        let detail = e.to_string();
                        if detail.starts_with("unknown variant `capture`") {
                            crate::tr("Update the session service to capture scrollback.")
                                .to_owned()
                        } else {
                            msg("Could not save screenshot. {}", &[&crate::tr(&detail)])
                        }
                    }
                };
                page.status(message, cx);
            });
        })
        .detach();
    }
}

struct Style {
    metrics: Metrics,
    theme: Terminal,
    face: Font,
    text: Arc<TextSystem>,
    raster: Arc<dyn PlatformTextSystem>,
}

struct Bitmap {
    x: i32,
    y: i32,
    width: usize,
    color: bool,
    data: Vec<u8>,
}

fn color(rgb: u32) -> Rgb<u8> {
    let [_, r, g, b] = rgb.to_be_bytes();
    Rgb([r, g, b])
}

fn blend(pixel: &mut Rgb<u8>, ink: Rgb<u8>, alpha: u8) {
    for (out, c) in pixel.0.iter_mut().zip(ink.0) {
        *out = ((u16::from(*out) * u16::from(255 - alpha) + u16::from(c) * u16::from(alpha) + 127)
            / 255) as u8;
    }
}

impl Bitmap {
    fn paint(&self, row: &mut RgbImage, clip: std::ops::Range<u32>, x: f32, y: f32, ink: Rgb<u8>) {
        let left = clip.start as i32 + x.round() as i32 + self.x;
        let top = y.round() as i32 + self.y;
        for (i, p) in self
            .data
            .chunks_exact(if self.color { 4 } else { 1 })
            .enumerate()
        {
            let x = (left + (i % self.width) as i32) as u32;
            let y = (top + (i / self.width) as i32) as u32;
            if clip.contains(&x) && y < row.height() {
                let out = row.get_pixel_mut(x, y);
                if let [b, g, r, a] = *p {
                    blend(out, Rgb([r, g, b]), a);
                } else {
                    blend(out, ink, p[0]);
                }
            }
        }
    }
}

impl Style {
    async fn save(&self, frame: Frame, mut history: Option<Capture>) -> Result<PathBuf> {
        let dir = files::screenshot_dir()?;
        let time = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)?
            .as_millis();
        let path = dir.join(format!("GladTerm-{time}.png"));
        let mut file = tempfile::NamedTempFile::new_in(&dir)?;
        let rows = if history.is_some() {
            frame.rows.saturating_add(frame.history)
        } else {
            frame.rows
        };
        ensure!(frame.cols <= 400 && rows <= 4200, "Invalid terminal frame");
        let width = frame.cols as u32 * self.metrics.cw as u32;
        let height = rows as u32 * self.metrics.ch as u32;
        let mut encoder = png::Encoder::new(file.as_file_mut(), width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header()?;
        let mut stream = writer.stream_writer()?;
        if let Some(history) = &mut history {
            let mut start = 0;
            while start < rows {
                let page = history.page(start).await?;
                ensure!(
                    page.cols == frame.cols && page.rows <= rows - start,
                    "Invalid terminal frame"
                );
                self.render(&page, &mut stream)?;
                start += page.rows;
            }
        } else {
            self.render(&frame, &mut stream)?;
        }
        stream.finish()?;
        writer.finish()?;
        file.persist_noclobber(&path)?;
        Ok(path)
    }

    fn rasterize(&self, params: &RenderGlyphParams) -> Result<Bitmap> {
        let bounds = self.raster.glyph_raster_bounds(params)?;
        let data = if bounds.size.width.0 == 0 || bounds.size.height.0 == 0 {
            vec![]
        } else {
            self.raster.rasterize_glyph(params, bounds)?.1
        };
        Ok(Bitmap {
            x: bounds.origin.x.0,
            y: bounds.origin.y.0,
            width: bounds.size.width.0 as usize,
            color: data.len() == 4 * (bounds.size.width.0 * bounds.size.height.0) as usize,
            data,
        })
    }

    fn render(&self, frame: &Frame, stream: &mut impl Write) -> Result<()> {
        // Both caches are local to one page, independent of the window's GPU atlas.
        let text = WindowTextSystem::new(self.text.clone());
        let mut cache = HashMap::new();
        let m = self.metrics;
        let (cw, ch) = (m.cw as u32, m.ch as u32);
        let mut row = RgbImage::new(frame.cols as u32 * cw, ch);
        for (number, runs) in frame.lines.iter().enumerate() {
            for pixel in row.pixels_mut() {
                *pixel = color(self.theme.background.0);
            }
            self.images(frame, number, true, &mut row);
            for Run(x, chars, fg, bg, flags, cells, slots) in runs.iter() {
                ensure!(
                    *x <= frame.cols && *cells <= frame.cols - *x,
                    "Invalid terminal frame"
                );
                let start = *x as u32 * cw;
                let end = start + *cells as u32 * cw;
                let bg = color(self.theme.resolve(*bg, slots[1]));
                let mut ink = color(self.theme.resolve(*fg, slots[0]));
                if flags & 16 != 0 {
                    blend(&mut ink, bg, 97);
                }
                if slots[1] != Some(17) {
                    for y in 0..ch {
                        for x in start..end {
                            row.put_pixel(x, y, bg);
                        }
                    }
                }
                if let Some(symbol) = Symbol::parse(chars, *cells) {
                    let cell =
                        Bounds::new(point(px(start as f32), px(0.)), size(px(m.cw), px(m.ch)));
                    symbol.rectangles(cell, |r| {
                        let round = |v| f32::from(v).round() as u32;
                        for y in round(r.top())..round(r.bottom()) {
                            for x in round(r.left())..round(r.right()) {
                                row.put_pixel(x, y, ink);
                            }
                        }
                    });
                } else if !chars.trim().is_empty() {
                    let line = layout::shape(&self.face, m, chars, *flags, &text);
                    let baseline = (m.ch + f32::from(line.ascent - line.descent)) * 0.5;
                    for run in &line.runs {
                        for glyph in run.glyphs.iter() {
                            let params = RenderGlyphParams {
                                font_id: run.font_id,
                                glyph_id: glyph.id,
                                font_size: line.font_size,
                                subpixel_variant: point(0, 0),
                                scale_factor: 1.,
                                is_emoji: glyph.is_emoji,
                                subpixel_rendering: false,
                                dilation: 0,
                            };
                            let bitmap = match cache.entry(params) {
                                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                                std::collections::hash_map::Entry::Vacant(e) => {
                                    let bitmap = self.rasterize(e.key())?;
                                    e.insert(bitmap)
                                }
                            };
                            bitmap.paint(
                                &mut row,
                                start..end,
                                f32::from(glyph.position.x),
                                baseline + f32::from(glyph.position.y),
                                ink,
                            );
                        }
                    }
                }
                for x in start..end {
                    if flags & 4 != 0 {
                        row.put_pixel(x, ch - 2, ink);
                    }
                    if flags & 8 != 0 {
                        row.put_pixel(x, ch / 2, ink);
                    }
                }
            }
            self.images(frame, number, false, &mut row);
            stream.write_all(row.as_raw())?;
        }
        Ok(())
    }

    fn images(&self, frame: &Frame, number: usize, below: bool, row: &mut RgbImage) {
        let cw = self.metrics.cw as usize;
        let ch = row.height() as usize;
        for p in &frame.terminal.images {
            let y = number as i64 - i64::from(p.y);
            if (p.z < 0) != below
                || p.x >= frame.cols
                || y < 0
                || y as usize >= p.rows
                || p.cols > 4096
                || p.rows > 4096
            {
                continue;
            }
            let Some((_, image)) = frame.pictures.iter().find(|(k, _)| *k == p.key) else {
                continue;
            };
            let Some(bytes) = image.as_bytes(0) else {
                continue;
            };
            let width = p.width as usize;
            let height = p.height as usize;
            if width > 8192 || height > 8192 || bytes.len() != 4 * width * height {
                continue;
            }
            for dy in 0..ch {
                let sy = (y as usize * ch + dy) * height / (p.rows * ch);
                for dx in 0..p.cols.min(frame.cols - p.x) * cw {
                    let sx = dx * width / (p.cols * cw);
                    let at = (sy * width + sx) * 4;
                    blend(
                        row.get_pixel_mut((p.x * cw + dx) as u32, dy as u32),
                        Rgb([bytes[at + 2], bytes[at + 1], bytes[at]]),
                        bytes[at + 3],
                    );
                }
            }
        }
    }
}
