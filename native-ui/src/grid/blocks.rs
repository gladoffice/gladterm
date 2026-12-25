//! The geometry of lines, blocks, Braille patterns and prompt segments, in
//! whole device pixels of one cell. Windows and saved pictures share it.
//! Neighbors meet at the cell edge without a gap or an overlap.
//! Straight shapes are areas. A test for single points defines all others.

use std::{collections::HashMap, sync::LazyLock};

/// Left, top, right and bottom from the corner of the cell.
pub(super) type Area = [i32; 4];

#[derive(Clone, Copy)]
pub(super) struct Symbol {
    pub ch: char,
    /// Many parts, or soft edges. A window keeps a picture of those.
    pub detailed: bool,
    /// How much of the color to use, out of 255. A picture has the full
    /// strength, because text rendering changes its softer pixels.
    pub opacity: u8,
    shape: Shape,
}

#[derive(Clone, Copy)]
enum Shape {
    /// Equal parts of the cell, one byte per row from the top. Bit 0 is left.
    Grid {
        rows: u64,
        cols: u8,
        count: u8,
    },
    /// Five by five parts. The middle one is as wide as a light line, and its
    /// neighbors hold the rest of a heavy or double line.
    Lines {
        rows: u64,
        double: bool,
    },
    Dashes {
        count: i32,
        vertical: bool,
        heavy: bool,
    },
    /// The strength of the color in the first and second half.
    Shade {
        halves: [u8; 2],
        vertical: bool,
    },
    /// Equal parts, two in a row and one bit each, with a space around them.
    Apart {
        rows: i32,
        bits: u32,
        dots: bool,
    },
    /// A line that gets weaker from its start.
    Fade {
        vertical: bool,
        back: bool,
    },
    /// The start, the middle or the end of a progress bar.
    Bar {
        part: u32,
        full: bool,
    },
    Picture(Picture),
}

/// Shapes with soft edges.
#[derive(Clone, Copy)]
enum Picture {
    /// Lines or polygons between points of the cell, see `point`.
    Path(&'static str, Style),
    /// A circle or ellipse, with its center and radii in halves of the cell.
    /// Without radii it is a circle as wide as the shorter side.
    Round {
        center: [i32; 2],
        radii: [i32; 2],
        filled: bool,
        /// Another one on the opposite side.
        twin: bool,
    },
    /// Straight arms, round corners between two sides, and a filled or empty
    /// circle, as in graphs of Git branches.
    Branch {
        arms: u8,
        corners: u8,
        node: Option<bool>,
    },
    Hatch {
        rising: bool,
    },
}

#[derive(Clone, Copy, PartialEq)]
enum Style {
    Filled,
    /// Filled with half the strength.
    Shaded,
    /// Filled except for a horizontal line in the middle.
    Divided,
    /// The border inside of the polygon.
    Outline,
    Line,
    /// Everything but the lines.
    Negative,
    /// Horizontal and vertical lines, also along the edges of the cell.
    Frame,
}

const LEFT: u32 = 0;
const RIGHT: u32 = 2;
const UP: u32 = 4;
const DOWN: u32 = 6;
const LIGHT: u8 = 1;
const DOUBLE: u8 = 3;

/// The lines of U+2500 to U+257F toward each side, two bits each: none, light,
/// heavy or double. Made from their Unicode names. Zero is another shape.
#[rustfmt::skip]
const ARMS: [u8; 128] = [
    0x05, 0x0a, 0x50, 0xa0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x44, 0x48, 0x84, 0x88,
    0x41, 0x42, 0x81, 0x82, 0x14, 0x18, 0x24, 0x28, 0x11, 0x12, 0x21, 0x22, 0x54, 0x58, 0x64, 0x94,
    0xa4, 0x68, 0x98, 0xa8, 0x51, 0x52, 0x61, 0x91, 0xa1, 0x62, 0x92, 0xa2, 0x45, 0x46, 0x49, 0x4a,
    0x85, 0x86, 0x89, 0x8a, 0x15, 0x16, 0x19, 0x1a, 0x25, 0x26, 0x29, 0x2a, 0x55, 0x56, 0x59, 0x5a,
    0x65, 0x95, 0xa5, 0x66, 0x69, 0x96, 0x99, 0x6a, 0x9a, 0xa6, 0xa9, 0xaa, 0x00, 0x00, 0x00, 0x00,
    0x0f, 0xf0, 0x4c, 0xc4, 0xcc, 0x43, 0xc1, 0xc3, 0x1c, 0x34, 0x3c, 0x13, 0x31, 0x33, 0x5c, 0xf4,
    0xfc, 0x53, 0xf1, 0xf3, 0x4f, 0xc5, 0xcf, 0x1f, 0x35, 0x3f, 0x5f, 0xf5, 0xff, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x01, 0x10, 0x04, 0x40, 0x02, 0x20, 0x08, 0x80, 0x09, 0x90, 0x06, 0x60,
];

/// Octants with a code point elsewhere. The others follow in ascending order.
const OTHER_OCTANTS: [u8; 26] = [
    0x00, 0x01, 0x02, 0x03, 0x05, 0x0a, 0x0f, 0x14, 0x28, 0x3f, 0x40, 0x50, 0x55, 0x5a, 0x5f, 0x80,
    0xa0, 0xa5, 0xaa, 0xaf, 0xc0, 0xf0, 0xf5, 0xfa, 0xfc, 0xff,
];

/// The polygons of U+1FB3C to U+1FB67, made from their Unicode names.
#[rustfmt::skip]
const MOSAICS: [&str; 44] = [
    "nmj", "omj", "nmd", "omd", "nma", "bcomd", "comd", "bcomj", "comj", "bcom", "fomj",
    "lon", "lom", "fon", "fom", "con", "fomab", "foma", "lomab", "loma", "omab", "lomd",
    "jacon", "jaco", "dacon", "daco", "acon", "dab", "dac", "jab", "jac", "mab", "jacf",
    "nmacl", "macl", "nmacf", "macf", "nmac", "bcf", "acf", "bcl", "acl", "bco", "dacl",
];

/// The diagonal lines of U+1FBA0 to U+1FBAE and of U+1FBD0 to U+1FBDF.
#[rustfmt::skip]
const DIAGONALS: [&str; 31] = [
    "bg", "bi", "gn", "in", "bgn", "bin", "gni", "gbi", "bg in", "bi gn", "bing", "bgni", "gbin",
    "ibgn", "bingb",
    "im", "cg", "ai", "go", "an", "bo", "cn", "bm", "ahc", "cho", "mho", "ahm", "anc", "cgo", "mbo",
    "aim",
];

/// The edge blocks of U+1CEA0 to U+1CEAF in four by four parts.
const QUARTERS: [u64; 16] = [
    0xc000, 0xe000, 0x7000, 0x3000, 0x1100, 0x1110, 0x0111, 0x0011, 0x0003, 0x0007, 0x000e, 0x000c,
    0x0088, 0x0888, 0x8880, 0x8800,
];

/// The corners of U+F5D6 to U+F5ED and the arms of the branch symbols, in the
/// order of Ghostty. Corners are ╭, ╮, ╰ and ╯ from the lowest bit.
const BRANCHES: [(u8, u8); 24] = [
    (1, 0),
    (2, 0),
    (4, 0),
    (8, 0),
    (4, VERTICAL),
    (1, VERTICAL),
    (5, 0),
    (8, VERTICAL),
    (2, VERTICAL),
    (10, 0),
    (2, HORIZONTAL),
    (1, HORIZONTAL),
    (3, 0),
    (8, HORIZONTAL),
    (4, HORIZONTAL),
    (12, 0),
    (12, VERTICAL),
    (3, VERTICAL),
    (10, HORIZONTAL),
    (5, HORIZONTAL),
    (9, VERTICAL),
    (6, VERTICAL),
    (9, HORIZONTAL),
    (6, HORIZONTAL),
];

/// The arms of the circles from U+F5EE, each one filled and empty.
const NODES: [u8; 16] = [
    0x00, 0x04, 0x01, 0x05, 0x40, 0x10, 0x50, 0x44, 0x41, 0x14, 0x11, 0x54, 0x51, 0x45, 0x15, 0x55,
];

const HORIZONTAL: u8 = 0x05;
const VERTICAL: u8 = 0x50;

const QUARTER: u8 = 64;
const HALF: u8 = 128;
const FULL: u8 = 255;

/// The measures that are the same in every cell of a terminal. At a fractional
/// scale, neighboring cells differ by a pixel.
#[derive(Clone, Copy)]
pub(super) struct Pen {
    /// The width of a light line.
    stroke: i32,
    /// The size of a cell before rounding.
    pub cell: [f32; 2],
}

impl Pen {
    pub(super) fn new(cell: [f32; 2]) -> Self {
        let stroke = (cell[1] / 20.).round().max(1.) as i32;
        Self { stroke, cell }
    }
}

/// Every symbol, made once.
static SYMBOLS: LazyLock<HashMap<char, Symbol>> = LazyLock::new(|| {
    ('\u{2500}'..='\u{1fbff}')
        .filter(|ch| is_drawing(*ch))
        .filter_map(|ch| Some((ch, Symbol::new(ch)?)))
        .collect()
});

/// Characters that are pictures instead of text. They join their neighbors
/// and backgrounds. The font still draws a few of them.
pub(super) fn is_drawing(ch: char) -> bool {
    matches!(ch, '\u{2500}'..='\u{259f}' | '\u{25e2}'..='\u{25e5}' | '\u{25f8}'..='\u{25fa}'
        | '\u{25ff}' | '\u{2800}'..='\u{28ff}' | '\u{e0a0}'..='\u{e0d7}'
        | '\u{ee00}'..='\u{ee05}' | '\u{f5d0}'..='\u{f60d}'
        | '\u{1cc00}'..='\u{1cebf}' | '\u{1fb00}'..='\u{1fbff}')
}

impl Symbol {
    /// Clusters, variation selectors and wide runs keep the font.
    pub(super) fn parse(text: &str, width: usize) -> Option<Self> {
        let mut chars = text.chars();
        let ch = chars.next().filter(|ch| is_drawing(*ch))?;
        if width != 1 || chars.next().is_some() {
            return None;
        }
        SYMBOLS.get(&ch).copied()
    }

