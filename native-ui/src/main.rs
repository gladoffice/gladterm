//! One live daemon view, one local draft, at most one disposable plugin worker.
mod grid;
mod reader;
mod rules;
mod wire;
mod worker;

use anyhow::{Context as _, Result, bail};
use gpui::{
    App, Bounds, Context, Div, FocusHandle, FontWeight, KeyDownEvent, Task, Window, WindowBounds,
    WindowOptions, div, prelude::*, px, rgb, size,
};
use grid::Grid;
use reader::Reader;
use std::rc::Rc;
use wire::{Frame, View};
use worker::{Reply, Worker};

const BAR: f32 = 52.;
const FOOTER: f32 = 30.;
const HELP: &str =
    "F6   Reader     ·     Ctrl Shift C / V   Copy / paste     ·     Close to detach";
const COMPOSING: &str = "Finish composing or press Escape first.";

// Frame updates coalesce while the plugin is busy. Draft results must still
// match the local text, and a paste requires the exact reviewed daemon frame.
enum Pending {
    Screen(u64),
    Draft(String),
}

struct Extension {
    worker: Worker,
    _replies: Task<()>,
    pending: Option<Pending>,
    rendered: Option<u64>,
}

// XIM can keep candidates private. F6 requests a change, but only an
// Escape returned by the input method completes it. Until then the draft
// can still accept the current candidate and PTY input stays suspended.
#[derive(Clone, Copy)]
enum Handoff {
    Reader,
    Terminal,
    Review,
}

enum Mode {
    Terminal,
    // Unexpected fallback must never turn draft typing into shell input.
    Paused,
    // A replacement daemon may reuse both the socket path and session ID.
    Disconnected,
    Reader(Extension),
    Review {
        seq: u64,
        preview: String,
        data: Vec<u8>,
    },
    // Queueing a paste is not acceptance by the daemon. A following Enter
    // must not reach a changed prompt while the sequence check is pending.
    Sending {
        _reply: Task<()>,
    },
}

struct Client {
    id: u64,
    focus: FocusHandle,
    xim: bool,
    handoff: Option<Handoff>,
    view: View,
    frame: Option<Rc<Frame>>,
    viewport: (usize, usize),
    plugin: String,
    rules: Vec<String>,
    observe: bool,
    mode: Mode,
    grid: Grid,
    reader: Reader,
    notice: String,
}

impl Client {
    fn status(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        self.notice = message.into();
        cx.notify();
    }

    fn composing(&self, cx: &App) -> bool {
        !self.grid.mark.is_empty() || self.reader.composing(cx)
    }

    fn switch(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        self.handoff = None;
        self.mode = mode;
        self.reader.reset(cx);
        self.grid = Grid::default();
        window.focus(&self.focus, cx);
        if self.xim && matches!(self.mode, Mode::Terminal) {
            window.invalidate_character_coordinates();
        }
        cx.notify();
    }

