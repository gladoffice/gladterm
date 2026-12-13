//! Terminal cells own their geometry. Only ASCII runs can be subdivided.
use super::{
    BAR, Client, FOOTER, Mode,
    wire::{Frame, Run},
};
use gpui::{
    App, Bounds, ClipboardItem, ContentMask, Context, Div, ElementInputHandler, EntityInputHandler,
    FontStyle, FontWeight, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, Size, TextRun, UTF16Selection, Window,
    canvas, div, fill, font, outline, point, prelude::*, px, rgb, rgba, size,
};
use std::ops::Range;

const CW: f32 = 9.;
const CH: f32 = 19.;
const X: f32 = 20.;
const Y: f32 = 12.;

pub fn initial_size() -> Size<Pixels> {
    size(px(CW * 100. + 2. * X), px(CH * 40. + 2. * Y + BAR + FOOTER))
}

pub fn dimensions(viewport: Size<Pixels>) -> (usize, usize) {
    let columns = (f32::from(viewport.width) - 2. * X) / CW;
    let rows = (f32::from(viewport.height) - 2. * Y - BAR - FOOTER) / CH;
    (
        columns.clamp(2., 400.) as usize,
        rows.clamp(1., 200.) as usize,
    )
}

// Row first so ordinary tuple ordering is reading order.
type Cell = (usize, usize);

#[derive(Default, Clone)]
pub struct Grid {
    selection: Option<(Cell, Cell)>,
    button: Option<u8>,
    wheel: f32,
    pub mark: String,
}

impl Frame {
    pub fn reports_mouse(&self) -> bool {
        self.mode("mouse_click") || self.mode("mouse_drag") || self.mode("mouse_motion")
    }

    fn cell(&self, pos: Point<Pixels>) -> Cell {
        let row = ((f32::from(pos.y) - BAR - Y) / CH) as usize;
        let col = ((f32::from(pos.x) - X) / CW) as usize;
        (row.min(self.rows - 1), col.min(self.cols - 1))
    }

    fn key(&self, stroke: &Keystroke) -> Option<Vec<u8>> {
        let m = stroke.modifiers;
        let key = stroke.key.as_str();
        let modifier = 1 + m.shift as u8 + 2 * m.alt as u8 + 4 * m.control as u8;
        let suffix = match key {
            "up" => "A",
            "down" => "B",
            "right" => "C",
            "left" => "D",
            "home" => "H",
            "end" => "F",
            "f1" => "P",
            "f2" => "Q",
            "f3" => "R",
            "f4" => "S",
            _ => "",
        };
        if !suffix.is_empty() {
            let prefix = if modifier != 1 {
                format!("[1;{modifier}")
            } else if key.starts_with('f') || self.mode("app_cursor") {
                "O".to_owned()
            } else {
                "[".to_owned()
            };
            return Some(format!("\x1b{prefix}{suffix}").into_bytes());
        }
        let number = match key {
            "insert" => 2,
            "delete" => 3,
            "pageup" => 5,
            "pagedown" => 6,
            "f5" => 15,
            "f6" => 17,
            "f7" => 18,
            "f8" => 19,
            "f9" => 20,
            "f10" => 21,
            "f11" => 23,
            "f12" => 24,
            _ => 0,
        };
        if number != 0 {
            let suffix = if modifier == 1 {
                String::new()
            } else {
                format!(";{modifier}")
            };
            return Some(format!("\x1b[{number}{suffix}~").into_bytes());
        }
        let mut bytes = match key {
            "enter" => vec![b'\r'],
            "backspace" => vec![if m.control { 8 } else { 127 }],
            "escape" => vec![27],
            "tab" if m.shift => b"\x1b[Z".to_vec(),
            "tab" => vec![b'\t'],
            _ if m.control => vec![match key {
                "space" | "2" => 0,
                "/" => 31,
                k if matches!(k.as_bytes(), [b'@'..=b'_' | b'a'..=b'z']) => k.as_bytes()[0] & 31,
                _ => return None,
            }],
            _ if m.alt => stroke.key_char.as_ref()?.as_bytes().to_vec(),
            // Normal printing keys and IME commits go through EntityInputHandler, once.
            _ => return None,
        };
        if m.alt {
            bytes.insert(0, 27);
        }
        Some(bytes)
    }

