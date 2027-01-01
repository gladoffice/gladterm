use super::super::{Engine, Frame, Replies, Screen, Size, tests::ENGINES};
use super::*;
use crate::terminal::{Animation, Play, Step};
use base64::Engine as _;

fn open(engine: Engine, cols: u16, rows: u16) -> (Box<dyn Screen>, Replies) {
    engine.open(Size(cols, rows)).unwrap()
}

fn frame(screen: &mut Box<dyn Screen>) -> Frame {
    screen.frame(1, None).unwrap()
}

fn answers(replies: &Replies) -> String {
    let bytes: Vec<u8> = replies.queue.borrow_mut().drain(..).collect();
    String::from_utf8(bytes).unwrap()
}

/// Rows of one color, `bands` times six pixels high.
fn sixel(width: u32, bands: usize) -> String {
    let rows = vec![format!("!{width}~"); bands].join("-");
    format!("\x1bPq\"1;1;{width};{}#1;2;100;0;0{rows}\x1b\\", bands * 6)
}

#[test]
fn a_sixel_picture_moves_the_cursor_like_a_vt340() {
    for &engine in ENGINES {
        // 40 pixels are three rows. The last band starts in the second.
        for (mode, cursor) in [("", (2, 2)), ("\x1b[?8452h", (5, 2))] {
            for split in [false, true] {
                let (mut screen, _) = open(engine, 20, 6);
                let output = format!("{mode}\r\n>>{}", sixel(20, 7));
                let step = if split { 1 } else { output.len() };
                for part in output.as_bytes().chunks(step) {
                    screen.advance(part);
                }
                let frame = frame(&mut screen);
                assert_eq!(frame.cursor, Some((cursor.0, 2 + 36 / 19 - 1)));
                assert_eq!(cursor.1, 2);
                let [image] = &frame.terminal.images[..] else {
                    panic!("{:?}", frame.terminal.images)
                };
                assert_eq!((image.x, image.y, image.cols, image.rows), (2, 1, 3, 3));
                assert_eq!((image.width, image.height, image.format), (20, 42, SIXEL));
                let view = image.view();
                assert_eq!(view.part, [0., 0., 20., 42.]);
                assert_eq!(view.area, [0., 0., 20. / 9., 42. / 19.]);
                assert_eq!(frame.pictures.len(), 1);
                assert!(frame.pictures[0].1.starts_with("q\"1;1;20;42#1;2"));
            }
        }
    }
}

#[test]
fn a_sixel_picture_scrolls_and_leaves_with_its_rows() {
    for &engine in ENGINES {
        let (mut screen, _) = open(engine, 20, 4);
        screen.advance(format!("\r\n\r\n\r\n{}", sixel(9, 10)).as_bytes());
        // Four rows are needed, so the screen moved up by three.
        let now = frame(&mut screen);
        assert_eq!(now.history, 3);
        assert_eq!(
            (now.terminal.images[0].y, now.terminal.images[0].rows),
            (0, 4)
        );
        screen.advance(b"\r\n\r\n");
        let now = frame(&mut screen);
        let image = &now.terminal.images[0];
        // Only the lower half is still visible.
        assert_eq!((image.y, image.rows), (0, 3));
        assert_eq!(image.view().part, [0., 19., 9., 41.]);
        screen.scroll(1);
        assert_eq!(frame(&mut screen).terminal.images[0].view().part[1], 0.);
        screen.scroll(i32::MIN);

        // Text replaces what it covers. Copied text never contains the cells.
        screen.advance(b"\x1b[2;1HX");
        let now = frame(&mut screen);
        assert_eq!(now.terminal.images.len(), 2);
        assert_eq!(now.lines[1][0].1, "X");
        assert!(now.lines[0].is_empty());
        let history = serde_json::to_string(&screen.transcript().unwrap()).unwrap();
        assert!(!history.contains('\u{10E000}'));

        screen.advance(b"\x1b[2J\x1b[H\x1b[3J");
        assert!(frame(&mut screen).pictures.is_empty());
    }
}

fn emulator<V: Vt>() -> Emulator<V> {
    let replies = Replies {
        colors: Default::default(),
        title: Default::default(),
        queue: Default::default(),
        size: Rc::new(std::cell::Cell::new(Size(20, 4))),
    };
    Emulator::open(Size(20, 4), replies).unwrap()
}

fn unused_pictures<V: Vt>() {
    let mut vt = emulator::<V>();
    vt.advance(sixel(9, 1).as_bytes());
    vt.advance(&[b'\n'; 100]);
    assert!(!vt.sweep());
    vt.advance(&[b'\n'; 5000]);
    assert!(!vt.compact_if_idle(1) && vt.graphics.files.len() == 1);
    assert!(vt.compact_if_idle(1) && vt.graphics.files.is_empty());

    // A video frees each picture when the next one covers it.
    for _ in 0..100 {
        vt.advance(b"\x1b[H");
        vt.advance(sixel(30, 3).as_bytes());
        assert_eq!(vt.graphics.files.len(), 1);
    }
    // The alternate screen neither shows nor keeps pictures of the other one.
    vt.advance(b"\x1b[?1049h\x1b[H");
    vt.advance(sixel(30, 3).as_bytes());
    assert!(!vt.sweep() && vt.graphics.files.len() == 2);
    assert_eq!(vt.frame(1, None).unwrap().pictures.len(), 1);
    vt.advance(b"\x1b[?1049l");
    assert_eq!(vt.graphics.files.len(), 1);
    vt.clear_scrollback().unwrap();
    assert_eq!(vt.graphics.files.len(), 1);
    vt.advance(b"\x1bc");
    assert!(vt.graphics.files.is_empty());

    // Many pictures replace the oldest ones.
    for _ in 0..200 {
        vt.advance((sixel(9, 1) + "\r\n").as_bytes());
    }
    assert_eq!(vt.graphics.files.len(), FILES);

    // One piece of output searches the history only once.
    let many = (sixel(9, 1) + "\r\n").repeat(200);
    let held = format!("\x1b[?2026h{many}");
    for (output, searches) in [(&many, 1), (&many, 1), (&held, 0)] {
        let before = vt.graphics.searches;
        vt.advance(output.as_bytes());
        assert_eq!(vt.graphics.searches - before, searches);
        assert_eq!(vt.graphics.files.len(), FILES);
    }
    let before = vt.graphics.searches;
    vt.flush();
    vt.advance(b"");
    assert_eq!(vt.graphics.searches - before, 1);
    // The newest pictures are the ones that stay.
    let shown = vt.frame(1, None).unwrap().terminal.images.len();
    assert_eq!(shown, 3);
}