    fn terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.mode, Mode::Sending { .. }) {
            return;
        }
        if self.composing(cx) {
            return self.status(COMPOSING, cx);
        }
        self.switch(Mode::Terminal, window, cx);
        self.status(HELP, cx);
        self.resize(window, cx);
    }

    fn pause(&mut self, reason: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.switch(Mode::Paused, window, cx);
        let resume = if self.xim {
            "Esc resumes typing · Cancel IME first"
        } else {
            "Click terminal to resume"
        };
        self.status(format!("{resume}   ·   {reason}"), cx);
    }

    fn request(&mut self, next: Handoff, window: &mut Window, cx: &mut Context<Self>) {
        if self.composing(cx) {
            return self.status(COMPOSING, cx);
        }
        if self.xim {
            self.handoff = Some(next);
            cx.notify();
        } else {
            self.complete(next, window, cx);
        }
    }

    fn complete(&mut self, next: Handoff, window: &mut Window, cx: &mut Context<Self>) {
        self.handoff = None;
        match next {
            Handoff::Reader => self.enable(window, cx),
            Handoff::Terminal => self.terminal(window, cx),
            Handoff::Review => self.review(window, cx),
        }
        cx.notify();
    }

    fn show_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.mode, Mode::Reader(_)) {
            self.request(Handoff::Terminal, window, cx);
        } else if self.xim && !matches!(self.mode, Mode::Terminal) {
            self.pause("Terminal input paused.", window, cx);
        } else {
            self.terminal(window, cx);
        }
    }

    fn enable(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.mode, Mode::Sending { .. }) {
            return;
        }
        if self.composing(cx) {
            return self.status(COMPOSING, cx);
        }
        let (worker, rx) = match Worker::start(&self.plugin, self.rules.clone()) {
            Ok(worker) => worker,
            Err(e) => return self.pause(&format!("Cannot start plugin: {e}"), window, cx),
        };
        let replies = cx.spawn_in(window, async move |this, cx| {
            while let Ok(reply) = rx.recv().await {
                let update = this.update_in(cx, |this, window, cx| {
                    let result = reply.and_then(|r| this.reply(r, window, cx));
                    if let Err(e) = result {
                        this.pause(&e, window, cx);
                    }
                });
                if update.is_err() {
                    break;
                }
            }
        });
        self.switch(
            Mode::Reader(Extension {
                worker,
                _replies: replies,
                pending: None,
                rendered: None,
            }),
            window,
            cx,
        );
        self.status("Loading Reader…", cx);
        if let Err(e) = self.project() {
            self.pause(&e, window, cx);
        }
    }

    fn update(&mut self, frame: Frame, window: &mut Window, cx: &mut Context<Self>) {
        if self.xim
            && matches!(self.mode, Mode::Terminal)
            && window.is_window_active()
            && self
                .frame
                .as_ref()
                .is_some_and(|old| old.cursor != frame.cursor)
        {
            window.invalidate_character_coordinates();
        }
        self.grid.invalidate(self.frame.as_deref(), &frame);
        self.frame = Some(Rc::new(frame));
        if matches!(self.mode, Mode::Review { .. }) {
            self.pause("Screen changed. Review the new prompt.", window, cx);
        } else if let Err(e) = self.project() {
            self.pause(&e, window, cx);
        }
        cx.notify();
    }

    fn project(&mut self) -> Result<(), String> {
        let (Mode::Reader(ext), Some(frame)) = (&mut self.mode, &self.frame) else {
            return Ok(());
        };
        if !self.observe && (frame.mode("alt") || frame.reports_mouse()) {
            return Err("Interactive screen. Use Terminal.".to_owned());
        }
        if ext.pending.is_none() && ext.rendered != Some(frame.seq) {
            ext.worker.screen(frame.logical_lines())?;
            ext.pending = Some(Pending::Screen(frame.seq));
        }
        Ok(())
    }

    fn reply(
        &mut self,
        reply: Reply,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Mode::Reader(ext) = &mut self.mode else {
            return Ok(());
        };
        match (ext.pending.take(), reply) {
            (Some(Pending::Screen(seq)), Reply::Screen { blocks, readonly }) => {
                let frame = self.frame.as_ref().unwrap();
                let locked = self.observe
                    || readonly
                    || frame.exit.is_some()
                    || frame.offset != 0
                    || !frame.mode("bracketed");
                ext.rendered = Some(seq);
                self.reader.project(blocks, locked, window, cx);
                let hint = if locked {
                    "Read only   ·   F6 to interact in Terminal"
                } else {
                    "F6   Terminal     ·     F5   Reload     ·     Draft stays local until pasted"
                };
                self.status(hint, cx);
            }
            (Some(Pending::Draft(before)), Reply::Draft { text }) => {
                if self.reader.transformed(&before, text, cx) {
                    self.status("Transformed locally. Review before pasting.", cx);
                } else {
                    self.status("Draft changed. Transform again to apply.", cx);
                }
            }
            _ => return Err("Unexpected plugin response. Check the plugin.".to_owned()),
        }
        self.project()
    }

    fn draft(&mut self, cx: &App) -> Result<(&mut Extension, u64, String), &'static str> {
        if let (Mode::Reader(ext), Some(frame)) = (&mut self.mode, &self.frame)
            && ext.pending.is_none()
            && ext.rendered == Some(frame.seq)
        {
            Ok((ext, frame.seq, self.reader.draft(cx)?))
        } else {
            Err("Wait for a stable screen and review it.")
        }
    }

    fn transform(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.draft(cx) {
            Ok((ext, _, text)) => match ext.worker.draft(text.clone()) {
                Ok(()) => ext.pending = Some(Pending::Draft(text)),
                Err(e) => self.pause(&e, window, cx),
            },
            Err(e) => self.status(e, cx),
        }
    }

    fn review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.draft(cx) {
            Ok((_, seq, draft)) => {
                if let Err(e) = reader::check_paste(&draft) {
                    return self.status(e, cx);
                }
                let data = format!("\x1b[200~{draft}\x1b[201~").into_bytes();
                self.preview(seq, draft, data, window, cx);
            }
            Err(e) => self.status(e, cx),
        }
    }

    fn preview(
        &mut self,
        seq: u64,
        preview: String,
        data: Vec<u8>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.switch(Mode::Review { seq, preview, data }, window, cx);
        self.status(
            "Check the prompt. Paste only into a text editor. No Enter is added.",
            cx,
        );
        self.resize(window, cx);
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Mode::Review { seq, data, .. } = &mut self.mode else {
            return;
        };
        let (seq, data) = (*seq, std::mem::take(data));
        self.guarded_paste(data, seq, window, cx);
    }

    fn guarded_paste(
        &mut self,
        data: Vec<u8>,
        seq: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rx = match self.view.guarded(data, seq) {
            Ok(rx) => rx,
            Err(error) => return self.pause(&error, window, cx),
        };
        let reply = cx.spawn_in(window, async move |this, cx| {
            let result = rx
                .recv()
                .await
                .unwrap_or_else(|_| Err("Paste result unknown. Check the prompt.".into()));
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(()) if this.xim => {
                    this.pause("Check terminal input before pressing Enter.", window, cx)
                }
                Ok(()) => {
                    this.switch(Mode::Terminal, window, cx);
                    this.status("Check terminal input before pressing Enter.", cx);
                    this.resize(window, cx);
                }
                Err(error) => this.pause(&error, window, cx),
            });
        });
        self.switch(Mode::Sending { _reply: reply }, window, cx);
        self.status("Waiting for the terminal to accept the paste…", cx);
    }

    fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        if !window.is_window_active()
            || matches!(self.mode, Mode::Sending { .. } | Mode::Disconnected)
        {
            cx.stop_propagation();
            return;
        }
        let escape = k.key == "escape" && k.modifiers == gpui::Modifiers::default();
        if escape && let Some(next) = self.handoff {
            if !self.composing(cx) {
                self.complete(next, window, cx);
            }
            cx.stop_propagation();
            return;
        }
        match k.key.as_str() {
            _ if escape && self.xim && matches!(self.mode, Mode::Paused) => {
                self.terminal(window, cx)
            }
            "f6" if self.handoff.is_some() => {
                self.handoff = None;
                cx.notify();
            }
            "f6" if matches!(self.mode, Mode::Reader(_) | Mode::Review { .. }) => {
                self.show_grid(window, cx)
            }
            "f6" if k.modifiers.shift && matches!(self.mode, Mode::Terminal) => {
                self.raw(b"\x1b[17~".to_vec(), cx)
            }
            "f6" => self.request(Handoff::Reader, window, cx),
            "f5" if matches!(self.mode, Mode::Reader(_)) => self.enable(window, cx),
            "escape" if matches!(self.mode, Mode::Review { .. }) => self.show_grid(window, cx),
            _ if self.handoff.is_some() && matches!(self.mode, Mode::Terminal) => {}
            _ if matches!(self.mode, Mode::Terminal) && self.grid.mark.is_empty() => {
                return self.terminal_key(k, window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn resize(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dims = grid::dimensions(window.viewport_size());
        if matches!(self.mode, Mode::Review { .. })
            && self
                .frame
                .as_ref()
                .is_some_and(|frame| frame.cols > dims.0 || frame.rows > dims.1)
        {
            return self.pause(
                "The full prompt must fit. Enlarge the window and review again.",
                window,
                cx,
            );
        }
        if self.viewport == dims || !matches!(self.mode, Mode::Terminal) {
            return;
        }
        self.viewport = dims;
        if let Err(e) = self.view.resize(dims.0, dims.1) {
            self.status(e, cx);
        }
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> Div {
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(BAR))
            .px(px(20.))
            .gap(px(8.))
            .border_b_1()
            .border_color(rgb(0x273546))
            .bg(rgb(0x151f2c));
        let button = |label: &'static str, width: f32, selected: bool| {
            div()
                .id(label)
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .h(px(30.))
                .w(px(width))
                .rounded_md()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(14.))
                .cursor_pointer()
                .on_mouse_down(gpui::MouseButton::Left, |_, win, _| win.prevent_default())
                .child(label)
                .when(selected, |s| {
                    s.bg(rgb(0x84e6ce))
                        .text_color(rgb(0x102723))
                        .hover(|s| s.bg(rgb(0xa6f6e1)))
                })
                .when(!selected, |s| {
                    s.text_color(rgb(0xd0ddee)).hover(|s| s.bg(rgb(0x293d54)))
                })
        };
        if matches!(self.mode, Mode::Sending { .. }) {
            return bar.child("Pasting…");
        }
        if let Mode::Review { preview, .. } = &self.mode {
            return bar
                .child(
                    div()
                        .flex_none()
                        .text_color(rgb(0x84e6ce))
                        .child("Paste  →"),
                )
                .child(
                    div()
                        .id("paste-preview")
                        .flex_1()
                        .min_w_0()
                        .max_h(px(48.))
                        .overflow_y_scroll()
                        .font_family("DejaVu Sans Mono")
                        .whitespace_normal()
                        .line_height(px(19.))
                        .child(preview.clone()),
                )
                .child(
                    button("Cancel", 90., false)
                        .on_click(cx.listener(|this, _, w, cx| this.show_grid(w, cx))),
                )
                .child(
                    button("Paste once", 112., true)
                        .on_click(cx.listener(|this, _, w, cx| this.confirm(w, cx))),
                );
        }
        let reading = matches!(self.mode, Mode::Reader(_));
        let input_hint = if self.xim {
            "   ·   F6 then Esc to switch"
        } else {
            ""
        };
        let bar = bar
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(0x84e6ce))
                    .child("▰   LOOM"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .ml_2()
                    .text_size(px(13.))
                    .text_color(rgb(0x95aac2))
                    .child(format!("/   PTY  {:02}{input_hint}", self.id)),
            )
            .when(self.reader.hidden_draft(cx).is_some(), |bar| {
                bar.child(button("Copy draft", 100., false).on_click(cx.listener(
                    |this, _, _, cx| {
                        if let Some(text) = this.reader.hidden_draft(cx) {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.to_owned()));
                            if !matches!(this.mode, Mode::Paused | Mode::Disconnected) {
                                this.status("Copied local draft. Terminal input unchanged.", cx);
                            }
                        }
                    },
                )))
            });
        if matches!(self.mode, Mode::Disconnected) {
            return bar.child(div().text_color(rgb(0xffacb3)).child("Disconnected"));
        }
        bar.child(
            button("Terminal", 106., !reading)
                .on_click(cx.listener(|this, _, w, cx| this.show_grid(w, cx))),
        )
        .child(
            button("Reader", 94., reading)
                .on_click(cx.listener(|this, _, w, cx| this.request(Handoff::Reader, w, cx))),
        )
        .child(
            button("Reload", 88., false)
                .when(reading, |s| {
                    s.on_click(cx.listener(|this, _, w, cx| this.enable(w, cx)))
                })
                .when(!reading, |s| s.opacity(0.42).cursor_default()),
        )
    }
}

