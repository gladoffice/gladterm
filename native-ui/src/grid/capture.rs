//! Export terminal cells directly. Never scroll the PTY, read other windows,
//! or allocate a texture as tall as the scrollback.
use super::{
    Client, Frame, Metrics, Preferences, Run,
    blocks::{Pen, Symbol},
    contrast::{Contrast, FAINT},
    layout,
};
use crate::{
    capture::{Glyphs, Png, Scale, blend, color},
    platform::{files::Place, text::Rasterizer},
    theme::library::Terminal,
    wire::Capture,
};
use anyhow::{Result, ensure};
use gpui::{
    AppContext as _, Context, Font, PlatformTextSystem, Task, TextSystem, WindowTextSystem,
};
use image::{Rgb, RgbImage};
use std::{collections::HashMap, io::Write, path::PathBuf, sync::Arc};

const OLD_SERVICE: &str = "Scrollback screenshots need a newer session service. Open Settings > About & updates and choose Restart service.";

impl Client {
    pub(crate) fn can_capture(&self) -> bool {
        !matches!(self.mode, crate::Mode::Disconnected)
    }

    /// Save the screen, even of a background tab. `all` adds every retained row.
    /// Also returns the factor of the picture, `scale` or less.
    pub(crate) fn capture(
        &mut self,
        place: Place,
        all: bool,
        scale: Scale,
        cx: &mut Context<Self>,
    ) -> Task<Result<(PathBuf, f32)>> {
        let prefs = cx.global::<Preferences>();
        let style = Style {
            metrics: self.grid.metrics,
            theme: prefs.terminal(),
            contrast: prefs.minimum_contrast.ratio(),
            face: crate::fonts::Face::Terminal.font(prefs),
            text: cx.text_system().clone(),
            raster: cx.global::<Rasterizer>().0.clone(),
        };
        // A hidden terminal receives no frames. Ask the service for its screen.
        let shown = self.area.is_some().then(|| (*self.frame).clone());
        let id = self.view.id;
        let instance = self.view.instance.clone();
        let socket = self.route.path().to_owned();
        cx.background_spawn(async move {
            let frame = match shown {
                Some(frame) => frame,
                None => crate::wire::screen(&socket, &instance, id).await?,
            };
            let history = if all && frame.history > 0 {
                Some(Capture::open(&socket, instance, id, frame.seq).await?)
            } else {
                None
            };
            style
                .save(&place, frame, history, scale)
                .await
                .map_err(|e| {
                    if e.to_string().starts_with("unknown variant `capture`") {
                        anyhow::Error::msg(OLD_SERVICE)
                    } else {
                        e
                    }
                })
        })
    }
}

struct Style {
    metrics: Metrics,
    theme: Terminal,
    contrast: Option<f32>,
    face: Font,
    text: Arc<TextSystem>,
    raster: Arc<dyn PlatformTextSystem>,
}

impl Style {
    async fn save(
        &self,
        place: &Place,
        frame: Frame,
        mut history: Option<Capture>,
        scale: Scale,
    ) -> Result<(PathBuf, f32)> {
        let rows = if history.is_some() {
            frame.rows.saturating_add(frame.history)
        } else {
            frame.rows
        };
        ensure!(frame.cols <= 400 && rows <= 4200, "Invalid terminal frame");
        // Read all pages before drawing. New output would end the export.
        let mut pages = vec![];
        if let Some(history) = &mut history {
            let mut start = 0;
            while start < rows {
                let page = history.page(start).await?;
                ensure!(
                    page.cols == frame.cols && (1..=rows - start).contains(&page.rows),
                    "Invalid terminal frame"
                );
                start += page.rows;
                pages.push(page);
            }
        }
        let size = |scale: Scale| {
            (
                frame.cols as u32 * scale.pixels(self.metrics.cw),
                rows as u32 * scale.pixels(self.metrics.ch),
            )
        };
        let scale = scale.fit(size);
        let (width, height) = size(scale);
        if history.is_none() {
            pages.push(frame);
        }
        let mut file = Png::create(place)?;
        let mut writer = file.writer(width, height)?;
        let mut stream = writer.stream_writer()?;
        for page in &pages {
            self.render(page, scale, &mut stream)?;
        }
        stream.finish()?;
        writer.finish()?;
        Ok((file.save()?, scale.factor()))
    }