    fn mouse(&self, pos: Point<Pixels>, mods: Modifiers, button: u8, up: bool) -> Vec<u8> {
        let (row, col) = self.cell(pos);
        let flags = 8 * mods.alt as u8 + 16 * mods.control as u8;
        if self.mode("sgr_mouse") {
            let end = if up { 'm' } else { 'M' };
            format!("\x1b[<{};{};{}{end}", flags + button, col + 1, row + 1).into_bytes()
        } else if row < 223 && col < 223 {
            vec![
                27,
                b'[',
                b'M',
                32 + flags + if up { 3 } else { button },
                33 + col as u8,
                33 + row as u8,
            ]
        } else {
            Vec::new()
        }
    }
}

fn paste(text: &str, bracketed: bool) -> Result<Vec<u8>, &'static str> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    if text
        .chars()
        .any(|c| c.is_control() && !(bracketed && matches!(c, '\n' | '\t')))
    {
        return Err("Paste blocked. Remove control characters or paste one line at a time.");
    }
    Ok(if bracketed {
        format!("\x1b[200~{text}\x1b[201~").into_bytes()
    } else {
        text.into_bytes()
    })
}

impl Grid {
    pub fn invalidate(&mut self, old: Option<&Frame>, new: &Frame) {
        if self.selection.is_some()
            && old.is_some_and(|f| {
                f.offset != new.offset
                    || f.cols != new.cols
                    || f.wraps != new.wraps
                    || f.lines != new.lines
            })
        {
            self.selection = None;
        }
        if !new.reports_mouse() {
            self.button = None;
        }
    }

    fn range(&self, frame: &Frame, row: usize) -> Range<usize> {
        let Some((a, b)) = self.selection else {
            return 0..0;
        };
        let ((y0, x0), (y1, x1)) = (a.min(b), a.max(b));
        if !(y0..=y1).contains(&row) {
            return 0..0;
        }
        let mut range =
            (if row == y0 { x0 } else { 0 })..(if row == y1 { x1 + 1 } else { frame.cols });
        // Touching the second cell of a wide glyph selects both cells.
        for Run(x, text, _, _, _, width) in frame.lines[row].iter() {
            if *width == 2
                && (!text.is_ascii() || text.len() != *width)
                && *x < range.end
                && x + 2 > range.start
            {
                range.start = range.start.min(*x);
                range.end = range.end.max(x + 2);
            }
        }
        range
    }

    fn selected(&self, frame: &Frame) -> Option<String> {
        let (a, b) = self.selection?;
        let mut text = String::new();
        let end = a.0.max(b.0);
        for row in a.0.min(b.0)..=end {
            let start = text.len();
            let range = self.range(frame, row);
            let mut column = range.start;
            for Run(x, s, _, _, _, width) in frame.lines[row].iter() {
                if x + width <= range.start || *x >= range.end {
                    continue;
                }
                text.extend(std::iter::repeat_n(' ', x.saturating_sub(column)));
                if s.is_ascii() && s.len() == *width {
                    text.push_str(&s[range.start.saturating_sub(*x)..(range.end - x).min(*width)]);
                } else {
                    text.push_str(s);
                }
                column = x + width;
            }
            if row == end || !frame.wraps.contains(&row) {
                text.truncate(start + text[start..].trim_end_matches(' ').len());
                if row < end {
                    text.push('\n');
                }
            }
        }
        Some(text)
    }
}

