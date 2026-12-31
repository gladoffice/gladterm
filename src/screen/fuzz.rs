//! Broken and hostile output with a fixed seed. Every step must keep the
//! screen consistent, and the size of a read must never change the result.
use super::{tests::ENGINES, *};

struct Random(u64);

/// Set SEEDS to try more.
fn seeds() -> std::ops::Range<u64> {
    0..std::env::var("SEEDS").map_or(60, |seeds| seeds.parse().unwrap())
}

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
                "\x1b]11;",
                "\x1b]21;",
                "\x1b]21;background=",
                "\x1b]50;CursorShape=",
                "\x1b]99;",
                "\x1b]7501;",
                "\x1b]7577;",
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
                1 => out.extend(
                    self.pick(&["?", ";", ";?", "=", "=?", "=1?;", ",", "/%2", "%zz"])
                        .bytes(),
                ),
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
                        // Wide characters at both edges, cut in half and wrapped.
                        "\x1b[999G界\u{301}",
                        "\x1b[H界\x1b[2G\x1b[P",
                        "\x1b[2;4r",
                        "\x1b[?1049h",
                        "\x1b[?1049l",
                        "\x1b]8;;http://a.b\x07",
                        "\x1b]52;c;aGk=\x07",
                        // More than ten notices in a minute would depend on the clock.
                        "\x1b]99;i=1:p=?;\x1b\\",
                        "\x1bPq#1;2;9;0;0!30~\x1b\\",
                        "\x1b_Ga=T,f=24,s=1,v=1,c=3,r=2;AAAA\x1b\\",
                    ])
                    .bytes(),
                ),
            }
        }
        out
    }
}

fn check(screen: &mut dyn Screen, size: Size, at: &str) -> Frame {
    let frame = screen.frame(1, None).unwrap();
    assert_eq!(
        (frame.cols, frame.rows),
        (size.0.into(), size.1.into()),
        "{at}"
    );
    assert_eq!(frame.lines.len(), frame.rows, "{at}");
    assert!(
        frame.offset <= frame.history && frame.history <= HISTORY_LIMIT,
        "{at}"
    );
    let grid = screen.text().grid;
    for (x, y) in frame.cursor.into_iter().chain([grid.cursor()]) {
        assert!(
            x < frame.cols && (0..frame.rows as i32).contains(&y),
            "{x},{y}: {at}"
        );
    }
    grid.rows(0..size.1.into(), &mut |y, row| {
        assert_eq!(row.cells.len(), frame.cols, "{at}");
        let mut left = &row.cells[..];
        while let [cell, rest @ ..] = left {
            left = match (cell.width, rest) {
                (1, _) => rest,
                (2, [tail, rest @ ..]) if tail.width == 0 => rest,
                // A wide character that did not fit went to the next row.
                (0, []) if row.wraps => rest,
                _ => panic!(
                    "half a character in row {y}, {} from the right: {at}",
                    left.len()
                ),
            };
        }
        true
    });
    // The window refuses a frame with other runs.
    for line in &frame.lines {
        let end = line.iter().fold(0, |end, run| {
            assert!(run.0 >= end && run.5 > 0, "{at}");
            run.0 + run.5
        });
        assert!(end <= frame.cols, "{at}");
    }
    frame
}

/// The rows as the service sends them.
fn sent(frame: &Frame, base: Option<&Frame>) -> Vec<serde_json::Value> {
    let bytes = frame.encode(base, true, true, false, None).unwrap();
    let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    serde_json::from_value(value["lines"].take()).unwrap()
}

