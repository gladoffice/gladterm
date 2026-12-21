//! Terminal cells own their geometry. Only ASCII runs can be subdivided.
mod blocks;
mod hints;
mod keyboard;
mod layout;
pub(crate) mod pictures;
use super::{
    BAR, Client, Mode,
    wire::{Frame, Run},
};
use gpui::{
    App, Bounds, ClipboardItem, Context, Div, ElementInputHandler, EntityInputHandler, Keystroke,
    Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    ScrollDelta, ScrollEvent, Size, UTF16Selection, Window, canvas, div, fill, font, outline,
    point, prelude::*, px, rgb, size,
};
use std::ops::Range;

const X: f32 = 20.;
const Y: f32 = 12.;

use crate::theme::{Preferences, Theme};

#[derive(Clone, Copy, PartialEq)]
pub struct Metrics {
    pub(super) font: f32,
    cw: f32,
    pub(crate) ch: f32,
}

impl Default for Metrics {
    fn default() -> Self {
        Self::new(crate::theme::DEFAULT_FONT_SIZE.into())
    }
}

impl Metrics {
    pub(super) fn new(font: f32) -> Self {
        let font = font.clamp(10., 32.);
        Self {
            font,
            cw: (font * 0.6).round(),
            ch: (font * 1.25).ceil(),
        }
    }

    pub fn configured(cx: &App, size: Option<f32>) -> Self {
        let options = cx.global::<Preferences>();
        let mut metrics = Self::new(size.unwrap_or(options.font_size.into()));
        let system = cx.text_system();
        let id = system.resolve_font(&font(options.font_family.clone()));
        if let Ok(width) = system.ch_advance(id, px(metrics.font)) {
            metrics.cw = f32::from(width).round().max(1.);
        }
        metrics
    }

    pub fn dimensions(self, viewport: Size<Pixels>, cx: &App) -> (usize, usize) {
        let columns = (f32::from(viewport.width) - 2. * X) / self.cw;
        let rows =
            (f32::from(viewport.height) - 2. * Y - BAR - cx.global::<Preferences>().bar_height())
                / self.ch;
        (
            columns.clamp(2., 400.) as usize,
            rows.clamp(1., 200.) as usize,
        )
    }

    fn cell(self, frame: &Frame, pos: Point<Pixels>) -> Cell {
        let row = ((f32::from(pos.y) - Y) / self.ch) as usize;
        let col = ((f32::from(pos.x) - X) / self.cw) as usize;
        (row.min(frame.rows - 1), col.min(frame.cols - 1))
    }

    // Mouse protocols report cells. Text selection instead starts and ends
    // at the nearest edge, including the edge after the last column.
    fn edge(self, frame: &Frame, pos: Point<Pixels>) -> Cell {
        let row = self.cell(frame, pos).0;
        let col = ((f32::from(pos.x) - X) / self.cw).round() as usize;
        (row, col.min(frame.cols))
    }

    fn offset(self, x: usize, y: usize) -> Point<Pixels> {
        point(px(x as f32 * self.cw), px(y as f32 * self.ch))
    }
}

pub fn initial_size() -> Size<Pixels> {
    // Keep the starting window footprint independent of the selected font.
    size(px(940.), px(866.))
}

// Row first so ordinary tuple ordering is reading order.
type Cell = (usize, usize);
type Span = (Cell, Cell);

#[derive(Clone, Copy)]
enum Drag {
    Text(Cell),
    Expand(Span, usize),
}

impl Drag {
    fn anchor(self) -> Span {
        match self {
            Self::Text(edge) => (edge, edge),
            Self::Expand(span, _) => span,
        }
    }

    fn selection(self, frame: &Frame, metrics: Metrics, pos: Point<Pixels>) -> Option<Span> {
        match self {
            Self::Text(anchor) => {
                let index = |(row, col): Cell| row * frame.cols + col;
                let cell = |i: usize| (i / frame.cols, i % frame.cols);
                let a = index(anchor);
                let b = index(metrics.edge(frame, pos));
                // Grid ranges use inclusive cell endpoints.
                (a != b).then(|| (cell(a.min(b)), cell(a.max(b) - 1)))
            }
            Self::Expand((start, end), clicks) => {
                let (left, right) = frame.span(metrics.cell(frame, pos), clicks);
                Some((start.min(left), end.max(right)))
            }
        }
    }
}