fn pictures_in_parts<V: Vt>() {
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01".to_vec();
    png.resize(64, 0);
    let png = BASE64_STANDARD.encode(png);
    let start = "\x1b]1337;MultipartFile=inline=1;size=64;width=3\x07";
    let part = |data: &str| format!("\x1b]1337;FilePart={data}\x07");
    let end = "\x1b]1337;FileEnd\x07";
    let mut parts = String::new();
    for data in png.as_bytes().chunks(20) {
        parts += &part(str::from_utf8(data).unwrap());
    }
    let shown = |vt: &mut Emulator<V>, output: &str| {
        vt.advance(output.as_bytes());
        let images = vt.frame(1, None).unwrap().terminal.images;
        images.iter().map(|i| i.cols).collect::<Vec<_>>()
    };
    let mut vt = emulator::<V>();
    for byte in format!("{start}{parts}").bytes() {
        vt.advance(&[byte]);
    }
    assert!(shown(&mut vt, "").is_empty());
    assert_eq!(shown(&mut vt, end), [3]);
    assert_eq!(shown(&mut vt, &format!("{parts}{end}")), [3]);
    // A download is no picture.
    let file = "\x1b]1337;MultipartFile=size=64\x07";
    assert_eq!(shown(&mut vt, &format!("{file}{parts}{end}")), [3]);

    // An unfinished one goes with the next one, a reset or an idle minute.
    let mut vt = emulator::<V>();
    let cut = format!("{start}{}", part("AAAA"));
    assert!(shown(&mut vt, &format!("{cut}\x1bc{parts}{end}")).is_empty());
    vt.advance(cut.as_bytes());
    assert!(!vt.compact_if_idle(1) && vt.graphics.parts.is_some());
    assert!(vt.compact_if_idle(1) && vt.graphics.parts.is_none());
    assert_eq!(shown(&mut vt, &format!("{cut}{start}{parts}{end}")), [3]);

    // An unfinished Kitty picture takes nothing from the next one of iTerm2.
    let mut vt = emulator::<V>();
    let kitty = "\x1b_Ga=T,f=24,s=1,v=1,c=9,q=2,m=1;AAAA\x1b\\";
    vt.advance(kitty.as_bytes());
    assert!(!vt.compact_if_idle(1) && vt.graphics.partial.is_some());
    assert!(vt.compact_if_idle(1) && vt.graphics.partial.is_none());
    assert_eq!(shown(&mut vt, &format!("{kitty}{start}{parts}{end}")), [3]);

    // Nor from the next one of Kitty, whether that comes in one piece or in two.
    let whole = "\x1b_Ga=T,f=24,s=1,v=1,c=5,q=2;AAAA\x1b\\";
    let half = "\x1b_Ga=T,f=24,s=1,v=1,c=5,q=2,m=1;AA\x1b\\\x1b_Gm=0;AA\x1b\\";
    for next in [whole, half] {
        let mut vt = emulator::<V>();
        assert_eq!(shown(&mut vt, &format!("{kitty}{next}")), [5]);
    }

    // All parts together have the limit of one picture.
    let mut vt = emulator::<V>();
    vt.advance(start.as_bytes());
    let large = part(&"A".repeat(1024 * 1024));
    for _ in 0..MAX_DATA / (1024 * 1024) {
        vt.advance(large.as_bytes());
    }
    assert_eq!(vt.graphics.parts.as_ref().unwrap().1.len(), MAX_DATA);
    vt.advance(part("A").as_bytes());
    assert!(vt.graphics.parts.is_none());
}

#[test]
fn iterm_pictures_have_the_size_that_a_program_asks_for() {
    // 90 by 38 pixels are ten columns and two rows.
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x5a\0\0\0\x26".to_vec();
    png.resize(64, 0);
    let png = BASE64_STANDARD.encode(png);
    for &engine in ENGINES {
        for (size, cells, area) in [
            ("width=auto", (10, 2), [10., 2.]),
            ("width=50%", (20, 4), [20., 4.]),
            ("width=46px", (6, 2), [46. / 9., 46. * 38. / 90. / 19.]),
            ("width=9px;height=9px", (1, 1), [1., 0.2]),
            ("height=10%", (5, 1), [5., 1.]),
            ("width=20;height=2", (20, 2), [10., 2.]),
            (
                "width=20;height=2;preserveAspectRatio=0",
                (20, 2),
                [20., 2.],
            ),
        ] {
            let (mut screen, _) = open(engine, 40, 10);
            screen.advance(format!("\x1b]1337;File=inline=1;{size}:{png}\x07").as_bytes());
            let image = &frame(&mut screen).terminal.images[0];
            assert_eq!((image.cols, image.rows), cells, "{size}");
            let [_, _, width, height] = image.view().area;
            let near = |a: f32, b: f32| (a - b).abs() < 0.01;
            assert!(near(width, area[0]) && near(height, area[1]), "{size}");
        }
        // Five columns are left. Kitty pictures are cut there instead.
        for (size, area) in [
            ("width=auto", [5., 1.]),
            ("width=10;height=4", [5., 1.]),
            ("width=10;height=4;preserveAspectRatio=0", [5., 2.]),
        ] {
            let (mut screen, _) = open(engine, 40, 10);
            screen.advance(format!("\x1b[36G\x1b]1337;File=inline=1;{size}:{png}\x07").as_bytes());
            let image = &frame(&mut screen).terminal.images[0];
            assert_eq!((image.x, image.cols), (35, 5), "{size}");
            assert_eq!(image.view().area[2..], area, "{size}");
        }
        // 20 pixels need two rows, but only one after the picture shrinks.
        let (mut screen, _) = open(engine, 40, 10);
        let size = "width=10;height=20px;preserveAspectRatio=0";
        screen.advance(format!("\x1b[35G\x1b]1337;File=inline=1;{size}:{png}\x07").as_bytes());
        let now = frame(&mut screen);
        let image = &now.terminal.images[0];
        assert_eq!((image.cols, image.rows), (6, 1));
        assert_eq!(now.cursor.unwrap().1, 0);
        // 17 rows shrink to exactly three, whatever the rounding.
        let (mut screen, _) = open(engine, 40, 10);
        let size = "width=17;height=17";
        screen.advance(format!("\x1b[38G\x1b]1337;File=inline=1;{size}:{png}\x07").as_bytes());
        let image = &frame(&mut screen).terminal.images[0];
        assert_eq!((image.cols, image.rows), (3, 3));
        // The same without a height. 45 by 19 pixels are one row.
        let (mut screen, _) = open(engine, 40, 10);
        screen.advance(format!("\x1b[36G\x1b]1337;File=inline=1;width=9:{png}\x07").as_bytes());
        let image = &frame(&mut screen).terminal.images[0];
        assert_eq!((image.cols, image.rows), (5, 1));
    }
}

