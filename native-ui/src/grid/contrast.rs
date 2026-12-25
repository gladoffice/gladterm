//! Keep text readable whose program did not expect this background. Only
//! painting uses this. Frames, copied text and the service keep every color.
use std::sync::LazyLock;

/// How much of the background shows through faint text, out of 255.
pub(super) const FAINT: u8 = 97;

/// Made for one picture of a grid. Its rows repeat few pairs of colors.
pub(super) struct Contrast {
    /// The contrast to reach, as WCAG defines it. `None` leaves every color.
    ratio: Option<f32>,
    /// The light of each channel value.
    linear: &'static [f32; 256],
    /// The latest answers with their questions, each in the place of its hash.
    recent: [(u64, (u32, bool)); 32],
}

impl Contrast {
    pub(super) fn new(ratio: Option<f32>) -> Self {
        static LINEAR: LazyLock<[f32; 256]> = LazyLock::new(|| {
            std::array::from_fn(|value| {
                let c = value as f32 / 255.;
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            })
        });
        Self {
            ratio,
            linear: &LINEAR,
            recent: [(0, (0, false)); 32],
        }
    }

    /// The color for this text on this background, and whether to blend it with
    /// the background as faint text. A new color for faint text includes that.
    #[inline]
    pub(super) fn ink(&mut self, text: &str, fg: u32, bg: u32, faint: bool) -> (u32, bool) {
        let Some(ratio) = self.ratio else {
            return (fg, faint);
        };
        // Equal colors hide text on purpose.
        if fg == bg || is_drawing(text) {
            return (fg, faint);
        }
        // One more bit tells a question from an empty place.
        let key = u64::from(fg) | u64::from(bg) << 24 | (2 | u64::from(faint)) << 48;
        let place = (key.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 59) as usize;
        if self.recent[place].0 != key {
            self.recent[place] = (key, self.find(fg, bg, faint, ratio));
        }
        self.recent[place].1
    }

    fn find(&self, fg: u32, bg: u32, faint: bool, ratio: f32) -> (u32, bool) {
        let raised = if faint {
            self.raise(mix(fg, bg, FAINT), bg, ratio * 2. / 3.)
        } else {
            self.raise(fg, bg, ratio)
        };
        raised.map_or((fg, faint), |color| (color, false))
    }

