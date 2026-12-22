use super::*;

const W: usize = 640;
const H: usize = 480;
const LINE: usize = 20;

// SplitMix64. Failures must repeat exactly.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

#[derive(Clone)]
struct Canvas {
    width: usize,
    rgb: Vec<u8>,
}

impl Canvas {
    fn new(width: usize, height: usize, color: [u8; 3]) -> Self {
        Self {
            width,
            rgb: color.repeat(width * height),
        }
    }

    fn height(&self) -> usize {
        self.rgb.len() / self.width / 3
    }

    fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, color: [u8; 3]) {
        for y in y..(y + h).min(self.height()) {
            for x in x..(x + w).min(self.width) {
                self.rgb[(y * self.width + x) * 3..][..3].copy_from_slice(&color);
            }
        }
    }

    // Seven by twelve pixels per character. The value selects the shape.
    fn text(&mut self, x: usize, y: usize, chars: impl IntoIterator<Item = u64>) {
        for (i, value) in chars.into_iter().enumerate() {
            let shape = Random(value).next();
            for bit in 0..42 {
                if shape >> bit & 1 == 1 {
                    let (dx, dy) = (bit % 6, bit / 6 * 2);
                    self.fill(x + i * 8 + dx, y + 4 + dy, 1, 2, [30, 34, 40]);
                }
            }
        }
    }

    fn paste(&mut self, from: &Self, top: usize, left: usize) {
        for y in 0..self.height() {
            let row = &from.rgb[((top + y) * from.width) * 3..][..(self.width - left) * 3];
            self.rgb[(y * self.width + left) * 3..][..row.len()].copy_from_slice(row);
        }
    }

    fn frame(self) -> Frame {
        let height = self.height();
        Frame::new(self.width, height, self.rgb)
    }
}

fn prose(seed: u64, lines: usize) -> Canvas {
    let mut random = Random(seed);
    let mut page = Canvas::new(W, lines * LINE, [250, 250, 248]);
    for line in 0..lines {
        if random.below(4) > 0 {
            let len = 8 + random.below(66);
            let words: Vec<_> = (0..len)
                .filter_map(|_| Some(random.next() % 40).filter(|c| *c > 5))
                .collect();
            page.text(8 + 32 * random.below(3), line * LINE, words);
        }
    }
    page
}

// Every row looks the same except for its number.
fn table(lines: usize, numbered: bool) -> Canvas {
    let mut page = Canvas::new(W, lines * LINE, [255; 3]);
    for line in 0..lines {
        page.fill(0, line * LINE, W, 1, [200; 3]);
        if numbered {
            let digits = [line / 100, line / 10 % 10, line % 10];
            page.text(8, line * LINE, digits.map(|d| 1000 + d as u64));
        }
        page.text(80, line * LINE, 0..40);
    }
    page
}

struct Run {
    result: Result<Picture>,
    picture: Option<image::RgbImage>,
    _dir: tempfile::TempDir,
}

fn run(frames: impl IntoIterator<Item = Frame>) -> Run {
    let dir = tempfile::tempdir().unwrap();
    let mut frames = frames.into_iter();
    let mut stitcher = Stitcher::new(frames.next().unwrap(), dir.path().into());
    for frame in frames {
        stitcher.push(frame, true).unwrap();
    }
    let result = stitcher.save(dir.path().join("out.png"));
    let picture = result
        .as_ref()
        .ok()
        .map(|p| image::open(&p.path).unwrap().to_rgb8());
    Run {
        result,
        picture,
        _dir: dir,
    }
}

impl Run {
    fn assert_page(&self, page: &Canvas, rows: Range<usize>) {
        let picture = self.picture.as_ref().expect("no picture");
        assert_eq!(picture.height() as usize, rows.len());
        let expected = &page.rgb[rows.start * page.width * 3..rows.end * page.width * 3];
        let wrong = picture
            .as_raw()
            .chunks(page.width * 3)
            .zip(expected.chunks(page.width * 3))
            .position(|(a, b)| a != b);
        assert_eq!(wrong, None, "first wrong row");
        assert!(!self.result.as_ref().unwrap().missing);
    }
}