#[derive(Default, Clone)]
pub struct Grid {
    pub metrics: Metrics,
    releases: std::collections::HashMap<String, Vec<u8>>,
    hovered_link: Option<String>,
    hover_cell: Option<Cell>,
    selection: Option<Span>,
    drag: Option<Drag>,
    button: Option<u8>,
    last_motion: Option<(Cell, Modifiers)>,
    wheel: f32,
    pub mark: String,
    cursor_off: bool,
    layouts: std::rc::Rc<std::cell::RefCell<layout::Layouts>>,
}

impl Frame {
    pub fn reports_mouse(&self) -> bool {
        self.mode("mouse_click") || self.mode("mouse_drag") || self.mode("mouse_motion")
    }

    // Work on cell positions, not UTF-8 byte offsets. Each non-ASCII run is
    // one rendered grapheme, sometimes spanning several physical cells.
    fn separator(&self, (row, col): Cell) -> bool {
        let line = &self.lines[row];
        let i = line.partition_point(|run| run.0 + run.5 <= col);
        let Some(Run(x, text, _, _, _, width, _)) = line.get(i) else {
            // A wrapped row omits its last cell when a wide glyph moves
            // to the next row. A real trailing space has its own cell.
            return col + 1 != self.cols || !self.wraps.contains(&row);
        };
        if col < *x {
            return true;
        }
        let at = if text.is_ascii() && text.len() == *width {
            col - x
        } else {
            0
        };
        text[at..].starts_with(|c: char| c.is_whitespace() || "()[]{}<>\"',;|".contains(c))
    }

