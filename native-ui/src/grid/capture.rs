//! Export terminal cells directly. Never scroll the PTY, read other windows,
//! or allocate a texture as tall as the scrollback.
use super::{Client, Frame, Metrics, Preferences, Run, blocks::Symbol, layout};
use crate::{
    capture::{Glyphs, Png, blend, color},
    platform::{files::Place, text::Rasterizer},
    theme::library::Terminal,
    wire::Capture,
};
use anyhow::{Result, ensure};
use gpui::{
    AppContext as _, Bounds, Context, Font, PlatformTextSystem, Task, TextSystem, WindowTextSystem,
    point, px, size,
};
use image::{Rgb, RgbImage};
use std::{io::Write, path::PathBuf, sync::Arc};

const OLD_SERVICE: &str = "Scrollback screenshots need a newer session service. Finish your sessions, stop the service and reopen GladTerm.";

impl Client {
    pub(crate) fn can_capture(&self) -> bool {
        !matches!(self.mode, crate::Mode::Disconnected)
    }

    /// Save the screen, even of a background tab. `all` adds every retained row.
    pub(crate) fn capture(
        &mut self,
        place: Place,
        all: bool,
        cx: &mut Context<Self>,
    ) -> Task<Result<PathBuf>> {
        let prefs = cx.global::<Preferences>();
        let style = Style {
            metrics: self.grid.metrics,
            theme: prefs.terminal(),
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
            style.save(&place, frame, history).await.map_err(|e| {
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
    ) -> Result<PathBuf> {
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
        let width = frame.cols as u32 * self.metrics.cw as u32;
        let height = rows as u32 * self.metrics.ch as u32;
        if history.is_none() {
            pages.push(frame);
        }
        let mut file = Png::create(place)?;
        let mut writer = file.writer(width, height)?;
        let mut stream = writer.stream_writer()?;
        for page in &pages {
            self.render(page, &mut stream)?;
        }
        stream.finish()?;
        writer.finish()?;
        file.save()
    }

    fn render(&self, frame: &Frame, stream: &mut impl Write) -> Result<()> {
        // Both caches are local to one page, independent of the window's GPU atlas.
        let text = WindowTextSystem::new(self.text.clone());
        let mut glyphs = Glyphs::new(self.raster.clone());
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
                    let line = layout::shape(&self.face, m, chars, *flags, *cells, &text);
                    let baseline = (m.ch + f32::from(line.ascent - line.descent)) * 0.5;
                    for run in &line.runs {
                        for glyph in run.glyphs.iter() {
                            glyphs.paint(
                                &mut row,
                                start..end,
                                (
                                    start as f32 + f32::from(glyph.position.x),
                                    baseline + f32::from(glyph.position.y),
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
