//! Run in a private display. Compare successive real GPUI frames without
//! retaining any strong layout references outside the window's text cache.
use gpui::{
    App, Context, LineLayout, ShapedLine, TextRun, Window, WindowOptions, div, font, prelude::*,
    px, rgb,
};
use std::sync::{Arc, Weak};
use std::time::Instant;

#[derive(Default)]
struct Probe {
    last: Vec<Weak<LineLayout>>,
    frame: usize,
}

impl Render for Probe {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let start = Instant::now();
        let mut hits = 0;
        // 40 rows of 50 unique double-width cells. Repaint with a different
        // foreground on every frame. Change row 0 once, then change font size.
        let mut next = Vec::with_capacity(2000);
        let run = TextRun {
            len: 3,
            font: font("DejaVu Sans Mono"),
            color: rgb(0x99ccdd + self.frame as u32).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        for i in 0..2000 {
            let code = if i < 50 && self.frame >= 1 {
                0x6000 + i
            } else {
                0x4e00 + i
            };
            let text = char::from_u32(code as u32).unwrap().to_string();
            debug_assert_eq!(text.len(), run.len);
            let line = window.text_system().shape_line(
                text.into(),
                px(if self.frame < 2 { 15. } else { 16. }),
                std::slice::from_ref(&run),
                None,
            );
            let layout = Arc::downgrade(&line);
            hits += usize::from(self.last.get(i).is_some_and(|prev| prev.ptr_eq(&layout)));
            next.push(layout);
        }
        println!(
            "frame={} reused={}/2000 shape_and_compare_us={}",
            self.frame,
            hits,
            start.elapsed().as_micros()
        );
        self.last = next;
        self.frame += 1;
        if self.frame < 4 {
            window.request_animation_frame();
        } else {
            window.on_next_frame(|_, cx| cx.quit());
        }
        div().child("GladTerm · Layout reuse probe")
    }
}

fn main() {
    println!("size_of::<ShapedLine>() = {} B", size_of::<ShapedLine>());
    gpui_platform::application().run(|cx: &mut App| {
        cx.open_window(WindowOptions::default(), |_, cx| {
            cx.new(|_| Probe::default())
        })
        .detach_and_log_err(cx);
    });
}