    fn span(&self, at: Cell, clicks: usize) -> Span {
        if clicks == 2 && self.separator(at) {
            return (at, at);
        }
        let (mut first, mut last) = (at.0, at.0);
        while first > 0 && self.wraps.contains(&(first - 1)) {
            first -= 1;
        }
        while last + 1 < self.rows && self.wraps.contains(&last) {
            last += 1;
        }
        if clicks >= 3 {
            return ((first, 0), (last, self.cols - 1));
        }
        let pos = |n: usize| (n / self.cols, n % self.cols);
        let mut a = at.0 * self.cols + at.1;
        let mut b = a;
        while a > first * self.cols && !self.separator(pos(a - 1)) {
            a -= 1;
        }
        while b + 1 < (last + 1) * self.cols && !self.separator(pos(b + 1)) {
            b += 1;
        }
        (pos(a), pos(b))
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
                "3" => 27,
                "4" => 28,
                "5" => 29,
                "6" => 30,
                "/" | "7" => 31,
                "8" => 127,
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

    fn mouse(&self, (row, col): Cell, mods: Modifiers, button: u8, up: bool) -> Vec<u8> {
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

pub(super) fn paste(text: &str, bracketed: bool) -> Result<Vec<u8>, &'static str> {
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
    pub fn new(metrics: Metrics) -> Self {
        Self {
            metrics,
            ..Self::default()
        }
    }

    pub fn cancel_gesture(&mut self) {
        self.hover_cell = None;
        self.hovered_link = None;
        self.releases.clear();
        self.drag = None;
        self.button = None;
        self.last_motion = None;
        self.wheel = 0.;
    }

    pub(super) fn drop_layouts(&self) {
        self.layouts.take();
    }

    pub fn reset(&mut self) {
        *self = Self {
            metrics: self.metrics,
            ..Self::default()
        };
    }

    pub fn invalidate(&mut self, f: &Frame, new: &Frame) {
        if f.terminal.keyboard != new.terminal.keyboard {
            self.releases.clear();
        }
        self.hover_cell = None;
        self.hovered_link = None;
        if let Some((a, b)) = self.selection.or_else(|| self.drag.map(Drag::anchor))
            && (f.offset != new.offset
                || f.cols != new.cols
                || f.rows != new.rows
                || f.mode("alt") != new.mode("alt")
                || (a.0.min(b.0)..=a.0.max(b.0)).any(|row| {
                    f.lines[row] != new.lines[row]
                        || f.wraps.contains(&row) != new.wraps.contains(&row)
                }))
        {
            self.selection = None;
            self.drag = None;
        }
        if (f.offset == 0) != (new.offset == 0) && new.reports_mouse() {
            self.cancel_gesture();
        } else if !new.reports_mouse() {
            self.button = None;
        }
        if f.modes != new.modes || (f.cols, f.rows) != (new.cols, new.rows) {
            self.last_motion = None;
        }
    }

    fn range(&self, frame: &Frame, row: usize) -> Range<usize> {
        self.selection
            .map_or(0..0, |span| Self::cell_range(frame, row, span))
    }

    fn cell_range(frame: &Frame, row: usize, (a, b): Span) -> Range<usize> {
        let ((y0, x0), (y1, x1)) = (a.min(b), a.max(b));
        if !(y0..=y1).contains(&row) {
            return 0..0;
        }
        let mut range =
            (if row == y0 { x0 } else { 0 })..(if row == y1 { x1 + 1 } else { frame.cols });
        // Touching any cell of a multi-cell grapheme selects the entire span.
        for Run(x, text, _, _, _, width, _) in frame.lines[row].iter() {
            if *width > 1
                && (!text.is_ascii() || text.len() != *width)
                && *x < range.end
                && x + width > range.start
            {
                range.start = range.start.min(*x);
                range.end = range.end.max(x + width);
            }
        }
        range
    }

    fn selected(&self, frame: &Frame) -> Option<String> {
        Some(Self::span_text(frame, self.selection?))
    }

    fn span_text(frame: &Frame, (a, b): Span) -> String {
        let mut text = String::new();
        let end = a.0.max(b.0);
        for row in a.0.min(b.0)..=end {
            let start = text.len();
            let range = Self::cell_range(frame, row, (a, b));
            let mut column = range.start;
            for Run(x, s, _, _, _, width, _) in frame.lines[row].iter() {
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
        text
    }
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
        let prefs = cx.global::<Preferences>();
        let family = crate::fonts::Face::Terminal.font(prefs);
        let theme = prefs.terminal();
        let default_shape = prefs.cursor_shape;
        let m = self.metrics;
        let rect = |x: usize, y: usize, width: usize| {
            Bounds::new(
                bounds.origin + m.offset(x, y),
                size(px(width as f32 * m.cw), px(m.ch)),
            )
        };
        // A Chat prompt or a smaller observer can expose just part of the grid.
        let mask = window.content_mask().bounds;
        let first = (f32::from(mask.top() - bounds.top()) / m.ch).floor() as usize;
        let end = (f32::from(mask.bottom() - bounds.top()) / m.ch).ceil() as usize;
        let visible = first.min(end).min(frame.rows)..end.min(frame.rows);
        let mut layouts = self.layouts.borrow_mut();
        layouts.prepare(&frame.lines[visible.clone()], &family, m, window);
        // Repaint only the glyphs touched by the selection or a block cursor.
        let overlay =
            |row: usize, range: Range<usize>, bg, fg, window: &mut Window| -> anyhow::Result<()> {
                let area = rect(range.start, row, range.len());
                window.paint_quad(fill(area, rgb(bg)));
                let runs = &frame.lines[row];
                for (Run(x, _, _, _, _, width, _), line) in runs.iter().zip(layouts.row(runs)) {
                    let left = range.start.max(*x);
                    let right = range.end.min(x + width);
                    if right > left {
                        line.paint(
                            rect(*x, row, *width).origin,
                            rect(left, row, right - left),
                            rgb(fg),
                            window,
                        )?;
                    }
                }
                Ok(())
            };
        self.paint_pictures(frame, bounds, true, window)?;
        for row in visible.clone() {
            let runs = &frame.lines[row];
            for (Run(x, _, fg, bg, flags, width, slots), line) in runs.iter().zip(layouts.row(runs))
            {
                let area = rect(*x, row, *width);
                if slots[1] != Some(17) {
                    window.paint_quad(fill(area, rgb(theme.resolve(*bg, slots[1]))));
                }
                let mut fg = rgb(theme.resolve(*fg, slots[0]));
                if flags & 16 != 0 {
                    fg.a = 0.62;
                }
                line.paint(area.origin, area, fg, window)?;
                for (bit, dy) in [(4, m.ch - 2.), (8, (m.ch / 2.).round())] {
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
                overlay(row, range, theme.selection.0, theme.selected_text.0, window)?;
            }
        }
        self.paint_pictures(frame, bounds, false, window)?;
        for link in &frame.terminal.links {
            if link.row >= frame.rows || link.end > frame.cols || link.end <= link.start {
                continue;
            }
            let area = rect(link.start, link.row, link.end - link.start);
            window.paint_quad(fill(
                Bounds::new(
                    area.origin + point(px(0.), px(m.ch - 2.)),
                    size(area.size.width, px(1.)),
                ),
                rgb(Theme::get(cx).ui().link),
            ));
        }
        if let Some((x, y)) = frame.cursor
            && visible.contains(&y)
            && (!active || !self.cursor_off)
        {
            use crate::theme::CursorShape;
            // Non-ASCII runs describe a whole grapheme, including its continuation cells.
            let line = &frame.lines[y];
            let i = line.partition_point(|run| run.0 + run.5 <= x);
            let range = match line.get(i) {
                Some(Run(start, text, _, _, _, width, _)) if *start <= x && !text.is_ascii() => {
                    *start..*start + width
                }
                _ => x..x + 1,
            };
            let area = rect(range.start, y, range.len());
            let ink = rgb(theme.cursor.0);
            let block = |fg, window: &mut Window| overlay(y, range, theme.cursor.0, fg, window);
            let hollow = outline(area, ink, Default::default());
            let beam = fill(Bounds::new(area.origin, size(px(2.), px(m.ch))), ink);
            if !active {
                window.paint_quad(hollow);
            } else if frame.mode("cursor_underline") {
                window.paint_quad(fill(
                    Bounds::new(
                        area.origin + point(px(0.), px(m.ch - 2.)),
                        size(area.size.width, px(2.)),
                    ),
                    ink,
                ));
            } else if frame.mode("cursor_block") {
                block(theme.cursor_text.0, window)?;
            } else if frame.mode("cursor_beam") {
                window.paint_quad(beam);
            } else {
                match default_shape {
                    CursorShape::HollowBlock => window.paint_quad(hollow),
                    CursorShape::VerticalBar => window.paint_quad(beam),
                    CursorShape::SolidBlock => block(theme.background.0, window)?,
                }
            }
        }
        if !self.mark.is_empty() {
            let line = layout::shape(&family, m, &self.mark.as_str().into(), 0, window);
            let (x, y) = frame.cursor.unwrap_or((0, frame.rows - 1));
            let mut origin = rect(x, y, 1).origin;
            origin.x = origin.x.min(bounds.right() - line.width).max(bounds.left());
            let area = Bounds::new(origin, size(line.width, px(m.ch)));
            window.paint_quad(fill(area, rgb(theme.foreground.0)));
            layout::paint(&line, origin, area, rgb(theme.background.0), window)?;
        }
        Ok(())
    }
}

impl Client {
    fn local_position(&self, position: Point<Pixels>) -> Point<Pixels> {
        if self.in_chat() {
            return position - self.chat.as_ref().unwrap().original.origin.get()
                + point(px(X), px(Y));
        }
        let area = self.area.expect("mouse event on a visible grid");
        position - point(px(area.x), px(area.y))
    }

    fn cell(&self, position: Point<Pixels>) -> Cell {
        self.grid
            .metrics
            .cell(&self.frame, self.local_position(position))
    }

    pub(super) fn stop_blink(&mut self) {
        self.cursor_timer = None;
        self.grid.cursor_off = false;
    }

    pub(super) fn update_blink(&mut self, w: &Window, cx: &mut Context<Self>) {
        if !cx.global::<Preferences>().always_blink
            || !self.active
            || !w.is_window_active()
            || !self.focus.is_focused(w)
            || !(matches!(self.mode, Mode::Terminal) || self.original_active())
            || self.frame.cursor.is_none()
            || self.frame.exit.is_some()
        {
            self.stop_blink();
        } else if self.cursor_timer.is_none() {
            self.cursor_timer = Some(cx.spawn(async |this, cx| {
                async_io::Timer::after(std::time::Duration::from_millis(500)).await;
                let _ = this.update(cx, |page, cx| {
                    page.cursor_timer = None;
                    page.grid.cursor_off = !page.grid.cursor_off;
                    cx.notify();
                });
            }));
        }
    }

    pub fn grid(&self, cx: &mut Context<Self>) -> Div {
        let grid = self.grid.clone();
        let frame = self.frame.clone();
        let focus = self.focus.clone();
        let input = self.accepts_grid_input().then(|| cx.entity());
        let origin = self
            .in_chat()
            .then(|| self.chat.as_ref().unwrap().original.origin.clone());
        let preview = self.in_chat() && !self.original_active();
        let canvas = canvas(
            |_, _, _| (),
            move |mut bounds, (), window, cx| {
                if let Some(origin) = origin {
                    // Clip the original grid, keeping its caret, mouse coordinates
                    // and IME positions in the PTY's original row/column space.
                    let m = grid.metrics;
                    let rows = ((f32::from(bounds.size.height) / m.ch).round() as usize).max(1);
                    let cols = ((f32::from(bounds.size.width) / m.cw) as usize).max(1);
                    let (x, y) = frame.cursor.unwrap_or((0, frame.rows.saturating_sub(1)));
                    let top = frame.rows.saturating_sub(rows).min(y.saturating_sub(1));
                    let left = x.saturating_sub(cols.saturating_sub(1));
                    bounds.origin -= m.offset(left, top);
                    origin.set(bounds.origin);
                }
                if let Some(entity) = input {
                    window.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx);
                }
                if let Err(e) = grid.paint(
                    &frame,
                    bounds,
                    !preview && focus.is_focused(window) && window.is_window_active(),
                    window,
                    cx,
                ) {
                    eprintln!("Cannot draw terminal text: {e}");
                }
            },
        )
        .size_full();
        let body = div()
            .flex_1()
            .min_h_0()
            .px(px(X))
            .py(px(if self.in_chat() { 4. } else { Y }))
            .overflow_hidden()
            .child(canvas);
        if self.handoff.is_some() || matches!(self.mode, Mode::Review { .. } | Mode::Disconnected) {
            return body;
        }
        if preview {
            return body.cursor_pointer().on_mouse_down(
                MouseButton::Left,
                cx.listener(|page, _, w, cx| {
                    w.prevent_default();
                    cx.stop_propagation();
                    page.focus_original(w, cx);
                }),
            );
        }
        // Keep right-click routing installed even when the previous frame
        // showed a pending paste. Only local menu navigation is safe then.
        if matches!(self.mode, Mode::Sending { .. }) {
            return body.on_mouse_down(MouseButton::Right, cx.listener(Self::down));
        }
        let mut body = body
            .when(self.grid.hovered_link.is_some(), |s| s.cursor_pointer())
            .on_any_mouse_down(cx.listener(Self::down))
            .capture_any_mouse_up(cx.listener(Self::up))
            .on_mouse_move(cx.listener(Self::motion))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::up))
            .on_scroll(cx.listener(Self::wheel));
        if !self.in_chat()
            && !self.view.watching()
            && self.frame.history > 0
            && !self.frame.mode("alt")
        {
            body = body.children(crate::scrollbar::vertical(
                crate::scrollbar::Area::History {
                    client: cx.weak_entity(),
                    history: self.frame.history,
                    rows: self.frame.rows,
                    offset: self.frame.offset,
                },
                cx,
            ));
        }
        if self.frame.reports_mouse() {
            for button in [MouseButton::Middle, MouseButton::Right] {
                body = body.on_mouse_up_out(button, cx.listener(Self::up));
            }
        }
        body
    }

    pub(super) fn accepts_input(&self) -> bool {
        self.can_type() && !self.chat.as_ref().is_some_and(|c| c.harness.is_acp())
    }

    // Control clients and file actions may only write to a full terminal.
    // The clipped prompt is for local, explicit user input only.
    pub(crate) fn accepts_grid_input(&self) -> bool {
        self.accepts_input()
            || (self.original_active()
                && self.active
                && self.menu.is_none()
                && self.handoff.is_none()
                && matches!(
                    self.mode,
                    Mode::Chat(crate::Projection::Events { checking: None, .. })
                ))
    }

    fn can_type(&self) -> bool {
        self.active
            && self.menu.is_none()
            && !self.view.watching()
            && matches!(self.mode, Mode::Terminal)
            && self.handoff.is_none()
    }

    pub(super) fn raw(&mut self, data: Vec<u8>, window: &mut Window, cx: &mut Context<Self>) {
        if !data.is_empty()
            && (self.accepts_grid_input()
                || (self.frame.inline.is_some() && data == [3] && self.can_type()))
            && self.frame.exit.is_none()
            && let Err(e) = self.view.input(data, self.native_target().cloned())
        {
            // Continuing after a missing byte could execute a different command.
            self.pause(&e, window, cx);
        }
    }

    pub fn report_focus(&mut self, active: bool, cx: &mut Context<Self>) {
        // Focus belongs to the tab, including its local ChatView. Only the
        // terminal grid may forward the user's keystrokes.
        if self.active
            && !self.view.watching()
            && matches!(self.mode, Mode::Terminal | Mode::Chat(_))
            && self.frame.mode("focus")
            && self.frame.exit.is_none()
            && let Err(e) = self.view.focus(active)
        {
            self.status(e, cx);
        }
    }

    pub fn activation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.active {
            return;
        }
        if !window.is_window_active() {
            self.menu = None;
            self.ime_check = None;
            self.handoff = None;
            self.grid.last_motion = None;
            self.grid.releases.clear();
        }
        self.report_focus(window.is_window_active(), cx);
        if window.is_window_active() && self.auto_chat(&self.frame, cx) {
            self.chat.as_mut().unwrap().open_when_ready = false;
            return self.enable(window, cx);
        }
        cx.notify();
    }