    fn render(&self, frame: &Frame, scale: Scale, stream: &mut impl Write) -> Result<()> {
        // Both caches are local to one page, independent of the window's GPU atlas.
        let text = WindowTextSystem::new(self.text.clone());
        let mut glyphs = Glyphs::new(self.raster.clone(), scale);
        let (cw, ch) = (scale.pixels(self.metrics.cw), scale.pixels(self.metrics.ch));
        // Lay out in units of the window, with cells of whole pixels.
        let m = Metrics {
            font: self.metrics.font,
            cw: scale.snap(self.metrics.cw),
            ch: scale.snap(self.metrics.ch),
        };
        let factor = scale.factor();
        let stroke = scale.pixels(1.);
        let mut contrast = Contrast::new(self.contrast);
        let pen = Pen::new([self.metrics.cw * factor, self.metrics.ch * factor]);
        let mut drawings = HashMap::new();
        let mut row = RgbImage::new(frame.cols as u32 * cw, ch);
        for (number, runs) in frame.lines.iter().enumerate() {
            for pixel in row.pixels_mut() {
                *pixel = color(self.theme.background.0);
            }
            self.images(frame, number, true, cw as usize, &mut row);
            for Run(x, chars, fg, bg, flags, cells, slots) in runs.iter() {
                ensure!(
                    *x <= frame.cols && *cells <= frame.cols - *x,
                    "Invalid terminal frame"
                );
                let start = *x as u32 * cw;
                let end = start + *cells as u32 * cw;
                let bg = self.theme.resolve(*bg, slots[1]);
                let fg = self.theme.resolve(*fg, slots[0]);
                let faint = flags & 16 != 0;
                let (fg, faint) =
                    if slots[1] == Some(17) && super::pictures::behind(frame, number, *x, *cells) {
                        (fg, faint)
                    } else {
                        contrast.ink(chars, fg, bg, faint)
                    };
                let (mut ink, bg) = (color(fg), color(bg));
                if faint {
                    blend(&mut ink, bg, FAINT);
                }
                if slots[1] != Some(17) {
                    for y in 0..ch {
                        for x in start..end {
                            row.put_pixel(x, y, bg);
                        }
                    }
                }
                if let Some(symbol) = Symbol::parse(chars, *cells) {
                    let size = [cw as i32, ch as i32];
                    let areas = drawings.entry(symbol.ch).or_insert_with(|| {
                        let mut areas = vec![];
                        symbol.areas(size, pen, |area, strength| {
                            let strength = u16::from(strength) * u16::from(symbol.opacity) / 255;
                            areas.push((area, strength as u8));
                        });
                        areas
                    });
                    for &([left, top, right, bottom], strength) in areas.iter() {
                        for y in top..bottom {
                            for x in left..right {
                                let pixel = row.get_pixel_mut(start + x as u32, y as u32);
                                blend(pixel, ink, strength);
                            }
                        }
                    }
                } else if !chars.trim().is_empty() {
                    let line = layout::shape(&self.face, m, chars, *flags, *cells, &text);
                    let baseline = (m.ch + f32::from(line.ascent - line.descent)) * 0.5 * factor;
                    for run in &line.runs {
                        for glyph in run.glyphs.iter() {
                            glyphs.paint(
                                &mut row,
                                start..end,
                                (
                                    start as f32 + f32::from(glyph.position.x) * factor,
                                    baseline + f32::from(glyph.position.y) * factor,
                                ),
                                run.font_id,
                                line.font_size,
                                glyph,
                                ink,
                            )?;
                        }
                    }
                }
                for x in start..end {
                    for y in 0..stroke {
                        if flags & 4 != 0 {
                            row.put_pixel(x, ch - 2 * stroke + y, ink);
                        }
                        if flags & 8 != 0 {
                            row.put_pixel(x, ch / 2 + y, ink);
                        }
                    }
                }
            }
            self.images(frame, number, false, cw as usize, &mut row);
            stream.write_all(row.as_raw())?;
        }
        Ok(())
    }