    fn new(ch: char) -> Option<Self> {
        let shape = Shape::parse(ch as u32)?;
        let mut symbol = Self {
            ch,
            detailed: matches!(shape, Shape::Picture(_)),
            opacity: match shape {
                Shape::Picture(Picture::Path(_, Style::Shaded)) => HALF,
                _ => FULL,
            },
            shape,
        };
        // Each part of a fading line needs its exact strength.
        if !matches!(shape, Shape::Picture(_) | Shape::Fade { .. }) {
            let mut parts = 0;
            symbol.areas([16, 32], Pen::new([16., 32.]), |_, _| parts += 1);
            symbol.detailed = parts > 3;
        }
        Some(symbol)
    }

    /// Emit disjoint areas of a cell with the strength of their color.
    pub(super) fn areas(&self, [w, h]: [i32; 2], pen: Pen, mut emit: impl FnMut(Area, u8)) {
        let Pen { stroke, cell } = pen;
        match self.shape {
            Shape::Grid { rows, cols, count } => {
                let cuts = |parts: u8, size| -> [i32; 9] {
                    std::array::from_fn(|i| split(i as i32, parts.into(), size))
                };
                grid(
                    rows,
                    count,
                    &cuts(cols, w),
                    &cuts(count, h),
                    |[l, t, r, b]| {
                        // In a small cell, a part can be narrower than a pixel.
                        let (l, t) = (l.min(w - 1), t.min(h - 1));
                        emit([l, t, r.max(l + 1), b.max(t + 1)], FULL);
                    },
                );
            }
            Shape::Lines { rows, double } => {
                let cuts = |size| {
                    let outer = stroke * if double { 3 } else { 2 };
                    let (first, middle) = ((size - outer) / 2, (size - stroke) / 2);
                    let cuts = [0, first, middle, middle + stroke, first + outer, size];
                    cuts.map(|cut| cut.clamp(0, size))
                };
                grid(rows, 5, &cuts(w), &cuts(h), |area| {
                    if area[0] < area[2] && area[1] < area[3] {
                        emit(area, FULL);
                    }
                });
            }
            Shape::Dashes {
                count,
                vertical,
                heavy,
            } => {
                let (length, across) = if vertical { (h, w) } else { (w, h) };
                let thick = stroke * if heavy { 2 } else { 1 };
                let side = (across - thick) / 2;
                let gap = (cell[usize::from(vertical)] as i32 / count / 3).max(1);
                for i in 0..count {
                    let (from, to) = (split(i, count, length), split(i + 1, count, length) - gap);
                    let to = to.max(from + 1);
                    let area = if vertical {
                        [side, from, side + thick, to]
                    } else {
                        [from, side, to, side + thick]
                    };
                    emit(area, FULL);
                }
            }
            Shape::Shade { halves, vertical } => {
                let [first, second] = halves;
                if first == second {
                    emit([0, 0, w, h], first);
                    return;
                }
                let (x, y) = (split(1, 2, w), split(1, 2, h));
                let (a, b) = if vertical {
                    ([0, 0, w, y], [0, y, w, h])
                } else {
                    ([0, 0, x, h], [x, 0, w, h])
                };
                for (area, strength) in [(a, first), (b, second)] {
                    if strength > 0 {
                        emit(area, strength);
                    }
                }
            }
            Shape::Apart { rows, bits, dots } => {
                let gap = (cell[0] as i32 / 12).max(1);
                // Dots are square, with the same space to their neighbors.
                let side = ((cell[0] / 4.).min(cell[1] / 8.) as i32).max(1);
                let place = |part, parts, size| {
                    let (from, to) = (split(part, parts, size), split(part + 1, parts, size));
                    if dots {
                        let from = from + (size / parts - side) / 2;
                        (from, from + side)
                    } else {
                        (from + gap, (to - gap).max(from + gap + 1))
                    }
                };
                for part in (0..2 * rows).filter(|part| bits >> part & 1 != 0) {
                    let (left, right) = place(part % 2, 2, w);
                    let (top, bottom) = place(part / 2, rows, h);
                    emit([left, top, right, bottom], FULL);
                }
            }
            Shape::Fade { vertical, back } => {
                let (length, side) = if vertical {
                    (h, (w - stroke) / 2)
                } else {
                    (w, (h - stroke) / 2)
                };
                for i in 0..length {
                    let at = if back { length - 1 - i } else { i };
                    let area = if vertical {
                        [side, at, side + stroke, at + 1]
                    } else {
                        [at, side, at + 1, side + stroke]
                    };
                    emit(area, ((length - i) * 255 / length) as u8);
                }
            }
            Shape::Bar { part, full } => {
                let (top, bottom) = (split(1, 6, h), h - split(1, 6, h));
                emit([0, top, w, top + stroke], FULL);
                emit([0, bottom - stroke, w, bottom], FULL);
                let (top, bottom) = (top + stroke, bottom - stroke);
                let (mut left, mut right) = (0, w);
                if part == 0 {
                    emit([0, top, stroke, bottom], FULL);
                    left = 2 * stroke;
                }
                if part == 2 {
                    emit([w - stroke, top, w, bottom], FULL);
                    right = w - 2 * stroke;
                }
                if full {
                    emit([left, top + stroke, right, bottom - stroke], FULL);
                }
            }
            Shape::Picture(picture) => picture.areas([w, h], pen, emit),
        }
    }
}

impl Shape {
    fn parse(cp: u32) -> Option<Self> {
        let even = |cols, count, bits: u64| Self::Grid {
            rows: (0..count).fold(0, |rows, row| {
                rows | (bits >> (row * cols) & ((1u64 << cols) - 1)) << (row * 8)
            }),
            cols,
            count,
        };
        // Eighths of the height and the width, as masks from the top and left.
        let rows = |mask: u8| even(1, 8, mask.into());
        let cols = |mask: u8| even(8, 1, mask.into());
        // The left and right columns with the top and bottom rows.
        let edges = |col: u64, row: u64| Self::Grid {
            rows: (col * 0x0101_0101_0101_0101) | row,
            cols: 8,
            count: 8,
        };
        let shade = |first, second, vertical| Self::Shade {
            halves: [first, second],
            vertical,
        };
        let path = |path, style| Self::Picture(Picture::Path(path, style));
        let round = |center, radii, filled, twin| {
            Self::Picture(Picture::Round {
                center,
                radii,
                filled,
                twin,
            })
        };
        let branch = |corners, arms, node| {
            Self::Picture(Picture::Branch {
                arms,
                corners,
                node,
            })
        };
        let apart = |rows, bits| Self::Apart {
            rows,
            bits,
            dots: false,
        };
        let n = cp & 0xf;
        let piece = [4 - 2 * (n as i32 % 4), 4 - 2 * (n as i32 / 4)];
        Some(match cp {
            0x2504..=0x250b | 0x254c..=0x254f => Self::Dashes {
                count: match n {
                    0x4..=0x7 => 3,
                    0x8..=0xb => 4,
                    _ => 2,
                },
                vertical: n & 2 != 0,
                heavy: n & 1 != 0,
            },
            0x256d..=0x2570 => branch([1, 2, 8, 4][(cp - 0x256d) as usize], 0, None),
            0x2571 | 0xe0bb | 0xe0bd => path("cm", Style::Line),
            0x2572 | 0xe0b9 | 0xe0bf => path("ao", Style::Line),
            0x2573 => path("cm ao", Style::Line),
            0x2500..=0x257f => lines(ARMS[(cp - 0x2500) as usize]),
            0x2580 => rows(0x0f),
            0x2581..=0x2588 => rows(0xff << (0x2588 - cp)),
            0x2589..=0x258f => cols(0xff >> (cp - 0x2588)),
            0x2590 => cols(0xf0),
            0x2591 => shade(QUARTER, QUARTER, false),
            0x2592 => shade(HALF, HALF, false),
            0x2593 => shade(FULL - QUARTER, FULL - QUARTER, false),
            0x2594 => rows(0x01),
            0x2595 => cols(0x80),
            0x2596..=0x259f => even(
                2,
                2,
                [4, 8, 1, 13, 9, 7, 11, 2, 6, 14][(cp - 0x2596) as usize],
            ),
            0x25e2 | 0xe0ba => path("cmo", Style::Filled),
            0x25e3 | 0xe0b8 => path("amo", Style::Filled),
            0x25e4 | 0xe0bc => path("acm", Style::Filled),
            0x25e5 | 0xe0be => path("aco", Style::Filled),
            0x25f8 => path("acm", Style::Outline),
            0x25f9 => path("aco", Style::Outline),
            0x25fa => path("amo", Style::Outline),
            0x25ff => path("cmo", Style::Outline),
            0x2800..=0x28ff => Self::Apart {
                rows: 4,
                // Dots 1 to 3 and 4 to 6 are columns. Dots 7 and 8 are below.
                bits: (0..)
                    .zip([0, 2, 4, 1, 3, 5, 6, 7])
                    .map(|(dot, part)| (cp >> dot & 1) << part)
                    .sum(),
                dots: true,
            },
            0xe0b0 => path("aim", Style::Filled),
            0xe0b1 => path("aim", Style::Line),
            0xe0b2 => path("cgo", Style::Filled),
            0xe0b3 => path("cgo", Style::Line),
            0xe0b4 => round([0, 1], [2, 1], true, false),
            0xe0b5 | 0x1ce0c => round([0, 1], [2, 1], false, false),
            0xe0b6 => round([2, 1], [2, 1], true, false),
            0xe0b7 | 0x1ce0b => round([2, 1], [2, 1], false, false),
            0xe0d2 => path("achom", Style::Divided),
            0xe0d4 => path("acomh", Style::Divided),
            0xee00..=0xee05 => Self::Bar {
                part: n % 3,
                full: n >= 3,
            },
            0xf5d0 => lines(HORIZONTAL),
            0xf5d1 => lines(VERTICAL),
            0xf5d2..=0xf5d5 => Self::Fade {
                vertical: n >= 4,
                back: n & 1 != 0,
            },
            0xf5d6..=0xf5ed => {
                let (corners, arms) = BRANCHES[(cp - 0xf5d6) as usize];
                branch(corners, arms, None)
            }
            0xf5ee..=0xf60d => branch(0, NODES[(cp - 0xf5ee) as usize / 2], Some(n & 1 == 0)),
            0x1cc1b => path("gic", Style::Frame),
            0x1cc1c => path("gio", Style::Frame),
            0x1cc1d => path("cag", Style::Frame),
            0x1cc1e => path("omg", Style::Frame),
            0x1cc21..=0x1cc2f => apart(2, n),
            // Four by four cells with a circle, and two by two inside of it.
            0x1cc35 | 0x1cc36 | 0x1cc39 | 0x1cc3a => round(piece, [2, 2], false, false),
            0x1cc30..=0x1cc3f => round(piece, [4, 4], false, false),
            0x1cd00..=0x1cde5 => {
                let mut octant = (cp - 0x1cd00) as u8;
                for other in OTHER_OCTANTS {
                    octant += u8::from(octant >= other);
                }
                even(2, 4, octant.into())
            }
            0x1ce00 => round([0, 1], [0, 0], false, true),
            0x1ce01 => round([1, 0], [0, 0], false, true),
            0x1ce16 => path("bn bc", Style::Frame),
            0x1ce17 => path("bn no", Style::Frame),
            0x1ce18 => path("bn ba", Style::Frame),
            0x1ce19 => path("bn nm", Style::Frame),
            0x1ce51..=0x1ce8f => apart(3, cp - 0x1ce50),
            0x1ce90..=0x1ce9f => even(4, 4, 1 << n),
            0x1cea0..=0x1ceaf => even(4, 4, QUARTERS[n as usize]),
            0x1fb00..=0x1fb3b => {
                // The left and right halves have code points elsewhere.
                let mut sextant = u64::from(cp - 0x1fb00) + 1;
                for half in [0b010101, 0b101010] {
                    sextant += u64::from(sextant >= half);
                }
                even(2, 3, sextant)
            }
            0x1fb3c..=0x1fb67 => path(MOSAICS[(cp - 0x1fb3c) as usize], Style::Filled),
            0x1fb68 => path("acomh", Style::Filled),
            0x1fb69 => path("ahcom", Style::Filled),
            0x1fb6a => path("achom", Style::Filled),
            0x1fb6b => path("acohm", Style::Filled),
            0x1fb6c => path("ahm", Style::Filled),
            0x1fb6d => path("ach", Style::Filled),
            0x1fb6e => path("cho", Style::Filled),
            0x1fb6f => path("mho", Style::Filled),
            0x1fb70..=0x1fb75 => cols(2 << (cp - 0x1fb70)),
            0x1fb76..=0x1fb7b => rows(2 << (cp - 0x1fb76)),
            0x1fb7c => edges(0x01, 0xff << 56),
            0x1fb7d => edges(0x01, 0xff),
            0x1fb7e => edges(0x80, 0xff),
            0x1fb7f => edges(0x80, 0xff << 56),
            0x1fb80 => rows(0b1000_0001),
            0x1fb81 => rows(0b1001_0101),
            0x1fb82..=0x1fb86 => rows(0xff >> [6, 5, 3, 2, 1][(cp - 0x1fb82) as usize]),
            0x1fb87..=0x1fb8b => cols(0xff << [6, 5, 3, 2, 1][(cp - 0x1fb87) as usize]),
            0x1fb8c => shade(HALF, 0, false),
            0x1fb8d => shade(0, HALF, false),
            0x1fb8e => shade(HALF, 0, true),
            0x1fb8f => shade(0, HALF, true),
            0x1fb90 => shade(HALF, HALF, false),
            0x1fb91 => shade(FULL, HALF, true),
            0x1fb92 => shade(HALF, FULL, true),
            0x1fb94 => shade(HALF, FULL, false),
            0x1fb95 => even(4, 8, 0xa5a5_a5a5),
            0x1fb96 => even(4, 8, 0x5a5a_5a5a),
            0x1fb97 => even(1, 4, 0b1010),
            0x1fb98 | 0x1fb99 => Self::Picture(Picture::Hatch { rising: n == 9 }),
            0x1fb9a => path("ach mho", Style::Filled),
            0x1fb9b => path("ahm cho", Style::Filled),
            0x1fb9c => path("acm", Style::Shaded),
            0x1fb9d => path("aco", Style::Shaded),
            0x1fb9e => path("cmo", Style::Shaded),
            0x1fb9f => path("amo", Style::Shaded),
            0x1fba0..=0x1fbae => path(DIAGONALS[n as usize], Style::Line),
            0x1fbaf => lines(HORIZONTAL | (2 * VERTICAL)),
            0x1fbbd => path("cm ao", Style::Negative),
            0x1fbbe => path("in", Style::Negative),
            0x1fbbf => path("bingb", Style::Negative),
            0x1fbce => even(3, 1, 0b011),
            0x1fbcf => even(3, 1, 0b001),
            0x1fbd0..=0x1fbdf => path(DIAGONALS[15 + n as usize], Style::Line),
            0x1fbe4 => even(4, 2, 0x06),
            0x1fbe5 => even(4, 2, 0x60),
            0x1fbe6 => even(2, 4, 0x14),
            0x1fbe7 => even(2, 4, 0x28),
            // At the top, right, bottom and left, then in the corners.
            0x1fbe0..=0x1fbeb => {
                let center = [[1, 0], [2, 1], [1, 2], [0, 1]][n as usize % 4];
                round(center, [0, 0], n >= 8, false)
            }
            0x1fbec..=0x1fbef => {
                let center = [[2, 0], [0, 2], [2, 2], [0, 0]][n as usize - 12];
                round(center, [0, 0], true, false)
            }
            _ => return None,
        })
    }
}

/// The parts of a line character. Each arm reaches over the lines that cross
/// it. Double arms are as wide as both strokes, with their inside left out.
fn lines(arms: u8) -> Shape {
    let arm = |side: u32| arms >> side & 3;
    let wide = |side| i32::from(arm(side) > LIGHT);
    // Each arm, the opposite one and the two across, and the direction.
    let sides = [
        (LEFT, RIGHT, [UP, DOWN], -1),
        (RIGHT, LEFT, [UP, DOWN], 1),
        (UP, DOWN, [LEFT, RIGHT], -1),
        (DOWN, UP, [LEFT, RIGHT], 1),
    ];
    let mut rows = 0;
    for y in -2..=2 {
        for x in -2..=2 {
            let (mut ink, mut inside) = (false, false);
            for (side, opposite, [a, b], direction) in sides {
                if arm(side) == 0 {
                    continue;
                }
                let (along, across): (i32, i32) = if side < UP { (x, y) } else { (y, x) };
                let along = along * direction;
                ink |= across.abs() <= wide(side) && along >= -wide(a).max(wide(b));
                // A single line across closes the end, or goes all the way through.
                let closed =
                    arm(a).max(arm(b)) == LIGHT && (arm(opposite) == 0 || arm(a) == arm(b));
                inside |= arm(side) == DOUBLE && across == 0 && along >= i32::from(closed);
            }
            rows |= u64::from(ink && !inside) << ((y + 2) * 8 + x + 2);
        }
    }
    let double = [LEFT, RIGHT, UP, DOWN].iter().any(|s| arm(*s) == DOUBLE);
    Shape::Lines { rows, double }
}

/// The end of the first `part` of `parts`, the same for one half and four eighths.
fn split(part: i32, parts: i32, size: i32) -> i32 {
    (2 * size * part + parts) / (2 * parts)
}

/// Emit the marked parts of a grid, equal rows and neighbors as one.
fn grid(rows: u64, count: u8, xs: &[i32], ys: &[i32], mut emit: impl FnMut(Area)) {
    let row = |y: usize| (rows >> (y * 8)) as u8;
    let count = usize::from(count);
    let mut top = 0;
    while top < count {
        let mut bits = row(top);
        let mut bottom = top + 1;
        while bottom < count && row(bottom) == bits {
            bottom += 1;
        }
        while bits != 0 {
            let left = bits.trailing_zeros();
            let right = left + (bits >> left).trailing_ones();
            emit([xs[left as usize], ys[top], xs[right as usize], ys[bottom]]);
            bits = (u32::from(bits) >> right << right) as u8;
        }
        top = bottom;
    }
}

/// The middle of a light line.
fn middle(size: f32, stroke: f32) -> f32 {
    ((size - stroke) / 2.).floor() + stroke / 2.
}

/// The points of a cell, by letter. The rows are the top, one third, the
/// middle, two thirds and the bottom.
///
/// a b c
/// d e f
/// g h i
/// j k l
/// m n o
fn point(letter: u8, [w, h]: [f32; 2], stroke: f32, style: Style) -> [f32; 2] {
    let (row, col) = ((letter - b'a') / 3, (letter - b'a') % 3);
    let part = |part, parts, size: f32| split(part, parts, size as i32) as f32;
    // Lines meet other lines. Areas meet blocks at the edges.
    let edged = matches!(style, Style::Line | Style::Negative | Style::Frame);
    let inset = if style == Style::Frame {
        stroke / 2.
    } else {
        0.
    };
    let x = match col {
        0 => inset,
        1 if edged => middle(w, stroke),
        1 if row == 2 => w / 2.,
        1 => part(1, 2, w),
        _ => w - inset,
    };
    let y = match row {
        0 => inset,
        1 => part(1, 3, h),
        2 if edged => middle(h, stroke),
        2 => h / 2.,
        3 => part(2, 3, h),
        _ => h - inset,
    };
    [x, y]
}

impl Picture {
    fn areas(self, [w, h]: [i32; 2], pen: Pen, mut emit: impl FnMut(Area, u8)) {
        const SAMPLES: i32 = 8;
        let covers = self.covers([w as f32, h as f32], pen);
        let at = |pixel: i32, sample| pixel as f32 + (sample as f32 + 0.5) / SAMPLES as f32;
        for y in 0..h {
            let strength = |x: i32| {
                let covers = |i| covers([at(x, i % SAMPLES), at(y, i / SAMPLES)]);
                // Most pixels are the same in their corners and their middle.
                let (last, middle) = (SAMPLES - 1, SAMPLES / 2 * (SAMPLES + 1));
                let some = [last, last * SAMPLES, SAMPLES * SAMPLES - 1, middle];
                let first = covers(0);
                if some.into_iter().all(|i| covers(i) == first) {
                    return if first { FULL } else { 0 };
                }
                let covered = (0..SAMPLES * SAMPLES).filter(|i| covers(*i)).count();
                (covered * usize::from(FULL) / (SAMPLES * SAMPLES) as usize) as u8
            };
            let (mut from, mut last) = (0, strength(0));
            for x in 1..=w {
                let next = if x < w { strength(x) } else { 0 };
                if x == w || next != last {
                    if last > 0 {
                        emit([from, y, x, y + 1], last);
                    }
                    (from, last) = (x, next);
                }
            }
        }
    }

