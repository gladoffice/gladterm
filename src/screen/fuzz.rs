//! Broken and hostile output with a fixed seed. Every step must keep the
//! screen consistent, and the size of a read must never change the result.
use super::{tests::ENGINES, *};

struct Random(u64);

impl Random {
    // SplitMix64
    fn next(&mut self) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 1) as usize
    }

    fn below(&mut self, end: usize) -> usize {
        self.next() % end
    }

    fn pick<'a, T: ?Sized>(&mut self, from: &[&'a T]) -> &'a T {
        from[self.below(from.len())]
    }

    fn number(&mut self) -> String {
        match self.below(8) {
            0 => String::new(),
            1 => self
                .pick(&["65535", "65536", "2147483648", "99999999999999999999", "-1"])
                .into(),
            2 => self.below(3000).to_string(),
            _ => self.below(20).to_string(),
        }
    }

    fn csi(&mut self, out: &mut Vec<u8>) {
        out.extend(b"\x1b[");
        out.extend(
            self.pick::<str>(&["", "", "", "?", ">", "<", "=", "!"])
                .bytes(),
        );
        for i in 0..self.below(5) {
            if i > 0 {
                out.push(b":;;;"[self.below(4)])
            }
            let modes = [
                "25", "47", "1004", "1047", "1049", "2004", "2026", "38", "48",
            ];
            let mode = self.below(3) == 0;
            let value = if mode {
                self.pick(&modes).into()
            } else {
                self.number()
            };
            out.extend(value.bytes());
        }
        out.extend(
            self.pick::<str>(&["", "", "", "", " ", "$", "\"", "'"])
                .bytes(),
        );
        out.push(match self.below(3) {
            0 => b"hlJKSTLMrbmu"[self.below(12)],
            _ => 0x40 + self.below(0x3f) as u8,
        });
    }

    fn string(&mut self, out: &mut Vec<u8>) {
        out.extend(
            self.pick::<str>(&[
                "\x1b]0;",
                "\x1b]4;",
                "\x1b]7;file://",
                "\x1b]8;;http:",
                "\x1b]9;",
                "\x1b]9;4;",
                "\x1b]10;",
                "\x1b]52;c;",
                "\x1b]52;p;",
                "\x1b]104",
                "\x1b]133;A",
                "\x1b]133;B",
                "\x1b]133;C",
                "\x1b]133;D;",
                "\x1b]777;notify;",
                "\x1b]1337;File=inline=1:",
                "\x1b_Ga=T,f=24,s=1,v=1;",
                "\x1b_Ga=T,f=100,m=1;",
                "\x1b_Ga=d",
                "\x1b_G",
                "\x1bP$q",
                "\x1bP",
                "\x1bX",
                "\x1b^",
                "\x1b]",
            ])
            .bytes(),
        );
        for _ in 0..self.below(4) {
            match self.below(4) {
                0 => out.extend(self.number().bytes()),
                1 => out.extend(self.pick(&["?", ";", ";?", "=", ",", "/%2", "%zz"]).bytes()),
                2 => out.extend(
                    self.pick(&["AAAA", "/wAA", "aGk=", "中", "\u{202e}"])
                        .bytes(),
                ),
                _ => self.bytes(out),
            }
        }
        // Some strings never end.
        out.extend(
            self.pick::<str>(&["\x07", "\x1b\\", "\x1b\\", "\x18", "\x1b", ""])
                .bytes(),
        );
    }

    fn bytes(&mut self, out: &mut Vec<u8>) {
        for _ in 0..self.below(6) {
            out.push(self.next() as u8)
        }
    }

    fn output(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        for _ in 0..1 + self.below(12) {
            match self.below(10) {
                0..=2 => self.csi(&mut out),
                3 | 4 => self.string(&mut out),
                5 => self.bytes(&mut out),
                6 => out.extend([27, b"78cDEHMNOZ=>(#%\\"[self.below(16)]]),
                7 => out.extend("\r\n".repeat(self.below(30)).bytes()),
                _ => out.extend(
                    self.pick(&[
                        "text ",
                        "\t",
                        "\u{8}",
                        "中文",
                        "e\u{301}\u{302}",
                        "🇩🇪🇩",
                        "👨\u{200d}👩",
                        "\u{200b}",
                        "\u{202e}x",
                        "\u{fe0f}",
                        "\u{9b}5n",
                    ])
                    .bytes(),
                ),
            }
        }
        out
    }
}

fn check(screen: &mut dyn Screen, size: Size) -> Frame {
    let frame = screen.frame(1, None).unwrap();
    assert_eq!((frame.cols, frame.rows), (size.0.into(), size.1.into()));
    assert_eq!(frame.lines.len(), frame.rows);
    assert!(frame.offset <= frame.history && frame.history <= HISTORY_LIMIT);
    if let Some((x, y)) = frame.cursor {
        assert!(x <= frame.cols && y < frame.rows as i32);
    }
    frame
}

#[test]
fn malformed_output_never_breaks_the_screen() {
    for &engine in ENGINES {
        for seed in 0..60 {
            let mut random = Random(seed);
            let mut size = Size(20, 6);
            let (mut whole, answers) = engine.open(size).unwrap();
            let (mut parts, same) = engine.open(size).unwrap();
            for step in 0..60 {
                let output = random.output();
                whole.advance(&output);
                let mut rest = &output[..];
                while !rest.is_empty() {
                    let n = 1 + random.below(rest.len().min(9));
                    parts.advance(&rest[..n]);
                    rest = &rest[n..];
                }
                let action = random.below(12);
                if action == 0 {
                    size = Size(2 + random.below(60) as u16, 1 + random.below(20) as u16)
                }
                let delta = random.below(50) as i32 - 20;
                for (screen, replies) in [(&mut whole, &answers), (&mut parts, &same)] {
                    match action {
                        0 => {
                            replies.size.set(size);
                            screen.resize(size).unwrap()
                        }
                        1 => screen.scroll(delta),
                        2 => screen.clear_scrollback().unwrap(),
                        3 | 4 => {
                            screen.flush();
                            // Finish what takes more than one turn.
                            screen.advance(b"")
                        }
                        5 => _ = screen.compact_if_idle(1),
                        _ => {}
                    }
                }
                let at = format!(
                    "seed {seed}, step {step}: {:?}",
                    output.escape_ascii().to_string()
                );
                assert_eq!(check(&mut *whole, size), check(&mut *parts, size), "{at}");
                assert_eq!(
                    whole.transcript().unwrap(),
                    parts.transcript().unwrap(),
                    "{at}"
                );
                assert_eq!(whole.take_changes(), parts.take_changes(), "{at}");
                assert_eq!(whole.take_copy(), parts.take_copy(), "{at}");
                assert_eq!(answers.queue.take(), same.queue.take(), "{at}");
            }
        }
    }
}