fn view(page: &Canvas, top: usize) -> Canvas {
    let mut view = Canvas::new(W, H, [0; 3]);
    view.paste(page, top, 0);
    view
}

// Mostly down in uneven steps, with pauses and some steps back.
fn walk(random: &mut Random, end: usize, largest: usize) -> Vec<usize> {
    let mut at = 0;
    let mut steps = vec![0];
    while at < end {
        match random.below(10) {
            0 => {}
            1 => at = at.saturating_sub(random.below(largest)),
            _ => at = (at + 1 + random.below(largest)).min(end),
        }
        steps.push(at);
    }
    steps
}

#[test]
fn uneven_steps_up_and_down_rebuild_the_page_exactly() {
    for seed in 0..12 {
        let page = prose(seed, 150);
        let steps = walk(&mut Random(seed), 150 * LINE - H, 200);
        run(steps.iter().map(|top| view(&page, *top).frame())).assert_page(&page, 0..150 * LINE);
    }
}

#[test]
fn scrolling_back_does_not_repeat_or_drop_rows() {
    let page = prose(3, 150);
    // The end is above the lowest position.
    let tops = [
        0, 90, 200, 330, 250, 100, 0, 0, 120, 260, 400, 520, 610, 480,
    ];
    run(tops.map(|top| view(&page, top).frame())).assert_page(&page, 0..610 + H);
}

#[test]
fn a_picture_starts_at_the_highest_position_before_scrolling_down() {
    let page = prose(4, 150);
    let tops = [700, 640, 500, 400, 470, 600, 750];
    run(tops.map(|top| view(&page, top).frame())).assert_page(&page, 400..750 + H);
}

#[test]
fn fixed_bars_appear_once_while_the_page_moves() {
    let (head, foot) = (60, 34);
    for seed in 0..8 {
        let mut random = Random(100 + seed);
        let page = if seed % 2 == 0 {
            prose(seed, 150)
        } else {
            table(150, true)
        };
        let end = 150 * LINE - (H - head - foot);
        let compose = |top: usize, progress: usize| {
            let mut out = Canvas::new(W, H, [0; 3]);
            let mut body = Canvas::new(W, H - head - foot, [0; 3]);
            body.paste(&page, top, 0);
            out.rgb[head * W * 3..(H - foot) * W * 3].copy_from_slice(&body.rgb);
            out.fill(0, 0, W, head, [40, 80, 140]);
            out.text(16, 20, 50..70);
            // A reading progress bar changes in the header.
            out.fill(0, head - 4, progress, 4, [240, 90, 40]);
            out.fill(0, H - foot, W, foot, [225; 3]);
            out.text(16, H - foot + 6, 80..100);
            // The status line shows a changing position.
            out.text(500, H - foot + 6, [top as u64 / 10, top as u64 % 10]);
            out
        };
        let steps = walk(&mut random, end, 150);
        let result = run(steps
            .iter()
            .map(|top| compose(*top, *top * W / end).frame()));
        let picture = result.picture.as_ref().unwrap();
        assert_eq!(picture.height() as usize, head + 150 * LINE + foot);
        let body = &picture.as_raw()[head * W * 3..(head + 150 * LINE) * W * 3];
        let mut rows = body.chunks(W * 3).zip(page.rgb.chunks(W * 3));
        assert_eq!(rows.position(|(a, b)| a != b), None, "seed {seed}");
        let last = compose(end, W);
        let bottom = &picture.as_raw()[(head + 150 * LINE) * W * 3..];
        assert!(bottom == &last.rgb[(H - foot) * W * 3..]);
    }
}

#[test]
fn a_sparse_page_moves_between_colored_bars() {
    let mut page = Canvas::new(W, 2400, [250; 3]);
    for line in 0..120u64 {
        page.text(8, line as usize * LINE, (0..line % 7).map(|c| line * 9 + c));
    }
    let compose = |top: usize| {
        let mut out = view(&page, top);
        out.fill(0, 0, W, 40, [40, 80, 140]);
        out.fill(0, H - 24, W, 24, [40, 80, 140]);
        out
    };
    let tops = [0, 60, 170, 300, 240, 130, 260, 420, 560, 700, 845];
    let result = run(tops.map(|top| compose(top).frame()));
    let picture = result.picture.unwrap();
    assert_eq!(picture.height() as usize, 845 + H);
    let body = 40 * W * 3..(845 + H - 24) * W * 3;
    assert!(picture.as_raw()[body.clone()] == page.rgb[body]);
}