    pub(super) fn terminal_command(
        &mut self,
        cmd: gladterm_control::Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use gladterm_control::Action::*;
        let frame = &self.frame;
        match cmd {
            FontUp | FontDown | FontReset => {
                let size = match cmd {
                    FontUp => Some(self.grid.metrics.font + 1.),
                    FontDown => Some(self.grid.metrics.font - 1.),
                    _ => None,
                };
                self.grid.metrics = Metrics::configured(cx, size);
                self.status(
                    crate::i18n::msg("Font size {} px", &[&self.grid.metrics.font]),
                    cx,
                );
                self.resize(window, cx);
                window.invalidate_character_coordinates();
            }
            Copy => {
                if let Some(text) = self.grid.selected(frame) {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    self.status("Copied terminal selection.", cx);
                }
            }
            _ if self.view.watching() => {
                self.status("Watching only. Take control to type or scroll.", cx)
            }
            Paste | Primary => {
                let item = if cmd == Paste {
                    cx.read_from_clipboard()
                } else {
                    cx.read_from_primary()
                };
                if let Some(item) = item {
                    self.paste(item, window, cx)
                }
            }
            ClearScrollback => {
                let rx = match self.view.clear_scrollback() {
                    Ok(rx) => rx,
                    Err(error) => return self.status(error, cx),
                };
                cx.spawn(async move |this, cx| {
                    let message = match rx.recv().await {
                        Ok(Ok(_)) => "Scrollback cleared.".to_owned(),
                        Ok(Err(error)) => error,
                        Err(_) => return, // The view was disconnected.
                    };
                    let _ = this.update(cx, |page, cx| {
                        if matches!(page.mode, Mode::Terminal) {
                            page.status(message, cx);
                        }
                    });
                })
                .detach();
            }
            LineUp | LineDown | PageUp | PageDown | Start | End => {
                let rows = frame.rows as i32;
                let delta = match cmd {
                    LineUp => 1,
                    LineDown => -1,
                    PageUp => rows,
                    PageDown => -rows,
                    Start => i32::MAX,
                    _ => i32::MIN,
                };
                if let Err(e) = self.view.scroll(delta) {
                    self.status(e, cx)
                }
            }
            _ => unreachable!(),
        }
    }

