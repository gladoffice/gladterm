//! One row of a terminal as text outside of the grid, such as the status line
//! in Chat. The font decides the widths there. Lines, blocks and other drawings
//! are painted like in the grid, so that they join without gaps.
use super::{Run, blocks::Symbol, layout::Pictures};
use gpui::{
    Bounds, Div, HighlightStyle, StyledText, canvas, div, point, prelude::*, rgb, transparent_black,
};

pub(crate) fn line(runs: &[Run], color: impl Fn(&Run) -> u32) -> Div {
    let mut text = String::new();
    let mut colors = Vec::new();
    let mut symbols = Vec::new();
    for run in runs {
        let start = text.len();
        text.push_str(&run.1);
        let ink = rgb(color(run));
        let symbol = Symbol::parse(&run.1, run.5);
        // The text keeps the place of a drawing.
        let color = symbol.map_or(ink.into(), |_| transparent_black());
        symbols.extend(symbol.map(|symbol| (start, symbol, ink)));
        colors.push((
            start..text.len(),
            HighlightStyle {
                color: Some(color),
                ..Default::default()
            },
        ));
    }
    let text = StyledText::new(text).with_highlights(colors);
    let layout = text.layout().clone();
    let drawings = (!symbols.is_empty()).then(|| {
        canvas(
            |_, _, _| {},
            move |_, (), window, cx| {
                let shown = layout.text();
                let height = layout.line_height();
                let pictures = Pictures::default();
                for (start, symbol, ink) in &symbols {
                    // The end of a long line is cut.
                    if !shown
                        .get(*start..)
                        .is_some_and(|s| s.starts_with(symbol.ch))
                    {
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
    div().relative().truncate().child(text).children(drawings)
}
