mod ime;
use gpui::{
    App, Bounds, Context, TextRun, Window, WindowBounds, WindowOptions, div, font, prelude::*, px,
    rgb, size,
};
use std::time::Instant;

const FAMILY: &str = "DejaVu Sans Mono";
const WARMUP: usize = 10;
const SAMPLES: usize = 60;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Grid,
    Rows,
    Inline,
    Cells,
}

struct Probe {
    mode: Mode,
    focus: gpui::FocusHandle,
    mark: String,
    committed: String,
    running: bool,
    times: Vec<Instant>,
    cpu: u64,
}

fn shape(window: &Window) {
    println!("gpu {:?}", window.gpu_specs());
    let ts = window.text_system();
    let line = |text: &'static str, width| {
        let run = TextRun {
            len: text.len(),
            font: font(FAMILY),
            color: gpui::white(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        ts.layout_line(text, px(16.), &[run], width)
    };
    let cell = line("A", None).width;
    for (sample, cols) in [
        ("ABx", 2),
        ("A中x", 3),
        ("Ae\u{301}x", 2),
        ("A🙂x", 3),
        ("A👩‍💻x", 3),
    ] {
        let x = sample.len() - 1;
        let natural = line(sample, None);
        let forced = line(sample, Some(cell));
        println!(
            "{sample} expected={:?} natural={:?} forced={:?}",
            cell * cols as f32,
            natural.x_for_index(x),
            forced.x_for_index(x)
        );
    }
}

fn cpu_ticks() -> u64 {
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap();
    stat.split_ascii_whitespace()
        .skip(13)
        .take(2)
        .map(|s| s.parse::<u64>().unwrap())
        .sum()
}

fn memory(label: &str) {
    let smaps = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap();
    let pss = smaps.lines().find(|line| line.starts_with("Pss:")).unwrap();
    println!("{label} {pss}");
}

fn row_text(frame: usize, row: usize) -> String {
    let text = format!(
        "{frame:04} | {row:02} | https://example.org/{row:02} / {:->43}",
        "done"
    );
    debug_assert_eq!(text.len(), 80);
    text
}

// Synthetic ASCII runs. Real wide cells must force a new run at an explicit column.
fn grid(frame: usize) -> impl IntoElement {
    gpui::canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| {
            let run = TextRun {
                len: 80,
                font: font(FAMILY),
                color: rgb(0xeeeef1).into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            for row in 0..24 {
                let origin = bounds.origin + gpui::point(px(0.), px(22. * row as f32));
                let line = window.text_system().shape_line(
                    row_text(frame, row).into(),
                    px(16.),
                    std::slice::from_ref(&run),
                    Some(px(10.)),
                );
                line.paint(origin, px(22.), gpui::TextAlign::Left, None, window, cx)
                    .unwrap();
            }
        },
    )
    .w_full()
    .h(px(24. * 22.))
}

impl Render for Probe {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let frame = self.times.len();
        if self.running {
            self.times.push(Instant::now());
            if frame == WARMUP {
                self.cpu = cpu_ticks();
            }
            if frame == WARMUP + SAMPLES {
                println!("ticks={}", cpu_ticks() - self.cpu);
                let mut intervals: Vec<_> = self.times[WARMUP..]
                    .windows(2)
                    .map(|pair| (pair[1] - pair[0]).as_micros())
                    .collect();
                intervals.sort_unstable();
                println!(
                    "interval_us p50={} p95={}",
                    intervals[SAMPLES / 2 - 1],
                    intervals[SAMPLES * 95 / 100 - 1]
                );
                memory("end");
                window.on_next_frame(|_, cx| cx.quit());
            } else {
                window.request_animation_frame();
            }
        }
        let running = self.running;
        let header = div()
            .flex()
            .gap_3()
            .h(px(36.))
            .items_center()
            .child("https://example.org")
            .child(
                div()
                    .id("expand")
                    .cursor_pointer()
                    .bg(rgb(0x87d8c6))
                    .text_color(rgb(0x112427))
                    .rounded_md()
                    .px_3()
                    .child(if running { "Measuring frames" } else { "Run" })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.running = true;
                        cx.notify();
                    })),
            )
            .child("A中x   Ae\u{301}x   A🙂x   A👩‍💻x")
            .on_children_prepainted(move |bounds, _, _| {
                if frame == 0 {
                    let center = bounds[1].center();
                    println!(
                        "layout running={running} click={:.0},{:.0} suffix={:.1}",
                        f32::from(center.x),
                        f32::from(center.y),
                        f32::from(bounds[2].origin.x)
                    );
                }
            });
        let focus = self.focus.clone();
        let sink = cx.entity();
        let input = div()
            .flex()
            .gap_1()
            .child("XIM")
            .child(self.committed.clone())
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |bounds, (), window, cx| {
                        window.handle_input(
                            &focus,
                            gpui::ElementInputHandler::new(bounds, sink),
                            cx,
                        );
                    },
                )
                .w(px(2.))
                .h(px(20.)),
            )
            .child(div().text_color(rgb(0x87d8c6)).child(self.mark.clone()));
        let mut root = div()
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(0x1d212a))
            .text_color(rgb(0xeeeef1))
            .text_size(px(16.))
            .line_height(px(22.))
            .font_family(FAMILY)
            .p_4()
            .child(header)
            .child(input);
        if self.mode == Mode::Grid {
            return root.child(grid(frame));
        }
        for row in 0usize..24 {
            let text = row_text(frame, row);
            let line = div().flex().h(px(22.)).whitespace_nowrap();
            let line = match self.mode {
                Mode::Grid => unreachable!(),
                Mode::Rows => line.child(text),
                Mode::Inline => line
                    .child(text[..34].to_owned())
                    .child(
                        div()
                            .id(("copy", row))
                            .mx_1()
                            .px_2()
                            .rounded_md()
                            .cursor_pointer()
                            .bg(rgb(0x364250))
                            .child("Copy")
                            .on_click(move |_, _, cx| {
                                let url = format!("https://example.org/{row:02}");
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(url));
                            }),
                    )
                    .child(text[34..].to_owned())
                    .on_children_prepainted(move |bounds, _, _| {
                        if row == 0 && !running {
                            let c = bounds[1].center();
                            println!("copy={:.0},{:.0}", f32::from(c.x), f32::from(c.y));
                        }
                    }),
                Mode::Cells => line.children(text.chars().map(|ch| div().child(ch.to_string()))),
            };
            root = root.child(line);
        }
        root
    }
}

fn main() {
    let mode = match std::env::args().nth(1).as_deref() {
        Some("grid") => Mode::Grid,
        Some("rows") => Mode::Rows,
        Some("inline") => Mode::Inline,
        Some("cells") => Mode::Cells,
        _ => panic!("choose grid | rows | inline | cells"),
    };
    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(980.), px(640.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |window, cx| {
                shape(window);
                window.on_next_frame(|_, _| memory("ready"));
                let focus = cx.focus_handle();
                window.focus(&focus, cx);
                cx.new(|_| Probe {
                    focus,
                    mark: String::new(),
                    committed: String::new(),
                    mode,
                    running: false,
                    times: Vec::new(),
                    cpu: 0,
                })
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