fn shape(text: &str, flags: u8, fg: gpui::Rgba, window: &Window) -> gpui::ShapedLine {
    let mut face = font("DejaVu Sans Mono");
    if flags & 1 != 0 {
        face.weight = FontWeight::BOLD;
    }
    if flags & 2 != 0 {
        face.style = FontStyle::Italic;
    }
    let run = TextRun {
        len: text.len(),
        font: face,
        color: fg.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window.text_system().shape_line(
        text.to_owned().into(),
        px(15.),
        &[run],
        text.is_ascii().then_some(px(CW)),
    )
}

impl Grid {
    fn paint(
        &self,
        frame: &Frame,
        bounds: Bounds<Pixels>,
        active: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> anyhow::Result<()> {
        let rect = |x: usize, y: usize, width: usize| {
            Bounds::new(
                bounds.origin + point(px(x as f32 * CW), px(y as f32 * CH)),
                size(px(width as f32 * CW), px(CH)),
            )
        };
        for (row, runs) in frame.lines.iter().enumerate() {
            for Run(x, text, fg, bg, flags, width) in runs.iter() {
                let area = rect(*x, row, *width);
                if *bg != 0x10151e {
                    window.paint_quad(fill(area, rgb(*bg)));
                }
                let fg = rgb(*fg);
                if !text.trim().is_empty() {
                    let line = shape(text, *flags, fg, window);
                    window.with_content_mask(Some(ContentMask { bounds: area }), |window| {
                        line.paint(area.origin, px(CH), gpui::TextAlign::Left, None, window, cx)
                    })?;
                }
                for (bit, dy) in [(4, 17.), (8, 10.)] {
                    if flags & bit != 0 {
                        let origin = area.origin + point(px(0.), px(dy));
                        window.paint_quad(fill(
                            Bounds::new(origin, size(area.size.width, px(1.))),
                            fg,
                        ));
                    }
                }
            }
            let range = self.range(frame, row);
            if !range.is_empty() {
                window.paint_quad(fill(rect(range.start, row, range.len()), rgba(0x609eff66)));
            }
        }
        if let Some((x, y)) = frame.cursor {
            let area = rect(x, y, 1);
            window.paint_quad(outline(area, rgb(0x84e6ce), Default::default()));
            if active {
                window.paint_quad(fill(
                    Bounds::new(area.origin, size(px(2.), px(CH))),
                    rgb(0x84e6ce),
                ));
            }
        }
        if !self.mark.is_empty() {
            let line = shape(&self.mark, 0, rgb(0x10151e), window);
            let (x, y) = frame.cursor.unwrap_or((0, frame.rows - 1));
            let mut origin = rect(x, y, 1).origin;
            origin.x = origin.x.min(bounds.right() - line.width).max(bounds.left());
            window.paint_quad(fill(
                Bounds::new(origin, size(line.width, px(CH))),
                rgb(0xd9e2ef),
            ));
            line.paint(origin, px(CH), gpui::TextAlign::Left, None, window, cx)?;
        }
        Ok(())
    }
}

impl Client {
    pub fn grid(&self, cx: &mut Context<Self>) -> Div {
        let grid = self.grid.clone();
        let frame = self.frame.clone();
        let focus = self.focus.clone();
        let input = self.accepts_input().then(|| cx.entity());
        let canvas = canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                if let Some(entity) = input {
                    window.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx);
                }
                if let Some(frame) = frame
                    && let Err(e) = grid.paint(
                        &frame,
                        bounds,
                        focus.is_focused(window) && window.is_window_active(),
                        window,
                        cx,
                    )
                {
                    eprintln!("Cannot draw terminal text: {e}");
                }
            },
        )
        .size_full();
        let body = div()
            .flex_1()
            .min_h_0()
            .px(px(X))
            .py(px(Y))
            .overflow_hidden()
            .child(canvas);
        if self.handoff.is_some()
            || matches!(
                self.mode,
                Mode::Review { .. } | Mode::Sending { .. } | Mode::Disconnected
            )
        {
            return body;
        }
        let mut body = body
            .on_any_mouse_down(cx.listener(Self::down))
            .capture_any_mouse_up(cx.listener(Self::up))
            .on_mouse_move(cx.listener(Self::motion))
            .on_scroll(cx.listener(Self::wheel));
        if self
            .frame
            .as_ref()
            .is_some_and(|frame| frame.reports_mouse())
        {
            for button in [MouseButton::Left, MouseButton::Middle, MouseButton::Right] {
                body = body.on_mouse_up_out(button, cx.listener(Self::up));
            }
        }
        body
    }

    fn accepts_input(&self) -> bool {
        self.active && matches!(self.mode, Mode::Terminal) && self.handoff.is_none()
    }

    pub fn raw(&mut self, data: Vec<u8>, cx: &mut Context<Self>) {
        if !data.is_empty()
            && self.accepts_input()
            && let Err(e) = self.view.input(data)
        {
            self.status(e, cx);
        }
    }

    pub fn activation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.active {
            return;
        }
        if !window.is_window_active() {
            self.handoff = None;
        }
        if self.frame.as_ref().is_some_and(|f| f.mode("focus")) {
            self.raw(
                if window.is_window_active() {
                    b"\x1b[I"
                } else {
                    b"\x1b[O"
                }
                .to_vec(),
                cx,
            );
        }
        cx.notify();
    }

    pub fn terminal_key(
        &mut self,
        stroke: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(frame) = &self.frame else {
            return;
        };
        let m = stroke.modifiers;
        let key = stroke.key.as_str();
        if m.shift && m.control && key == "c" {
            if let Some(text) = self.grid.selected(frame) {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.status("Copied terminal selection.", cx);
            }
        } else if m.shift && m.control && key == "v" {
            if let Some(item) = cx.read_from_clipboard() {
                self.paste(item, window, cx);
            }
        } else if m.shift && matches!(key, "pageup" | "pagedown") {
            let rows = frame.rows as i32;
            if let Err(e) = self.view.scroll(if key == "pageup" { rows } else { -rows }) {
                self.status(e, cx);
            }
        } else if let Some(data) = frame.key(stroke) {
            self.raw(data, cx);
        } else {
            return;
        }
        cx.stop_propagation();
    }

    fn down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.mode, Mode::Paused) {
            self.show_grid(window, cx);
            return;
        }
        let Some(frame) = &self.frame else {
            return;
        };
        self.grid.selection = None;
        if !e.modifiers.shift && frame.reports_mouse() {
            let button = match e.button {
                MouseButton::Left => 0,
                MouseButton::Middle => 1,
                MouseButton::Right => 2,
                _ => return,
            };
            self.grid.button = Some(button);
            self.raw(frame.mouse(e.position, e.modifiers, button, false), cx);
        } else if e.button == MouseButton::Left {
            let point = frame.cell(e.position);
            self.grid.selection = Some((point, point));
        }
        cx.notify();
    }

    fn up(&mut self, e: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let (Some(frame), Some(button)) = (&self.frame, self.grid.button.take()) {
            self.raw(frame.mouse(e.position, e.modifiers, button, true), cx);
        }
    }

    fn motion(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(frame) = &self.frame else {
            return;
        };
        if let Some((anchor, _)) = self.grid.selection
            && e.dragging()
        {
            self.grid.selection = Some((anchor, frame.cell(e.position)));
            cx.notify();
        } else if !e.modifiers.shift
            && (frame.mode("mouse_motion")
                || frame.mode("mouse_drag") && self.grid.button.is_some())
        {
            self.raw(
                frame.mouse(
                    e.position,
                    e.modifiers,
                    32 + self.grid.button.unwrap_or(3),
                    false,
                ),
                cx,
            );
        }
    }

    fn wheel(&mut self, e: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(frame) = &self.frame else {
            return;
        };
        if !matches!(self.mode, Mode::Terminal) {
            return;
        }
        self.grid.wheel += match e.delta {
            ScrollDelta::Pixels(p) => f32::from(p.y) / CH,
            // GPUI 0.3.0's X11 and Wayland backends emit three lines per notch.
            ScrollDelta::Lines(p) => (if e.modifiers.shift { p.x } else { p.y }) / 3.,
        };
        let steps = self.grid.wheel.trunc() as i32;
        self.grid.wheel -= steps as f32;
        if steps == 0 {
            return;
        }
        if !e.modifiers.shift && frame.reports_mouse() {
            self.raw(
                frame
                    .mouse(
                        e.position,
                        e.modifiers,
                        if steps > 0 { 64 } else { 65 },
                        false,
                    )
                    .repeat(steps.unsigned_abs() as usize),
                cx,
            );
        } else if !e.modifiers.shift && frame.mode("alt") && frame.mode("alternate_scroll") {
            let prefix = if frame.mode("app_cursor") { "O" } else { "[" };
            let arrow = if steps > 0 { "A" } else { "B" };
            self.raw(
                format!("\x1b{prefix}{arrow}")
                    .repeat(steps.unsigned_abs() as usize)
                    .into_bytes(),
                cx,
            );
        } else if let Err(e) = self.view.scroll(3 * steps) {
            self.status(e, cx);
        }
    }
}

