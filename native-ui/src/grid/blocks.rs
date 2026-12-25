//! The geometry of lines, blocks, Braille patterns and prompt segments, in
//! whole device pixels of one cell. Windows and saved pictures share it.
//! Neighbors meet at the cell edge without a gap or an overlap.

/// Left, top, right and bottom from the corner of the cell.
pub(super) type Area = [i32; 4];

#[derive(Clone, Copy)]
pub(super) struct Symbol {
    pub ch: char,
    /// Many parts, or soft edges. A window keeps a picture of those.
    pub detailed: bool,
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
    Braille(u32),
    Curve(Curve),
}

/// Shapes with soft edges, defined by the distance from their outline.
#[derive(Clone, Copy)]
enum Curve {
    Corner {
        right: bool,
        down: bool,
    },
    Diagonal {
        rising: bool,
        falling: bool,
    },
    /// The filled half below or above a diagonal.
    Half {
        rising: bool,
        below: bool,
    },
    Triangle {
        left: bool,
        outline: bool,
    },
    Round {
        left: bool,
        outline: bool,
    },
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

const QUARTER: u8 = 64;
const HALF: u8 = 128;
const FULL: u8 = 255;

/// The width of a light line in a cell of this height.
pub(super) fn stroke(height: f32) -> i32 {
    (height / 20.).round().max(1.) as i32
}

impl Symbol {
    /// Clusters, variation selectors and wide runs keep the font.
    pub(super) fn parse(text: &str, width: usize) -> Option<Self> {
        let mut chars = text.chars();
        let ch = chars.next().filter(|ch| *ch >= '\u{2500}')?;
        if width != 1 || chars.next().is_some() {
            return None;
        }
        let mut symbol = Self {
            ch,
            detailed: true,
            shape: Shape::parse(ch as u32)?,
        };
        if !matches!(symbol.shape, Shape::Curve(_)) {
            let mut parts = 0;
            symbol.areas([16, 32], 2, |_, _| parts += 1);
            symbol.detailed = parts > 3;
        }
        Some(symbol)
    }

