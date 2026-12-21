//! One visible grid of shaped glyphs, shared with the canvas for that grid.
//! Rows remain immutable as the frame reader moves them through scrollback.
use super::{Metrics, Run, blocks::Symbol};
use gpui::{
    Bounds, ContentMask, Font, FontStyle, FontWeight, LineLayout, Pixels, Point, Rgba,
    SharedString, TextRun, Window, point, px,
};
use std::{collections::HashMap, sync::Arc};

pub(super) enum Ink {
    Blank,
    Text(Arc<LineLayout>),
    Symbol(Symbol),
}

impl Ink {
    pub(super) fn paint(
        &self,
        origin: Point<Pixels>,
        bounds: Bounds<Pixels>,
        fg: Rgba,
        window: &mut Window,
    ) -> anyhow::Result<()> {
        match self {
            Self::Text(line) => paint(line, origin, bounds, fg, window)?,
            Self::Symbol(symbol) => symbol.paint(bounds, fg, window),
            Self::Blank => (),
        }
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
            shape(face, metrics, &run.1, run.4, window)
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
}

pub(super) fn shape(
    face: &Font,
    m: Metrics,
    text: &SharedString,
    flags: u8,
    window: &Window,
) -> Arc<LineLayout> {
    let mut font = face.clone();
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
    let line = window
        .text_system()
        .layout_line(text, px(m.font), &[style], fixed);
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
    line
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