#[test]
fn iterm_pictures_arrive_in_parts() {
    pictures_in_parts::<crate::screen::Alacritty>();
    #[cfg(feature = "ghostty")]
    pictures_in_parts::<crate::ghostty::Ghostty>();
}

#[test]
fn a_prompt_behind_other_text_stays_with_it_in_a_new_width() {
    for &engine in ENGINES {
        let (mut screen, _) = open(engine, 80, 24);
        // The output before the prompt has no line break at its end.
        screen.advance(format!("{}\x1b]133;A\x07$ command", "x".repeat(50)).as_bytes());
        for (cols, before) in [(40, 10), (20, 10), (60, 50), (80, 50)] {
            screen.resize(Size(cols, 24)).unwrap();
            screen.scroll(99);
            let now = frame(&mut screen);
            let prompts = &now.terminal.prompts;
            assert_eq!(prompts.len(), 1, "{engine:?} {cols}");
            let row = now.lines[prompts[0] as usize][0].1.as_str();
            let (text, prompt) = row.split_once('$').unwrap_or_default();
            assert_eq!(text, "x".repeat(before), "{engine:?} {cols}");
            assert!(prompt.starts_with(" comm"), "{engine:?} {cols}");
        }
        // Behind text that fills its row exactly.
        let (mut screen, _) = open(engine, 80, 24);
        screen.advance(format!("{}\x1b]133;A\x07$ command", "x".repeat(80)).as_bytes());
        screen.resize(Size(40, 24)).unwrap();
        screen.scroll(99);
        let now = frame(&mut screen);
        let row = &now.lines[now.terminal.prompts[0] as usize];
        assert!(row[0].1.starts_with("$ command"), "{engine:?}");
    }
}

#[test]
fn prompts_and_pictures_stay_with_their_text_in_a_new_width() {
    for &engine in ENGINES {
        let (mut screen, _) = open(engine, 80, 24);
        screen.advance(b"\x1b]133;A\x07$ first\r\n");
        screen.advance(("x".repeat(60) + "\r\n").repeat(100).as_bytes());
        screen.advance(b"\x1b]133;A\x07$ second\r\n");
        let picture = kitty("a=T,C=1,q=2", 1, 1);
        // Beside a word, far to its right, and behind a line that will wrap.
        screen.advance(format!("word{picture}\r\n").as_bytes());
        screen.advance(format!("far\x1b[61G{picture}\r\n").as_bytes());
        screen.advance(format!("{}{picture}\r\n1\r\n2\r\n3\r\n", "y".repeat(50)).as_bytes());
        for (cols, last) in [
            (40, (10, "y")),
            (30, (20, "y")),
            (100, (50, "y")),
            (80, (50, "y")),
        ] {
            screen.resize(Size(cols, 24)).unwrap();
            let now = frame(&mut screen);
            let starts = |y: i32| now.lines[y as usize][0].1.as_str();
            let prompts = &now.terminal.prompts;
            assert_eq!(prompts.len(), 2, "{engine:?} {cols}");
            assert!(
                starts(prompts[1]).starts_with("$ second"),
                "{engine:?} {cols}"
            );
            let images = &now.terminal.images;
            let places: Vec<_> = images.iter().map(|i| (i.x, &starts(i.y)[..1])).collect();
            assert_eq!(places, [(4, "w"), (60, "f"), last], "{engine:?} {cols}");
            screen.scroll(i32::MAX);
            let top = frame(&mut screen);
            assert_eq!(top.terminal.prompts[0], 0, "{engine:?} {cols}");
            assert!(top.lines[0][0].1.starts_with("$ first"));
            screen.scroll(i32::MIN);
        }
        // Nobody knows the rows behind a full-screen program.
        screen.advance(b"\x1b[?1049h");
        screen.resize(Size(60, 24)).unwrap();
        screen.advance(b"\x1b[?1049l");
        let now = frame(&mut screen);
        assert!(now.terminal.prompts.is_empty() && now.terminal.images.is_empty());
    }
}