    fn light(&self, color: u32) -> f32 {
        let [_, r, g, b] = color.to_be_bytes().map(|c| self.linear[usize::from(c)]);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// The nearest color toward black or white that is readable, if `fg` is not.
    fn raise(&self, fg: u32, bg: u32, ratio: f32) -> Option<u32> {
        let (own, back) = (self.light(fg), self.light(bg) + 0.05);
        // Text with as much light as the first, or as little as the second.
        let (bright, dark) = (back * ratio - 0.05, back / ratio - 0.05);
        if own >= bright || own <= dark {
            return None;
        }
        // Stay on the same side of the background if there is enough room.
        let white = match (bright <= 1., dark >= 0.) {
            (true, true) => own + 0.05 >= back,
            (false, false) => 1.05 / back > back / 0.05,
            (white, _) => white,
        };
        let pole = if white { 0xffffff } else { 0 };
        // The first of 255 steps that is enough, or the last.
        let (mut low, mut high) = (0, 255);
        while high - low > 1 {
            let step = low + (high - low) / 2;
            let light = self.light(mix(fg, pole, step));
            if if white {
                light >= bright
            } else {
                light <= dark
            } {
                high = step
            } else {
                low = step
            }
        }
        Some(mix(fg, pole, high))
    }
}

/// `part` of 255 of the second color. Rounds like the blending of screenshots.
fn mix(a: u32, b: u32, part: u8) -> u32 {
    let part = u32::from(part);
    let channel = |shift: u32| {
        let (a, b) = ((a >> shift) & 255, (b >> shift) & 255);
        ((a * (255 - part) + b * part + 127) / 255) << shift
    };
    channel(16) | channel(8) | channel(0)
}

/// Lines, blocks, Braille patterns and prompt segments are pictures. They join
/// their neighbors and backgrounds, so they keep their colors.
fn is_drawing(text: &str) -> bool {
    // Most text is ASCII. Every one of these has a higher first byte.
    text.as_bytes().first().is_some_and(|b| *b >= 0xe2)
        && text.starts_with(|ch| {
            matches!(ch, '\u{2500}'..='\u{259f}' | '\u{2800}'..='\u{28ff}'
                | '\u{e0a0}'..='\u{e0d7}' | '\u{1cc00}'..='\u{1cebf}'
                | '\u{1fb00}'..='\u{1fbff}')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIGHT: u32 = 0xf5f6f7;
    const DARK: u32 = 0x1b1b1b;

    fn ratio(a: u32, b: u32) -> f32 {
        let contrast = Contrast::new(None);
        let (a, b) = (contrast.light(a) + 0.05, contrast.light(b) + 0.05);
        a.max(b) / a.min(b)
    }

    #[test]
    fn text_moves_no_further_than_the_chosen_contrast() {
        assert!((ratio(0, 0xffffff) - 21.).abs() < 0.01);
        assert!((ratio(0x767676, 0xffffff) - 4.54).abs() < 0.01);
        // Claude Code writes these for a dark window.
        for fg in [0xa8a8a8, 0x888888, 0x4eba65, 0xb1b9f9, 0xffffff, 0xf4f6f7] {
            for want in [3., 4.5, 7.] {
                let mut contrast = Contrast::new(Some(want));
                let (color, faint) = contrast.ink("text", fg, LIGHT, false);
                if ratio(fg, LIGHT) >= want {
                    assert_eq!((color, faint), (fg, false));
                    continue;
                }
                let got = ratio(color, LIGHT);
                assert!(
                    !faint && (want..want + 0.12).contains(&got),
                    "{fg:06x} {got}"
                );
                assert!(contrast.ink("text", color, LIGHT, false).0 == color);
                let (color, _) = contrast.ink("text", mix(0, fg, 40), DARK, false);
                assert!(ratio(color, DARK) >= want, "{color:06x}");
            }
        }
        // Green stays green, with the same share of each channel.
        let [_, r, g, b] = Contrast::new(Some(4.5))
            .ink("ok", 0x4eba65, LIGHT, false)
            .0
            .to_be_bytes();
        let share = |c: u8, of: u8| f32::from(c) / f32::from(of);
        assert!(
            (share(r, g) - 78. / 186.).abs() < 0.01 && (share(b, g) - 101. / 186.).abs() < 0.01
        );
    }

    #[test]
    fn every_background_gets_the_contrast_that_exists() {
        for bg in (0..=0xffffff).step_by(0x1357) {
            for fg in [0, 0x777777, 0xffffff, 0x2020ff, bg ^ 0x010101] {
                if fg == bg {
                    continue;
                }
                let (color, _) = Contrast::new(Some(4.5)).ink("a", fg, bg, false);
                assert!(ratio(color, bg) >= 4.49, "{fg:06x} on {bg:06x}");
                let (color, _) = Contrast::new(Some(7.)).ink("a", fg, bg, false);
                let most = ratio(0, bg).max(ratio(0xffffff, bg));
                assert!(ratio(color, bg) >= most.min(6.99), "{fg:06x} on {bg:06x}");
            }
        }
    }

    #[test]
    fn faint_text_is_readable_but_weaker() {
        for bg in [LIGHT, DARK, 0xffffff, 0x777777, 0x205080] {
            for fg in [0x263950, 0xdbe4f3, 0xa8a8a8, 0x888888, 0x4eba65] {
                let mut contrast = Contrast::new(Some(4.5));
                let (normal, _) = contrast.ink("a", fg, bg, false);
                let (color, faint) = contrast.ink("a", fg, bg, true);
                let shown = if faint { mix(color, bg, FAINT) } else { color };
                let got = ratio(shown, bg);
                assert!(
                    got >= 2.99 && got < ratio(normal, bg),
                    "{fg:06x} on {bg:06x}"
                );
            }
        }
        // Enough contrast keeps the blending with whatever is behind the window.
        let default = Contrast::new(Some(4.5)).ink("a", 0xdbe4f3, DARK, true);
        assert_eq!(default, (0xdbe4f3, true));
    }

    #[test]
    fn drawings_hidden_text_and_off_keep_their_colors() {
        let mut contrast = Contrast::new(Some(7.));
        for text in [
            "─",
            "█",
            "░",
            "⣿",
            "\u{e0b0}",
            "\u{e0a0}",
            "\u{1fb00}",
            "\u{1cc00}",
            "\u{1cebf}",
        ] {
            for faint in [false, true] {
                assert_eq!(
                    contrast.ink(text, 0xeeeeee, LIGHT, faint),
                    (0xeeeeee, faint)
                );
            }
        }
        assert_eq!(contrast.ink("secret", LIGHT, LIGHT, true), (LIGHT, true));
        for text in ["a", " ", "", "é", "中", "→", "●", "😀"] {
            assert_ne!(
                contrast.ink(text, 0xeeeeee, LIGHT, false).0,
                0xeeeeee,
                "{text}"
            );
        }
        let mut off = Contrast::new(None);
        assert_eq!(off.ink("a", 0xeeeeee, LIGHT, true), (0xeeeeee, true));
    }

    /// Run with `--ignored --nocapture` in a release build.
    #[test]
    #[ignore = "measures time"]
    fn time_per_style_run() {
        use std::{hint::black_box, time::Instant};
        let cases = [
            ("off", None, 0xa8a8a8, LIGHT, false),
            ("readable", Some(4.5), 0x263950, LIGHT, false),
            ("raised", Some(4.5), 0xa8a8a8, LIGHT, false),
            ("raised, faint", Some(4.5), 0xa8a8a8, LIGHT, true),
        ];
        // A dense screen with 200 columns and 60 rows, and 8 pairs of colors.
        let start = Instant::now();
        for _ in 0..100 {
            let mut contrast = Contrast::new(Some(4.5));
            for run in 0..12_000 {
                black_box(contrast.ink("x", 0xa0a0a0 + run % 8, black_box(LIGHT), false));
            }
        }
        println!("12000 runs: {:?}", start.elapsed() / 100);
        for (name, ratio, fg, bg, faint) in cases {
            let mut contrast = Contrast::new(ratio);
            let best = (0..50)
                .map(|_| {
                    let start = Instant::now();
                    for _ in 0..10_000 {
                        black_box(contrast.ink(
                            black_box("text"),
                            black_box(fg),
                            black_box(bg),
                            black_box(faint),
                        ));
                    }
                    start.elapsed()
                })
                .min()
                .unwrap();
            let first = (0..1000)
                .map(|_| {
                    let mut contrast = black_box(Contrast::new(ratio));
                    let start = Instant::now();
                    black_box(contrast.ink("text", black_box(fg), bg, faint));
                    start.elapsed()
                })
                .min()
                .unwrap();
            println!(
                "{name}: first {first:?}, then {:.1} ns",
                best.as_nanos() as f64 / 10_000.
            );
        }
    }
}