impl Render for Client {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div()
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::key))
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .bg(rgb(0x10151e))
            .text_color(rgb(0xd9e2ef))
            .font_family("sans-serif")
            .text_size(px(15.))
            .line_height(px(22.))
            .child(self.toolbar(cx));
        let root = if matches!(self.mode, Mode::Reader(_)) {
            root.child(self.reader.render(window, cx))
        } else {
            root.child(self.grid(cx))
        };
        let meter = self.frame.as_ref().map_or_else(
            || "Connecting…".to_owned(),
            |f| {
                let state = match &f.exit {
                    Some(status) => status.clone(),
                    None if matches!(self.mode, Mode::Disconnected) => "OFFLINE".to_owned(),
                    None if f.offset > 0 => format!("↑ {} / {}", f.offset, f.history),
                    None => "LIVE".to_owned(),
                };
                format!("{} × {}   /   {}  {}", f.cols, f.rows, state, f.seq)
            },
        );
        let notice = match self.handoff {
            Some(Handoff::Reader) => {
                "Typing paused. Cancel IME first. Esc opens Reader · F6 stays here."
            }
            Some(Handoff::Terminal) => "Finish or cancel IME. Esc opens Terminal · F6 stays here.",
            Some(Handoff::Review) => "Finish or cancel IME. Esc reviews the draft · F6 stays here.",
            None => &self.notice,
        };
        root.child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap_3()
                .h(px(FOOTER))
                .px(px(20.))
                .border_t_1()
                .border_color(rgb(0x273546))
                .bg(rgb(0x151f2c))
                .text_size(px(13.))
                .text_color(rgb(0x9eb3ce))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .when(self.handoff.is_some(), |s| s.text_color(rgb(0xffd69a)))
                        .child(notice.to_owned()),
                )
                .child(div().flex_none().child(meter)),
        )
    }
}

