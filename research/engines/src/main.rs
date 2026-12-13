use alacritty_terminal::{
    Term,
    event::VoidListener,
    grid::Dimensions,
    index::{Column, Line},
    term::{Config, cell::Flags, test::TermSize},
    vte::ansi::Processor,
};
use ghostty_vt::{
    Terminal as Ghost, TerminalOptions,
    render::{CellIterator, RenderState, RowIterator},
    screen::CellWide,
    snapshot,
    terminal::{CompressionMode, Point, PointCoordinate, PointSpace},
};
use std::{hint::black_box, sync::Arc, time::Instant};

const COLS: usize = 120;
const ROWS: usize = 40;
const HISTORY: usize = 1000;

trait Engine: Sized {
    const NAME: &'static str;
    fn new() -> Self {
        Self::sized(COLS, ROWS, HISTORY)
    }
    fn sized(cols: usize, rows: usize, history: usize) -> Self;
    fn feed(&mut self, data: &[u8]);
    fn cursor(&self) -> (usize, usize);
    fn history(&self) -> usize;
    fn resize_width(&mut self, cols: usize);
    fn visible(&self) -> String;
    fn prefix(&self) -> String {
        self.visible().lines().next().unwrap().trim_end().to_owned()
    }
}

struct Alacritty(Term<VoidListener>, Processor);

impl Engine for Alacritty {
    const NAME: &'static str = "alacritty";
    fn sized(cols: usize, rows: usize, history: usize) -> Self {
        let cfg = Config {
            scrolling_history: history,
            ..Config::default()
        };
        Self(
            Term::new(cfg, &TermSize::new(cols, rows), VoidListener),
            Processor::new(),
        )
    }
    fn feed(&mut self, data: &[u8]) {
        self.1.advance(&mut self.0, data);
    }
    fn cursor(&self) -> (usize, usize) {
        let point = self.0.grid().cursor.point;
        (point.column.0, point.line.0 as usize)
    }
    fn history(&self) -> usize {
        self.0.grid().history_size()
    }
    fn resize_width(&mut self, cols: usize) {
        self.0.resize(TermSize::new(cols, ROWS));
    }
    fn visible(&self) -> String {
        let mut out = String::new();
        for y in 0..self.0.screen_lines() {
            for x in 0..self.0.columns() {
                let c = &self.0.grid()[Line(y as _)][Column(x)];
                if c.flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                {
                    continue;
                }
                out.push(c.c);
                if let Some(extra) = c.zerowidth() {
                    out.extend(extra);
                }
            }
            out.push('\n');
        }
        out
    }
}

impl Engine for Ghost {
    const NAME: &'static str = "ghostty";
    fn sized(cols: usize, rows: usize, history: usize) -> Self {
        let mut term = Ghost::new(TerminalOptions {
            cols: cols as _,
            rows: rows as _,
            ..Default::default()
        })
        .unwrap();
        if history == 0 {
            term.set_scrollback_max_bytes(Some(0)).unwrap();
        } else {
            term.set_scrollback_max_lines(Some(history)).unwrap();
        }
        term
    }
    fn feed(&mut self, data: &[u8]) {
        self.vt_write(data);
        if self.has_events() {
            drop(self.events());
        }
    }
    fn cursor(&self) -> (usize, usize) {
        (self.cursor_x().unwrap() as _, self.cursor_y().unwrap() as _)
    }
    fn history(&self) -> usize {
        self.scrollback_rows().unwrap()
    }
    fn resize_width(&mut self, cols: usize) {
        self.resize(cols as _, ROWS as _, 8, 16).unwrap();
    }
    fn visible(&self) -> String {
        let mut out = String::new();
        let mut render = RenderState::new().unwrap();
        let mut rows = RowIterator::new().unwrap();
        let mut cells = CellIterator::new().unwrap();
        let frame = render.update(self).unwrap();
        let mut lines = rows.update(&frame).unwrap();
        while let Some(line) = lines.next() {
            let mut iter = cells.update(line).unwrap();
            while let Some(cell) = iter.next() {
                let len = out.len();
                cell.graphemes_utf8(&mut out).unwrap();
                if out.len() == len && cell.raw_cell().unwrap().wide().unwrap() == CellWide::Narrow
                {
                    out.push(' ');
                }
            }
            out.push('\n');
        }
        out
    }
}

#[derive(Debug)]
struct WezConfig(usize);

impl wez::TerminalConfiguration for WezConfig {
    fn color_palette(&self) -> wez::color::ColorPalette {
        Default::default()
    }
    fn scrollback_size(&self) -> usize {
        self.0
    }
}