#[test]
fn prompts_and_pictures_stay_when_a_smaller_screen_cuts_a_menu() {
    for &engine in ENGINES {
        let (mut screen, _) = open(engine, 80, 24);
        screen.advance(("x".repeat(60) + "\r\n").repeat(30).as_bytes());
        screen.advance(format!("word{}\r\n", kitty("a=T,C=1,q=2", 1, 1)).as_bytes());
        screen.advance(b"\x1b]133;A\x07$ command");
        // The menu ends in the last row, and the cursor goes back to the prompt.
        screen.advance(format!("{}\x1b[6A\x1b[10G", "\r\nmenu".repeat(6)).as_bytes());
        let last = screen.text().place().last;
        screen.text().give(last);
        screen.resize(Size(40, 20)).unwrap();
        let now = frame(&mut screen);
        let starts = |y: i32| now.lines[y as usize][0].1.as_str();
        assert_eq!(now.terminal.prompts.len(), 1, "{engine:?}");
        assert!(
            starts(now.terminal.prompts[0]).starts_with("$ command"),
            "{engine:?}"
        );
        assert!(
            starts(now.terminal.images[0].y).starts_with("word"),
            "{engine:?}"
        );
    }
}

#[test]
fn prompts_and_pictures_leave_with_the_rows_that_a_shorter_screen_cuts() {
    for &engine in ENGINES {
        let (mut screen, _) = open(engine, 20, 10);
        let picture = kitty("a=T,C=1,q=2", 1, 1);
        screen.advance(format!("\x1b]133;A\x07$ {picture}\x1b[8H").as_bytes());
        screen.advance(format!("\x1b]133;A\x07$ {picture}\x1b[H").as_bytes());
        for rows in [4, 10] {
            screen.resize(Size(20, rows)).unwrap();
            let now = frame(&mut screen).terminal;
            assert_eq!(now.prompts, [0], "{engine:?} {rows}");
            let places: Vec<_> = now.images.iter().map(|i| (i.x, i.y)).collect();
            assert_eq!(places, [(2, 0)], "{engine:?} {rows}");
        }
    }
}

#[test]
fn unused_sixel_pictures_are_freed_with_the_scrollback() {
    unused_pictures::<crate::screen::Alacritty>();
    #[cfg(feature = "ghostty")]
    unused_pictures::<crate::ghostty::Ghostty>();
}

#[test]
fn pictures_sent_ahead_replace_the_oldest_ones() {
    for &engine in ENGINES {
        let (mut screen, replies) = open(engine, 20, 6);
        for id in 1..=FILES {
            screen.advance((kitty(&format!("a=T,q=2,i={id}"), 1, 1) + "\r\n").as_bytes());
        }
        // Nothing shows these two before both have arrived.
        screen.advance(b"\x1b[?1049h");
        for id in [101, 102] {
            screen.advance(kitty(&format!("a=t,q=1,i={id}"), 1, 1).as_bytes());
        }
        for (id, answer) in [
            (101, "OK"),
            (102, "OK"),
            (1, "ENOENT:image"),
            (2, "ENOENT:image"),
            (3, "OK"),
        ] {
            screen.advance(format!("\x1b_Ga=p,i={id}\x1b\\").as_bytes());
            assert_eq!(answers(&replies), format!("\x1b_Gi={id};{answer}\x1b\\"));
        }
    }
}

#[test]
fn a_picture_of_a_full_screen_program_leaves_with_its_row() {
    for &engine in ENGINES {
        // The cursor at the bottom moves the rows up, one at the top cuts them.
        for (cursor, rows, places) in [(1, 4, vec![]), (10, 4, vec![1]), (10, 2, vec![])] {
            for cols in [20, 15] {
                let (mut screen, _) = open(engine, 20, 10);
                let picture = kitty("a=T,C=1,q=2", 1, 1);
                let text = format!("\x1b[?1049h\x1b[8H{picture}\x1b[{cursor}H");
                screen.advance(text.as_bytes());
                for rows in [rows, 10] {
                    screen.resize(Size(cols, rows)).unwrap();
                    let images = frame(&mut screen).terminal.images;
                    let now: Vec<_> = images.iter().map(|i| i.y).collect();
                    assert_eq!(now, places, "{engine:?} {cursor} {cols}x{rows}");
                }
            }
        }
    }
}

#[test]
fn a_narrower_screen_cuts_a_sixel_picture() {
    for &engine in ENGINES {
        let (mut screen, _) = open(engine, 20, 5);
        screen.advance((sixel(135, 6) + "\r\nend").as_bytes());
        for (cols, wide) in [(10, 90.), (20, 90.)] {
            screen.resize(Size(cols, 5)).unwrap();
            let frame = frame(&mut screen);
            assert_eq!(frame.terminal.images.len(), 1);
            assert_eq!(frame.terminal.images[0].view().part, [0., 0., wide, 36.]);
            assert_eq!(frame.lines[2][0].1, "end");
        }
    }
}

#[test]
#[cfg(feature = "ghostty")]
fn a_right_margin_cuts_a_sixel_picture() {
    let (mut screen, _) = open(Engine::Ghostty, 20, 5);
    screen.advance(b"\x1b[?69h\x1b[3;10s\x1b[2;8H");
    screen.advance(sixel(90, 6).as_bytes());
    let cut = frame(&mut screen);
    let images: Vec<_> = cut.terminal.images.iter().collect();
    assert_eq!(images.len(), 1);
    assert_eq!((images[0].x, images[0].y), (7, 1));
    assert_eq!(images[0].view().part, [0., 0., 27., 36.]);
    // Beyond the margin the whole picture fits.
    screen.advance(b"\x1b[2J\x1b[1;12H");
    screen.advance(sixel(45, 1).as_bytes());
    let whole = frame(&mut screen);
    assert_eq!(whole.terminal.images[0].view().part, [0., 0., 45., 6.]);
}