#[test]
fn moving_details_do_not_disturb_the_page() {
    let page = prose(7, 200);
    let end = 200 * LINE - H;
    let mut random = Random(9);
    let side = 150;
    let steps = walk(&mut random, end, 120);
    let frames = steps.iter().enumerate().map(|(i, top)| {
        let mut out = Canvas::new(W, H, [0; 3]);
        out.paste(&page, *top, side);
        // A still side bar, a scrollbar, a caret and a small animation.
        out.fill(0, 0, side, H, [235; 3]);
        for line in 0..H / LINE {
            out.text(8, line * LINE, (0..12).map(|c| c + line as u64 * 12));
        }
        out.fill(W - 10, 0, 10, H, [230; 3]);
        out.fill(W - 10, top * (H - 60) / end, 10, 60, [120; 3]);
        if i % 2 == 0 {
            out.fill(300, 200, 2, 18, [0; 3]);
        }
        for y in 0..3 {
            for x in 0..4 {
                let shade = random.below(256) as u8;
                out.fill(500 + 16 * x, 20 + 16 * y, 16, 16, [shade; 3]);
            }
        }
        for value in &mut out.rgb {
            *value = value.saturating_add(random.below(5) as u8);
        }
        out.frame()
    });
    let result = run(frames);
    let picture = result.picture.unwrap();
    assert_eq!(picture.height() as usize, 200 * LINE);
    let mut wrong = 0;
    for y in 100..200 * LINE - 300 {
        // Left of the animation and the scrollbar.
        for x in side..290 {
            let at = (y * W + x - side) * 3;
            let pixel = picture.get_pixel(x as u32, y as u32);
            wrong += usize::from(pixel.0[0].abs_diff(page.rgb[at]) > 5);
        }
    }
    assert_eq!(wrong, 0);
}

#[test]
fn numbered_rows_are_told_apart() {
    let page = table(150, true);
    for seed in 0..6 {
        // Whole rows and arbitrary steps.
        let unit = if seed % 2 == 0 { LINE } else { 1 };
        let steps = walk(&mut Random(seed), (150 * LINE - H) / unit, 140 / unit);
        let result = run(steps.iter().map(|top| view(&page, *top * unit).frame()));
        result.assert_page(&page, 0..150 * LINE);
    }
}

#[test]
fn identical_rows_are_refused_instead_of_guessed() {
    let page = table(150, false);
    let result = run((0..40).map(|i| view(&page, i * 27).frame()));
    // Every shift is ambiguous, so nothing is joined.
    let error = result.result.unwrap_err().to_string();
    assert!(error.starts_with("No scrolling was seen"), "{error}");
}

#[test]
fn a_covered_area_resumes_and_a_jump_is_reported() {
    let page = prose(12, 200);
    let cover = |seed| view(&prose(seed, 40), 0).frame();
    let mut frames: Vec<_> = (0..10).map(|i| view(&page, i * 60).frame()).collect();
    frames.extend((0..30).map(|_| cover(77)));
    frames.extend((9..20).map(|i| view(&page, i * 60).frame()));
    // Coming back to GladTerm covers the area again for a moment.
    frames.extend((0..5).map(|_| cover(78)));
    run(frames).assert_page(&page, 0..19 * 60 + H);

    let mut frames: Vec<_> = (0..10).map(|i| view(&page, i * 60).frame()).collect();
    frames.extend((0..15).map(|_| view(&page, 3000).frame()));
    let result = run(frames);
    assert!(result.result.unwrap().missing);
    assert_eq!(result.picture.unwrap().height() as usize, 540 + H);
}