#[test]
fn malformed_output_never_breaks_the_screen() {
    for &engine in ENGINES {
        for seed in seeds() {
            let mut random = Random(seed);
            let mut size = Size(20, 6);
            let (mut whole, answers) = engine.open(size).unwrap();
            let (mut parts, same) = engine.open(size).unwrap();
            let mut previous = check(&mut *whole, size, "start");
            let mut old = sent(&previous, None);
            for step in 0..60 {
                let output = random.output();
                // Anything can happen between two bytes.
                let (before, after) = output.split_at(random.below(output.len() + 1));
                let action = random.below(12);
                if action == 0 {
                    size = match random.below(8) {
                        0 => Size(2, 1),
                        1 => Size(400, 2),
                        2 => Size(2, 200),
                        _ => Size(2 + random.below(60) as u16, 1 + random.below(20) as u16),
                    }
                }
                let delta = random.below(50) as i32 - 20;
                let few = 1 + random.below(9);
                for (screen, replies, read) in
                    [(&mut whole, &answers, usize::MAX), (&mut parts, &same, few)]
                {
                    before.chunks(read).for_each(|data| screen.advance(data));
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
                    after.chunks(read).for_each(|data| screen.advance(data));
                }
                let at = format!(
                    "seed {seed}, step {step}: {:?}",
                    output.escape_ascii().to_string()
                );
                let frame = check(&mut *whole, size, &at);
                assert_eq!(frame, parts.frame(1, None).unwrap(), "{at}");
                // Rebuild the rows from the changes as the window does.
                let rebuilt: Vec<_> = sent(&frame, Some(&previous))
                    .into_iter()
                    .enumerate()
                    .map(|(y, row)| match row {
                        serde_json::Value::Null => old[y].clone(),
                        serde_json::Value::Number(y) => old[y.as_u64().unwrap() as usize].clone(),
                        row => row,
                    })
                    .collect();
                let rows = sent(&frame, None);
                assert_eq!(rows.len(), frame.rows, "{at}");
                assert_eq!(rebuilt, rows, "{at}");
                (previous, old) = (frame, rows);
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

#[test]
fn text_beside_a_cut_wide_character_keeps_every_letter() {
    // One cell, and two.
    let one = "\x1bPq\"1;1;9;12#1;2;9;0;0!9~\x1b\\";
    let two = "\x1bPq\"1;1;18;12#1;2;9;0;0!18~\x1b\\";
    for (output, text) in [
        (format!("中文中\x1b[1;2H{two}\x1b[Habcdef"), "abcdef"),
        (format!("A中\x1b[1;2H\x1b[P{one}"), "A"),
        ("中\r\x1b[1K\rAB".into(), "AB"),
        ("中\r\x1b[1J\rAB".into(), "AB"),
        ("中\r\x1b[01K\rAB".into(), "AB"),
        ("中\r\x1b[10K".into(), "中"),
        ("中\r\x1b[X\rAB".into(), "AB"),
        ("中文\x1b[2G\x1b[2P\x1b[HA".into(), "A"),
        ("abcdef\x1b[5G\x1b[4P".into(), "abcd"),
        ("中\r\x1b[P\rA\r\x1b[CB".into(), "AB"),
        ("中\x1b[2G\x1b[@\rABC".into(), "ABC"),
        ("abcd中\r\x1b[@\rABCDEF".into(), "ABCDEF"),
    ] {
        for &engine in ENGINES {
            let (mut screen, _) = engine.open(Size(6, 4)).unwrap();
            screen.advance(output.as_bytes());
            let lines = screen.transcript().unwrap().lines;
            let lines: Vec<_> = lines.iter().map(|(_, line)| line.trim_end()).collect();
            assert_eq!(lines.join("\n").trim_end(), text, "{engine:?}: {output:?}");
        }
    }
    // A wide character that wrapped left an empty cell above. Ghostty forgets it.
    for cut in [one, "\x1b[2X", "\x1b[2G\x1b[P", "\x1b[2G\x1b[1K"] {
        let (mut screen, _) = Engine::Alacritty.open(Size(6, 4)).unwrap();
        screen.advance(format!("abcde中Z\x1b[2;1H{cut}\x1b[2;1HXYZ").as_bytes());
        assert_eq!(
            screen.transcript().unwrap().lines[0].1,
            "abcde XYZ",
            "{cut:?}"
        );
    }
    for &engine in ENGINES {
        let (mut screen, replies) = engine.open(Size(6, 4)).unwrap();
        screen.advance("\x1b[?1049habcd中".as_bytes());
        replies.size.set(Size(5, 4));
        screen.resize(Size(5, 4)).unwrap();
        screen.advance(b"\x1b[HABCDE");
        assert_eq!(screen.look().text, "ABCDE", "{engine:?}");
    }
}

/// What both engines do in the same way. The differences that remain are in
/// docs/vt.md.
#[cfg(feature = "ghostty")]
#[derive(Clone, Debug)]
enum Step {
    Output(String),
    /// Open or leave the alternate screen.
    Switch,
    Resize(u16),
    Scroll(i32),
    Clear,
    Flush,
    Idle,
}

#[cfg(feature = "ghostty")]
impl Step {
    /// The engines clear the half of a wide character with different colors, so
    /// `wide` text comes without styles and links.
    fn random(random: &mut Random, wide: bool) -> Self {
        let n = random.below(9);
        let one = |random: &mut Random, from: &[&str]| from[random.below(from.len())].to_owned();
        Self::Output(match random.below(36) {
            0..=6 => {
                let other = if wide { "中文" } else { "e\u{301}" };
                let words = [
                    "one ",
                    "two",
                    other,
                    "\r\t",
                    "0123456789",
                    "   ",
                    "\u{1f1e8}\u{1f1f3}",
                ];
                one(random, &words).repeat(1 + random.below(3))
            }
            7..=9 => "\r\n".repeat(1 + random.below(4)),
            10 => format!("\x1b[{n};{}H", random.below(24)),
            11 => format!("\x1b[{n}") + &one(random, &["C", "D", "G", "d"]),
            12 => {
                let above = if wide { "\r" } else { "\x1b[4H\x1b[1J" };
                one(random, &["\r\x1b[J", above, "\x1b[99Hx\x1b[2J"])
            }
            13 => one(random, &["\x1b[9G\x1b[K", "\r\x1b[2K"]),
            14 => one(random, &["\r\x1bD", "\x1bE", "\r\x1bM"]),
            15 => one(random, &["\x1b]8;;\x07\x1b7", "\x1b]8;;\x07\x1b8"]),
            16 => format!("\x1b[{n}") + &one(random, &["L\r", "S", "T"]),
            17 => format!("\x1b[2H\x1b[{n}M\r"),
            18 => one(random, &["\x1b[r", "\x1b[2;4r", "\x1b[1;4r"]),
            19 => {
                let modes = ["25", "2026", "3", "1002", "1006", "2004"];
                format!("\x1b[?{}", one(random, &modes)) + &one(random, &["h", "l"])
            }
            20 => format!("\x1b]133;{}\x07", one(random, &["A", "B", "C", "D;1"])),
            21 => {
                let titles = ["\x1b[22t", "\x1b[23t", "\x1b]2;t\x07", "\x1b]0;u\x07"];
                one(random, &titles)
            }
            22 => one(random, &["\x1b[6n", "\x1b[c", "\x1b[18t", "\x1b[3J"]),
            23 => {
                // The cursor stays on its row, inside the scroll region.
                let width = 9 * n + 9;
                format!("\x1bPq\"1;1;{width};12#1;2;9;0;0!{width}~\x1b\\")
            }
            24 => {
                let rows = 1 + random.below(4);
                format!("\x1b_Ga=T,f=24,s=1,v=1,c={},r={rows};AAAA\x1b\\", n + 1)
            }
            25 => return Self::Switch,
            26 => return Self::Resize(4 + random.below(9) as u16),
            27 => return Self::Scroll(random.below(20) as i32 - 6),
            28 => return if n == 0 { Self::Clear } else { Self::Idle },
            29 => return Self::Flush,
            30.. if wide => {
                // Cut characters in the middle, then write beside them.
                let x = 1 + random.below(20);
                let cut = match random.below(8) {
                    0 | 1 => "\x1b[1K".into(),
                    // Alacritty spares the first row when the cursor is on the second.
                    2 => format!("\x1b[4;{x}H\x1b[1J"),
                    3 => "\x1bPq\"1;1;9;12#1;2;9;0;0!9~\x1b\\".into(),
                    _ => format!("\x1b[{n}") + &one(random, &["@", "P", "X"]),
                };
                let y = 1 + random.below(17);
                format!("\x1b[{x}G{cut}\x1b[{y}G") + &one(random, &["ab", "abc", "界"])
            }
            30 | 31 => {
                let styles = "0 1 2 3 7 8 9 4 4:3 24 31 42 95 38;5;200 48;2;1;2;3 39 49 27 22";
                let styles: Vec<_> = styles.split(' ').collect();
                format!("\x1b[{}m", one(random, &styles))
            }
            32 => {
                let links = ["", "http://a.b", "https://c.d/e"];
                format!("\x1b]8;;{}\x07", one(random, &links))
            }
            33 => {
                let colors = ["4;1;#123456", "104", "11;#010203", "111", "10;?", "4;1;?"];
                format!("\x1b]{}\x07", one(random, &colors))
            }
            34 => format!("\r\x1b[{n}") + &one(random, &["@", "P", "X"]),
            _ => "\r\x1b[2K\x1b[?7l0123456789012345678901234\x1b[?7h\r".into(),
        })
    }
}

/// The first step with a difference between the engines.
#[cfg(feature = "ghostty")]
fn difference(steps: &[Step]) -> Option<(usize, String)> {
    let mut alternate = false;
    let size = Size(20, 6);
    let mut screens = [Engine::Alacritty, Engine::Ghostty].map(|e| e.open(size).unwrap());
    for (i, step) in steps.iter().enumerate() {
        if matches!(step, Step::Switch) {
            alternate = !alternate
        }
        let [a, b] = screens.each_mut().map(|(screen, replies)| {
            match step {
                Step::Output(output) => screen.advance(output.as_bytes()),
                Step::Switch => {
                    let end = if alternate { 'h' } else { 'l' };
                    let reset = "\x1b[m\x1b]8;;\x07";
                    screen.advance(format!("{reset}\x1b[?1049{end}\x1b7").as_bytes())
                }
                Step::Resize(_) if alternate => {}
                Step::Resize(rows) => {
                    screen.advance(b"\x1b[?2026l\x1b[r\x1b[?6l\r\x1b]8;;\x07\x1b7");
                    replies.size.set(Size(20, *rows));
                    screen.resize(Size(20, *rows)).unwrap()
                }
                Step::Scroll(delta) => screen.scroll(*delta),
                Step::Clear => screen.clear_scrollback().unwrap(),
                Step::Flush => {
                    screen.flush();
                    screen.advance(b"")
                }
                Step::Idle => _ = screen.compact_if_idle(0),
            }
            let mut place = screen.text().place();
            let mut frame = screen.frame(1, None).unwrap();
            let mut lines = std::mem::take(&mut frame.lines);
            // The engines forget at different times that a row wraps.
            frame.wraps.clear();
            place.line = 0;
            for line in &mut lines {
                let mut runs = usize::MAX;
                while std::mem::replace(&mut runs, line.len()) != line.len() {
                    trim_line(line, false)
                }
            }
            let queue: Vec<u8> = replies.queue.take().into();
            let changes = screen.take_changes();
            ((frame, place, changes, queue), lines)
        });
        if a != b {
            let [a, b] = [a, b].map(|(seen, lines)| {
                let lines: String = lines.iter().map(|l| format!("\n{l:?}")).collect();
                format!("{seen:#?}{lines}")
            });
            let lines = a.lines().zip(b.lines()).filter(|(a, b)| a != b);
            let lines: Vec<_> = lines.map(|(a, b)| format!("\nA {a}\nG {b}")).collect();
            return Some((i, lines.concat()));
        }
    }
    None
}

#[cfg(feature = "ghostty")]
#[test]
fn both_engines_show_ordinary_output_alike() {
    let mut wrong = 0;
    for seed in seeds() {
        let mut random = Random(seed);
        let mut steps: Vec<_> = (0..200)
            .map(|_| Step::random(&mut random, seed % 2 == 0))
            .collect();
        let Some((last, _)) = difference(&steps) else {
            continue;
        };
        steps.truncate(last + 1);
        // Leave only the steps that matter.
        for i in (0..steps.len()).rev() {
            let step = steps.remove(i);
            if difference(&steps).is_none() {
                steps.insert(i, step);
            }
        }
        let (_, difference) = difference(&steps).unwrap();
        eprintln!("seed {seed}: {steps:?}{difference}\n");
        wrong += 1;
    }
    assert_eq!(wrong, 0);
}

/// A program that gets no answer waits until its patience ends.
#[cfg(feature = "ghostty")]
#[test]
fn no_question_that_alacritty_answers_stays_open() {
    let mut questions: Vec<String> = [
        "5n", "6n", "?6n", "c", "0c", ">c", ">0c", "=c", ">q", "?u", "?4m", "14t", "16t", "18t",
        "4$p", "20$p", "12$p", "99$p", "?1;1;0S", "?2;1;0S", "?996n", "21t",
    ]
    .iter()
    .map(|end| format!("\x1b[{end}"))
    .collect();
    questions.extend(
        (0..3000)
            .chain([5522, 8452, 9001, 9999])
            .map(|n| format!("\x1b[?{n}$p")),
    );
    for query in [
        "4;1;?",
        "10;?",
        "11;?",
        "12;?",
        "17;?",
        "19;?",
        "52;c;?",
        "99;i=1:p=?;",
    ] {
        questions.extend([format!("\x1b]{query}\x07"), format!("\x1b]{query}\x1b\\")]);
    }
    questions.extend(["\x1bZ", "\x1bP$qm\x1b\\", "\x1bP+q544e\x1b\\", "\x05"].map(String::from));
    // Programs send a question that every terminal answers after others.
    questions.extend(["\x1bP$qm\x1b\\\x1b[c", "\x1bP+q544e\x1b\\\x1b[c"].map(String::from));
    questions.push("\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\".into());
    for question in questions {
        let [a, g] = [Engine::Alacritty, Engine::Ghostty].map(|engine| {
            let (mut screen, replies) = engine.open(Size(20, 6)).unwrap();
            screen.advance(question.as_bytes());
            String::from_utf8(replies.queue.take().into()).unwrap()
        });
        assert!(a.is_empty() || !g.is_empty(), "{question:?}: {a:?}");
    }
}

/// Each mark and each picture stands beside its number, so a wrong row shows.
fn marks_behind_a_program<V: Vt>(seed: u64) -> (usize, usize) {
    let mut random = Random(seed);
    let size = Size(20 + random.below(80) as u16, 5 + random.below(30) as u16);
    let replies = Replies {
        colors: Default::default(),
        title: Default::default(),
        queue: Default::default(),
        size: Rc::new(std::cell::Cell::new(size)),
    };
    let mut screen = Emulator::<V>::open(size, replies).unwrap();
    let mut lines = 5 + random.below(60);
    if random.below(20) == 0 {
        lines += 3000 + random.below(3000)
    }
    for i in 0..lines {
        let text = random.pick(&["", "text", "long text ", "宽宽宽 "]);
        let text = text.repeat(random.below(30));
        let picture = "\x1b_Ga=T,f=24,s=1,v=1,C=1,q=2;AAAA\x1b\\";
        let line = match random.below(4) {
            0 => format!("\x1b]133;A\x07${i} {text}"),
            1 => format!("{picture}#{i} {text}"),
            2 => text,
            _ => String::new(),
        };
        screen.advance(format!("{line}\r\n").as_bytes());
    }
    if random.below(3) == 0 {
        // A menu, and the cursor goes back up.
        let up = random.below(usize::from(size.1));
        screen.advance(format!("menu\x1b[{up}A\r").as_bytes());
    }
    let marks = |screen: &mut Emulator<V>| {
        let mut texts = Vec::new();
        let spots = screen.spots();
        let prompts = screen.facts.info.prompts.len();
        for (i, (y, _)) in spots.into_iter().enumerate() {
            let mut text = String::new();
            let mut y = y;
            loop {
                let mut wraps = false;
                screen.vt.rows(y..y + 1, &mut |_, row| {
                    row.push_to(&mut text);
                    wraps = row.wraps;
                    false
                });
                if !wraps || text.contains(' ') {
                    break;
                }
                y += 1;
            }
            let name = text.split(' ').next().unwrap().to_owned();
            assert!(
                name.starts_with(if i < prompts { '$' } else { '#' }),
                "{seed}: {text}"
            );
            texts.push(name);
        }
        texts
    };
    let before = marks(&mut screen);
    screen.advance(b"\x1b[?1049h\x1b[Hprogram");
    for _ in 0..1 + random.below(4) {
        match random.below(12) {
            0 => screen.advance(b"\x1b[?7l"),
            1 => screen.advance(b"\x1b[?7h"),
            2 => screen.advance(b"\x1b[?47h"),
            3 => screen.advance(b"\x1b[?1047l\x1b[?1047h"),
            4 => screen.advance("\n".repeat(random.below(50)).as_bytes()),
            _ => {
                let size = Size(2 + random.below(110) as u16, 2 + random.below(40) as u16);
                screen.resize(size).unwrap()
            }
        }
    }
    screen.advance(b"\x1b[?1049l");
    let after = marks(&mut screen);
    let mut rest = before.iter();
    for mark in &after {
        assert!(rest.any(|old| old == mark), "{seed}: {mark} of {before:?}");
    }
    (before.len(), after.len())
}

#[test]
fn a_mark_behind_a_full_screen_program_is_right_or_gone() {
    let (mut before, mut after) = (0, 0);
    for seed in seeds() {
        let mut add = |(old, new)| (before, after) = (before + old, after + new);
        add(marks_behind_a_program::<Alacritty>(seed));
        #[cfg(feature = "ghostty")]
        add(marks_behind_a_program::<crate::ghostty::Ghostty>(seed));
    }
    eprintln!("{after} of {before} marks are left");
    assert!(after > before / 10);
}