fn main() -> Result<()> {
    let usage = "Usage: loom-ui SOCKET ID [--plugin plugins/lens.py] [--rich] [--observe] [--rules FILE]...";
    let mut args = std::env::args().skip(1);
    let path = args.next().context(usage)?;
    let id = args.next().context(usage)?.parse::<u64>().context(usage)?;
    let mut plugin = concat!(env!("CARGO_MANIFEST_DIR"), "/../plugins/lens.py").to_owned();
    let mut rich = false;
    let mut observe = false;
    let mut rules = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--plugin" => plugin = args.next().context(usage)?,
            "--rich" => rich = true,
            "--observe" => observe = true,
            "--rules" => rules.push(args.next().context(usage)?),
            _ => bail!("{usage}"),
        }
    }
    let (view, frames) = View::connect(&path, id)?;
    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, grid::initial_size(), cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(540.), px(360.))),
                ..Default::default()
            },
            move |window, cx| {
                window.set_window_title(&format!("Loom · Session {id}"));
                if std::env::var_os("LOOM_GPU").is_some() {
                    window.on_next_frame(|w, _| eprintln!("GPU {:?}", w.gpu_specs()));
                }
                cx.new(|cx| {
                    let focus = cx.focus_handle();
                    window.focus(&focus, cx);
                    let mut client = Client {
                        id,
                        focus,
                        xim: cx.compositor_name() == "X11"
                            && std::env::var("XMODIFIERS").is_ok_and(|value| {
                                value
                                    .strip_prefix("@im=")
                                    .is_some_and(|im| !im.is_empty() && im != "none")
                            }),
                        view,
                        frame: None,
                        viewport: grid::dimensions(window.viewport_size()),
                        plugin,
                        rules,
                        observe,
                        mode: Mode::Terminal,
                        handoff: None,
                        grid: Grid::default(),
                        reader: Reader::new(cx),
                        notice: HELP.to_owned(),
                    };
                    cx.observe_window_bounds(window, Client::resize).detach();
                    cx.observe_window_activation(window, Client::activation)
                        .detach();
                    cx.observe_window_visibility(window, |this, visibility, _, _| {
                        this.view.set_visible(visibility.is_visible())
                    })
                    .detach();
                    cx.spawn_in(window, async move |this, cx| {
                        while let Ok(message) = frames.recv().await {
                            if this
                                .update_in(cx, |client, window, cx| match message {
                                    Ok(frame) => client.update(frame, window, cx),
                                    Err(e) => client.pause(&e, window, cx),
                                })
                                .is_err()
                            {
                                return;
                            }
                        }
                        let _ = this.update_in(cx, |client, window, cx| {
                            client.switch(Mode::Disconnected, window, cx);
                            client.status(
                                "Last known screen. Check ./loom list and open a new window.",
                                cx,
                            );
                        });
                    })
                    .detach();
                    if rich {
                        client.enable(window, cx);
                    }
                    client
                })
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}