#[test]
fn another_window_at_the_start_or_after_returning_is_not_the_picture() {
    let (page, other) = (prose(20, 200), prose(21, 200));
    let dir = tempfile::tempdir().unwrap();
    let mut stitcher = Stitcher::new(view(&other, 0).frame(), dir.path().into());
    stitcher.push(view(&other, 0).frame(), false).unwrap();
    for i in 0..12 {
        stitcher.push(view(&page, i * 50).frame(), true).unwrap();
    }
    for i in 0..100 {
        stitcher.push(view(&other, i * 30).frame(), false).unwrap();
    }
    let result = stitcher.save(dir.path().join("out.png"));
    let picture = result
        .as_ref()
        .ok()
        .map(|p| image::open(&p.path).unwrap().to_rgb8());
    Run {
        result,
        picture,
        _dir: dir,
    }
    .assert_page(&page, 0..550 + H);
}

#[test]
fn fractional_scaling_keeps_the_length() {
    // The page moves by thirds of a pixel, as with a scaled desktop.
    let page = prose(30, 420);
    let small = |top: usize| {
        let mut out = Canvas::new(W, H, [0; 3]);
        for y in 0..H {
            let at = top + y * 4;
            for x in 0..W * 3 {
                let sum: u32 = (0..4)
                    .map(|i| u32::from(page.rgb[(at + i) / 3 * W * 3 + x]))
                    .sum();
                out.rgb[y * W * 3 + x] = (sum / 4) as u8;
            }
        }
        out.frame()
    };
    let result = run((0..60).map(|i| small(i * 149)));
    let height = result.picture.unwrap().height() as usize;
    let expected = 59 * 149 / 4 + H;
    assert!(height.abs_diff(expected) <= 20, "{height} {expected}");
    assert!(!result.result.unwrap().missing);
}

#[test]
fn a_ticker_or_an_idle_page_is_not_scrolling() {
    let (page, ticker) = (prose(40, 40), prose(41, 200));
    let frames = (0..40).map(|i| {
        let mut out = view(&page, 0);
        for y in 0..200 {
            let from = (((i * 20 + y) * W + 40) * 3)..(((i * 20 + y) * W + 190) * 3);
            out.rgb[((100 + y) * W + 400) * 3..][..450].copy_from_slice(&ticker.rgb[from]);
        }
        out.frame()
    });
    assert!(run(frames).result.is_err());
    assert!(run((0..9).map(|_| view(&page, 0).frame())).result.is_err());
}

#[test]
fn the_height_is_limited() {
    let page = prose(50, 60);
    let long = Canvas {
        width: W,
        rgb: (0..30)
            .flat_map(|i| prose(1000 + i, 60).rgb)
            .chain(page.rgb)
            .collect(),
    };
    let dir = tempfile::tempdir().unwrap();
    let mut stitcher = Stitcher::new(view(&long, 0).frame(), dir.path().into());
    let mut top = 0;
    while !stitcher.full() {
        top += 170;
        stitcher.push(view(&long, top).frame(), true).unwrap();
    }
    let result = stitcher.save(dir.path().join("out.png"));
    assert!(result.as_ref().unwrap().full);
    let picture = Some(image::open(dir.path().join("out.png")).unwrap().to_rgb8());
    Run {
        result,
        picture,
        _dir: dir,
    }
    .assert_page(&long, 0..MAX_HEIGHT);
}

#[test]
#[ignore = "prints timings"]
fn speed_at_full_hd() {
    let mut page = Canvas::new(1920, 6000, [255; 3]);
    for line in 0..300 {
        page.text(8, line * LINE, (0..200).map(|c| line as u64 * 200 + c));
    }
    let frames: Vec<_> = (0..100)
        .map(|i| {
            let mut out = Canvas::new(1920, 1080, [0; 3]);
            out.paste(&page, i * 45, 0);
            out
        })
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let mut frames = frames.into_iter().map(Canvas::frame);
    let mut stitcher = Stitcher::new(frames.next().unwrap(), dir.path().into());
    let start = std::time::Instant::now();
    frames.for_each(|f| stitcher.push(f, true).unwrap());
    println!("{:?} per frame", start.elapsed() / 99);
    let start = std::time::Instant::now();
    let height = 1080 + 99 * 45;
    stitcher.save(dir.path().join("out.png")).unwrap();
    println!("{:?} for {height} rows", start.elapsed());
}
