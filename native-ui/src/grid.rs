//! Terminal cells own their geometry. Only ASCII runs can be subdivided.
mod blocks;
mod capture;
mod contrast;
mod decoration;
mod hints;
pub(crate) use hints::web_url;
mod keyboard;
#[cfg(test)]
pub(crate) use keyboard::all_keys;
mod layout;
mod line;
pub(crate) use line::line;
mod mouse;
mod search;
pub(crate) use search::{Search, Text as SearchText};
mod selection;
use selection::Destination;
pub(crate) use selection::{begin_copy, is_last_copy, note_copy, notice};
pub(crate) mod pictures;
use super::{
    BAR, Client, Mode,
    wire::{Frame, MAX_INPUT, Run, TOO_LONG},
};
use gpui::{
    App, Bounds, ClipboardItem, Context, Div, ElementInputHandler, EntityInputHandler, Keystroke,
    Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    ScrollEvent, Size, UTF16Selection, Window, canvas, div, fill, font, outline, point, prelude::*,
    px, rgb, size,
};
use std::ops::Range;
use unicode_width::UnicodeWidthStr;

const X: f32 = 20.;
const Y: f32 = 12.;

use crate::{
    terminal::CELL,
    theme::{Preferences, Theme},
};

#[derive(Clone, Copy, PartialEq)]
pub struct Metrics {
    pub(super) font: f32,
    pub(crate) cw: f32,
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

    /// The room that this many columns and lines need, without the bar above.
    /// Half a cell more, so that rounding a divider cannot cost one.
    pub fn room(self, cols: f32, rows: f32, cx: &App) -> (f32, f32) {
        (
            (cols + 0.5) * self.cw + 2. * X,
            (rows + 0.5) * self.ch + 2. * Y + cx.global::<Preferences>().bar_height(),
        )
    }

    fn cell(self, frame: &Frame, pos: Point<Pixels>) -> Cell {
        let row = ((f32::from(pos.y) - Y) / self.ch) as usize;
        let col = ((f32::from(pos.x) - X) / self.cw) as usize;
        (row.min(frame.rows - 1), col.min(frame.cols - 1))
    }

    /// What a program with the mouse learns: the cell, or with mode 1016 the pixel
    /// in cells of the size that the service tells programs. So the font, the
    /// scale and the place of the pane do not matter.
    fn reported(self, frame: &Frame, pos: Point<Pixels>) -> Cell {
        if !frame.mode("sgr_pixels") {
            return self.cell(frame, pos);
        }
        let (w, h) = (usize::from(CELL.0), usize::from(CELL.1));
        let row = ((f32::from(pos.y) - Y) / self.ch * h as f32) as usize;
        let col = ((f32::from(pos.x) - X) / self.cw * w as f32) as usize;
        (row.min(frame.rows * h - 1), col.min(frame.cols * w - 1))
    }

    // Text selection instead starts and ends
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
                let b = index(frame.absolute(metrics.edge(frame, pos)));
                // Grid ranges use inclusive cell endpoints.
                (a != b).then(|| (cell(a.min(b)), cell(a.max(b) - 1)))
            }
            Self::Expand((start, end), clicks) => {
                let (left, right) = frame.span(metrics.cell(frame, pos), clicks);
                Some((
                    start.min(frame.absolute(left)),
                    end.max(frame.absolute(right)),
                ))
            }
        }
    }
}

