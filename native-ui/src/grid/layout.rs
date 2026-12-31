//! One visible grid of shaped glyphs, shared with the canvas for that grid.
//! Rows remain immutable as the frame reader moves them through scrollback.
use super::{
    Metrics, Run,
    blocks::{Pen, Symbol},
};
use gpui::{
    App, Bounds, ContentMask, Font, FontStyle, FontWeight, LineLayout, Pixels, Point, Rgba,
    SharedString, TextRun, Window, fill, point, px,
};
use std::{cell::RefCell, collections::HashMap, fmt::Write, ops::Range, sync::Arc};

pub(super) enum Ink {
    Blank,
    Text(Arc<LineLayout>),
    Symbol(Symbol),
}

/// The device pixels of an area. Neighbors compute their shared edge from
/// different origins, so an edge in the middle of a pixel needs a clear side.
fn pixels(area: Bounds<Pixels>, scale: f32) -> [f32; 4] {
    [area.left(), area.top(), area.right(), area.bottom()]
        .map(|edge| (f32::from(edge) * scale - 0.01).round())
}

fn from_pixels([left, top, right, bottom]: [f32; 4], scale: f32) -> Bounds<Pixels> {
    let at = |x, y| point(px(x / scale), px(y / scale));
    Bounds::from_corners(at(left, top), at(right, bottom))
}

/// The same area with edges between device pixels.
pub(super) fn snap(area: Bounds<Pixels>, scale: f32) -> Bounds<Pixels> {
    from_pixels(pixels(area, scale), scale)
}

/// Pictures of the symbols with many parts, by character, size in device
/// pixels and size of a cell before rounding. The atlas of the window keeps the
/// rasterized ones, like glyphs, and asks for the source when it has none.
#[derive(Default)]
pub(super) struct Pictures(RefCell<HashMap<PictureKey, Picture>>);
type PictureKey = (char, [i32; 2], [u32; 2]);
type Picture = (SharedString, Arc<[u8]>);

impl Pictures {
    fn get(&self, symbol: &Symbol, size: [i32; 2], pen: Pen) -> Picture {
        self.0
            .borrow_mut()
            .entry((symbol.ch, size, pen.cell.map(f32::to_bits)))
            .or_insert_with(|| {
                let [w, h] = size;
                let mut svg = format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}">"#
                );
                symbol.areas(size, pen, |[l, t, r, b], strength| {
                    let opacity = f32::from(strength) / 255.;
                    let _ = write!(
                        svg,
                        r#"<path d="M{l} {t}H{r}V{b}H{l}z" fill-opacity="{opacity}"/>"#
                    );
                });
                svg.push_str("</svg>");
                (
                    format!("cell/{:?}/{}", pen.cell, symbol.ch).into(),
                    svg.into_bytes().into(),
                )
            })
            .clone()
    }

    /// Paint a symbol over an area, with the size of a cell before rounding.
    pub(super) fn paint(
        &self,
        symbol: &Symbol,
        cell: [f32; 2],
        bounds: Bounds<Pixels>,
        fg: Rgba,
        window: &mut Window,
        cx: &App,
    ) -> anyhow::Result<()> {
        let scale = window.scale_factor();
        let edges @ [left, top, right, bottom] = pixels(bounds, scale);
        let size = [(right - left) as i32, (bottom - top) as i32];
        let pen = Pen::new(cell.map(|side| side * scale));
        let tint = |strength: u8| Rgba {
            a: fg.a * f32::from(strength) / 255.,
            ..fg
        };
        if symbol.detailed {
            let (path, svg) = self.get(symbol, size, pen);
            let area = from_pixels(edges, scale);
            let color = tint(symbol.opacity).into();
            return window.paint_svg(area, path, Some(&svg), Default::default(), color, cx);
        }
        symbol.areas(size, pen, |[l, t, r, b], strength| {
            let area = [
                left + l as f32,
                top + t as f32,
                left + r as f32,
                top + b as f32,
            ];
            window.paint_quad(fill(from_pixels(area, scale), tint(strength)));
        });
        Ok(())
    }
}