    /// Whether a point of the cell belongs to the picture.
    fn covers(self, size: [f32; 2], pen: Pen) -> Box<dyn Fn([f32; 2]) -> bool> {
        let stroke = pen.stroke as f32;
        let [w, h] = size;
        let center = [middle(w, stroke), middle(h, stroke)];
        match self {
            Self::Path(path, style) => {
                let closed = !matches!(style, Style::Line | Style::Negative | Style::Frame);
                let mut edges = vec![];
                for path in path.split(' ') {
                    let points: Vec<_> = path
                        .bytes()
                        .map(|letter| point(letter, size, stroke, style))
                        .collect();
                    edges.extend(points.windows(2).map(|pair| [pair[0], pair[1]]));
                    if closed {
                        edges.push([points[points.len() - 1], points[0]]);
                    }
                }
                Box::new(move |at| {
                    let near =
                        |distance| edges.iter().any(|edge| reach(at, *edge, style) <= distance);
                    let inside =
                        || edges.iter().filter(|edge| crosses(at, **edge)).count() % 2 == 1;
                    match style {
                        Style::Filled | Style::Shaded => inside(),
                        Style::Divided => (at[1] - center[1]).abs() > stroke / 2. && inside(),
                        Style::Outline => inside() && near(stroke),
                        Style::Line | Style::Frame => near(stroke / 2.),
                        Style::Negative => !near(stroke / 2.),
                    }
                })
            }
            Self::Round {
                center: [x, y],
                radii,
                filled,
                twin,
            } => {
                let half = [w / 2., h / 2.];
                let [rx, ry] = if radii == [0, 0] {
                    [pen.cell[0].min(pen.cell[1]) / 2.; 2]
                } else {
                    [radii[0] as f32 * half[0], radii[1] as f32 * half[1]]
                };
                let (x, y) = (x as f32 * half[0], y as f32 * half[1]);
                let ring = move |dx: f32, dy: f32| {
                    let (dx, dy) = (dx / rx, dy / ry);
                    let part = dx.hypot(dy);
                    // The distance from the outline, exact for a circle.
                    let inside = (1. - part) * part / (dx / rx).hypot(dy / ry);
                    part <= 1. && (filled || inside <= stroke)
                };
                Box::new(move |[px, py]| {
                    ring(px - x, py - y) || twin && ring(px - (w - x), py - (h - y))
                })
            }
            Self::Branch {
                arms,
                corners,
                node,
            } => {
                let [cx, cy] = center;
                let radius = cx.min(cy).min(w - cx).min(h - cy);
                Box::new(move |[x, y]| {
                    let (dx, dy) = (x - cx, y - cy);
                    let distance = dx.hypot(dy);
                    if let Some(filled) = node
                        && distance <= radius
                    {
                        return filled || distance >= radius - stroke;
                    }
                    let half = stroke / 2.;
                    let arm = |side: u32, along: f32, across: f32| {
                        arms >> side & 3 != 0 && along >= -half && across.abs() <= half
                    };
                    let corner = |bit: u8, right: f32, down: f32| {
                        let room_x = if right > 0. { w - cx } else { cx };
                        let room_y = if down > 0. { h - cy } else { cy };
                        // The last pixel is straight, so that it matches the neighbor.
                        let radius = (room_x.min(room_y) - 1.).max(0.);
                        let left = (radius - dx * right).max(0.);
                        let up = (radius - dy * down).max(0.);
                        corners >> bit & 1 != 0 && (left.hypot(up) - radius).abs() <= half
                    };
                    arm(LEFT, -dx, dy)
                        || arm(RIGHT, dx, dy)
                        || arm(UP, -dy, dx)
                        || arm(DOWN, dy, dx)
                        || corner(0, 1., 1.)
                        || corner(1, -1., 1.)
                        || corner(2, 1., -1.)
                        || corner(3, -1., -1.)
                })
            }
            Self::Hatch { rising } => {
                // Whole numbers of lines continue in every neighbor.
                let count = (pen.cell[0] / stroke / 3.).floor().max(1.);
                let width = w * h / w.hypot(h) / count;
                Box::new(move |[x, y]| {
                    let across = if rising { x / w + y / h } else { x / w - y / h } * count;
                    (across - across.round()).abs() * width <= stroke / 2.
                })
            }
        }
    }
}

/// The distance from a line between two points. A frame has square ends.
fn reach([x, y]: [f32; 2], [a, b]: [[f32; 2]; 2], style: Style) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let along = ((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy);
    let along = along.clamp(0., 1.);
    let (x, y) = (x - a[0] - along * dx, y - a[1] - along * dy);
    if style == Style::Frame {
        x.abs().max(y.abs())
    } else {
        x.hypot(y)
    }
}

/// Whether a line to the left of the point crosses this edge.
fn crosses([x, y]: [f32; 2], [a, b]: [[f32; 2]; 2]) -> bool {
    (a[1] > y) != (b[1] > y) && x > a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: [([i32; 2], i32); 7] = [
        ([6, 13], 1),
        ([8, 18], 1),
        ([9, 19], 1),
        ([13, 27], 1),
        ([14, 28], 1),
        ([17, 35], 2),
        ([38, 80], 4),
    ];

    fn parse(ch: char) -> Symbol {
        Symbol::parse(ch.encode_utf8(&mut [0; 4]), 1).unwrap()
    }

    /// The strength of every pixel, drawn at most once.
    fn pixels(ch: char, size: [i32; 2], stroke: i32) -> Vec<Vec<u8>> {
        let cell = size.map(|side| side as f32);
        pixels_with(ch, size, Pen { stroke, cell })
    }

    fn pixels_with(ch: char, size: [i32; 2], pen: Pen) -> Vec<Vec<u8>> {
        let [w, h] = size;
        let symbol = parse(ch);
        let mut out = vec![vec![0; w as usize]; h as usize];
        symbol.areas(size, pen, |[l, t, r, b], strength| {
            assert!(0 <= l && l < r && r <= w && 0 <= t && t < b && b <= h && strength > 0);
            for row in &mut out[t as usize..b as usize] {
                for pixel in &mut row[l as usize..r as usize] {
                    assert_eq!(*pixel, 0, "{ch} draws a pixel twice");
                    *pixel = (u16::from(strength) * u16::from(symbol.opacity) / 255) as u8;
                }
            }
        });
        out
    }

    fn edges(ch: char, size: [i32; 2], stroke: i32) -> [Vec<u8>; 4] {
        let rows = pixels(ch, size, stroke);
        [
            rows.iter().map(|row| row[0]).collect(),
            rows.iter().map(|row| row[row.len() - 1]).collect(),
            rows[0].clone(),
            rows[rows.len() - 1].clone(),
        ]
    }

    /// The parts of a cell with these columns and rows that are drawn.
    fn parts(ch: char, cols: usize, rows: usize) -> String {
        let pixels = pixels(ch, [8 * cols as i32, 8 * rows as i32], 1);
        let part = |i: usize| pixels[i / cols * 8 + 4][i % cols * 8 + 4] > 0;
        (0..cols * rows)
            .filter(|i| part(*i))
            .map(|i| (i + 1).to_string())
            .collect()
    }

    #[test]
    fn every_line_meets_its_neighbors() {
        for (size, stroke) in SIZES {
            for ch in '\u{2500}'..='\u{257f}' {
                let edges = edges(ch, size, stroke);
                let cp = ch as usize;
                let arms = match ch {
                    '╭' => 0x44,
                    '╮' => 0x41,
                    '╯' => 0x11,
                    '╰' => 0x14,
                    '╱'..='╳' => {
                        assert!(pixels(ch, size, stroke).iter().flatten().any(|p| *p > 0));
                        continue;
                    }
                    _ => ARMS[cp - 0x2500],
                };
                if arms == 0 {
                    // Dashes start at an edge and end with a gap.
                    assert!(edges[0].contains(&FULL) || edges[2].contains(&FULL), "{ch}");
                    continue;
                }
                for (side, edge) in edges.iter().enumerate() {
                    let full = edge.len() as i32;
                    let middle = (full - stroke) / 2;
                    let double = (full - 3 * stroke) / 2;
                    let want = |at: i32| match arms >> (2 * side) & 3 {
                        0 => false,
                        1 => (middle..middle + stroke).contains(&at),
                        2 => ((full - 2 * stroke) / 2..(full + 2 * stroke) / 2).contains(&at),
                        _ => {
                            (double..double + 3 * stroke).contains(&at)
                                && !(double + stroke..double + 2 * stroke).contains(&at)
                        }
                    };
                    for (at, pixel) in (0..).zip(edge) {
                        let want = if want(at) { FULL } else { 0 };
                        assert_eq!(*pixel, want, "{ch} {size:?} side {side} at {at}");
                    }
                }
            }
        }
    }

    #[test]
    fn lines_match_their_unicode_names() {
        let arms = |ch: char| {
            let arms = ARMS[ch as usize - 0x2500];
            [LEFT, RIGHT, UP, DOWN].map(|side| arms >> side & 3)
        };
        // DOWN LIGHT AND RIGHT HEAVY, RIGHT LIGHT AND LEFT VERTICAL HEAVY,
        // DOWN SINGLE AND LEFT DOUBLE, VERTICAL DOUBLE AND HORIZONTAL SINGLE,
        // HEAVY UP, LIGHT LEFT AND HEAVY RIGHT.
        assert_eq!(arms('┍'), [0, 2, 0, 1]);
        assert_eq!(arms('╉'), [2, 1, 2, 2]);
        assert_eq!(arms('╕'), [3, 0, 0, 1]);
        assert_eq!(arms('╫'), [1, 1, 3, 3]);
        assert_eq!(arms('╹'), [0, 0, 2, 0]);
        assert_eq!(arms('╼'), [1, 2, 0, 0]);
    }

    #[test]
    fn double_lines_turn_and_cross_without_closing() {
        let draw = |ch| {
            let Shape::Lines { rows, .. } = parse(ch).shape else {
                panic!()
            };
            [0, 8, 16, 24, 32].map(|row| (rows >> row) as u8)
        };
        // Bit 0 is left.
        assert_eq!(draw('╔'), [0, 0b11110, 0b00010, 0b11010, 0b01010]);
        assert_eq!(draw('╬'), [0b01010, 0b11011, 0, 0b11011, 0b01010]);
        assert_eq!(draw('╪'), [0b00100, 0b11111, 0b00100, 0b11111, 0b00100]);
        assert_eq!(draw('╫'), [0b01010, 0b01010, 0b11111, 0b01010, 0b01010]);
        assert_eq!(draw('╟'), [0b01010, 0b01010, 0b11010, 0b01010, 0b01010]);
        assert_eq!(draw('╤'), [0, 0b11111, 0, 0b11111, 0b00100]);
        assert_eq!(draw('╒'), [0, 0b11100, 0b00100, 0b11100, 0b00100]);
        assert_eq!(draw('╨'), [0b01010, 0b01010, 0b11111, 0, 0]);
    }

    #[test]
    fn blocks_fill_their_part_of_the_cell() {
        for (size, stroke) in SIZES {
            let all = |ch, strength| {
                let pixels = pixels(ch, size, stroke);
                assert!(pixels.iter().flatten().all(|p| *p == strength), "{ch}");
            };
            all('█', 255);
            all('░', 64);
            all('▒', 128);
            all('▓', 191);
            // Each pair fills the cell once.
            for (a, b) in ["▀▄", "▌▐", "▘▟", "▝▙", "▖▜", "▗▛", "▚▞", "▂🮅", "🬀🬻", "🮌🮍"]
                .iter()
                .map(|pair| (pair.chars().next().unwrap(), pair.chars().nth(1).unwrap()))
            {
                let (a, b) = (pixels(a, size, stroke), pixels(b, size, stroke));
                for (a, b) in a.iter().flatten().zip(b.iter().flatten()) {
                    assert!((*a == 0) != (*b == 0));
                }
            }
        }
        // The digits in the Unicode names.
        assert_eq!(parts('\u{1fb00}', 2, 3), "1");
        assert_eq!(parts('\u{1fb14}', 2, 3), "235");
        assert_eq!(parts('\u{1fb2c}', 2, 3), "12346");
        assert_eq!(parts('\u{1fb3b}', 2, 3), "23456");
        assert_eq!(parts('\u{1cd00}', 2, 4), "3");
        assert_eq!(parts('\u{1cd0d}', 2, 4), "135");
        assert_eq!(parts('\u{1cde5}', 2, 4), "2345678");
        assert_eq!(parts('\u{1fb81}', 1, 8), "1358");
        assert_eq!(parts('\u{1fb75}', 8, 1), "7");
        assert_eq!(parts('\u{1fb89}', 8, 1), "45678");
    }

    #[test]
    fn braille_dots_are_even() {
        for (size, stroke) in SIZES {
            let count = |ch| {
                pixels(ch, size, stroke)
                    .iter()
                    .flatten()
                    .filter(|p| **p > 0)
                    .count()
            };
            assert_eq!(count('⠀'), 0);
            for bit in 0..8 {
                let ch = char::from_u32(0x2800 + (1 << bit)).unwrap();
                assert_eq!(8 * count(ch), count('⣿'));
            }
        }
        // Dots 1, 6 and 7, and the same distance to the next cell.
        let rows = pixels('⡡', [8, 16], 1);
        let lit = |x: usize, y: usize| rows[y][x] > 0;
        assert!(lit(1, 1) && lit(5, 9) && lit(1, 13) && !lit(5, 1) && !lit(1, 9));
    }

    #[test]
    fn cells_of_one_terminal_look_the_same() {
        // Font sizes of 10 to 32 at common scales, with cells as in a window.
        for scale in [1., 1.25, 1.5, 1.75, 2.] {
            for font in 10..=32 {
                let font = font as f32;
                let cell = [(font * 0.6).round() * scale, (font * 1.25).ceil() * scale];
                let pen = Pen::new(cell);
                let [w, h] = cell.map(|side| [side.floor() as i32, side.ceil() as i32]);
                let lit = |ch, size| {
                    let pixels = pixels_with(ch, size, pen).concat();
                    pixels.iter().filter(|p| **p > 0).count()
                };
                // The ink of a hatch for its diagonal, which grows with each line.
                let ink = |ch, [w, h]: [i32; 2]| {
                    let pixels = pixels_with(ch, [w, h], pen).concat();
                    let ink: f32 = pixels.into_iter().map(f32::from).sum();
                    ink / (w as f32).hypot(h as f32)
                };
                for size in [[w[0], h[1]], [w[1], h[0]], [w[1], h[1]]] {
                    let first = [w[0], h[0]];
                    assert_eq!(lit('⣿', first), lit('⣿', size), "{font} {scale}");
                    for ch in ['\u{1fb98}', '\u{1fb99}'] {
                        let part = ink(ch, first) / ink(ch, size);
                        assert!((0.9..1.1).contains(&part), "{ch} {font} {scale}: {part}");
                    }
                }
            }
        }
    }

    #[test]
    fn every_symbol_shows_in_the_smallest_cells() {
        for size in [[6, 13], [7, 15], [8, 18]] {
            for ch in SYMBOLS.keys().filter(|ch| **ch != '⠀') {
                assert!(
                    pixels(*ch, size, 1).concat().iter().any(|p| *p > 0),
                    "{ch:?}"
                );
            }
        }
        assert_eq!(parse('\u{1fb9c}').opacity, HALF);
        assert!(!is_drawing('\u{ee06}'));
    }

    #[test]
    fn prompt_segments_cover_the_side_they_start_from() {
        for (size, stroke) in SIZES {
            for (ch, side) in [
                ('\u{e0b0}', 0),
                ('\u{e0b2}', 1),
                ('\u{e0b4}', 0),
                ('\u{e0b6}', 1),
            ] {
                let edge = &edges(ch, size, stroke)[side];
                assert!(
                    edge[2..edge.len() - 2].iter().all(|p| *p > 200),
                    "{ch} {size:?} {edge:?}"
                );
            }
            let [left, right, top, bottom] = edges('\u{e0b8}', size, stroke);
            assert!(left[left.len() - 1] == 255 && bottom[0] == 255);
            assert!(right[0] == 0 && top[top.len() - 1] == 0);
        }
    }

    #[test]
    fn mosaics_and_triangles_fill_the_cell_together() {
        let half = |ch| {
            let pixels = pixels(ch, [14, 28], 1);
            pixels
                .concat()
                .into_iter()
                .map(i32::from)
                .collect::<Vec<_>>()
        };
        let mosaics = ('\u{1fb3c}'..='\u{1fb51}').zip('\u{1fb52}'..='\u{1fb67}');
        for (a, b) in mosaics.chain([
            ('◢', '◤'),
            ('◣', '◥'),
            ('\u{1fb68}', '\u{1fb6c}'),
            ('\u{1fb69}', '\u{1fb6d}'),
            ('\u{1fb6a}', '\u{1fb6e}'),
            ('\u{1fb6b}', '\u{1fb6f}'),
            ('\u{1fb9a}', '\u{1fb9b}'),
            ('\u{1fb95}', '\u{1fb96}'),
            ('\u{1fbbd}', '╳'),
            ('\u{1fbbe}', '\u{1fba3}'),
            ('\u{1fbbf}', '\u{1fbae}'),
        ]) {
            for (a, b) in half(a).into_iter().zip(half(b)) {
                assert!((250..=255).contains(&(a + b)), "{a} {b}");
            }
        }
    }

    #[test]
    fn pictures_reach_their_neighbors() {
        let touches = |ch, side: usize| edges(ch, [14, 28], 1)[side].iter().any(|p| *p > 0);
        // Circles with arms, in the order left, right, up and down.
        for (ch, arms) in [
            ('\u{f5f4}', [true, true, false, false]),
            ('\u{f5fb}', [false, false, true, true]),
            ('\u{f600}', [false, true, true, false]),
            ('\u{f5da}', [false, true, true, true]),
            ('\u{f5e5}', [true, true, true, false]),
            ('\u{1cc1b}', [true, true, false, false]),
        ] {
            for (side, arm) in arms.into_iter().enumerate().take(2) {
                // The circle itself touches both sides, so ask for a full pixel.
                let full = edges(ch, [14, 28], 2)[side].contains(&FULL);
                assert!(!arm || full, "{ch:?} {side}");
            }
            assert_eq!(
                [touches(ch, 2), touches(ch, 3)],
                [arms[2] || ch == '\u{1cc1b}', arms[3]]
            );
        }
        // A circle of two halves.
        for pair in [
            "\u{1fbe1}\u{1fbe3}",
            "\u{1fbe9}\u{1fbeb}",
            "\u{1ce0b}\u{1ce0c}",
        ] {
            let mut halves = pair.chars();
            let mut edge = |side: usize| edges(halves.next().unwrap(), [14, 28], 2)[side].clone();
            assert_eq!(edge(1), edge(0));
        }
        // The outline runs on at the same height, within one pixel.
        let height = |ch, side: usize| {
            let edge = &edges(ch, [14, 28], 2)[side];
            edge.iter().position(|p| *p == FULL).unwrap()
        };
        assert!(height('\u{1cc30}', 1).abs_diff(height('\u{1cc31}', 0)) <= 1);
    }

    #[test]
    fn only_a_few_drawings_keep_the_font() {
        let drawn = |cp: &u32| {
            let text = char::from_u32(*cp).unwrap().to_string();
            Symbol::parse(&text, 1).is_some()
        };
        for range in [
            0x2500..=0x259f,
            0x25e2..=0x25e5,
            0x25f8..=0x25fa,
            0x25ff..=0x25ff,
            0x2800..=0x28ff,
            0xe0b0..=0xe0bf,
            0xee00..=0xee05,
            0xf5d0..=0xf60d,
            0x1cc1b..=0x1cc1e,
            0x1cc21..=0x1cc3f,
            0x1cd00..=0x1cde5,
            0x1ce16..=0x1ce19,
            0x1ce51..=0x1ceaf,
            0x1fb00..=0x1fb92,
            0x1fb94..=0x1fbaf,
            0x1fbbd..=0x1fbbf,
            0x1fbce..=0x1fbef,
        ] {
            assert_eq!(range.clone().find(|cp| !drawn(cp)), None);
        }
        assert_eq!(
            (0..=0x2ffff)
                .filter(|cp| char::from_u32(*cp).is_some())
                .filter(drawn)
                .count(),
            1090
        );
    }

    #[test]
    fn other_text_keeps_the_font() {
        for text in [
            "",
            "a",
            "中",
            "●",
            "└\u{301}",
            "█\u{fe0e}",
            "──",
            "\u{e0a0}",
            "🮓",
        ] {
            assert!(Symbol::parse(text, 1).is_none(), "{text}");
        }
        assert!(Symbol::parse("█", 2).is_none());
        // Common borders and blocks need no picture.
        for ch in "─│┌┼━┃═║░▒▓█▀▌▚┄".chars() {
            assert!(!parse(ch).detailed, "{ch}");
        }
        for ch in "╭╬╱⣿\u{e0b0}".chars() {
            assert!(parse(ch).detailed, "{ch}");
        }
    }
}
