//! Cells that show a part of a picture. They scroll, move and disappear with
//! the text. Programs print U+10EEEE for Kitty pictures, which also works inside
//! tmux. SIXEL pictures use cells of our own, so later text replaces them.
use super::super::{F, Glyph};
use alacritty_terminal::vte::ansi::{Color, Rgb};
use std::sync::Arc;

const PLACEHOLDER: char = '\u{10EEEE}';
/// The cell of the first column of a SIXEL picture. Each column has its own
/// character, so all cells of a row share one allocation for the row number.
const SIXEL: u32 = 0x10E000;
const COLUMNS: u32 = 400;
/// More separate pieces than this are not drawn.
const TILES: usize = 1024;

/// Whether a cell belongs to a picture and has no text.
pub(in crate::screen) fn is_picture(c: char) -> bool {
    c == PLACEHOLDER || (SIXEL..SIXEL + COLUMNS).contains(&(c as u32))
}

/// Which cell of which picture this is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Mark {
    pub sixel: bool,
    pub id: u32,
    pub placement: u32,
    pub row: u32,
    pub col: u32,
}

/// Neighboring cells that show neighboring parts of one picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Tile {
    pub mark: Mark,
    pub x: usize,
    pub y: usize,
    pub cols: usize,
    pub rows: usize,
}

fn number(color: Color) -> u32 {
    match color {
        Color::Spec(c) => u32::from_be_bytes([0, c.r, c.g, c.b]),
        Color::Indexed(i) => i.into(),
        Color::Named(name) => Some(name as u32).filter(|n| *n < 256).unwrap_or(0),
    }
}

fn color(number: u32) -> Color {
    let [_, r, g, b] = number.to_be_bytes();
    Color::Spec(Rgb { r, g, b })
}

/// The id of a SIXEL picture in its cells.
pub(super) fn id(key: u64) -> u32 {
    key as u32 & 0xff_ffff
}

/// One row of cells for a SIXEL picture.
pub(super) fn row(key: u64, row: u32, bg: Color) -> Glyph {
    let mut cell = Glyph {
        fg: color(id(key)),
        bg,
        ..Default::default()
    };
    cell.set_underline_color(Some(color(row)));
    cell
}

pub(super) fn column(row: &Glyph, col: u32) -> Glyph {
    Glyph {
        c: char::from_u32(SIXEL + col).unwrap_or(' '),
        fg: row.fg,
        bg: row.bg,
        flags: F::empty(),
        extra: row.extra.as_ref().map(Arc::clone),
    }
}

/// `left` is the cell before this one if it also shows a picture.
pub(super) fn read(cell: &Glyph, left: Option<Mark>) -> Option<Mark> {
    let low = number(cell.fg);
    let under = cell.underline_color().map_or(0, number);
    if cell.c != PLACEHOLDER {
        return is_picture(cell.c).then(|| Mark {
            sixel: true,
            id: low,
            placement: 0,
            row: under,
            col: cell.c as u32 - SIXEL,
        });
    }
    let marks = cell.zerowidth().unwrap_or_default();
    let given = |i: usize| {
        let digit = DIGITS.binary_search(&(*marks.get(i)? as u32));
        digit.ok().map(|n| n as u32)
    };
    let left = left.filter(|l| !l.sixel && id(l.id.into()) == low && l.placement == under);
    // A program may leave out what follows from the cell to the left.
    let (row, col, high) = match (given(0), given(1), given(2), left) {
        (None, _, _, Some(l)) => (l.row, l.col + 1, l.id >> 24),
        (Some(row), None, _, Some(l)) if l.row == row => (row, l.col + 1, l.id >> 24),
        (Some(row), Some(col), None, Some(l)) if l.row == row && l.col + 1 == col => {
            (row, col, l.id >> 24)
        }
        (row, col, high, _) => (
            row.unwrap_or_default(),
            col.unwrap_or_default(),
            high.unwrap_or_default(),
        ),
    };
    Some(Mark {
        sixel: false,
        id: low | (high & 0xff) << 24,
        placement: under,
        row,
        col,
    })
}

#[derive(Default)]
pub(in crate::screen) struct Tiles {
    list: Vec<Tile>,
    left: Option<(Mark, usize, usize)>,
}

impl Tiles {
    /// Visit the picture cells of a screen in reading order.
    pub fn add(&mut self, cell: &Glyph, x: usize, y: usize) {
        let left = self.left.filter(|l| (l.1 + 1, l.2) == (x, y));
        let Some(mark) = read(cell, left.map(|l| l.0)) else {
            return;
        };
        self.left = Some((mark, x, y));
        if left.is_some()
            && let Some(last) = self.list.last_mut()
            && (last.x + last.cols, last.y) == (x, y)
            && mark
                == (Mark {
                    col: last.mark.col + last.cols as u32,
                    ..last.mark
                })
        {
            last.cols += 1;
        } else if self.list.len() < TILES {
            self.list.push(Tile {
                mark,
                x,
                y,
                cols: 1,
                rows: 1,
            });
        }
    }

    /// Join the rows of each picture.
    pub(super) fn join(self) -> Vec<Tile> {
        let mut out: Vec<Tile> = Vec::new();
        for tile in self.list {
            let above = out.iter_mut().rev().find(|t| {
                (t.x, t.cols, t.y + t.rows) == (tile.x, tile.cols, tile.y)
                    && tile.mark
                        == Mark {
                            row: t.mark.row + t.rows as u32,
                            ..t.mark
                        }
            });
            match above {
                Some(above) => above.rows += 1,
                None => out.push(tile),
            }
        }
        out
    }
}