struct Row {
    // Holding the source keeps its allocation unique for the lifetime of the key.
    source: Arc<[Run]>,
    index: usize,
    lines: Vec<Ink>,
}

#[derive(Default)]
pub(super) struct Layouts {
    face: Font,
    metrics: Metrics,
    rows: HashMap<*const Run, Row>,
    pictures: Pictures,
}

impl Layouts {
    pub(super) fn prepare(
        &mut self,
        visible: &[Arc<[Run]>],
        face: &Font,
        metrics: Metrics,
        window: &Window,
    ) {
        self.update(visible, face, metrics, |run| {
            shape(face, metrics, &run.1, run.4, run.5, window.text_system())
        });
    }

    fn update(
        &mut self,
        visible: &[Arc<[Run]>],
        face: &Font,
        metrics: Metrics,
        mut layout: impl FnMut(&Run) -> Arc<LineLayout>,
    ) {
        if self.metrics != metrics || &self.face != face {
            self.rows.clear();
            self.pictures.0.take();
            self.metrics = metrics;
            self.face = face.clone();
        }
        for (index, source) in visible.iter().enumerate() {
            let row = self.rows.entry(source.as_ptr()).or_insert_with(|| Row {
                source: source.clone(),
                index,
                lines: source
                    .iter()
                    .map(|run| {
                        if run.1.trim().is_empty() {
                            Ink::Blank
                        } else if let Some(symbol) = Symbol::parse(&run.1, run.5) {
                            Ink::Symbol(symbol)
                        } else {
                            Ink::Text(layout(run))
                        }
                    })
                    .collect(),
            });
            row.index = index;
        }
        self.rows.retain(|_, row| {
            visible
                .get(row.index)
                .is_some_and(|line| Arc::ptr_eq(line, &row.source))
        });
    }

    pub(super) fn row(&self, source: &[Run]) -> &[Ink] {
        &self.rows[&source.as_ptr()].lines
    }

    pub(super) fn paint(
        &self,
        ink: &Ink,
        origin: Point<Pixels>,
        bounds: Bounds<Pixels>,
        fg: Rgba,
        window: &mut Window,
        cx: &App,
    ) -> anyhow::Result<()> {
        let symbol = match ink {
            Ink::Text(line) => return paint(line, origin, bounds, fg, window),
            Ink::Symbol(symbol) => symbol,
            Ink::Blank => return Ok(()),
        };
        let cell = [self.metrics.cw, self.metrics.ch];
        self.pictures.paint(symbol, cell, bounds, fg, window, cx)
    }
}