    fn images(&self, frame: &Frame, number: usize, below: bool, cw: usize, row: &mut RgbImage) {
        let ch = row.height() as usize;
        for p in &frame.terminal.images {
            if (p.z < 0) != below || !super::pictures::valid(p, frame) {
                continue;
            }
            let Some((_, image)) = frame.pictures.iter().find(|(k, _)| *k == p.key) else {
                continue;
            };
            let Some(bytes) = image.frame(false).0.as_bytes(0) else {
                continue;
            };
            let width = p.width as usize;
            let height = p.height as usize;
            if width * height == 0 || bytes.len() != 4 * width * height {
                continue;
            }
            let view = p.view();
            // The pixel of the picture below the middle of a pixel on the screen.
            let source = |at: usize, cell: f32, first: f32, axis: usize, side: usize| {
                let start = (first + view.area[axis]) * cell;
                let done = (at as f32 + 0.5 - start) / (view.area[axis + 2] * cell);
                let pixel = view.part[axis] + done * view.part[axis + 2];
                ((0. ..1.).contains(&done) && pixel >= 0.).then(|| (pixel as usize).min(side - 1))
            };
            let cells = p.x..(p.x + p.cols).min(frame.cols);
            for dy in 0..ch {
                let y = number * ch + dy;
                let Some(sy) = source(y, ch as f32, p.y as f32, 1, height) else {
                    continue;
                };
                for x in cells.start * cw..cells.end * cw {
                    let Some(sx) = source(x, cw as f32, p.x as f32, 0, width) else {
                        continue;
                    };
                    let at = (sy * width + sx) * 4;
                    blend(
                        row.get_pixel_mut(x as u32, dy as u32),
                        Rgb([bytes[at + 2], bytes[at + 1], bytes[at]]),
                        bytes[at + 3],
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_join_and_lines_stay_visible_at_every_factor() {
        let prefs = Preferences::default();
        let raster = crate::platform::text::rasterizer();
        let text = Arc::new(TextSystem::new(raster.clone()));
        crate::fonts::register(&text).unwrap();
        let style = Style {
            metrics: Metrics::new(14.),
            theme: prefs.terminal(),
            contrast: None,
            face: crate::fonts::Face::Terminal.font(&prefs),
            text,
            raster,
        };
        let (ink, back) = (0xffffff, 0x10151e);
        let run =
            |x, text: &str, flags, cells| Run(x, text.into(), ink, back, flags, cells, [None; 2]);
        let mut frame = super::super::tests::frame();
        let blocks: Vec<_> = (0..6).map(|x| run(x, "█", 0, 1)).collect();
        frame.lines = vec![
            blocks.clone().into(),
            blocks.into(),
            vec![run(0, "      ", 4 | 8, 6)].into(),
        ];
        for factor in [1., 1.25, 1.5, 1.75, 2., 3.] {
            let scale = Scale::new(factor);
            let (width, height) = (6 * scale.pixels(8.), scale.pixels(18.));
            let mut bytes = vec![];
            style.render(&frame, scale, &mut bytes).unwrap();
            let picture = RgbImage::from_raw(width, 3 * height, bytes).unwrap();
            for (x, y, pixel) in picture.enumerate_pixels() {
                let stroke = scale.pixels(1.);
                let y = y as i32 - 2 * height as i32;
                let line = |top: u32| (top..top + stroke).contains(&(y as u32));
                let inked = y < 0 || line(height / 2) || line(height - 2 * stroke);
                let expected = color(if inked { ink } else { back });
                assert_eq!(*pixel, expected, "{factor}: {x}, {y}");
            }
        }

        // An underline that is hard to see on the theme. A picture below the
        // second row replaces the background of the theme there.
        let style = Style {
            contrast: Some(4.5),
            ..style
        };
        let gray = 0x303030;
        let row = Run(0, "      ".into(), gray, back, 4, 6, [None, Some(17)]);
        frame.lines = vec![vec![row].into(); 3];
        frame.terminal.images = vec![crate::terminal::Placement {
            key: 1,
            x: 2,
            y: 1,
            cols: 2,
            rows: 1,
            z: -1,
            format: 32,
            width: 1,
            height: 1,
            view: None,
        }];
        let mut bytes = vec![];
        style.render(&frame, Scale::new(1.), &mut bytes).unwrap();
        let picture = RgbImage::from_raw(48, 54, bytes).unwrap();
        let kept = [0, 1, 2].map(|row| *picture.get_pixel(0, row * 18 + 16) == color(gray));
        assert_eq!(kept, [false, true, false]);
    }
}