#[test]
fn fixed_sixel_pictures_neither_scroll_nor_move_the_cursor() {
    for &engine in ENGINES {
        let (mut screen, replies) = open(engine, 20, 3);
        screen.advance(b"\x1b[?80h\x1b[?80$p\x1b[2;5H");
        screen.advance(sixel(9, 20).as_bytes());
        let now = frame(&mut screen);
        assert_eq!((now.cursor, now.history), (Some((4, 1)), 0));
        assert_eq!(
            (now.terminal.images[0].x, now.terminal.images[0].rows),
            (0, 3)
        );
        screen.advance(b"\x1b[?80l\x1b[?80$p\x1b[?8452$p\x1b[?1070$p");
        assert_eq!(
            answers(&replies),
            "\x1b[?80;1$y\x1b[?80;2$y\x1b[?8452;2$y\x1b[?1070;3$y"
        );
    }
}

#[test]
fn programs_learn_about_sixel_and_its_limits() {
    for &engine in ENGINES {
        let (mut screen, replies) = open(engine, 80, 24);
        for (query, answer) in [
            ("\x1b[c", "\x1b[?62;4;22c"),
            ("\x1b[0c", "\x1b[?62;4;22c"),
            ("\x1b[16t", "\x1b[6;19;9t"),
            ("\x1b[14t", "\x1b[4;456;720t"),
            ("\x1b[?1;1;0S", "\x1b[?1;0;1024S"),
            ("\x1b[?1;4S", "\x1b[?1;0;1024S"),
            ("\x1b[?1;3;256S", "\x1b[?1;3S"),
            ("\x1b[?2;1;0S", "\x1b[?2;0;720;456S"),
            ("\x1b[?2;4;0S", "\x1b[?2;0;2896;2896S"),
            ("\x1b[?2;9S", "\x1b[?2;2S"),
            ("\x1b[?3;1S", "\x1b[?3;1S"),
            ("\x1b[?S", "\x1b[?0;1S"),
        ] {
            screen.advance(query.as_bytes());
            assert_eq!(answers(&replies), answer, "{query:?}");
        }
    }
}

#[test]
fn sixel_colors_repeats_and_pixel_shapes_are_exact() {
    use crate::sixel::{Shape, decode, measure, transparent};
    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];
    const NONE: [u8; 4] = [0; 4];
    let draw = |data: &str| {
        let (shape, pixels) = decode(data.as_bytes()).unwrap();
        let rows: Vec<Vec<[u8; 4]>> = pixels
            .chunks(shape.width as usize * 4)
            .map(|row| row.as_chunks().0.to_vec())
            .collect();
        (shape, rows)
    };
    // `@` is the top pixel, `A` the second one and `~` all six.
    let (shape, rows) = draw("9;1q#1;2;100;0;0!2@$#2;1;0;50;100?\r\n!2A-#1@");
    assert_eq!((shape.width, shape.height, shape.band), (3, 7, 6));
    assert_eq!(rows[0], [RED, RED, NONE]);
    assert_eq!(rows[1], [NONE, BLUE, BLUE]);
    assert_eq!(rows[6], [RED, NONE, NONE]);
    // The declared size counts, and later pixels can go beyond it.
    let (shape, rows) = draw("q\"3;1;2;5#1;2;100;0;0@@@");
    assert_eq!((shape.width, shape.height), (3, 5));
    assert_eq!((rows[2][2], rows[3][0]), (RED, NONE));
    // Without a declaration, pixels are twice as tall as wide.
    assert_eq!(measure(b"0;0;0q~").unwrap().height, 12);
    assert_eq!(measure(b"7q~").unwrap().height, 6);
    // Later raster attributes cannot change drawn pixels.
    assert_eq!(measure(b"9q~\"5;1;99;99~").unwrap().height, 6);
    assert_eq!(draw("9q#1025;2;0;0;100~#1~").1[0], [BLUE, BLUE]);
    assert!(transparent(b"0;1;0q~") && !transparent(b"q0;1") && !transparent(b"1;0q"));

    let empty = Some(Shape {
        width: 0,
        height: 0,
        band: 0,
    });
    for data in ["q", "q?", "q!!!##\"\"$$", "q\"1;1;0;0", "q\u{1}\u{2}é"] {
        assert_eq!(measure(data.as_bytes()), empty, "{data:?}");
    }
    for data in [
        "q!99999999999~".to_owned(),
        "q\"1;1;8192;8192".into(),
        "q\"1;1;99999999999;1".into(),
        "q\"99999;1;1;1~".into(),
        format!("9q{}", "-".repeat(1400)),
        // Painting the same pixels again and again.
        format!("9q{}", "!8192~$".repeat(1000)),
        "no header".into(),
    ] {
        assert!(measure(data.as_bytes()).is_none(), "{data:.20}");
        assert!(decode(data.as_bytes()).is_none());
    }
}

#[test]
fn broken_and_endless_strings_never_reach_the_text() {
    for &engine in ENGINES {
        let (mut screen, _) = open(engine, 20, 4);
        // Other device control strings are ignored, whatever they contain.
        screen.advance(b"a\x1bP$qm\x07q\x1b\\b\x1bP+q544e\x1b\\c\x1bPq~~\x18d\x1bP1;2\x1b\\e");
        let now = frame(&mut screen);
        assert_eq!(now.lines[0][0].1, "abcde");
        assert!(now.pictures.is_empty());
        for _ in 0..800 {
            screen.advance(&[b'~'; 16384]);
        }
        screen.advance(b"\x1bc\x1bPq");
        for _ in 0..800 {
            screen.advance(&[b'~'; 16384]);
        }
        screen.advance(b"\x1b\\ok");
        let now = frame(&mut screen);
        assert_eq!(now.lines[0][0].1, "ok");
        assert!(now.pictures.is_empty());
    }
}

const RGB: &str = "/wAA";

/// A picture of `w` times `h` red pixels.
fn kitty(keys: &str, w: usize, h: usize) -> String {
    format!("\x1b_G{keys},f=24,s={w},v={h};{}\x1b\\", RGB.repeat(w * h))
}