#[derive(Default, Clone)]
pub struct Grid {
    pub metrics: Metrics,
    releases: std::collections::HashMap<String, Vec<u8>>,
    /// The Return that is held down came too early after an error.
    return_ignored: bool,
    hovered_link: Option<String>,
    hover_cell: Option<Cell>,
    selection: Option<Span>,
    anchor: Option<Drag>,
    drag: Option<Drag>,
    pointer: Point<Pixels>,
    saved: Option<std::rc::Rc<std::cell::RefCell<selection::Saved>>>,
    buttons: Vec<u8>,
    last_motion: Option<(Cell, Modifiers)>,
    wheel: mouse::Wheel,
    pub mark: String,
    cursor_off: bool,
    pub(super) copied_at: Option<selection::Notice>,
    /// The text of that copy, while the window has no keyboard.
    pub(super) copied: Option<std::rc::Rc<crate::wire::Copied>>,
    /// The numbers of the last copies of the program. Its next one may follow
    /// before the reply to the one before.
    program_copies: [u64; 2],
    layouts: std::rc::Rc<std::cell::RefCell<layout::Layouts>>,
    /// The pictures of the last paint, for a click.
    painted: std::rc::Rc<std::cell::RefCell<pictures::Painted>>,
    search: Option<Search>,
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
        keyboard::key(stroke).plain(self.input_modes())
    }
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
        self.buttons.clear();
        self.last_motion = None;
        self.wheel = mouse::Wheel::default();
    }

    pub(super) fn drop_layouts(&self) {
        self.layouts.take();
        self.painted.take();
    }

    pub fn reset(&mut self) {
        *self = Self {
            metrics: self.metrics,
            search: self.search.take(),
            ..Self::default()
        };
    }

    pub fn invalidate(&mut self, f: &Frame, new: &Frame) {
        if f.terminal.keyboard != new.terminal.keyboard {
            self.releases.clear();
        }
        self.hover_cell = None;
        self.hovered_link = None;
        self.follow_selection(f, new);
        if (f.offset == 0) != (new.offset == 0) && new.reports_mouse() && self.drag.is_none() {
            self.cancel_gesture();
        } else if !new.reports_mouse() {
            self.buttons.clear();
        }
        if f.modes != new.modes || (f.cols, f.rows) != (new.cols, new.rows) {
            self.last_motion = None;
        }
    }

    fn paint(
        &self,
        frame: &std::rc::Rc<Frame>,
        bounds: Bounds<Pixels>,
        active: bool,
        side: crate::worker::Side,
        window: &mut Window,
        cx: &mut App,
    ) -> anyhow::Result<Option<std::time::Duration>> {
        let prefs = cx.global::<Preferences>();
        let family = crate::fonts::Face::Terminal.font(prefs);
        let theme = prefs.terminal();
        let default_shape = prefs.cursor_shape;
        let mut contrast = contrast::Contrast::new(prefs.minimum_contrast.ratio());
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
        let cx = &*cx;
        let scale = window.scale_factor();
        let mut layouts = self.layouts.borrow_mut();
        layouts.prepare(&frame.lines[visible.clone()], &family, m, window);
        let layouts = &*layouts;
        // Repaint only the glyphs touched by the selection or a block cursor.
        let overlay =
            |row: usize, range: Range<usize>, bg, fg, window: &mut Window| -> anyhow::Result<()> {
                let area = rect(range.start, row, range.len());
                window.paint_quad(fill(layout::snap(area, scale), rgb(bg)));
                let runs = &frame.lines[row];
                for (Run(x, _, _, _, flags, width, _), line) in runs.iter().zip(layouts.row(runs)) {
                    let left = range.start.max(*x);
                    let right = range.end.min(x + width);
                    if right > left {
                        let clip = rect(left, row, right - left);
                        let origin = rect(*x, row, *width).origin;
                        layouts.paint(line, origin, clip, rgb(fg), window, cx)?;
                        if flags & 12 != 0 {
                            decoration::paint(
                                clip,
                                clip.left() - bounds.left(),
                                *flags,
                                rgb(fg),
                                window,
                            );
                        }
                    }
                }
                Ok(())
            };
        let still = cx.reduce_motion();
        // Many tiny pictures would need too many rectangles.
        let mut budget = 4096;
        self.painted.borrow_mut().clear();
        let below = self.paint_pictures(frame, bounds, true, still, &mut budget, window);
        let marks = self.search.as_ref().map(|search| search.marks(frame));
        let mut marks = marks.iter().flat_map(|m| m.iter()).peekable();
        for row in visible.clone() {
            let runs = &frame.lines[row];
            for (Run(x, text, fg, bg, flags, width, slots), line) in
                runs.iter().zip(layouts.row(runs))
            {
                let area = rect(*x, row, *width);
                let bg = theme.resolve(*bg, slots[1]);
                if slots[1] != Some(17) {
                    window.paint_quad(fill(layout::snap(area, scale), rgb(bg)));
                }
                let fg = theme.resolve(*fg, slots[0]);
                let faint = flags & 16 != 0;
                let (fg, faint) =
                    if slots[1] == Some(17) && pictures::behind(frame, row, *x, *width) {
                        (fg, faint)
                    } else {
                        contrast.ink(text, fg, bg, faint)
                    };
                let mut fg = rgb(fg);
                if faint {
                    fg.a = 1. - f32::from(contrast::FAINT) / 255.;
                }
                layouts.paint(line, area.origin, area, fg, window, cx)?;
                if flags & 12 != 0 {
                    decoration::paint(area, area.left() - bounds.left(), *flags, fg, window);
                }
            }
            while let Some(mark) = marks.next_if(|mark| mark.row <= row) {
                if mark.row == row {
                    let (bg, fg) = theme.background.search_match(mark.selected);
                    overlay(row, mark.columns.clone(), bg, fg, window)?;
                }
            }
            let range = self.range(frame, row);
            if !range.is_empty() {
                overlay(row, range, theme.selection.0, theme.selected_text.0, window)?;
            }
        }
        let above = self.paint_pictures(frame, bounds, false, still, &mut budget, window);
        for link in &frame.terminal.links {
            if link.row >= frame.rows
                || link.end > frame.cols
                || link.end <= link.start
                || link.uri.starts_with(crate::worker::FILE)
                    && crate::worker::file_address(&link.uri, side).is_none()
            {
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
            let line = layout::shape(
                &family,
                m,
                &self.mark.as_str().into(),
                0,
                2, // A composed symbol takes at most two cells.
                window.text_system(),
            );
            let (x, y) = frame.cursor.unwrap_or((0, frame.rows - 1));
            let mut origin = rect(x, y, 1).origin;
            origin.x = origin.x.min(bounds.right() - line.width).max(bounds.left());
            let area = Bounds::new(origin, size(line.width, px(m.ch)));
            window.paint_quad(fill(area, rgb(theme.foreground.0)));
            layout::paint(&line, origin, area, rgb(theme.background.0), window)?;
        }
        Ok([below, above].into_iter().flatten().min())
    }
}