pub(super) fn shape(
    face: &Font,
    m: Metrics,
    text: &SharedString,
    flags: u8,
    cells: usize,
    system: &gpui::WindowTextSystem,
) -> Arc<LineLayout> {
    let mut chars = text.chars();
    let symbol = chars
        .next()
        .filter(|&ch| chars.next().is_none() && is_loose_symbol(ch));
    let mut font = face.clone();
    let emoji = is_emoji(text, cells);
    if emoji {
        font = crate::fonts::emoji(font);
    } else if let Some(ch) = symbol.filter(|_| cells == 1) {
        font = crate::fonts::symbols(font, ch);
    } else if text.starts_with(crate::fonts::is_segment_edge) {
        font = crate::fonts::segment_edges(font);
    }
    if flags & 1 != 0 {
        font.weight = FontWeight::BOLD;
    }
    if flags & 2 != 0 {
        font.style = FontStyle::Italic;
    }
    let style = TextRun {
        len: text.len(),
        font,
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let fixed = text.is_ascii().then_some(px(m.cw));
    let line = system.layout_line(text, px(m.font), &[style], fixed);
    // GPUI forces one cell per glyph. An ASCII ligature can span two or
    // three cells, with the original byte offsets giving exact columns.
    if let Some(cell) = fixed
        && line.runs.iter().map(|r| r.glyphs.len()).sum::<usize>() < line.len
    {
        let mut runs = line.runs.clone();
        for run in &mut runs {
            let mut glyphs = std::mem::take(&mut run.glyphs).into_vec();
            for glyph in &mut glyphs {
                glyph.position.x = cell * glyph.index as f32;
            }
            run.glyphs = gpui::ShapedGlyphs::from_vec(glyphs);
        }
        return Arc::new(LineLayout {
            font_size: line.font_size,
            width: cell * line.len as f32,
            ascent: line.ascent,
            descent: line.descent,
            runs,
            len: line.len,
        });
    }
    if (emoji || symbol.is_some())
        && let [run] = line.runs.as_slice()
        && let [glyph] = &run.glyphs[..]
    {
        // Color glyphs may have no outline. Use the advance for those.
        let ink = symbol
            .filter(|_| !emoji)
            .and_then(|ch| {
                system
                    .typographic_bounds(run.font_id, line.font_size, ch)
                    .ok()
            })
            .filter(|ink| ink.size.width > px(0.))
            .map_or(px(0.)..line.width, |ink| ink.left()..ink.right());
        let (scale, shift) = fit(ink, px(m.cw * cells as f32));
        if scale < 1. || shift != px(0.) {
            let mut glyph = glyph.clone();
            glyph.position.x += shift;
            return Arc::new(LineLayout {
                font_size: line.font_size * scale,
                width: line.width * scale,
                ascent: line.ascent * scale,
                descent: line.descent * scale,
                runs: vec![gpui::ShapedRun {
                    font_id: run.font_id,
                    glyphs: gpui::ShapedGlyphs::from_vec(vec![glyph]),
                }],
                len: line.len,
            });
        }
    }
    line
}

fn is_emoji(text: &str, cells: usize) -> bool {
    text.contains('\u{fe0f}')
        // A composition can have more text before a keycap.
        || text.ends_with(crate::fonts::KEYCAP)
            && crate::fonts::keycaps(text).next() == Some(0..text.len())
        || cells >= 2
            && !text.contains('\u{fe0e}')
            && text.starts_with(|ch| {
                matches!(ch, '\u{1f000}'..='\u{1faff}' | '\u{2300}'..='\u{27bf}' | '\u{2b00}'..='\u{2bff}')
            })
}

// Bullets and stars often come from a fallback font with wider glyphs. Leave
// letters alone, and shapes that join their neighbors at the cell edge.
fn is_loose_symbol(ch: char) -> bool {
    !ch.is_ascii()
        // Unicode counts this symbol as a letter.
        && (!ch.is_alphanumeric() || ch == 'ℹ')
        && !crate::fonts::is_segment_edge(ch)
        && !matches!(ch, '\u{2500}'..='\u{259f}' | '\u{1fb00}'..='\u{1fbff}')
}

/// The scale and shift that keep a glyph's ink inside its cells.
fn fit(ink: Range<Pixels>, width: Pixels) -> (f32, Pixels) {
    let scale = (width / (ink.end - ink.start)).min(1.);
    let left = ink.start * scale;
    let right = ink.end * scale;
    let shift = if left < px(0.) || scale < 1. {
        -left
    } else {
        (width - right).min(px(0.))
    };
    (scale, shift)
}

// Keep just the GPUI glyph layout, independent of color, screen position,
// selection and cursor. GPUI still owns the atlas, rasterization and clipping.
pub(super) fn paint(
    line: &LineLayout,
    origin: Point<Pixels>,
    bounds: Bounds<Pixels>,
    fg: Rgba,
    window: &mut Window,
) -> anyhow::Result<()> {
    if !bounds.intersects(&window.content_mask().bounds) {
        return Ok(());
    }
    let baseline = origin
        + point(
            px(0.),
            (bounds.size.height + line.ascent - line.descent) / 2.,
        );
    let color = fg.into();
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        let clip = window.content_mask().bounds;
        let partial = clip.left() > origin.x || clip.right() < origin.x + line.width;
        window.paint_layer(|window| {
            for run in &line.runs {
                // A cursor or partial selection may expose one cell of a long
                // run. Skip offscreen atlas lookups but include overhangs.
                let visible = (partial && run.glyphs.len() > 1).then(|| {
                    let width = window
                        .text_system()
                        .bounding_box(run.font_id, line.font_size)
                        .size
                        .width;
                    clip.left() - width..=clip.right() + width
                });
                for glyph in run.glyphs.iter() {
                    let at = baseline + glyph.position;
                    if visible.as_ref().is_some_and(|range| !range.contains(&at.x)) {
                        continue;
                    }
                    if glyph.is_emoji {
                        window.paint_emoji(at, run.font_id, glyph.id, line.font_size)?;
                    } else {
                        window.paint_glyph(at, run.font_id, glyph.id, line.font_size, color)?;
                    }
                }
            }
            Ok(())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::Frame;
    use gpui::font;

    #[test]
    fn symbols_from_wider_fonts_stay_inside_their_cells() {
        let place = |left: f32, right: f32| {
            let (scale, shift) = fit(px(left)..px(right), px(8.));
            (
                scale,
                f32::from(px(left) * scale + shift),
                f32::from(px(right) * scale + shift),
            )
        };
        assert_eq!(place(1., 7.), (1., 1., 7.));
        assert_eq!(place(2., 10.), (1., 0., 8.));
        assert_eq!(place(-1., 6.), (1., 0., 7.));
        let (scale, left, right) = place(2., 12.);
        assert_eq!((scale, left), (0.8, 0.));
        assert!((right - 8.).abs() < 0.001);
        assert!(is_loose_symbol('⏺') && is_loose_symbol('✻') && is_loose_symbol('ℹ'));
        assert!(!is_loose_symbol('é') && !is_loose_symbol('中') && !is_loose_symbol('╭'));
        assert!(is_emoji("😀", 2) && is_emoji("✅", 2) && is_emoji("🇨🇳", 2) && is_emoji("❤️", 1));
        assert!(is_emoji("1️⃣", 1) && is_emoji("#⃣", 1) && !is_emoji("1", 1) && !is_emoji("12⃣", 2));
        assert!(!is_emoji("❤", 1) && !is_emoji("✻", 1) && !is_emoji("。", 2) && !is_emoji("中", 2));
    }

    /// Every sequence is one picture, in the cells of the terminal and in Chat.
    #[test]
    fn emoji_sequences_are_joined() {
        use crate::{fonts::Face, platform::text::tests as text};
        let system = text::system();
        let p = crate::theme::Preferences::default();
        let m = Metrics::default();
        let chat = Face::Chat.font(&p);
        let ids = |line: &LineLayout| text::glyphs(line).into_iter().map(|glyph| glyph.1);
        let letters: Vec<_> = ids(&text::shape(&system, "ab", chat.clone())).collect();
        let plain = text::shape(&system, "😀", chat.clone()).width;
        // The emoji font has pictures for a flag without tags and keys without a frame.
        let mut seen: Vec<_> = ["🏴", "1", "2"]
            .iter()
            .flat_map(|part| {
                let font = crate::fonts::emoji(chat.clone());
                ids(&text::shape(&system, part, font)).collect::<Vec<_>>()
            })
            .collect();
        let mut report = String::new();
        let mut failed = false;
        for (sequence, cells) in [
            ("😀", 2),
            ("👨\u{200d}👩\u{200d}👧\u{200d}👦", 8),
            ("👩🏽\u{200d}🚀", 6),
            ("🇨🇳", 2),
            (
                "🏴\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}",
                2,
            ),
            (
                "🏴\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}",
                2,
            ),
            ("1\u{fe0f}\u{20e3}", 1),
            // macOS draws this one as text, also in a single glyph.
            #[cfg(not(target_os = "macos"))]
            ("2\u{20e3}", 1),
        ] {
            let face = Face::Terminal.font(&p);
            let grid = shape(&face, m, &sequence.into(), 0, cells, &system);
            let alone = text::shape(&system, sequence, chat.clone());
            let between = text::shape(&system, &format!("a{sequence}b"), chat.clone());
            let id = ids(&grid).next();
            let expected =
                id.map(|id| vec![(0, letters[0]), (1, id), (1 + sequence.len(), letters[1])]);
            let joined = id.is_some_and(|id| !seen.contains(&id))
                && grid.runs[0].glyphs[0].is_emoji
                && text::glyphs(&grid).len() == 1
                && grid.width <= px(m.cw * cells as f32 + 0.01)
                && text::glyphs(&alone) == text::glyphs(&grid)
                && (alone.width - plain).abs() < px(0.01)
                && Some(text::glyphs(&between)) == expected;
            failed |= !joined;
            seen.extend(id);
            report += &format!(
                "{} joined={joined} plain={plain:?}\n grid {grid:?}\n chat {alone:?}\n between {between:?}\n",
                sequence.escape_unicode(),
            );
        }
        assert!(!failed, "before {seen:?}, letters {letters:?}\n{report}");
    }

    #[test]
    fn neighbors_share_their_edge_at_every_origin_and_scale() {
        for scale in [1., 1.25, 1.5, 1.75, 2., 7. / 6.] {
            for origin in [0., 20.5, 333.333_34, 1234.6667, 777.4] {
                let cell = |x: usize| {
                    let origin = point(px(origin + x as f32 * 9.), px(origin));
                    pixels(Bounds::new(origin, gpui::size(px(9.), px(19.))), scale)
                };
                for x in 0..300 {
                    assert_eq!(cell(x)[2], cell(x + 1)[0], "{scale} {origin} {x}");
                    // GPUI rounds the scaled edges again.
                    let snapped = from_pixels(cell(x), scale);
                    let edge = f32::from(snapped.right()) * scale;
                    assert!((edge - cell(x)[2]).abs() < 0.01);
                }
            }
        }
    }

    #[test]
    fn only_shape_new_runs_when_rows_scroll_and_discard_evicted_layouts() {
        let mut frame = super::super::tests::frame();
        let mut cache = Layouts::default();
        let m = Metrics::default();
        let face = font("JetBrains Mono");
        let mut count = 0;
        let mut prepare = |cache: &mut Layouts, frame: &Frame, face: &Font, m| {
            let before = count;
            cache.update(&frame.lines, face, m, |_| {
                count += 1;
                Arc::new(LineLayout::default())
            });
            count - before
        };

        assert_eq!(prepare(&mut cache, &frame, &face, m), 5);
        let Ink::Text(first) = &cache.row(&frame.lines[1])[0] else {
            panic!()
        };
        let first = first.clone();
        frame.cursor = Some((1, 0));
        assert_eq!(prepare(&mut cache, &frame, &face, m), 0);
        let dropped = Arc::downgrade(&frame.lines[0]);
        frame.lines.remove(0);
        frame
            .lines
            .push(vec![Run(0, "bar".into(), 1, 2, 0, 3, [None; 2])].into());
        assert_eq!(prepare(&mut cache, &frame, &face, m), 1);
        assert!(
            matches!(&cache.row(&frame.lines[0])[0], Ink::Text(line) if Arc::ptr_eq(&first, line))
        );
        assert!(dropped.upgrade().is_none());

        assert_eq!(prepare(&mut cache, &frame, &font("Inter"), m), 3);
        assert_eq!(
            prepare(
                &mut cache,
                &frame,
                &font("Inter"),
                Metrics::new(m.font + 1.)
            ),
            3
        );
    }
}