#[test]
fn placeholders_show_parts_of_a_picture_and_copy_as_spaces() {
    for &engine in ENGINES {
        let (mut screen, replies) = open(engine, 20, 6);
        // 36 by 38 pixels fill four columns and two rows.
        screen.advance(kitty("a=T,U=1,i=42,p=7,c=4,r=2", 36, 38).as_bytes());
        assert_eq!(answers(&replies), "\x1b_Gi=42,p=7;OK\x1b\\");
        let now = frame(&mut screen);
        assert_eq!(now.cursor, Some((0, 0)));
        assert!(now.terminal.images.is_empty() && now.pictures.is_empty());
        let p = '\u{10EEEE}';
        // All marks, only the row, and none at all mean the same.
        let rows = [
            format!("{p}\u{305}\u{305}{p}\u{305}\u{30D}{p}{p}"),
            format!("{p}\u{30D}{p}{p}\u{30D}{p}\u{30D}"),
        ];
        let text = format!(
            "a\x1b[38;5;42m{}\x1b[39mb\r\n \x1b[38;2;0;0;42m{}\x1b[m",
            rows[0], rows[1]
        );
        for byte in text.as_bytes() {
            screen.advance(&[*byte]);
        }
        let now = frame(&mut screen);
        let [image] = &now.terminal.images[..] else {
            panic!("{:?}", now.terminal.images)
        };
        assert_eq!((image.x, image.y, image.cols, image.rows), (1, 0, 4, 2));
        assert_eq!(image.view().part, [0., 0., 36., 38.]);
        assert_eq!(now.pictures.len(), 1);
        assert_eq!(now.lines[0].len(), 1);
        assert_eq!(now.lines[0][0].1, "a    b");
        assert!(now.lines[1].is_empty());
        let text = serde_json::to_value(screen.transcript().unwrap()).unwrap();
        assert_eq!(text["lines"][0][1], "a    b");
        assert_eq!(text["lines"][1][1], "");

        // One cell in the middle, then a picture that does not exist.
        screen.advance(format!("\x1b[2J\x1b[H\x1b[38;5;42;58;5;7m{p}\u{30D}\u{30E}").as_bytes());
        screen.advance(format!(" \x1b[58;5;8m{p} \x1b[38;5;9;59m{p}").as_bytes());
        let now = frame(&mut screen);
        assert_eq!(now.terminal.images.len(), 1);
        assert_eq!(now.terminal.images[0].view().part, [18., 19., 9., 19.]);

        // Only deleting by name reaches these.
        screen.advance(b"\x1b_Ga=d\x1b\\\x1b_Ga=d,d=A\x1b\\");
        assert_eq!(frame(&mut screen).terminal.images.len(), 1);
        screen.advance(b"\x1b_Ga=d,d=I,i=42\x1b\\");
        assert!(frame(&mut screen).terminal.images.is_empty());
    }
}

#[test]
fn placeholders_keep_proportions_and_use_large_ids() {
    for &engine in ENGINES {
        let (mut screen, _) = open(engine, 20, 6);
        let id = 42 + (2 << 24);
        // A square in four by two cells of 9 by 19 pixels leaves room above.
        screen.advance(kitty(&format!("a=t,q=2,i={id}"), 10, 10).as_bytes());
        screen.advance(format!("\x1b_Ga=p,U=1,q=2,i={id},c=4,r=2\x1b\\").as_bytes());
        let p = '\u{10EEEE}';
        screen.advance(format!("\x1b[38;5;42m{p}\u{305}\u{305}\u{30E}{p}{p}{p}").as_bytes());
        let image = frame(&mut screen).terminal.images[0].clone();
        assert_eq!((image.cols, image.rows), (4, 1));
        let view = image.view();
        assert_eq!(view.area, [0., 1. / 19., 4., 18. / 19.]);
        assert_eq!(view.part, [0., 0., 10., 5.]);
        // Every mark of the table must be a combining character for the grid.
        for (n, mark) in cells_digits().into_iter().enumerate() {
            let cell = format!("\x1b[2J\x1b[H\x1b[38;5;1m{p}{mark}");
            screen.advance(cell.as_bytes());
            assert_eq!(frame(&mut screen).cursor, Some((1, 0)), "{n}");
        }
    }
}

fn cells_digits() -> Vec<char> {
    cells::DIGITS
        .iter()
        .map(|c| char::from_u32(*c).unwrap())
        .collect()
}

#[test]
fn parts_and_offsets_of_kitty_pictures() {
    for &engine in ENGINES {
        let (mut screen, replies) = open(engine, 40, 10);
        screen.advance(kitty("a=t,i=1", 40, 40).as_bytes());
        let mut view = |keys: &str| {
            screen.advance(format!("\x1b_Ga=p,i=1,p=1,C=1,{keys}\x1b\\").as_bytes());
            let image = frame(&mut screen).terminal.images[0].clone();
            (image.cols, image.rows, image.view())
        };
        let (cols, rows, all) = view("q=1");
        assert_eq!((cols, rows), (5, 3));
        assert_eq!(all.area, [0., 0., 40. / 9., 40. / 19.]);
        let (cols, rows, part) = view("x=10,y=20,w=9,h=100,X=3,Y=5");
        assert_eq!((cols, rows), (2, 2));
        assert_eq!(part.part, [10., 20., 9., 20.]);
        assert_eq!(part.area, [3. / 9., 5. / 19., 1., 20. / 19.]);
        let (cols, rows, wide) = view("c=20");
        assert_eq!((cols, rows), (20, 10));
        assert_eq!(wide.area, [0., 0., 20., 180. / 19.]);
        answers(&replies);
        screen.advance(b"\x1b_Ga=p,i=1,x=40\x1b\\\x1b_Ga=p,i=1,P=1\x1b\\\x1b_Ga=p,i=9\x1b\\");
        assert_eq!(
            answers(&replies),
            "\x1b_Gi=1;EINVAL:bounds\x1b\\\x1b_Gi=1;ENOTSUP:placement\x1b\\\x1b_Gi=9;ENOENT:image\x1b\\"
        );
    }
}

