use std::{ffi::c_void, hint::black_box, slice, time::Instant};

type Vt = *mut c_void;
const COLS: usize = 120;
const ROWS: usize = 40;

#[repr(C)]
#[derive(Default, Debug, Clone, Copy)]
struct Glyph {
    fg: [u8; 3],
    bg: [u8; 3],
    style: u8,
    width: u8,
    ptr: *const u8,
    len: usize,
}

unsafe extern "C" {
    fn fixture(cols: u16, rows: u16, bytes: *const u8, len: usize) -> Vt;
    fn begin(vt: Vt);
    fn gladtermvt_free(vt: Vt);
    fn gladtermvt_row(vt: Vt, wrap: *mut bool) -> i32;
    fn gladtermvt_cell(vt: Vt, cell: *mut Glyph) -> i32;
    fn batch(vt: Vt, out: *mut Glyph, text: *mut u8, cap: usize, fast: bool);
}

// Compare every exported attribute as well as text. Use a reusable byte
// vector as a sink so allocation, JSON and the GUI are not in the timing.
fn collect(vt: Vt, mode: usize, dst: &mut Vec<u8>) {
    let mut glyphs = [Glyph::default(); COLS];
    let mut bytes = [0; COLS * 16];
    dst.clear();
    unsafe { begin(vt) };
    for _ in 0..ROWS {
        let mut wrap = false;
        assert_eq!(unsafe { gladtermvt_row(vt, &mut wrap) }, 0);
        dst.push(wrap as u8);
        if mode > 0 {
            unsafe {
                batch(
                    vt,
                    glyphs.as_mut_ptr(),
                    bytes.as_mut_ptr(),
                    bytes.len(),
                    mode == 2,
                )
            }
        }
        for g in &mut glyphs {
            if mode == 0 {
                assert_eq!(unsafe { gladtermvt_cell(vt, g) }, 0);
            }
            dst.push(g.width);
            if g.width == 0 {
                continue;
            }
            dst.extend(g.fg);
            dst.extend(g.bg);
            dst.push(g.style);
            dst.extend(g.len.to_le_bytes());
            if g.len != 0 {
                dst.extend_from_slice(unsafe { slice::from_raw_parts(g.ptr, g.len) });
            }
        }
    }
}

fn main() {
    const CASES: [&str; 3] = ["per-cell", "batch", "batch-ASCII"];
    for (name, line) in [
        ("sparse", "$ pwd"),
        ("ASCII", &"export TERM=xterm ".repeat(6)),
        ("styled", &"\x1b[1;34ma中e\u{301}👩‍💻\x1b[0m! ".repeat(10)),
        (
            "mixed",
            "\x1b[38;2;40;101;20m=>\x1b[0m build.rs \x1b[8msecret\x1b[0m\x1b[41m\x1b[K\x1b[0m",
        ),
    ] {
        let input = vec![line; ROWS].join("\r\n");
        let vt = unsafe { fixture(COLS as u16, ROWS as u16, input.as_ptr(), input.len()) };
        let mut expected = Vec::new();
        let mut dst = Vec::new();
        collect(vt, 0, &mut expected);
        for mode in 1..3 {
            collect(vt, mode, &mut dst);
            assert_eq!(dst, expected, "{name} {}", CASES[mode]);
        }
        let mut timings = [vec![], vec![], vec![]];
        const FRAMES: u32 = 32;
        for round in 0..16 {
            for turn in 0..3 {
                let mode = (turn + round) % 3;
                let start = Instant::now();
                for _ in 0..FRAMES {
                    collect(vt, mode, &mut dst);
                    black_box(&dst);
                }
                let us = start.elapsed().as_secs_f64() * 1e6 / f64::from(FRAMES);
                if round > 0 {
                    timings[mode].push(us);
                }
            }
        }
        unsafe { gladtermvt_free(vt) }
        for (case, mut values) in CASES.into_iter().zip(timings) {
            values.sort_by(f64::total_cmp);
            println!(
                "{name:>8} {case:>11} {:7.1} us [{:.1}, {:.1}]",
                values[7], values[0], values[14]
            );
        }
    }
}