impl Engine for wez::Terminal {
    const NAME: &'static str = "wezterm-fork";
    fn sized(cols: usize, rows: usize, history: usize) -> Self {
        let size = wez::TerminalSize {
            cols,
            rows,
            ..Default::default()
        };
        Self::new(
            size,
            Arc::new(WezConfig(history)),
            "probe",
            "1",
            Box::new(std::io::sink()),
        )
    }
    fn feed(&mut self, data: &[u8]) {
        self.advance_bytes(data);
    }
    fn cursor(&self) -> (usize, usize) {
        let p = self.cursor_pos();
        (p.x, p.y as usize)
    }
    fn history(&self) -> usize {
        self.screen().phys_row(0)
    }
    fn resize_width(&mut self, cols: usize) {
        self.resize(wez::TerminalSize {
            cols,
            rows: ROWS,
            ..Default::default()
        });
    }
    fn visible(&self) -> String {
        let mut out = String::new();
        let screen = self.screen();
        // A wrapped deque in the measured fork can panic in with_phys_lines.
        let range = screen.phys_range(&(0..screen.physical_rows as _));
        for line in screen.lines_in_phys_range(range) {
            out.push_str(&line.as_str());
            out.push('\n');
        }
        out
    }
}

fn probe<E: Engine>() {
    for text in ["A個B", "A👩‍💻B", "Ae\u{301}B"] {
        let mut uncut = E::new();
        uncut.feed(text.as_bytes());
        let mut diffs = vec![];
        for split in 1..text.len() {
            let mut t = E::new();
            t.feed(&text.as_bytes()[..split]);
            t.feed(&text.as_bytes()[split..]);
            if t.prefix() != uncut.prefix() || t.cursor() != uncut.cursor() {
                diffs.push(split);
            }
        }
        println!(
            "{} {:?} uncut={:?} at {:?}, changed when split after bytes {:?}",
            E::NAME,
            text,
            uncut.prefix(),
            uncut.cursor(),
            diffs
        );
    }
    let mut t = E::new();
    t.feed(b"a");
    let marks = "\u{301}".repeat(4096);
    t.feed(marks.as_bytes());
    println!(
        "{} repeated combining marks=4096, first row bytes={}, history={}",
        E::NAME,
        t.prefix().len(),
        t.history()
    );
    for chunk in [4096, 1] {
        let feed = |term: &mut E, s: &str| {
            for part in s.as_bytes().chunks(chunk) {
                term.feed(part);
            }
        };
        let mut t = E::new();
        feed(&mut t, "source\x1b[?1049h\x1b[2J\x1b[Hnew\x1b[?1049l!");
        assert_eq!(t.prefix(), "source!");
        feed(&mut t, "\r\x1b[2Kdone\rGO");
        assert_eq!(t.prefix(), "GOne");
        feed(&mut t, "\x1b[?2026h\r\x1b[2Kready\x1b[?2026l");
        assert_eq!(t.prefix(), "ready");
        let mut cases = vec![];
        for s in [
            "中",
            "e\u{301}",
            "❤️",
            "⚠️",
            "👩‍💻",
            "🇨🇳",
            "☝🏻",
            "\x1b[?2027h👩‍💻",
            "\x1b[?2027h☝🏻",
        ] {
            let mut t = E::new();
            feed(&mut t, s);
            cases.push(t.cursor().0);
        }
        let mut t = E::new();
        feed(&mut t, &"x".repeat(90));
        t.resize_width(60);
        let narrow = (t.cursor(), t.history(), t.prefix().len());
        t.resize_width(COLS);
        println!(
            "{} chunk={chunk} widths={cases:?} reflow={narrow:?} → {:?}",
            E::NAME,
            (t.cursor(), t.history(), t.prefix().len())
        );
    }
}

fn anchor_probe() {
    // A pin tracks the position. It cannot certify what a user would act on.
    let mut t = <Ghost as Engine>::new();
    t.feed("a".repeat(90).as_bytes());
    t.feed(b"link");
    let pin = t
        .track_grid_ref(Point::Active(PointCoordinate { x: 90, y: 0 }))
        .unwrap();
    t.resize_width(60);
    let at = pin.point(PointSpace::Active).unwrap().unwrap();
    assert_eq!((at.x, at.y), (30, 1));
    let value = |term: &Ghost| {
        let n = pin
            .snapshot(term)
            .unwrap()
            .unwrap()
            .cell()
            .unwrap()
            .codepoint()
            .unwrap();
        char::from_u32(n).unwrap()
    };
    assert_eq!(value(&t), 'l');
    t.feed(b"\x1b[2;31Hz");
    assert_eq!(value(&t), 'z');
    t.feed("next\r\n".repeat(3000).as_bytes());
    assert!(!pin.has_value());
    println!("ghostty pin reflow (90,0) → (30,1), overwrite l → z, evicted after scroll");
}