#[test]
fn deleting_by_place_number_and_range() {
    for &engine in ENGINES {
        let place = "\x1b[2;3H\x1b_Ga=p,i=1,C=1,c=2,r=2,z=5\x1b\\";
        for (keys, gone) in [
            ("d=c", false),
            ("d=p,x=4,y=3", true),
            ("d=p,x=5,y=3", false),
            ("d=q,x=3,y=2,z=4", false),
            ("d=q,x=3,y=2,z=5", true),
            ("d=x,x=4", true),
            ("d=y,y=1", false),
            ("d=z,z=5", true),
            ("d=n,I=3", true),
            ("d=n,I=4", false),
            ("d=r,x=1,y=1", true),
            ("d=r,x=2,y=9", false),
            ("d=??", false),
        ] {
            let (mut screen, _) = open(engine, 20, 6);
            screen.advance(kitty("a=t,I=3,q=2", 1, 1).as_bytes());
            screen.advance(place.as_bytes());
            screen.advance(format!("\x1b[H\x1b_Ga=d,{keys}\x1b\\").as_bytes());
            let shown = frame(&mut screen).terminal.images.len();
            assert_eq!(shown, usize::from(!gone), "{keys}");
            // Lowercase letters keep the data.
            screen.advance(b"\x1b_Ga=p,i=1,p=2\x1b\\");
            assert_eq!(frame(&mut screen).terminal.images.len(), shown + 1);
        }
    }
}

#[test]
fn feature_queries_name_what_works() {
    for &engine in ENGINES {
        let (mut screen, replies) = open(engine, 20, 6);
        for (query, answer) in [
            ("i=31,e=T,U=1,C=1", "i=31,e=T,U=1,C=1"),
            ("i=31,e=f,r=1,X=1,t=s", "i=31,e=f,r=1,X=1"),
            ("i=31,e=a,s=4,v=2,z=-1", "i=31,e=a,v=2,z=-1"),
            ("i=31,e=c", "i=31,e=c"),
            ("i=31,e=p,P=1,c=0", "i=31,e=p"),
            ("i=31,e=r", "i=31"),
        ] {
            screen.advance(format!("\x1b_Ga=q,{query}\x1b\\").as_bytes());
            assert_eq!(answers(&replies), format!("\x1b_G{answer};OK\x1b\\"));
        }
    }
}

#[test]
fn frames_reach_the_window_as_steps() {
    for &engine in ENGINES {
        let (mut screen, replies) = open(engine, 20, 6);
        screen.advance(kitty("a=T,i=5,q=1", 4, 4).as_bytes());
        let base = frame(&mut screen);
        assert!(base.terminal.animations.is_empty());
        // A frame can arrive in pieces, like a picture.
        screen.advance(b"\x1b_Ga=f,i=5,f=24,s=1,v=1,x=3,y=2,c=1,z=70,X=1,m=1;/w\x1b\\");
        screen.advance(b"\x1b_Ga=f,m=0;AA\x1b\\");
        screen.advance(kitty("a=f,i=5,r=2,Y=255,z=-1", 4, 4).as_bytes());
        screen.advance(b"\x1b_Ga=c,i=5,r=2,c=1,w=1,h=2,X=1,y=2\x1b\\");
        screen.advance(b"\x1b_Ga=a,i=5,r=1,z=50,s=3,v=3\x1b\\");
        assert_eq!(
            answers(&replies),
            "\x1b_Gi=5,r=2;OK\x1b\\\x1b_Gi=5,r=2;OK\x1b\\\x1b_Gi=5;OK\x1b\\"
        );
        let now = frame(&mut screen);
        let motion = &now.terminal.animations[0];
        assert_eq!(
            (motion.gaps.as_slice(), motion.play),
            (&[50, 0][..], Play::Looping)
        );
        assert_eq!((motion.loops, motion.steps.len()), (Some(2), 3));
        let step = |i: usize| -> (Step, String) {
            let (key, text) = &now.pictures[i + 1];
            assert_eq!(*key, motion.steps[i]);
            let (step, data) = text.split_once('\n').unwrap();
            (serde_json::from_str(step).unwrap(), data.into())
        };
        let draw = Step::Draw {
            frame: 1,
            base: Some(0),
            color: 0,
            at: (3, 2),
            format: 24,
            size: (1, 1),
            replace: true,
        };
        assert_eq!(step(0), (draw, "/wAA".into()));
        assert!(matches!(
            step(1).0,
            Step::Draw {
                frame: 1,
                color: 255,
                ..
            }
        ));
        let copy = Step::Copy {
            from: 1,
            to: 0,
            source: (1, 0),
            at: (0, 2),
            size: (1, 2),
            replace: false,
        };
        assert_eq!(step(2), (copy, String::new()));
        // A window that knows the picture receives only the steps.
        let wire = |base| -> serde_json::Value {
            let bytes = now.encode(base, true, true, true, None).unwrap();
            serde_json::from_slice(&bytes).unwrap()
        };
        assert_eq!(wire(Some(&base))["pictures"].as_array().unwrap().len(), 3);
        assert!(wire(Some(&now)).get("pictures").is_none());
        assert_eq!(wire(None)["pictures"].as_array().unwrap().len(), 4);

        screen.advance(b"\x1b_Ga=d,d=f,i=5,r=1\x1b\\");
        assert_eq!(frame(&mut screen).terminal.animations[0].gaps, [0]);
    }
}

