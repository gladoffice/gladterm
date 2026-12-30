//! Export terminal cells directly. Never scroll the PTY, read other windows,
//! or allocate a texture as tall as the scrollback.
use super::{
    Client, Frame, Metrics, Preferences, Run,
    blocks::{Pen, Symbol},
    contrast::{Contrast, FAINT},
    decoration, layout,
};
use crate::{
    capture::{Glyphs, Png, Scale, blend, color},
    platform::{files::Place, text::Rasterizer},
    terminal::underline,
    theme::library::Terminal,
    wire::Capture,
};
use anyhow::{Result, ensure};
use gpui::{
    AppContext as _, Context, Font, PlatformTextSystem, RenderImage, Task, TextSystem,
    WindowTextSystem,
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
            still: cx.reduce_motion(),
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
    /// Animations stand still.
    still: bool,
}

/// The one frame of each picture that the whole export shows.
type Stills = HashMap<u64, Arc<RenderImage>>;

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
        // The desktop shows those of the screen right now.
        let stills = self.stills([&frame].into_iter().chain(&pages));
        if history.is_none() {
            pages.push(frame);
        }
        let mut file = Png::create(place)?;
        let mut writer = file.writer(width, height)?;
        let mut stream = writer.stream_writer()?;
        for page in &pages {
            self.render(page, &stills, scale, &mut stream)?;
        }
        stream.finish()?;
        writer.finish()?;
        Ok((file.save()?, scale.factor()))
    }

    fn stills<'a>(&self, frames: impl IntoIterator<Item = &'a Frame>) -> Stills {
        let mut stills = Stills::new();
        for (key, picture) in frames.into_iter().flat_map(|frame| &frame.pictures) {
            let still = stills.entry(*key);
            still.or_insert_with(|| picture.frame(self.still).0.clone());
        }
        stills
    }

    fn render(
        &self,
        frame: &Frame,
        stills: &Stills,
        scale: Scale,
        stream: &mut impl Write,
    ) -> Result<()> {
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
            self.images(frame, stills, number, true, cw as usize, &mut row);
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
                let mut fill = |x: u32, y: u32, width: u32| {
                    for x in x..(x + width).min(end) {
                        for y in y..(y + stroke).min(ch) {
                            row.put_pixel(x, y, ink);
                        }
                    }
                };
                if flags & 8 != 0 {
                    fill(start, ch / 2, end - start);
                }
                let unit = stroke as f32;
                if flags & decoration::STYLE == underline::CURLY {
                    for x in start..end {
                        for y in 0..(3 * stroke).min(ch) {
                            let (dx, dy) = ((x - start) as f32 + 0.5, y as f32 + 0.5);
                            let covered = decoration::wave(dx, dy - 1.5 * unit, unit);
                            let pixel = row.get_pixel_mut(x, ch - (3 * stroke).min(ch) + y);
                            blend(pixel, ink, (covered * 255.).round() as u8);
                        }
                    }
                } else if flags & underline::SINGLE != 0 {
                    let shown = 0. ..(end - start) as f32;
                    let line = |x, y, width| fill(start + x as u32, y as u32, width as u32);
                    decoration::underline(*flags, start as f32, shown, ch as f32, unit, line);
                }
            }
            self.images(frame, stills, number, false, cw as usize, &mut row);
            stream.write_all(row.as_raw())?;
        }
        Ok(())
    }

    fn images(
        &self,
        frame: &Frame,
        stills: &Stills,
        number: usize,
        below: bool,
        cw: usize,
        row: &mut RgbImage,
    ) {
        let ch = row.height() as usize;
        for p in &frame.terminal.images {
            if (p.z < 0) != below || !super::pictures::valid(p, frame) {
                continue;
            }
            let Some(bytes) = stills.get(&p.key).and_then(|image| image.as_bytes(0)) else {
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
            still: false,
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
            style
                .render(&frame, &Stills::new(), scale, &mut bytes)
                .unwrap();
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
        let none = Stills::new();
        style
            .render(&frame, &none, Scale::new(1.), &mut bytes)
            .unwrap();
        let picture = RgbImage::from_raw(48, 54, bytes).unwrap();
        let kept = [0, 1, 2].map(|row| *picture.get_pixel(0, row * 18 + 16) == color(gray));
        assert_eq!(kept, [false, true, false]);

        // The kinds of underlines, with a color change inside the pattern.
        let style = Style {
            contrast: None,
            ..style
        };
        frame.terminal.images.clear();
        let marks = |flags: u8, factor| {
            let mut frame = frame.clone();
            frame.lines = vec![vec![run(0, "  ", flags, 2), run(2, "    ", flags, 4)].into()];
            let mut bytes = vec![];
            let scale = Scale::new(factor);
            style.render(&frame, &none, scale, &mut bytes).unwrap();
            let picture =
                RgbImage::from_raw(6 * scale.pixels(8.), scale.pixels(18.), bytes).unwrap();
            let mut rows = std::collections::BTreeMap::<u32, String>::new();
            for (x, y, pixel) in picture.enumerate_pixels().filter(|(x, ..)| *x < 24) {
                if *pixel != color(back) {
                    let row = rows.entry(y).or_insert_with(|| ".".repeat(24));
                    row.replace_range(x as usize..=x as usize, "#");
                }
            }
            rows.into_iter().collect::<Vec<_>>()
        };
        let full = "#".repeat(24);
        assert_eq!(marks(underline::SINGLE, 1.), [(16, full.clone())]);
        assert_eq!(
            marks(underline::DOUBLE, 1.),
            [(14, full.clone()), (16, full)]
        );
        let dots = "#..#..#..#..#..#..#..#..".to_owned();
        assert_eq!(marks(underline::DOTTED, 1.), [(16, dots)]);
        let dashes = "####..####..####..####..".to_owned();
        assert_eq!(marks(underline::DASHED, 1.), [(16, dashes)]);
        let dots = "##....##....##....##....".to_owned();
        assert_eq!(
            marks(underline::DOTTED, 2.),
            [(32, dots.clone()), (33, dots)]
        );
        // The wave touches all three rows, none of them everywhere.
        let wave = marks(underline::CURLY, 1.);
        assert_eq!(
            wave.iter().map(|(y, _)| *y).collect::<Vec<_>>(),
            [15, 16, 17]
        );
        assert!(wave[0].1.contains('.') && wave[2].1.contains('.'));

        // An animation that begins with red and is blue after a minute.
        let page = |elapsed: u64| {
            let mut page = frame.clone();
            page.lines = vec![Default::default(); 3];
            page.terminal.images = vec![crate::terminal::Placement {
                key: 1,
                x: 0,
                y: 0,
                cols: 6,
                rows: 3,
                z: 0,
                format: 24,
                width: 1,
                height: 1,
                view: None,
            }];
            page.terminal.animations = vec![crate::terminal::Animation {
                key: 1,
                steps: vec![2],
                gaps: vec![60_000, 60_000],
                play: crate::terminal::Play::Looping,
                elapsed,
                ..Default::default()
            }];
            let blue = crate::terminal::Step::Draw {
                frame: 1,
                base: None,
                color: 0,
                at: (0, 0),
                format: 24,
                size: (1, 1),
                replace: true,
            };
            let blue = serde_json::to_string(&blue).unwrap() + "\nAAD/";
            let data = [(1, "/wAA".to_owned()), (2, blue)];
            page.pictures = super::super::pictures::resolve(&mut page.terminal, &data, &Vec::new());
            page
        };
        let mut style = style;
        let (red, blue) = (page(0), page(70_000));
        for (still, first, second, color) in [
            (true, &blue, &red, [255, 0, 0]),
            (false, &blue, &red, [0, 0, 255]),
            // However long the export takes, all pages show the same frame.
            (false, &red, &blue, [255, 0, 0]),
        ] {
            style.still = still;
            let stills = style.stills([first, second]);
            for page in [&red, &blue] {
                let mut bytes = vec![];
                style
                    .render(page, &stills, Scale::new(1.), &mut bytes)
                    .unwrap();
                assert!(bytes.chunks(3).all(|pixel| pixel == color), "{still}");
            }
        }
    }
}