fn snapshot_probe() {
    // Each cut represents a client detaching mid-read. The rest must still parse.
    let bytes = "first中\x1b[?1049h\x1b[H\x1b[31m中文\x1b[0m\x1b[?1049l!".as_bytes();
    for tracking in [0, 256] {
        let mut errors = 0;
        for split in 0..=bytes.len() {
            let mut t = <Ghost as Engine>::new();
            t.set_continuation_max_bytes(tracking).unwrap();
            t.feed(&bytes[..split]);
            let Ok(saved) = snapshot::encode(&t) else {
                errors += 1;
                continue;
            };
            let mut restored = snapshot::Decoder::from_slice(&saved).decode().unwrap();
            restored.feed(&bytes[split..]);
            assert_eq!(restored.prefix(), "first中!");
            assert_eq!(restored.cursor(), (8, 0));
        }
        println!(
            "ghostty snapshot continuation={tracking} rejected={errors}/{}",
            bytes.len() + 1
        );
        if tracking > 0 {
            assert_eq!(errors, 0)
        }
    }
    let mut t = <Ghost as Engine>::new();
    t.feed("a".repeat(100_000).as_bytes());
    let saved = snapshot::encode(&t).unwrap();
    let mut encode_us = vec![];
    let mut decode_us = vec![];
    for _ in 0..21 {
        let start = Instant::now();
        let data = snapshot::encode(&t).unwrap();
        encode_us.push(start.elapsed().as_micros());
        let start = Instant::now();
        let restored = snapshot::Decoder::from_slice(&data).decode().unwrap();
        decode_us.push(start.elapsed().as_micros());
        assert_eq!(restored.cursor(), t.cursor());
        assert_eq!(restored.history(), t.history());
    }
    encode_us.sort_unstable();
    decode_us.sort_unstable();
    println!(
        "ghostty 100000 ASCII snapshot bytes={} median encode={} µs decode={} µs",
        saved.len(),
        encode_us[10],
        decode_us[10]
    );
}

fn time_feed<E: Engine>(bytes: &[u8], chunk: usize) -> f64 {
    let mut t = E::new();
    let start = Instant::now();
    for part in bytes.chunks(chunk) {
        t.feed(part);
    }
    let seconds = start.elapsed().as_secs_f64();
    black_box(t);
    bytes.len() as f64 / 1048576.0 / seconds
}

fn perf(name: &str, bytes: &[u8], chunk: usize) {
    let mut runs: [Vec<f64>; 3] = Default::default();
    let tasks = [
        time_feed::<Alacritty>,
        time_feed::<Ghost>,
        time_feed::<wez::Terminal>,
    ];
    for round in 0..=9 {
        for j in 0..3 {
            let i = (round + j) % 3;
            let rate = tasks[i](bytes, chunk);
            if round > 0 {
                runs[i].push(rate);
            }
        }
    }
    print!("{name} bytes={} chunk={chunk} MiB/s:", bytes.len());
    for r in &mut runs {
        r.sort_by(f64::total_cmp);
        print!(" {:.1} [{:.1},{:.1}]", r[4], r[0], r[8]);
    }
    println!();
}

const ASCII: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJKLMNOPQRSTUVWX\r\n";
const ANSI: &str = "\x1b[1;32mPASS\x1b[0m build 中文 e\u{301} \x1b[38;2;89;144;233mhttps://example.test/terminal\x1b[0m\r\n";

fn memory<E: Engine>(compact: Option<fn(&mut E)>) {
    let mut terms: Vec<E> = Vec::new();
    let report = |step: &str| {
        let rss = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap();
        let pss = rss.lines().find(|line| line.starts_with("Pss:")).unwrap();
        let threads = std::fs::read_dir("/proc/self/task").unwrap().count();
        println!("{} {step} {pss} threads={threads}", E::NAME);
    };
    report("base");
    terms.resize_with(50, E::new);
    report("empty");
    let lines = std::env::args()
        .nth(2)
        .map(|s| s.parse().unwrap())
        .unwrap_or(1600);
    let stream = ANSI.repeat(lines);
    for term in &mut terms {
        term.feed(stream.as_bytes());
    }
    report("filled");
    println!("history retained per term={}", terms[0].history());
    if let Some(compact) = compact {
        let start = Instant::now();
        for term in &mut terms {
            compact(term);
        }
        println!("full sweep {:?}", start.elapsed());
        report("compressed");
        println!("history retained after compression={}", terms[0].history());
    }
    drop(terms);
    std::thread::sleep(std::time::Duration::from_millis(100));
    report("dropped");
    let mut again: Vec<E> = (0..50).map(|_| E::new()).collect();
    for term in &mut again {
        term.feed(stream.as_bytes());
    }
    report("refilled");
    drop(again);
    std::thread::sleep(std::time::Duration::from_millis(100));
    report("dropped_again");
}