/// The first row of the original prompt that a panel of `rows` shows. A dialog
/// can end far above the bottom of the screen, so follow its last row, and keep
/// the selected row of a long list in view.
fn crop_top(f: &Frame, rows: usize, dialog: bool) -> usize {
    let content = f
        .lines
        .iter()
        .rposition(|runs| runs.iter().any(|run| !run.1.trim().is_empty()));
    let end = match content {
        Some(last) if dialog => last + 1,
        _ => f.rows,
    };
    // The user can be typing at the cursor, and an input method follows it.
    let shown = f.cursor.map(|(_, y)| y);
    let shown = shown.or_else(|| dialog.then(|| selected_row(f)).flatten());
    // With the row above, if there is room for both.
    let shown = shown.map(|row| row.saturating_sub(usize::from(rows > 1)));
    end.saturating_sub(rows).min(shown.unwrap_or(usize::MAX))
}

/// The row that a list of a program marks as selected. An old message starts
/// with the same arrow, but in the first column and without a choice beside it.
fn selected_row(f: &Frame) -> Option<usize> {
    let text = |row: usize| {
        f.lines
            .get(row)
            .map_or_else(String::new, |line| crate::chat::run_text(line))
    };
    // The number of a choice and the columns where it starts and ends.
    let choice = |text: &str, number: Option<usize>| {
        let mut places = text.match_indices(". ").filter_map(|(end, _)| {
            let start = text[..end]
                .trim_end_matches(|c: char| c.is_ascii_digit())
                .len();
            let found = text[start..end].parse::<usize>().ok()?;
            let arrow = text[..start].trim_end().ends_with(['❯', '›', '>']);
            number
                .map_or(arrow, |number| number == found)
                .then(|| (found, text[..start].width(), text[..end].width()))
        });
        places.next()
    };
    (0..f.lines.len()).rev().find(|&row| {
        let line = text(row);
        if let Some((number, start, end)) = choice(&line, None) {
            let around = (row.saturating_sub(3)..=row + 3).filter(|&other| other != row);
            return around.map(text).any(|other| {
                [number.checked_sub(1), number.checked_add(1)]
                    .into_iter()
                    .flatten()
                    .any(|next| {
                        choice(&other, Some(next)).is_some_and(|(_, a, b)| a == start || b == end)
                    })
            });
        }
        // Without numbers another choice starts below the arrow or its text.
        let start = line.len() - line.trim_start().len();
        let Some(rest) = line[start..].strip_prefix(['❯', '›']) else {
            return false;
        };
        let label = start + 1 + rest.len() - rest.trim_start().len();
        start > 0
            && [row.checked_sub(1), row.checked_add(1)]
                .into_iter()
                .flatten()
                .any(|other| {
                    let other = text(other);
                    let indent = other.len() - other.trim_start().len();
                    !other.trim().is_empty() && [start, label].contains(&indent)
                })
    })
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

    fn reported(&self, position: Point<Pixels>) -> Cell {
        self.grid
            .metrics
            .reported(&self.frame, self.local_position(position))
    }

    pub(super) fn stop_blink(&mut self) {
        self.cursor_timer = None;
        self.grid.cursor_off = false;
    }

    pub(super) fn update_blink(&mut self, w: &Window, cx: &mut Context<Self>) {
        if !(cx.global::<Preferences>().always_blink || self.frame.mode("cursor_blink"))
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

    /// Repaint for the next frame of a picture. Only painting starts this, so
    /// a hidden tab or window has no timer.
    fn animate(&mut self, delay: std::time::Duration, w: &Window, cx: &mut Context<Self>) {
        if w.visibility() == gpui::WindowVisibility::Hidden {
            self.picture_timer = None;
            return;
        }
        let delay = delay.max(std::time::Duration::from_millis(16));
        self.picture_timer = Some(cx.spawn(async move |this, cx| {
            async_io::Timer::after(delay).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        }));
    }

    pub fn grid(&self, cx: &mut Context<Self>) -> Div {
        self.speaking_grid(self.plain_grid(cx))
    }

    fn plain_grid(&self, cx: &mut Context<Self>) -> Div {
        let side = self.side();
        let grid = self.grid.clone();
        let frame = self.frame.clone();
        let focus = self.focus.clone();
        let input = self.accepts_grid_input().then(|| cx.entity());
        let origin = self
            .in_chat()
            .then(|| self.chat.as_ref().unwrap().original.origin.clone());
        let preview = self.in_chat() && !self.original_active();
        let dialog = self
            .chat
            .as_ref()
            .is_some_and(|c| c.state.permission || c.harness.hides_prompt(&frame));
        let page = cx.weak_entity();
        // The text of a cropped prompt gets its place while it is painted.
        let locate = self.speech.as_ref().map(|speech| speech.locate());
        let locate_crop = self.speech.as_ref().map(|speech| speech.locate());
        let cropped = origin.is_some();
        let canvas = canvas(
            move |bounds, _, _| {
                if let Some(locate) = locate.filter(|_| !cropped) {
                    locate(bounds.origin);
                }
            },
            move |mut bounds, (), window, cx| {
                if let Some(origin) = origin {
                    // Clip the original grid, keeping its caret, mouse coordinates
                    // and IME positions in the PTY's original row/column space.
                    let m = grid.metrics;
                    let rows = ((f32::from(bounds.size.height) / m.ch).round() as usize).max(1);
                    let cols = ((f32::from(bounds.size.width) / m.cw) as usize).max(1);
                    let (x, _) = frame.cursor.unwrap_or_default();
                    let top = crop_top(&frame, rows, dialog);
                    let left = x.saturating_sub(cols.saturating_sub(1));
                    bounds.origin -= m.offset(left, top);
                    origin.set(bounds.origin);
                    if let Some(locate) = locate_crop {
                        locate(bounds.origin);
                    }
                }
                if let Some(entity) = input {
                    window.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx);
                }
                match grid.paint(
                    &frame,
                    bounds,
                    !preview && focus.is_focused(window) && window.is_window_active(),
                    side,
                    window,
                    cx,
                ) {
                    Ok(None) => {}
                    Ok(Some(delay)) => {
                        let _ = page.update(cx, |page, cx| page.animate(delay, window, cx));
                    }
                    Err(e) => eprintln!("Cannot draw terminal text: {e}"),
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

    /// Whether pasted and composed text goes to the program.
    fn takes_text(&self, window: &Window) -> bool {
        self.accepts_grid_input()
            && self.focus.is_focused(window)
            && window.is_window_active()
            && !self.unread()
    }

    fn can_type(&self) -> bool {
        self.active
            && self.menu.is_none()
            && !self.view.watching()
            && matches!(self.mode, Mode::Terminal)
            && self.handoff.is_none()
    }

    pub(super) fn raw(&mut self, data: Vec<u8>, window: &mut Window, cx: &mut Context<Self>) {
        self.write(data, false, window, cx);
    }

    /// Only movement of the mouse may be dropped on its way to the program.
    fn write(
        &mut self,
        data: Vec<u8>,
        movement: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(speech) = &mut self.speech {
            speech.typed = Some(std::time::Instant::now());
        }
        self.program_activity();
        if !data.is_empty()
            && (self.accepts_grid_input()
                || (self.frame.inline.is_some() && data == [3] && self.can_type()))
            && self.frame.exit.is_none()
            && let Err(e) = self
                .view
                .input(data, self.native_target().cloned(), movement)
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
        self.program_activity();
        self.report_focus(window.is_window_active(), cx);
        self.accept_copy(window, cx);
        if window.is_window_active() && self.auto_chat(&self.frame, cx) {
            self.chat.as_mut().unwrap().open_when_ready = false;
            return self.enable(window, cx);
        }
        cx.notify();
    }

    /// Without a size, use the one in Settings.
    pub(super) fn set_font(
        &mut self,
        size: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.grid.metrics = Metrics::configured(cx, size);
        self.status(
            crate::i18n::msg("Font size {} px", &[&self.grid.metrics.font]),
            cx,
        );
        self.resize(window, cx);
        window.invalidate_character_coordinates();
    }

    pub(crate) fn font_size(&self) -> f32 {
        self.grid.metrics.font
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
                self.set_font(size, window, cx);
            }
            Copy => self.copy_selection(Destination::Clipboard, cx),
            _ if self.view.watching() => {
                self.status("Watching only. Take control to type or scroll.", cx)
            }
            Paste | Primary => {
                let item = if cmd == Paste {
                    cx.read_from_clipboard()
                } else {
                    crate::platform::input::read_primary(cx)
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

    // A drop from another window can hide this grid before its window repaints.
    // Until then the old frame still sends mouse events here, so ignore them.
    fn down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.area.is_none() {
            window.prevent_default(); // Leave keyboard focus on the visible pane.
            return;
        }
        if matches!(self.mode, Mode::Paused) {
            self.show_grid(window, cx);
            return;
        }
        if self.original_active() {
            self.focus_original(window, cx);
        }
        let frame = &self.frame;
        if e.button == MouseButton::Left
            && e.modifiers.secondary(cx)
            && let Some(uri) = frame.web_link(self.cell(e.position))
        {
            hints::browse(uri, cx);
            return;
        }
        let report = self.mouse_to_program(e.modifiers) && frame.reports_mouse();
        if e.button == MouseButton::Left
            && e.modifiers == Modifiers::secondary_key(cx)
            && !report
            && let Some(location) = self.location_at(self.cell(e.position), cx)
        {
            self.open_terminal_location(location, cx);
            return;
        }
        if e.button == MouseButton::Right && !report {
            if e.modifiers == Modifiers::default()
                && cx.global::<Preferences>().right_click_copy_paste
            {
                if self.grid.selection.is_some() {
                    self.copy_selection(Destination::CopyAndClear, cx);
                } else {
                    self.terminal_command(gladterm_control::Action::Paste, window, cx);
                }
                return;
            }
            let picture = pictures::uppermost(&self.grid.painted.borrow(), e.position);
            return self.grid_menu(self.grid.selected(frame), picture, e, window, cx);
        }
        let local = self.local_position(e.position);
        if e.button == MouseButton::Left
            && e.modifiers.shift
            && !report
            && let Some(anchor) = self.grid.anchor
        {
            self.grid.drag = Some(anchor);
            self.select_to(anchor, e.position, cx);
            return;
        }
        self.grid.clear_selection();
        self.grid.last_motion = None;
        let point = self.cell(e.position);
        if report {
            let Some(button) = mouse::button(e.button) else {
                return;
            };
            let data = frame.mouse(self.reported(e.position), e.modifiers, button, false);
            if !data.is_empty() {
                self.grid.buttons.retain(|&b| b != button);
                self.grid.buttons.push(button);
                self.raw(data, window, cx);
            }
        } else if e.button == MouseButton::Middle {
            if let Some(item) = crate::platform::input::read_primary(cx) {
                self.paste(item, window, cx);
            }
        } else if e.button == MouseButton::Left {
            let anchor = if e.click_count < 2 {
                Drag::Text(frame.absolute(self.grid.metrics.edge(frame, local)))
            } else {
                let (a, b) = frame.span(point, e.click_count);
                let span = (frame.absolute(a), frame.absolute(b));
                self.grid.selection = Some(span);
                Drag::Expand(span, e.click_count)
            };
            self.grid.pointer = local;
            self.grid.anchor = Some(anchor);
            self.grid.drag = Some(anchor);
        }
        cx.notify();
    }

    fn up(&mut self, e: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.area.is_none() {
            return;
        }
        if let Some(button) = mouse::button(e.button)
            && let Some(i) = self.grid.buttons.iter().position(|&b| b == button)
        {
            self.grid.buttons.remove(i);
            self.grid.last_motion = None;
            let frame = &self.frame;
            self.raw(
                frame.mouse(self.reported(e.position), e.modifiers, button, true),
                window,
                cx,
            );
        } else if e.button == MouseButton::Left
            && let Some(drag) = self.grid.drag.take()
        {
            self.select_to(drag, e.position, cx);
            self.copy_selection(Destination::Primary, cx);
        }
    }

    fn select_to(&mut self, drag: Drag, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.grid.pointer = self.local_position(position);
        let selection = drag.selection(&self.frame, self.grid.metrics, self.grid.pointer);
        if selection != self.grid.selection {
            self.grid.selection = selection;
            cx.notify();
        }
    }

    fn motion(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.active || self.area.is_none() {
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
            // A drag that began outside, such as a file, is not for the program.
            && !(e.dragging() && self.grid.buttons.is_empty())
            && (frame.mode("mouse_motion")
                || frame.mode("mouse_drag") && !self.grid.buttons.is_empty())
        {
            // Movement below the reported unit, usually a cell, would send
            // identical bytes ahead of the next key.
            let point = self.reported(e.position);
            if self.grid.last_motion == Some((point, e.modifiers)) {
                return;
            }
            // Keys need the room in the queue more than old positions do.
            if self.view.is_behind() {
                self.grid.last_motion = None;
                return;
            }
            self.grid.last_motion = Some((point, e.modifiers));
            self.write(
                frame.mouse(
                    point,
                    e.modifiers,
                    32 + self.grid.buttons.last().copied().unwrap_or(3),
                    false,
                ),
                true,
                window,
                cx,
            );
        } else {
            self.grid.last_motion = None;
        }
    }

    fn wheel(&mut self, e: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let frame = &self.frame;
        if self.area.is_none() || !self.accepts_grid_input() {
            return;
        }
        if self.grid.drag.is_some() {
            self.grid.pointer = self.local_position(e.position);
        }
        let to_program = self.grid.drag.is_none() && self.mouse_to_program(e.modifiers);
        let reporting = to_program && frame.reports_mouse();
        let arrows = to_program && frame.mode("alt") && frame.mode("alternate_scroll");
        let target = if reporting {
            mouse::Target::Mouse
        } else if arrows {
            mouse::Target::Arrows
        } else {
            mouse::Target::History
        };
        let (horizontal, steps) = self.grid.wheel.steps(
            target,
            e.delta,
            e.modifiers.shift,
            self.grid.metrics,
            f32::from(cx.global::<Preferences>().wheel_lines),
        );
        if steps == 0 && horizontal == 0 {
            return;
        }
        if reporting {
            let at = self.reported(e.position);
            let mut data = Vec::new();
            for (base, count) in [(64, steps), (66, horizontal)] {
                if count != 0 {
                    let button = base + u8::from(count < 0);
                    let event = frame.mouse(at, e.modifiers, button, false);
                    for _ in 0..count.unsigned_abs() {
                        data.extend_from_slice(&event);
                    }
                }
            }
            self.raw(data, window, cx);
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

/// Text as a paste that the view can send. After an error nothing was sent, so
/// typing can go on.
pub(super) fn paste(text: &str, bracketed: bool) -> Result<Vec<u8>, &'static str> {
    let data = crate::input::paste(text, bracketed)?;
    if data.len() > MAX_INPUT {
        return Err(TOO_LONG);
    }
    Ok(data)
}

// An append-only sink. Already committed PTY input cannot be edited or queried by an IME.
impl EntityInputHandler for Client {
    fn paste(&mut self, item: ClipboardItem, window: &mut Window, cx: &mut Context<Self>) {
        if self.takes_text(window)
            && let Some(text) = item.text()
        {
            let frame = &self.frame;
            if !self.grid.mark.is_empty() {
                return self.status(super::COMPOSING, cx);
            }
            match self.view.encode_paste(&text, frame.mode("bracketed")) {
                Ok(data) if self.ime.review_paste() => {
                    self.preview(frame.seq, text, data, window, cx);
                }
                // The user pastes into what they see, like typing. A program
                // that redraws all the time must not refuse it.
                Ok(data) => self.raw(data, window, cx),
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
        if self.takes_text(window) {
            if text.chars().any(char::is_control) {
                return self.status(
                    "Input contains control characters. Use Ctrl+Shift+V to paste.",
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
        if self.takes_text(window) {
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
pub(crate) mod tests {
    use super::*;
    pub(crate) fn frame() -> Frame {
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
            evicted: 0,
            cursor: None,
            modes: vec![],
            exit: None,
            resumed: false,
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
    fn a_long_list_keeps_its_selected_row_in_view() {
        let screen = |rows: &[&str]| {
            let mut f = frame();
            let run = |text: &&str| vec![Run(0, (*text).into(), 0, 0, 0, text.len(), [None; 2])];
            f.lines = rows.iter().map(|text| run(text).into()).collect();
            f.rows = rows.len();
            f
        };
        let list = |selected: usize, arrow: &str| {
            let blank = " ".repeat(arrow.chars().count());
            let mut rows = vec!["❯ 1. an old message".to_owned(), String::new()];
            rows.extend(
                (1..=12)
                    .map(|n| format!("{} {n}. choice", if n == selected { arrow } else { &blank })),
            );
            rows.push("  esc to close".into());
            rows.extend(vec![String::new(); 5]);
            let rows: Vec<_> = rows.iter().map(String::as_str).collect();
            screen(&rows)
        };
        // Follow the last row of the list instead of the blank rows below it.
        assert_eq!(crop_top(&list(12, "  ❯"), 6, true), 9);
        assert_eq!(crop_top(&list(12, "  ❯"), 6, false), 14);
        // A selected row farther up stays in view.
        assert_eq!(crop_top(&list(3, "  ❯"), 6, true), 3);
        assert_eq!(crop_top(&list(3, "›"), 6, true), 3);
        assert_eq!(crop_top(&list(3, "over the text  ›"), 6, true), 3);
        let names = screen(&[
            "❯ old",
            "",
            "  one",
            "  ❯ two",
            "  three",
            "  four",
            "  five",
        ]);
        assert_eq!(crop_top(&names, 3, true), 2);
        // One row has no room for the choice above.
        assert_eq!(crop_top(&names, 1, true), 3);
        // The cursor of a draft wins over a choice.
        let mut draft = list(3, "  ❯");
        draft.cursor = Some((4, 9));
        assert_eq!(crop_top(&draft, 4, true), 8);
        assert_eq!(crop_top(&draft, 1, true), 9);
        // A quoted old message is no list.
        let quote = screen(&["old", "  ❯ said", "", "a", "b", "c", "d", "e"]);
        assert_eq!(crop_top(&quote, 3, true), 5);
        // The program can print any number.
        let largest = format!("  > {}. choice", usize::MAX);
        let numbers = screen(&["  > 0. choice", "a", &largest, "a", "b"]);
        assert_eq!(crop_top(&numbers, 1, true), 4);
        // Only an old message starts like this.
        assert_eq!(crop_top(&list(0, "   "), 6, true), 9);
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
    fn a_paste_that_cannot_be_sent_is_refused_before_it_pauses_typing() {
        for bracketed in [false, true] {
            let brackets = if bracketed { 12 } else { 0 };
            let longest = "a".repeat(MAX_INPUT - brackets);
            assert_eq!(paste(&longest, bracketed).unwrap().len(), MAX_INPUT);
            assert_eq!(paste(&(longest + "a"), bracketed), Err(TOO_LONG));
        }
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
    fn modify_other_keys_names_shift_when_it_is_held() {
        let mut frame = frame();
        // This is what Linux delivers: a symbol comes without its Shift.
        let sent = |frame: &Frame, symbol: &str, held: Modifiers| {
            let stroke = Keystroke {
                modifiers: Modifiers {
                    shift: false,
                    ..held
                },
                key: symbol.into(),
                key_char: Some(symbol.into()),
            };
            let stroke = frame.with_shift(&stroke, held);
            let bytes = frame.enhanced(&stroke, crate::input::Event::Press);
            bytes.map(|bytes| String::from_utf8(bytes).unwrap())
        };
        let control = Modifiers::control();
        let shifted = Modifiers {
            shift: true,
            ..control
        };
        let alt = Modifiers {
            alt: true,
            ..shifted
        };
        frame.terminal.modify_keys = 1;
        assert_eq!(sent(&frame, ">", shifted).unwrap(), "\x1b[27;6;62~");
        assert_eq!(sent(&frame, "%", alt).unwrap(), "\x1b[27;8;37~");
        // A French keyboard has a key for this one.
        assert_eq!(sent(&frame, "!", control).unwrap(), "\x1b[27;5;33~");
        assert_eq!(sent(&frame, "~", shifted), None);
        frame.terminal.keyboard = 1;
        assert_eq!(sent(&frame, ">", shifted).unwrap(), "\x1b[62;5u");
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