// An append-only sink. Already committed PTY input cannot be edited or queried by an IME.
impl EntityInputHandler for Client {
    fn paste(&mut self, item: ClipboardItem, window: &mut Window, cx: &mut Context<Self>) {
        if self.accepts_input()
            && self.focus.is_focused(window)
            && window.is_window_active()
            && let (Some(frame), Some(text)) = (&self.frame, item.text())
        {
            if !self.grid.mark.is_empty() {
                return self.status(super::COMPOSING, cx);
            }
            match paste(&text, frame.mode("bracketed")) {
                Ok(data) if self.xim => {
                    if data.len() > 128 * 1024 {
                        return self.status("Paste in chunks smaller than 128 KiB.", cx);
                    }
                    self.preview(frame.seq, text, data, window, cx);
                }
                Ok(data) => self.guarded_paste(data, frame.seq, window, cx),
                Err(e) => self.status(e, cx),
            }
        }
    }

    fn text_for_range(
        &mut self,
        r: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let units: Vec<u16> = self.grid.mark.encode_utf16().collect();
        let text = String::from_utf16(units.get(r.clone())?).ok()?;
        *adjusted = Some(r);
        Some(text)
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let end = self.grid.mark.encode_utf16().count();
        Some(UTF16Selection {
            range: end..end,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        (!self.grid.mark.is_empty()).then(|| 0..self.grid.mark.encode_utf16().count())
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.grid.mark.clear();
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.grid.mark.is_empty() {
            self.unmark_text(window, cx);
        }
        if self.accepts_input() && self.focus.is_focused(window) && window.is_window_active() {
            if text.chars().any(char::is_control) {
                return self.status(
                    "Input contains control characters. Use Ctrl Shift V to paste.",
                    cx,
                );
            }
            self.raw(text.as_bytes().to_vec(), cx);
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.accepts_input() && self.focus.is_focused(window) && window.is_window_active() {
            self.grid.mark = text.to_owned();
            cx.notify();
        }
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let frame = self.frame.as_ref()?;
        let (x, y) = frame.cursor.unwrap_or((0, frame.rows - 1));
        Some(Bounds::new(
            bounds.origin + point(px(x as f32 * CW), px(y as f32 * CH)),
            size(px(CW), px(CH)),
        ))
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame() -> Frame {
        let run = |col, text: &str, width| Run(col, text.to_owned(), 0xffffff, 0x10151e, 0, width);
        Frame {
            seq: 1,
            cols: 6,
            rows: 3,
            offset: 0,
            history: 0,
            cursor: None,
            modes: vec![],
            exit: None,
            wraps: vec![0],
            lines: vec![
                vec![
                    run(0, "go", 2),
                    run(2, "中", 2),
                    run(4, "e\u{301}", 1),
                    run(5, " ", 1),
                ]
                .into(),
                vec![run(0, "go", 2)].into(),
                vec![run(0, "home", 4)].into(),
            ],
        }
    }

    #[test]
    fn drag_across_wide_glyph_and_soft_wrap_preserves_combining_text() {
        let f = frame();
        let grid = Grid {
            selection: Some(((2, 1), (0, 3))),
            ..Default::default()
        };
        assert_eq!(grid.range(&f, 0), 2..6);
        assert_eq!(grid.selected(&f).as_deref(), Some("中e\u{301} go\nho"));
    }

    #[test]
    fn paste_cannot_inject_bracket_terminator_or_implicit_return() {
        assert!(paste("echo hi\n", false).is_err());
        assert!(paste("hi\x1b[201~", true).is_err());
        assert_eq!(
            paste("hi\r\nworld", true).unwrap(),
            b"\x1b[200~hi\nworld\x1b[201~"
        );
    }

    #[test]
    fn keys_and_mouse_track_visible_terminal_modes() {
        let mut frame = frame();
        let encode =
            |frame: &Frame, s: &'static str| frame.key(&Keystroke::parse(s).unwrap()).unwrap();
        assert_eq!(encode(&frame, "up"), b"\x1b[A");
        assert_eq!(encode(&frame, "ctrl-c"), [3]);
        frame.modes = vec!["app_cursor".into(), "sgr_mouse".into()];
        assert_eq!(encode(&frame, "up"), b"\x1bOA");
        assert_eq!(encode(&frame, "ctrl-right"), b"\x1b[1;5C");
        let p = point(px(X + CW), px(BAR + Y + CH));
        assert_eq!(
            frame.mouse(p, Modifiers::default(), 0, true),
            b"\x1b[<0;2;2m"
        );
    }
}