    // Historical rows have no corresponding mouse coordinates in the program.
    fn mouse_to_program(&self, modifiers: Modifiers) -> bool {
        self.frame.offset == 0 && !modifiers.shift && !self.view.watching()
    }

    fn down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.mode, Mode::Paused) {
            self.show_grid(window, cx);
            return;
        }
        if self.original_active() {
            self.focus_original(window, cx);
        }
        let frame = &self.frame;
        if e.button == MouseButton::Left
            && e.modifiers.control
            && let Some(uri) = frame.uri(self.cell(e.position))
        {
            hints::browse(uri, cx);
            return;
        }
        let report = self.mouse_to_program(e.modifiers) && frame.reports_mouse();
        if e.button == MouseButton::Left
            && e.modifiers == Modifiers::control()
            && !report
            && let Some(location) = self.location_at(self.cell(e.position), cx)
        {
            self.open_terminal_location(location, cx);
            return;
        }
        if e.button == MouseButton::Right && !report {
            let selected = self.grid.selected(frame);
            if e.modifiers == Modifiers::default()
                && cx.global::<Preferences>().right_click_copy_paste
            {
                if let Some(text) = selected {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    self.grid.selection = None;
                    self.status("Copied terminal selection.", cx);
                } else {
                    self.terminal_command(gladterm_control::Action::Paste, window, cx);
                }
                return;
            }
            return self.grid_menu(selected, e, window, cx);
        }
        self.grid.selection = None;
        self.grid.drag = None;
        self.grid.last_motion = None;
        let point = self.cell(e.position);
        if report {
            let button = match e.button {
                MouseButton::Left => 0,
                MouseButton::Middle => 1,
                MouseButton::Right => 2,
                _ => return,
            };
            self.grid.button = Some(button);
            self.raw(frame.mouse(point, e.modifiers, button, false), window, cx);
        } else if e.button == MouseButton::Middle {
            if let Some(item) = cx.read_from_primary() {
                self.paste(item, window, cx);
            }
        } else if e.button == MouseButton::Left {
            self.grid.drag = Some(if e.click_count < 2 {
                Drag::Text(
                    self.grid
                        .metrics
                        .edge(frame, self.local_position(e.position)),
                )
            } else {
                let anchor = frame.span(point, e.click_count);
                self.grid.selection = Some(anchor);
                Drag::Expand(anchor, e.click_count)
            });
        }
        cx.notify();
    }

    fn up(&mut self, e: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(button) = self.grid.button.take() {
            self.grid.last_motion = None;
            let frame = &self.frame;
            self.raw(
                frame.mouse(self.cell(e.position), e.modifiers, button, true),
                window,
                cx,
            );
        } else if e.button == MouseButton::Left
            && let Some(drag) = self.grid.drag.take()
        {
            self.select_to(drag, e.position, cx);
            if let Some(text) = self.grid.selected(&self.frame) {
                cx.write_to_primary(ClipboardItem::new_string(text));
            }
        }
    }

    fn select_to(&mut self, drag: Drag, position: Point<Pixels>, cx: &mut Context<Self>) {
        let selection = drag.selection(
            &self.frame,
            self.grid.metrics,
            self.local_position(position),
        );
        if selection != self.grid.selection {
            self.grid.selection = selection;
            cx.notify();
        }
    }

    fn motion(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.active {
            return;
        }
        let point = self.cell(e.position);
        self.hover_terminal_link(point, cx);
        let frame = &self.frame;
        if let Some(drag) = self.grid.drag
            && e.dragging()
        {
            self.select_to(drag, e.position, cx);
        } else if self.mouse_to_program(e.modifiers)
            && (frame.mode("mouse_motion")
                || frame.mode("mouse_drag") && self.grid.button.is_some())
        {
            // These protocols report character cells. Sub-cell pointer
            // movement would send identical bytes ahead of the next key.
            if self.grid.last_motion == Some((point, e.modifiers)) {
                return;
            }
            self.grid.last_motion = Some((point, e.modifiers));
            self.raw(
                frame.mouse(
                    point,
                    e.modifiers,
                    32 + self.grid.button.unwrap_or(3),
                    false,
                ),
                window,
                cx,
            );
        } else {
            self.grid.last_motion = None;
        }
    }

    fn wheel(&mut self, e: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let frame = &self.frame;
        if !self.accepts_grid_input() {
            return;
        }
        let to_program = self.mouse_to_program(e.modifiers);
        let reporting = to_program && frame.reports_mouse();
        let arrows = to_program && frame.mode("alt") && frame.mode("alternate_scroll");
        self.grid.wheel += match e.delta {
            ScrollDelta::Pixels(p) => f32::from(p.y) / self.grid.metrics.ch,
            // A wheel notch is three lines in GPUI but one event in a TUI.
            ScrollDelta::Lines(p) => {
                let lines = if e.modifiers.shift && p.y == 0. {
                    p.x
                } else {
                    p.y
                };
                if reporting || arrows {
                    lines / 3.
                } else {
                    lines / 3. * f32::from(cx.global::<Preferences>().wheel_lines)
                }
            }
        };
        let steps = self.grid.wheel.trunc() as i32;
        self.grid.wheel -= steps as f32;
        if steps == 0 {
            return;
        }
        if reporting {
            self.raw(
                frame
                    .mouse(
                        self.cell(e.position),
                        e.modifiers,
                        if steps > 0 { 64 } else { 65 },
                        false,
                    )
                    .repeat(steps.unsigned_abs() as usize),
                window,
                cx,
            );
        } else if arrows {
            let prefix = if frame.mode("app_cursor") { "O" } else { "[" };
            let arrow = if steps > 0 { "A" } else { "B" };
            self.raw(
                format!("\x1b{prefix}{arrow}")
                    .repeat(steps.unsigned_abs() as usize)
                    .into_bytes(),
                window,
                cx,
            );
        } else if let Err(e) = self.view.scroll(steps) {
            self.status(e, cx);
        }
    }
}