/// The combining marks that count rows and columns, from
/// rowcolumn-diacritics.txt of the Kitty graphics protocol. See NOTICE.md.
#[rustfmt::skip]
pub(super) const DIGITS: [u32; 297] = [
    0x0305, 0x030D, 0x030E, 0x0310, 0x0312, 0x033D, 0x033E, 0x033F, 0x0346, 0x034A, 0x034B, 0x034C,
    0x0350, 0x0351, 0x0352, 0x0357, 0x035B, 0x0363, 0x0364, 0x0365, 0x0366, 0x0367, 0x0368, 0x0369,
    0x036A, 0x036B, 0x036C, 0x036D, 0x036E, 0x036F, 0x0483, 0x0484, 0x0485, 0x0486, 0x0487, 0x0592,
    0x0593, 0x0594, 0x0595, 0x0597, 0x0598, 0x0599, 0x059C, 0x059D, 0x059E, 0x059F, 0x05A0, 0x05A1,
    0x05A8, 0x05A9, 0x05AB, 0x05AC, 0x05AF, 0x05C4, 0x0610, 0x0611, 0x0612, 0x0613, 0x0614, 0x0615,
    0x0616, 0x0617, 0x0657, 0x0658, 0x0659, 0x065A, 0x065B, 0x065D, 0x065E, 0x06D6, 0x06D7, 0x06D8,
    0x06D9, 0x06DA, 0x06DB, 0x06DC, 0x06DF, 0x06E0, 0x06E1, 0x06E2, 0x06E4, 0x06E7, 0x06E8, 0x06EB,
    0x06EC, 0x0730, 0x0732, 0x0733, 0x0735, 0x0736, 0x073A, 0x073D, 0x073F, 0x0740, 0x0741, 0x0743,
    0x0745, 0x0747, 0x0749, 0x074A, 0x07EB, 0x07EC, 0x07ED, 0x07EE, 0x07EF, 0x07F0, 0x07F1, 0x07F3,
    0x0816, 0x0817, 0x0818, 0x0819, 0x081B, 0x081C, 0x081D, 0x081E, 0x081F, 0x0820, 0x0821, 0x0822,
    0x0823, 0x0825, 0x0826, 0x0827, 0x0829, 0x082A, 0x082B, 0x082C, 0x082D, 0x0951, 0x0953, 0x0954,
    0x0F82, 0x0F83, 0x0F86, 0x0F87, 0x135D, 0x135E, 0x135F, 0x17DD, 0x193A, 0x1A17, 0x1A75, 0x1A76,
    0x1A77, 0x1A78, 0x1A79, 0x1A7A, 0x1A7B, 0x1A7C, 0x1B6B, 0x1B6D, 0x1B6E, 0x1B6F, 0x1B70, 0x1B71,
    0x1B72, 0x1B73, 0x1CD0, 0x1CD1, 0x1CD2, 0x1CDA, 0x1CDB, 0x1CE0, 0x1DC0, 0x1DC1, 0x1DC3, 0x1DC4,
    0x1DC5, 0x1DC6, 0x1DC7, 0x1DC8, 0x1DC9, 0x1DCB, 0x1DCC, 0x1DD1, 0x1DD2, 0x1DD3, 0x1DD4, 0x1DD5,
    0x1DD6, 0x1DD7, 0x1DD8, 0x1DD9, 0x1DDA, 0x1DDB, 0x1DDC, 0x1DDD, 0x1DDE, 0x1DDF, 0x1DE0, 0x1DE1,
    0x1DE2, 0x1DE3, 0x1DE4, 0x1DE5, 0x1DE6, 0x1DFE, 0x20D0, 0x20D1, 0x20D4, 0x20D5, 0x20D6, 0x20D7,
    0x20DB, 0x20DC, 0x20E1, 0x20E7, 0x20E9, 0x20F0, 0x2CEF, 0x2CF0, 0x2CF1, 0x2DE0, 0x2DE1, 0x2DE2,
    0x2DE3, 0x2DE4, 0x2DE5, 0x2DE6, 0x2DE7, 0x2DE8, 0x2DE9, 0x2DEA, 0x2DEB, 0x2DEC, 0x2DED, 0x2DEE,
    0x2DEF, 0x2DF0, 0x2DF1, 0x2DF2, 0x2DF3, 0x2DF4, 0x2DF5, 0x2DF6, 0x2DF7, 0x2DF8, 0x2DF9, 0x2DFA,
    0x2DFB, 0x2DFC, 0x2DFD, 0x2DFE, 0x2DFF, 0xA66F, 0xA67C, 0xA67D, 0xA6F0, 0xA6F1, 0xA8E0, 0xA8E1,
    0xA8E2, 0xA8E3, 0xA8E4, 0xA8E5, 0xA8E6, 0xA8E7, 0xA8E8, 0xA8E9, 0xA8EA, 0xA8EB, 0xA8EC, 0xA8ED,
    0xA8EE, 0xA8EF, 0xA8F0, 0xA8F1, 0xAAB0, 0xAAB2, 0xAAB3, 0xAAB7, 0xAAB8, 0xAABE, 0xAABF, 0xAAC1,
    0xFE20, 0xFE21, 0xFE22, 0xFE23, 0xFE24, 0xFE25, 0xFE26, 0x10A0F, 0x10A38, 0x1D185, 0x1D186,
    0x1D187, 0x1D188, 0x1D189, 0x1D1AA, 0x1D1AB, 0x1D1AC, 0x1D1AD, 0x1D242, 0x1D243, 0x1D244,
];