    /// Emit disjoint areas of a cell with the strength of their color.
    pub(super) fn areas(&self, [w, h]: [i32; 2], stroke: i32, mut emit: impl FnMut(Area, u8)) {
        match self.shape {
            Shape::Grid { rows, cols, count } => {
                let cuts = |parts: u8, size| -> [i32; 9] {
                    std::array::from_fn(|i| split(i as i32, parts.into(), size))
                };
                grid(rows, count, &cuts(cols, w), &cuts(count, h), emit);
            }
            Shape::Lines { rows, double } => {
                let cuts = |size| {
                    let outer = stroke * if double { 3 } else { 2 };
                    let (first, middle) = ((size - outer) / 2, (size - stroke) / 2);
                    let cuts = [0, first, middle, middle + stroke, first + outer, size];
                    cuts.map(|cut| cut.clamp(0, size))
                };
                grid(rows, 5, &cuts(w), &cuts(h), emit);
            }
            Shape::Dashes {
                count,
                vertical,
                heavy,
            } => {
                let (length, across) = if vertical { (h, w) } else { (w, h) };
                let thick = stroke * if heavy { 2 } else { 1 };
                let side = (across - thick) / 2;
                let gap = (length / count / 3).max(1);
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
            Shape::Braille(dots) => {
                let side = (w / 4).min(h / 8).max(1);
                // Dots 1 to 8 in the order of their bits.
                for (dot, (x, y)) in (0..).zip([
                    (0, 0),
                    (0, 1),
                    (0, 2),
                    (1, 0),
                    (1, 1),
                    (1, 2),
                    (0, 3),
                    (1, 3),
                ]) {
                    if dots >> dot & 1 != 0 {
                        let x = split(x, 2, w) + (w / 2 - side) / 2;
                        let y = split(y, 4, h) + (h / 4 - side) / 2;
                        emit([x, y, x + side, y + side], FULL);
                    }
                }
            }
            Shape::Curve(curve) => {
                let size = [w as f32, h as f32];
                for y in 0..h {
                    let strength = |x: i32| {
                        let at = [x as f32 + 0.5, y as f32 + 0.5];
                        (curve.coverage(size, stroke as f32, at) * 255.).round() as u8
                    };
                    let mut from = 0;
                    let mut last = strength(0);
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
        let n = cp & 0xf;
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
            0x256d..=0x2570 => Self::Curve(Curve::Corner {
                right: matches!(cp, 0x256d | 0x2570),
                down: cp < 0x256f,
            }),
            0x2571..=0x2573 => Self::Curve(Curve::Diagonal {
                rising: cp != 0x2572,
                falling: cp != 0x2571,
            }),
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
            0x2800..=0x28ff => Self::Braille(cp & 0xff),
            0xe0b0..=0xe0b3 => Self::Curve(Curve::Triangle {
                left: n >= 2,
                outline: n & 1 != 0,
            }),
            0xe0b4..=0xe0b7 => Self::Curve(Curve::Round {
                left: n >= 6,
                outline: n & 1 != 0,
            }),
            0xe0b8 | 0xe0ba | 0xe0bc | 0xe0be => Self::Curve(Curve::Half {
                rising: matches!(n, 0xa | 0xc),
                below: n < 0xc,
            }),
            0xe0b9 | 0xe0bb | 0xe0bd | 0xe0bf => Self::Curve(Curve::Diagonal {
                rising: matches!(n, 0xb | 0xd),
                falling: matches!(n, 0x9 | 0xf),
            }),
            0x1cd00..=0x1cde5 => {
                let mut octant = (cp - 0x1cd00) as u8;
                for other in OTHER_OCTANTS {
                    octant += u8::from(octant >= other);
                }
                even(2, 4, octant.into())
            }
            // The quarter blocks among the octants.
            0x1cea0 => even(2, 4, 0x80),
            0x1cea3 => even(2, 4, 0x40),
            0x1cea8 => even(2, 4, 0x01),
            0x1ceab => even(2, 4, 0x02),
            0x1fbe6 => even(2, 4, 0x14),
            0x1fbe7 => even(2, 4, 0x28),
            0x1fb00..=0x1fb3b => {
                // The left and right halves have code points elsewhere.
                let mut sextant = u64::from(cp - 0x1fb00) + 1;
                for half in [0b010101, 0b101010] {
                    sextant += u64::from(sextant >= half);
                }
                even(2, 3, sextant)
            }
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
fn grid(rows: u64, count: u8, xs: &[i32], ys: &[i32], mut emit: impl FnMut(Area, u8)) {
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
            let area = [xs[left as usize], ys[top], xs[right as usize], ys[bottom]];
            if area[0] < area[2] && area[1] < area[3] {
                emit(area, FULL);
            }
            bits = (u32::from(bits) >> right << right) as u8;
        }
        top = bottom;
    }
}

impl Curve {
    /// How much of the pixel around this point is covered, from 0 to 1.
    fn coverage(self, [w, h]: [f32; 2], stroke: f32, [x, y]: [f32; 2]) -> f32 {
        let inside = |distance: f32| (0.5 + distance).clamp(0., 1.);
        let line = |distance: f32| inside(stroke / 2. - distance.abs());
        // The distance from a diagonal, positive below it.
        let diagonal = |rising: bool| {
            let across = if rising { x / w - 1. } else { -x / w };
            (across + y / h) * w * h / w.hypot(h)
        };
        // Prompt segments point right or left from the full height of the cell.
        let segment = |left: bool| {
            let x = if left { w - x } else { x };
            (x / w, (2. * y / h - 1.).abs())
        };
        let filled = |distance: f32, outline: bool| {
            if outline {
                line(distance - stroke / 2.)
            } else {
                inside(distance)
            }
        };
        match self {
            Self::Corner { right, down } => {
                // The middle of the straight lines, and the room toward an edge.
                let middle = |size: f32| ((size - stroke) / 2.).floor() + stroke / 2.;
                let room = |size: f32, far| {
                    if far {
                        size - middle(size)
                    } else {
                        middle(size)
                    }
                };
                // The last pixel is straight, so that it matches the neighbor.
                let radius = (room(w, right).min(room(h, down)) - 1.).max(0.);
                let toward = |at: f32, size: f32, far: bool| {
                    let from = if far {
                        at - middle(size)
                    } else {
                        middle(size) - at
                    };
                    (radius - from).max(0.)
                };
                line(toward(x, w, right).hypot(toward(y, h, down)) - radius)
            }
            Self::Diagonal { rising, falling } => {
                let one = |rising| line(diagonal(rising));
                f32::max(
                    if rising { one(true) } else { 0. },
                    if falling { one(false) } else { 0. },
                )
            }
            Self::Half { rising, below } => {
                let distance = diagonal(rising);
                inside(if below { distance } else { -distance })
            }
            Self::Triangle { left, outline } => {
                let (along, across) = segment(left);
                let distance = (1. - along - across) * w * h / (2. * w).hypot(h);
                filled(distance, outline)
            }
            Self::Round { left, outline } => {
                let (along, across) = segment(left);
                let radius = along.hypot(across);
                let slope = (along / w).hypot(2. * across / h) / radius;
                filled((1. - radius) / slope, outline)
            }
        }
    }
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
        let [w, h] = size;
        let mut out = vec![vec![0; w as usize]; h as usize];
        parse(ch).areas(size, stroke, |[l, t, r, b], strength| {
            assert!(0 <= l && l < r && r <= w && 0 <= t && t < b && b <= h && strength > 0);
            for row in &mut out[t as usize..b as usize] {
                for pixel in &mut row[l as usize..r as usize] {
                    assert_eq!(*pixel, 0, "{ch} draws a pixel twice");
                    *pixel = strength;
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
