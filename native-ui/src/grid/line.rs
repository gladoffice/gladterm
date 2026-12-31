//! One row of a terminal as text outside of the grid, such as the status line
//! in Chat. The font decides the widths there. Lines, blocks and other drawings
//! are painted like in the grid, so that they join without gaps.
use super::{Run, blocks::Symbol, layout::Pictures};
use gpui::{
    Bounds, Div, HighlightStyle, SharedString, StyledText, TextAlign, TextLayout, canvas,
    combine_highlights, div, point, prelude::*, rgb,
};

pub(crate) fn line(
    runs: &[Run],
    selected: std::ops::Range<usize>,
    highlight: HighlightStyle,
    color: impl Fn(&Run) -> u32,
) -> (Div, TextLayout, SharedString) {
    let mut text = String::new();
    let mut colors = Vec::new();
    let mut symbols = Vec::new();
    let mut narrow = Vec::new();
    for run in runs {
        let start = text.len();
        text.push_str(&run.1);
        // Fonts for text often lack these, and the color font would come next.
        // The grid tries the fonts of the user before this one. Here it goes first.
        if run.5 == 1
            && run.1.starts_with(
                |c: char| matches!(c, '\u{2300}'..='\u{27bf}' | '\u{2b00}'..='\u{2bff}'),
            )
            && !run.1.contains('\u{fe0f}')
        {
            narrow.push((start..text.len(), "JuliaMono".into()));
        }
        let ink = rgb(color(run));
        let symbol = Symbol::parse(&run.1, run.5);
        // The text keeps the place of a drawing. GPUI blends a transparent color
        // with the one below, so fade it out.
        let fade_out = symbol.map(|_| 1.);
        symbols.extend(symbol.map(|symbol| {
            let ink = if selected.contains(&start) {
                highlight.color.map_or(ink, Into::into)
            } else {
                ink
            };
            (start, symbol, ink)
        }));
        colors.push((
            start..text.len(),
            HighlightStyle {
                color: Some(ink.into()),
                fade_out,
                ..Default::default()
            },
        ));
    }
    let original = SharedString::from(text);
    let text = StyledText::new(original.clone());
    let text = if selected.is_empty() {
        text.with_highlights(colors)
    } else {
        text.with_highlights(combine_highlights(colors, [(selected, highlight)]))
    }
    .with_font_family_overrides(narrow);
    let layout = text.layout().clone();
    let drawings = (!symbols.is_empty()).then(|| {
        let layout = layout.clone();
        canvas(
            |_, _, _| {},
            move |_, (), window, cx| {
                let shown = layout.text();
                let height = layout.line_height();
                let pictures = Pictures::default();
                for (start, symbol, ink) in &symbols {
                    let Some(rest) = shown.get(*start..) else {
                        break;
                    };
                    // A long line is cut. The mark for it takes the color of the
                    // first drawing that is missing, so it needs its own.
                    if rest == "…" {
                        let mut style = window.text_style();
                        style.color = (*ink).into();
                        let size = style.font_size.to_pixels(window.rem_size());
                        let mark = [style.to_run(rest.len())];
                        let system = window.text_system().clone();
                        let mark = system.shape_line("…".into(), size, &mark, None);
                        if let Some(at) = layout.position_for_index(*start) {
                            let _ = mark.paint(at, height, TextAlign::Left, None, window, cx);
                        }
                    }
                    if !rest.starts_with(symbol.ch) {
                        break;
                    }
                    let end = start + symbol.ch.len_utf8();
                    let (Some(from), Some(to)) = (
                        layout.position_for_index(*start),
                        layout.position_for_index(end),
                    ) else {
                        break;
                    };
                    let area = Bounds::from_corners(from, point(to.x, from.y + height));
                    // Equal widths can differ in the last bits. Keep one picture.
                    let width = (f32::from(to.x - from.x) * 8.).round() / 8.;
                    let cell = [width, height.into()];
                    if let Err(e) = pictures.paint(symbol, cell, area, *ink, window, cx) {
                        eprintln!("Cannot draw a status line: {e}");
                    }
                }
            },
        )
        .absolute()
        .size_full()
    });
    let row = div().relative().truncate().child(text).children(drawings);
    (row, layout, original)
}
