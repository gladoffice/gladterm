//! Draw straight TUI borders and solid bars to the cell edges. Adjacent
//! rectangles share their endpoints, which GPUI snaps to device pixels.
use gpui::{Bounds, Pixels, Rgba, Window, fill, point, px};

const L: u8 = 1;
const R: u8 = 2;
const U: u8 = 4;
const D: u8 = 8;

#[derive(Clone, Copy)]
pub(super) enum Symbol {
    Line(u8, bool),
    Block {
        left: u8,
        top: u8,
        right: u8,
        bottom: u8,
    },
}

impl Symbol {
    pub(super) fn parse(text: &str, width: usize) -> Option<Self> {
        // The supported symbols are three-byte UTF-8 scalars. Keep clusters,
        // variation selectors and wider runs intact for font shaping.
        if width != 1 || text.len() != 3 {
            return None;
        }
        let ch = text.chars().next()?;
        let block = |left, top, right, bottom| Self::Block {
            left,
            top,
            right,
            bottom,
        };
        let dirs = match ch {
            '─' | '━' => L | R,
            '│' | '┃' => U | D,
            '┌' | '┏' => R | D,
            '┐' | '┓' => L | D,
            '└' | '┗' => R | U,
            '┘' | '┛' => L | U,
            '├' | '┣' => R | U | D,
            '┤' | '┫' => L | U | D,
            '┬' | '┳' => L | R | D,
            '┴' | '┻' => L | R | U,
            '┼' | '╋' => L | R | U | D,
            '▀' => return Some(block(0, 0, 8, 4)),
            '▁'..='█' => return Some(block(0, ('█' as u32 - ch as u32) as u8, 8, 8)),
            '▉'..='▏' => return Some(block(0, 0, ('▐' as u32 - ch as u32) as u8, 8)),
            '▐' => return Some(block(4, 0, 8, 8)),
            '▔' => return Some(block(0, 0, 8, 1)),
            '▕' => return Some(block(7, 0, 8, 8)),
            _ => return None,
        };
        let heavy = matches!(
            ch,
            '━' | '┃' | '┏' | '┓' | '┗' | '┛' | '┣' | '┫' | '┳' | '┻' | '╋'
        );
        Some(Self::Line(dirs, heavy))
    }

    pub(super) fn paint(self, cell: Bounds<Pixels>, color: Rgba, window: &mut Window) {
        self.rectangles(cell, |rect| window.paint_quad(fill(rect, color)));
    }

    pub(super) fn rectangles(self, cell: Bounds<Pixels>, mut emit: impl FnMut(Bounds<Pixels>)) {
        let mut draw = |l, t, r, b| emit(Bounds::from_corners(point(l, t), point(r, b)));
        match self {
            Self::Block {
                left,
                top,
                right,
                bottom,
            } => {
                let x = |n: u8| cell.left() + cell.size.width * (n as f32 / 8.);
                let y = |n: u8| cell.top() + cell.size.height * (n as f32 / 8.);
                draw(x(left), y(top), x(right), y(bottom));
            }
            Self::Line(dirs, heavy) => {
                let stroke = px((f32::from(cell.size.height) / 20.).round().max(1.))
                    * if heavy { 2. } else { 1. };
                let x = cell.left() + (cell.size.width - stroke) / 2.;
                let y = cell.top() + (cell.size.height - stroke) / 2.;
                if dirs == (U | D) {
                    draw(x, cell.top(), x + stroke, cell.bottom());
                    return;
                }
                // Do not blend dimmed colors twice at intersections.
                draw(
                    if dirs & L != 0 { cell.left() } else { x },
                    y,
                    if dirs & R != 0 {
                        cell.right()
                    } else {
                        x + stroke
                    },
                    y + stroke,
                );
                if dirs & U != 0 {
                    draw(x, cell.top(), x + stroke, y);
                }
                if dirs & D != 0 {
                    draw(x, y + stroke, x + stroke, cell.bottom());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    #[test]
    fn borders_and_blocks_connect_even_at_fractional_origins() {
        let cell = Bounds::new(point(px(3.25), px(7.5)), size(px(9.), px(19.)));
        let parts = |text, bounds| {
            let mut out = vec![];
            Symbol::parse(text, 1)
                .unwrap()
                .rectangles(bounds, |b| out.push(b));
            out
        };
        let corner = parts("┌", cell);
        let right = parts("─", Bounds::new(point(cell.right(), cell.top()), cell.size));
        let below = parts(
            "│",
            Bounds::new(point(cell.left(), cell.bottom()), cell.size),
        );
        assert_eq!(corner[0].top_right(), right[0].origin);
        assert_eq!(corner[1].bottom_left(), below[0].origin);
        assert_eq!(parts("█", cell), [cell]);
        assert_eq!(parts("▌", cell)[0].right(), parts("▐", cell)[0].left());
        assert_eq!(parts("▀", cell)[0].bottom(), parts("▄", cell)[0].top());
        for text in ["╭", "═", "░", "└\u{301}", "█\u{fe0e}"] {
            assert!(Symbol::parse(text, 1).is_none());
        }
        assert!(Symbol::parse("█", 2).is_none());
    }
}
