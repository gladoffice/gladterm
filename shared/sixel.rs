//! SIXEL pictures as DEC STD 070 and the VT340 define them. The service only
//! measures one. The window draws it on the thread that reads frames. Both walk
//! the same bytes, so they agree on the size and on what is refused.

/// The longest side of any terminal picture.
pub const MAX_SIDE: u32 = 8192;
/// Pixels of all pictures of one terminal together.
pub const MAX_PIXELS: usize = 8 * 1024 * 1024;
pub const COLORS: usize = 1024;
/// Pixels that one SIXEL picture, or the animations of one terminal, can paint.
/// The largest picture can be painted over four times.
pub const WORK: usize = 4 * MAX_PIXELS;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub width: u32,
    pub height: u32,
    /// Top of the last band of sixels, which decides where the cursor goes.
    pub band: u32,
}

/// A run of equal columns.
struct Paint {
    x: u32,
    y: u32,
    count: u32,
    bits: u8,
    aspect: u32,
    color: [u8; 3],
}

#[allow(dead_code)] // Only the service reads terminal output.
/// Whether the text after `ESC P` starts a SIXEL picture.
pub fn starts(data: &[u8]) -> bool {
    data.iter()
        .find(|b| !matches!(b, b'0'..=b'9' | b';'))
        .is_some_and(|b| *b == b'q')
}

#[allow(dead_code)]
/// Whether pixels without a color leave the background alone.
pub fn transparent(data: &[u8]) -> bool {
    let head = data.split(|b| *b == b'q').next().unwrap_or_default();
    head.split(|b| *b == b';').nth(1) == Some(b"1")
}

/// The size of the picture in `P1;P2;P3q…`, or nothing if it is too large.
pub fn measure(data: &[u8]) -> Option<Shape> {
    walk(data, |_| {})
}

#[allow(dead_code)] // Only the window draws.
/// RGBA pixels. Those without a color stay transparent.
pub fn decode(data: &[u8]) -> Option<(Shape, Vec<u8>)> {
    let shape = measure(data)?;
    let width = shape.width as usize;
    let mut pixels = vec![0; width * shape.height as usize * 4];
    walk(data, |p| {
        let [r, g, b] = p.color;
        for bit in (0..6).filter(|bit| p.bits & 1 << bit != 0) {
            for y in 0..p.aspect {
                let row = (p.y + bit * p.aspect + y) as usize * width;
                let start = (row + p.x as usize) * 4;
                let run = &mut pixels[start..start + p.count as usize * 4];
                run.as_chunks_mut().0.fill([r, g, b, 255]);
            }
        }
    })?;
    Some((shape, pixels))
}

fn walk(data: &[u8], mut paint: impl FnMut(Paint)) -> Option<Shape> {
    let start = data.iter().position(|b| *b == b'q')?;
    let mut at = 0;
    let mut aspect = match numbers(&data[..start], &mut at).0[0] {
        0 | 1 | 5 | 6 => 2,
        2 => 5,
        3 | 4 => 3,
        _ => 1,
    };
    let mut colors = [[0; 3]; COLORS];
    for (color, percent) in colors.iter_mut().zip(VT340) {
        *color = percent.map(channel);
    }
    let mut color = colors[15];
    let (mut width, mut height) = (0, 0);
    let (mut x, mut y) = (0u32, 0u32);
    let mut count = 1;
    let mut work = 0usize;
    let mut fresh = true;
    at = start + 1;
    while let Some(&byte) = data.get(at) {
        at += 1;
        match byte {
            b'?'..=b'~' => {
                let bits = byte - b'?';
                if bits != 0 {
                    let right = x.saturating_add(count);
                    let bottom = y + (8 - bits.leading_zeros()) * aspect;
                    if right > MAX_SIDE || bottom > MAX_SIDE {
                        return None;
                    }
                    work += (count * aspect * bits.count_ones()) as usize;
                    if work > WORK {
                        return None;
                    }
                    width = right.max(width);
                    height = bottom.max(height);
                    paint(Paint {
                        x,
                        y,
                        count,
                        bits,
                        aspect,
                        color,
                    });
                }
                x = x.saturating_add(count);
                count = 1;
                fresh = false;
            }
            b'!' => count = numbers(data, &mut at).0[0].max(1),
            b'$' => x = 0,
            b'-' => {
                (x, y) = (0, y + 6 * aspect);
                if y > MAX_SIDE {
                    return None;
                }
                fresh = false;
            }
            b'#' => {
                let ([index, model, a, b, c], given) = numbers(data, &mut at);
                let slot = &mut colors[index as usize % COLORS];
                match model {
                    1 if given == 5 => *slot = hls(a, b, c),
                    2 if given == 5 => *slot = [a, b, c].map(channel),
                    _ => {}
                }
                color = *slot;
            }
            b'"' => {
                let ([tall, wide, w, h, _], _) = numbers(data, &mut at);
                // The size of a pixel cannot change below drawn ones.
                if fresh {
                    if tall > 0 && wide > 0 {
                        aspect = (tall.saturating_add(wide / 2) / wide).clamp(1, MAX_SIDE);
                    }
                    if w > MAX_SIDE || h > MAX_SIDE {
                        return None;
                    }
                    (width, height) = (w, h);
                }
            }
            _ => {}
        }
    }
    (width as usize * height as usize <= MAX_PIXELS).then_some(Shape {
        width,
        height,
        band: y,
    })
}

/// Up to five numbers and how many there are. `at` moves behind them.
fn numbers(data: &[u8], at: &mut usize) -> ([u32; 5], usize) {
    let mut out = [0u32; 5];
    let mut index = 0;
    while let Some(byte) = data.get(*at) {
        match byte {
            b'0'..=b'9' => {
                if let Some(n) = out.get_mut(index) {
                    *n = n.saturating_mul(10).saturating_add(u32::from(byte - b'0'));
                }
            }
            b';' => index += 1,
            _ => break,
        }
        *at += 1;
    }
    (out, index + 1)
}

fn channel(percent: u32) -> u8 {
    ((percent.min(100) * 255 + 50) / 100) as u8
}

/// DEC counts the hue from blue.
fn hls(hue: u32, light: u32, saturation: u32) -> [u8; 3] {
    let hue = ((hue % 360 + 240) % 360) as f32 / 60.;
    let light = light.min(100) as f32 / 100.;
    let chroma = (1. - (2. * light - 1.).abs()) * saturation.min(100) as f32 / 100.;
    let second = chroma * (1. - (hue % 2. - 1.).abs());
    let (r, g, b) = match hue as u32 {
        0 => (chroma, second, 0.),
        1 => (second, chroma, 0.),
        2 => (0., chroma, second),
        3 => (0., second, chroma),
        4 => (second, 0., chroma),
        _ => (chroma, 0., second),
    };
    [r, g, b].map(|v| ((v + light - chroma / 2.) * 255.).round() as u8)
}

/// The first colors of a VT340 in percent. All others start black.
const VT340: [[u32; 3]; 16] = [
    [0, 0, 0],
    [20, 20, 80],
    [80, 13, 13],
    [20, 80, 20],
    [80, 20, 80],
    [20, 80, 80],
    [80, 80, 20],
    [53, 53, 53],
    [26, 26, 26],
    [33, 33, 60],
    [60, 26, 26],
    [33, 60, 33],
    [60, 33, 60],
    [33, 60, 60],
    [60, 60, 33],
    [80, 80, 80],
];