// An append-only sink. Already committed PTY input cannot be edited or queried by an IME.
impl EntityInputHandler for Client {
    fn paste(&mut self, item: ClipboardItem, window: &mut Window, cx: &mut Context<Self>) {
        if self.accepts_grid_input()
            && self.focus.is_focused(window)
            && window.is_window_active()
            && let Some(text) = item.text()
        {
            let frame = &self.frame;
            if !self.grid.mark.is_empty() {
                return self.status(super::COMPOSING, cx);
            }
            match paste(&text, frame.mode("bracketed")) {
                Ok(data) if self.ime.review_paste() => {
                    if data.len() > 128 * 1024 {
                        return self.status("Paste in chunks smaller than 128 KiB.", cx);
                    }
                    self.preview(frame.seq, text, data, window, cx);
                }
                Ok(data) if self.original_active() => self.paste_original(data, window, cx),
                Ok(data) => self.guarded_paste(data, frame.seq, None, window, cx),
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
        if self.accepts_grid_input() && self.focus.is_focused(window) && window.is_window_active() {
            if text.chars().any(char::is_control) {
                return self.status(
                    "Input contains control characters. Use Ctrl Shift V to paste.",
                    cx,
                );
            }
            self.raw(text.as_bytes().to_vec(), window, cx);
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
        if self.accepts_grid_input() && self.focus.is_focused(window) && window.is_window_active() {
            crate::observe_preedit(text, cx);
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
        let frame = &self.frame;
        let (x, y) = frame.cursor.unwrap_or((0, frame.rows - 1));
        let m = self.grid.metrics;
        Some(Bounds::new(
            bounds.origin + m.offset(x, y),
            size(px(m.cw), px(m.ch)),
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
    pub(super) fn frame() -> Frame {
        let run =
            |col, text: &str, width| Run(col, text.into(), 0xffffff, 0x10151e, 0, width, [None; 2]);
        Frame {
            terminal: Default::default(),
            pictures: Vec::new(),
            inline: None,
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
    fn dragging_in_a_joined_emoji_copies_it_once_and_highlights_all_cells() {
        let mut f = frame();
        f.lines[0] = vec![Run(1, "👩‍💻".into(), 0xffffff, 0, 0, 4, [None; 2])].into();
        let grid = Grid {
            selection: Some(((0, 3), (0, 4))),
            ..Default::default()
        };
        assert_eq!(grid.range(&f, 0), 1..5);
        assert_eq!(grid.selected(&f).unwrap(), "👩‍💻");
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
    fn word_and_line_cross_soft_wrap_but_stop_before_a_hard_break() {
        let mut f = frame();
        let mut grid = Grid {
            selection: Some(f.span((0, 3), 2)),
            ..Grid::default()
        };
        assert_eq!(grid.selected(&f).as_deref(), Some("go中e\u{301}"));
        grid.selection = Some(f.span((1, 1), 3));
        assert_eq!(grid.selected(&f).as_deref(), Some("go中e\u{301} go"));
        let mut changed = f.clone();
        changed.seq += 1;
        assert!(f.same_grid(&changed));
        changed.lines[2] = vec![].into();
        assert!(!f.same_grid(&changed));
        grid.invalidate(&f, &changed);
        assert!(grid.selection.is_some());
        f.wraps.clear();
        grid.invalidate(&changed, &f);
        assert!(grid.selection.is_none());
    }

    #[test]
    fn double_click_stops_at_angle_brackets_across_a_wrap() {
        let mut f = frame();
        f.lines[0] = vec![Run(0, " <http".into(), 0, 0, 0, 6, [None; 2])].into();
        f.lines[1] = vec![Run(0, "://x>".into(), 0, 0, 0, 5, [None; 2])].into();
        let g = Grid {
            selection: Some(f.span((1, 3), 2)),
            ..Grid::default()
        };
        assert_eq!(g.selected(&f).as_deref(), Some("http://x"));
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
    fn drag_selects_between_edges_in_either_direction() {
        let f = frame();
        let m = Metrics::default();
        let at = |col: f32, row: usize| point(px(X + m.cw * col), px(Y + row as f32 * m.ch));
        let drag = |a, b| Drag::Text(m.edge(&f, a)).selection(&f, m, b);
        let one = Some(((0, 0), (0, 0)));
        assert_eq!(drag(at(0.1, 0), at(0.9, 0)), one);
        assert_eq!(drag(at(1.2, 0), at(0., 0)), one);
        assert_eq!(drag(at(0.7, 0), at(1.2, 0)), None);
        let cols = f.cols as f32;
        assert_eq!(drag(at(cols, 0), at(1., 1)), Some(((1, 0), (1, 0))));
        assert_eq!(drag(at(cols, 0), at(0., 1)), None);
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
        let m = Metrics::default();
        let p = m.cell(&frame, point(px(X + m.cw), px(Y + m.ch)));
        assert_eq!(
            frame.mouse(p, Modifiers::default(), 0, true),
            b"\x1b[<0;2;2m"
        );
    }
}
