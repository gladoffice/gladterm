//! Draw terminal decorations across the allocated cells, including spaces.
use crate::terminal::underline;
use gpui::{Bounds, Pixels, Rgba, UnderlineStyle, Window, fill, point, px, size};
use std::ops::Range;

/// The bits that tell the kinds of underlines apart.
pub(super) const STYLE: u8 = 0xe0 | underline::SINGLE;

/// The straight parts of an underline that is not curly: the distance from the
/// left, the top of the line and the length. `height` is that of the cells and
/// `unit` the thickness. The pattern counts from `column`, the left edge of the
/// grid, across color changes, wide glyphs and partial selection highlights.
pub(super) fn underline(
    flags: u8,
    column: f32,
    shown: Range<f32>,
    height: f32,
    unit: f32,
    mut line: impl FnMut(f32, f32, f32),
) {
    let y = height - 2. * unit;
    let style = flags & STYLE;
    let mark = match style {
        underline::DOTTED => unit,
        underline::DASHED => 4. * unit,
        _ => {
            if style == underline::DOUBLE {
                line(shown.start, y - 2. * unit, shown.end - shown.start);
            }
            return line(shown.start, y, shown.end - shown.start);
        }
    };
    let period = mark + 2. * unit;
    let mut x = shown.start - (column + shown.start) % period;
    while x < shown.end {
        let left = x.max(shown.start);
        let right = (x + mark).min(shown.end);
        if right > left {
            line(left, y, right - left);
        }
        x += period;
    }
}

/// How much of a pixel a curly underline covers. `x` counts from the start of
/// the text and `y` from the middle of the line, which is three units high. This
/// is the wave of GPUI's shaders.
pub(super) fn wave(x: f32, y: f32, unit: f32) -> f32 {
    let height = 3. * unit;
    let frequency = std::f32::consts::TAU * unit / height;
    let amplitude = 0.8 * unit / height;
    let (sine, cosine) = (x / height * frequency).sin_cos();
    let slope = cosine * amplitude * frequency;
    let distance = (y / height - sine * amplitude) / slope.hypot(1.) * height;
    (0.5 + unit * 0.5 - distance.abs()).clamp(0., 1.)
}

pub(super) fn paint(
    area: Bounds<Pixels>,
    column_offset: Pixels,
    flags: u8,
    fg: Rgba,
    window: &mut Window,
) {
    let line = |x, y, width| fill(Bounds::new(point(x, y), size(width, px(1.))), fg);
    if flags & 8 != 0 {
        window.paint_quad(line(
            area.left(),
            area.top() + px((f32::from(area.size.height) / 2.).round()),
            area.size.width,
        ));
    }
    if flags & underline::SINGLE == 0 {
        return;
    }
    if flags & STYLE == underline::CURLY {
        return window.paint_underline(
            point(area.left(), area.bottom() - px(3.)),
            area.size.width,
            &UnderlineStyle {
                thickness: px(1.),
                color: Some(fg.into()),
                wavy: true,
            },
        );
    }
    let visible = area.intersect(&window.content_mask().bounds);
    let from = |x: Pixels| f32::from(x - area.left());
    let shown = from(visible.left())..from(visible.right());
    let height = f32::from(area.size.height);
    underline(
        flags,
        f32::from(column_offset),
        shown,
        height,
        1.,
        |x, y, width| {
            window.paint_quad(line(area.left() + px(x), area.top() + px(y), px(width)));
        },
    );
}