#[test]
fn impossible_frames_are_refused() {
    for &engine in ENGINES {
        let (mut screen, replies) = open(engine, 20, 6);
        screen.advance(kitty("a=t,i=5,q=1", 4, 4).as_bytes());
        for (command, answer) in [
            (kitty("a=f,i=6", 1, 1), "\x1b_Gi=6;ENOENT:image\x1b\\"),
            (kitty("a=f,i=5,x=4", 1, 1), "\x1b_Gi=5;EINVAL:bounds\x1b\\"),
            (
                kitty("a=f,i=5,x=4294967295", 1, 1),
                "\x1b_Gi=5;EINVAL:bounds\x1b\\",
            ),
            (kitty("a=f,i=5,c=2", 1, 1), "\x1b_Gi=5;ENOENT:frame\x1b\\"),
            (
                "\x1b_Ga=f,i=5,f=24,s=2,v=2;AAAA\x1b\\".into(),
                "\x1b_Gi=5;EINVAL:dimensions\x1b\\",
            ),
            (
                "\x1b_Ga=c,i=5,r=1,c=2\x1b\\".into(),
                "\x1b_Gi=5;ENOENT:frame\x1b\\",
            ),
            (
                "\x1b_Ga=c,i=5,r=1,c=1\x1b\\".into(),
                "\x1b_Gi=5;EINVAL:overlap\x1b\\",
            ),
            (
                "\x1b_Ga=c,i=5,r=1,c=1,w=2,h=9\x1b\\".into(),
                "\x1b_Gi=5;EINVAL:bounds\x1b\\",
            ),
            (
                "\x1b_Ga=c,i=5,r=1,c=1,w=2,h=2,x=2\x1b\\".into(),
                "\x1b_Gi=5;OK\x1b\\",
            ),
            (
                "\x1b_Ga=a,i=6,s=3\x1b\\".into(),
                "\x1b_Gi=6;ENOENT:image\x1b\\",
            ),
            ("\x1b_Ga=a,i=5,c=9,r=9,z=9,s=9\x1b\\".into(), ""),
        ] {
            screen.advance(command.as_bytes());
            assert_eq!(answers(&replies), answer);
        }
        // The bytes of 1024 by 512 pixels fit twice.
        let (mut screen, replies) = open(engine, 20, 6);
        let (first, next) = (black("a=t,i=1"), black("a=f,i=1"));
        screen.advance(first.as_bytes());
        screen.advance(next.as_bytes());
        screen.advance(next.as_bytes());
        assert_eq!(
            answers(&replies),
            "\x1b_Gi=1;OK\x1b\\\x1b_Gi=1,r=2;OK\x1b\\\x1b_Gi=1;ENOSPC:frames\x1b\\"
        );
    }
}

/// Compressed, 1024 by 512 pixels.
fn black(keys: &str) -> String {
    let mut data = Vec::new();
    let mut zip = flate2::write::ZlibEncoder::new(&mut data, flate2::Compression::fast());
    std::io::Write::write_all(&mut zip, &vec![0; 1024 * 512 * 3]).unwrap();
    zip.finish().unwrap();
    let data = BASE64_STANDARD.encode(data);
    format!("\x1b_G{keys},o=z,f=24,s=1024,v=512;{data}\x1b\\")
}

#[test]
fn steps_have_a_limit_for_the_pixels_they_paint() {
    for &engine in ENGINES {
        let (mut screen, replies) = open(engine, 20, 6);
        screen.advance(black("a=t,q=1,i=1").as_bytes());
        let mut run = |command: &str| {
            screen.advance(command.as_bytes());
            answers(&replies)
        };
        // A new frame counts as its own pixels and those put on it.
        assert_eq!(run("\x1b_Ga=f,q=1,i=1,f=24,s=1,v=1;AAAA\x1b\\"), "");
        let copy = "\x1b_Ga=c,q=1,i=1,r=1,c=2\x1b\\";
        let side = 1024 * 512;
        for _ in 0..(WORK - side - 1) / side {
            assert_eq!(run(copy), "");
        }
        assert_eq!(run(copy), "\x1b_Gi=1;ENOSPC:frames\x1b\\");
        // A smaller step still fits, and removing a frame always does.
        assert_eq!(run("\x1b_Ga=c,q=1,i=1,r=1,c=2,w=9,h=9\x1b\\"), "");
        assert_eq!(run("\x1b_Ga=d,d=f,i=1,r=2\x1b\\"), "");
        // All pictures share the limit, so another animation needs the room.
        assert_eq!(run(&kitty("a=t,q=1,i=2", 1, 1)), "");
        assert_eq!(run("\x1b_Ga=p,q=1,i=1\x1b\\"), "");
        assert_eq!(run(&black("a=t,q=1,i=3")), "");
        assert_eq!(run("\x1b_Ga=f,q=1,i=3,f=24,s=1,v=1;AAAA\x1b\\"), "");
        assert_eq!(
            run("\x1b_Ga=p,q=1,i=1\x1b\\"),
            "\x1b_Gi=1;ENOENT:image\x1b\\"
        );
        assert_eq!(run("\x1b_Ga=p,q=1,i=2\x1b\\"), "");
    }
}

#[test]
fn time_alone_decides_which_frame_is_shown() {
    let mut a = Animation {
        gaps: vec![0, 10, 0, 20],
        ..Default::default()
    };
    let at = |a: &Animation, ms| {
        let now = a.at(ms);
        (now.frame, now.next)
    };
    assert_eq!(at(&a, 500), (0, None));
    a.play = Play::Looping;
    // The first frame without a time is skipped, as are all others like it.
    assert_eq!(at(&a, 0), (1, Some(10)));
    assert_eq!(at(&a, 9), (1, Some(1)));
    assert_eq!(at(&a, 10), (3, Some(20)));
    assert_eq!(at(&a, 30), (1, Some(10)));
    assert_eq!(at(&a, 30_000_000_010), (3, Some(20)));
    a.loops = Some(2);
    assert_eq!(at(&a, 59), (3, Some(1)));
    assert_eq!(at(&a, 60), (3, None));
    assert_eq!(at(&a, u64::MAX), (3, None));
    a.loops = Some(1);
    assert_eq!(at(&a, 30), (3, None));
    // While loading, the last frame waits for the next one.
    a.play = Play::Loading;
    let held = a.at(5000);
    assert_eq!((held.frame, held.elapsed, held.next), (3, 20, None));
    a.gaps = vec![0, 0];
    assert_eq!(at(&a, 5), (0, None));
    a.gaps.clear();
    assert_eq!(at(&a, 5), (0, None));
}
