//! What programs learn about the colors of the window: OSC 4 and 10–12, and
//! whether it is light or dark with `CSI ? 996 n` and private mode 2031.
use super::{Emulator, Replies, palette, vt::Vt};

/// The 16 ANSI colors, text, background and cursor as 0xRRGGBB. Frames never
/// use them. They name the source of a color, and each window has its own theme.
pub type Colors = [u32; 19];

/// The program that set mode 2031.
pub(super) struct Listener {
    /// What it knows, or could ask when it set the mode.
    light: bool,
    /// Its process group, once the session has looked.
    group: Option<Option<u32>>,
}

fn report(light: bool) -> &'static [u8] {
    if light {
        b"\x1b[?997;2n"
    } else {
        b"\x1b[?997;1n"
    }
}

impl Listener {
    pub fn follow(&mut self, group: &dyn Fn() -> Option<u32>) {
        self.group.get_or_insert_with(group);
    }

    pub fn notice(&mut self, light: bool, foreground: Option<u32>) -> Option<&'static [u8]> {
        let gone = self.group.flatten().is_some_and(|g| Some(g) != foreground);
        if gone || self.light == light {
            return None;
        }
        self.light = light;
        Some(report(light))
    }
}

impl Replies {
    /// The color with this number as long as no program changes it.
    pub(super) fn color(&self, i: usize) -> [u8; 3] {
        let place = match i {
            0..=15 => Some(i),
            256..=258 => Some(i - 240),
            _ => None,
        };
        let own = place.and_then(|place| Some(self.colors.get()?[place]));
        own.map_or_else(
            || palette(i),
            |rgb| [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8],
        )
    }
}

impl<V: Vt> Emulator<V> {
    /// The color that a question gets as its answer.
    pub(super) fn reported(&self, i: usize) -> [u8; 3] {
        self.vt.color(i).unwrap_or_else(|| self.replies.color(i))
    }

    pub(super) fn is_light(&self) -> bool {
        let [r, g, b] = self.reported(257).map(u32::from);
        299 * r + 587 * g + 114 * b >= 128_000
    }

    pub(super) fn answer_scheme(&mut self) {
        let light = self.is_light();
        if let Some(listener) = &mut self.scheme {
            listener.light = light
        }
        self.replies.push(report(light))
    }

    pub(super) fn follow_scheme(&mut self, follow: bool) {
        self.scheme = follow.then(|| Listener {
            light: self.is_light(),
            group: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Size, tests::ENGINES};
    use super::Colors;

    const DARK: Colors = window([0xeeeeee, 0x1b1b1b, 0x52c8ff]);
    const LIGHT: Colors = window([0x263950, 0xf5f6f7, 0x0058ae]);

    const fn window([text, background, cursor]: [u32; 3]) -> Colors {
        let mut colors = [0xb91c39; 19];
        colors[16] = text;
        colors[17] = background;
        colors[18] = cursor;
        colors
    }

    #[test]
    fn programs_learn_the_colors_of_the_window_and_each_change_once() {
        for &engine in ENGINES {
            let (mut screen, replies) = engine.open(Size(20, 4)).unwrap();
            let mut run = |colors: Option<Colors>, foreground, data: &str| {
                if let Some(colors) = colors {
                    replies.colors.set(Some(colors));
                }
                let notice = colors.and_then(|_| screen.scheme_notice(foreground));
                screen.advance(data.as_bytes());
                screen.scheme_followed_by(&|| foreground);
                let answers: Vec<u8> = replies.queue.borrow_mut().drain(..).collect();
                let text = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).unwrap();
                (notice.map(text), text(&answers))
            };
            let (dark, light) = ("\x1b[?997;1n", "\x1b[?997;2n");
            let told = |report: &str| (Some(report.to_owned()), String::new());
            let nothing = (None, String::new());
            let answer = |text: &str| (None, text.to_owned());

            // Without a window that tells its colors, the service has its own.
            let asked = "\x1b[?996n\x1b]11;?\x07\x1b[?2031$p";
            let host = "\x1b]11;rgb:1010/1515/1e1e\x07\x1b[?2031;2$y";
            assert_eq!(run(None, Some(7), asked), answer(&format!("{dark}{host}")));
            // Nobody asked for notices.
            assert_eq!(run(Some(LIGHT), Some(7), ""), nothing);
            let all = "\x1b]10;?;?;?\x1b\\\x1b]4;1;?;16;?\x07";
            let colors = "\x1b]10;rgb:2626/3939/5050\x1b\\\x1b]11;rgb:f5f5/f6f6/f7f7\x1b\\\x1b]12;rgb:0000/5858/aeae\x1b\\\x1b]4;1;rgb:b9b9/1c1c/3939\x07\x1b]4;16;rgb:0000/0000/0000\x07";
            assert_eq!(run(None, Some(7), all), answer(colors));

            let set = "\x1b[?2031h\x1b[?2031$p";
            assert_eq!(run(None, Some(7), set), answer("\x1b[?2031;1$y"));
            assert_eq!(run(Some(LIGHT), Some(7), ""), nothing);
            assert_eq!(run(Some(DARK), Some(7), ""), told(dark));
            assert_eq!(run(Some(DARK), Some(7), ""), nothing);
            assert_eq!(run(Some([0; 19]), Some(7), ""), nothing);
            // Another program in the foreground never asked.
            assert_eq!(run(Some(LIGHT), Some(8), ""), nothing);
            assert_eq!(run(Some(LIGHT), Some(7), "\x1b[?996n").1, light);
            assert_eq!(run(Some(LIGHT), Some(7), ""), nothing);
            // A background that the program chose counts, as in OSC 11.
            run(None, Some(7), "\x1b]11;#ffffff\x07");
            assert_eq!(run(Some(DARK), Some(7), "\x1b[?996n"), answer(light));
            run(None, Some(7), "\x1b]111\x07");
            assert_eq!(run(Some(DARK), Some(7), ""), told(dark));
            for end in ["\x1b[?2031l", "\x1bc"] {
                run(None, Some(7), "\x1b[?2031h");
                assert_eq!(
                    run(None, Some(7), &format!("{end}\x1b[?2031$p")).1,
                    "\x1b[?2031;2$y"
                );
                assert_eq!(run(Some(LIGHT), Some(7), ""), nothing);
                assert_eq!(run(Some(DARK), Some(7), ""), nothing);
            }
        }
    }
}