fn capture<E: Engine>(data: &[u8]) {
    let mut base = E::new();
    base.feed(data);
    let text = base.visible();
    for token in ["Welcome to Claude Code", "Hello, Claude!"] {
        assert!(text.contains(token), "{} startup missing {token}", E::NAME);
    }
    let mut different = vec![];
    for chunk in [1, 2, 7, 64, 256, 1024] {
        let mut t = E::new();
        for part in data.chunks(chunk) {
            t.feed(part);
        }
        if t.visible() != text || t.cursor() != base.cursor() {
            different.push(chunk);
        }
    }
    println!(
        "{} startup={} B title+code ok, cursor={:?}, differs from uncut at chunks={different:?}",
        E::NAME,
        data.len(),
        base.cursor()
    );
}

fn replay() {
    let mut args = std::env::args().skip(2);
    let path = std::path::PathBuf::from(args.next().unwrap());
    let name = path
        .parent()
        .unwrap()
        .file_name()
        .unwrap()
        .to_string_lossy();
    let data = std::fs::read(&path).unwrap();
    let mut number = || args.next().unwrap().parse::<usize>().unwrap();
    let (cols, rows, history) = (number(), number(), number());
    let run = |chunk: usize| {
        let mut a = Alacritty::sized(cols, rows, history);
        let mut g = Ghost::sized(cols, rows, history);
        let mut w = wez::Terminal::sized(cols, rows, history);
        for b in data.chunks(chunk) {
            a.feed(b);
            g.feed(b);
            w.feed(b);
        }
        let lines = |text: String| {
            text.replace('\t', " ")
                .lines()
                .map(str::trim_end)
                .collect::<Vec<_>>()
                .join("\n")
        };
        [
            (lines(a.visible()), a.cursor()),
            (lines(g.visible()), g.cursor()),
            (lines(w.visible()), w.cursor()),
        ]
    };
    let whole = run(usize::MAX);
    let split = run(1);
    let labels = ["A", "G", "W"];
    for i in 0..3 {
        if whole[i] != split[i] {
            println!("{name} {} split differs", labels[i]);
        }
        for j in i + 1..3 {
            let (left, right) = (&whole[i], &whole[j]);
            if left != right {
                let line = left
                    .0
                    .lines()
                    .zip(right.0.lines())
                    .position(|(x, y)| x != y);
                println!(
                    "{name} {}{} text={} first_line={line:?} cursors={:?}/{:?}",
                    labels[i],
                    labels[j],
                    left.0 == right.0,
                    left.1,
                    right.1
                );
            }
        }
    }
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("replay") => replay(),
        Some("alacritty") => memory::<Alacritty>(None),
        Some("ghostty") => memory::<Ghost>(Some(|t| {
            t.compress(CompressionMode::Full).unwrap();
        })),
        Some("wezterm") => memory::<wez::Terminal>(None),
        Some("bench") => {
            println!("Order: Alacritty, Ghostty, WezTerm fork");
            for (name, unit, chunk) in [
                ("ascii", ASCII, 4096),
                ("ansi", ANSI, 4096),
                ("ansi", ANSI, 64),
                (
                    "redraw",
                    "\x1b[20;10H\x1b[2K\x1b[38;5;172mBuilding…\x1b[0m\x1b[21;10H\x1b[K✓ passed",
                    4096,
                ),
                (
                    "osc8",
                    "\x1b]8;;https://example.test/jobs/923\x1b\\job 923\x1b]8;;\x1b\\\r\n",
                    4096,
                ),
            ] {
                perf(name, unit.repeat(2_097_152 / unit.len()).as_bytes(), chunk);
            }
        }
        Some("capture") => {
            let data = std::fs::read(std::env::args().nth(2).unwrap()).unwrap();
            capture::<Alacritty>(&data);
            capture::<Ghost>(&data);
            capture::<wez::Terminal>(&data);
        }
        _ => {
            probe::<Alacritty>();
            probe::<Ghost>();
            probe::<wez::Terminal>();
            anchor_probe();
            snapshot_probe();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_buffer_and_cursor_survive_alt_screen() {
        probe::<Alacritty>();
        probe::<Ghost>();
        probe::<wez::Terminal>();
    }

    #[test]
    fn a_reflowed_anchor_follows_positions_through_replacement() {
        anchor_probe();
    }

    #[test]
    fn restore_a_split_stream() {
        snapshot_probe();
    }

    #[test]
    fn interrupted_sync_becomes_visible_when_host_flushes() {
        let mut t = Alacritty::new();
        t.feed(b"start\x1b[?2026h\rend  ");
        assert_eq!(t.prefix(), "start");
        t.1.stop_sync(&mut t.0);
        assert_eq!(t.prefix(), "end");
    }
}
