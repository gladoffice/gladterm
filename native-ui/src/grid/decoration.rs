//! Draw terminal decorations across the allocated cells, including spaces.
use crate::terminal::underline;
use gpui::{Bounds, Pixels, Rgba, UnderlineStyle, Window, fill, point, px, size};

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
    let y = area.bottom() - px(2.);
    match flags & (0xe0 | underline::SINGLE) {
        underline::CURLY => window.paint_underline(
            point(area.left(), area.bottom() - px(3.)),
            area.size.width,
            &UnderlineStyle {
                thickness: px(1.),
                color: Some(fg.into()),
                wavy: true,
            },
        ),
        underline::DOUBLE => {
            window.paint_quad(line(area.left(), y - px(2.), area.size.width));
            window.paint_quad(line(area.left(), y, area.size.width));
        }
        style @ (underline::DOTTED | underline::DASHED) => {
            // Anchor the pattern to the grid even across color changes,
            // wide glyphs and partial selection highlights.
            let mark = if style == underline::DOTTED { 1. } else { 4. };
            let period = mark + 2.;
            let visible = area.intersect(&window.content_mask().bounds);
            let start = column_offset + (visible.left() - area.left());
            let mut x = visible.left() - px(f32::from(start) % period);
            while x < visible.right() {
                let left = x.max(visible.left());
                let right = (x + px(mark)).min(visible.right());
                if right > left {
                    window.paint_quad(line(left, y, right - left));
                }
                x += px(period);
            }
        }
        _ => window.paint_quad(line(area.left(), y, area.size.width)),
    }
}
