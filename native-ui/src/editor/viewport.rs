//! Only shape the blocks near the viewport. Block boundaries are derived
//! from the rope, so inserting a line does not rebuild a document-wide map.
use super::{Buffer, Draft, Text, code, fold::Fold, motion::Motion};
use crate::views::mark_directions;
use crop::{Rope, RopeSlice};
use gpui::{
    AnyElement, Bounds, Context, ElementInputHandler, Font, ListAlignment, ListOffset, ListState,
    Pixels, Point, TextLayout, TextRun, Window, WrappedLine, canvas, div, fill, list, prelude::*,
    px, rgb, size,
};
use std::{
    cell::{Cell, RefCell},
    cmp::Ordering,
    ops::Range,
    rc::Rc,
};

#[cfg(test)]
const INLINE: usize = 64 * 1024;
const BLOCK: usize = 2048;
// On either side of the line numbers and text.
const PADDING: f32 = 12.;
// A sum of coordinates can end just before the character that it belongs to.
const ROUNDING: Pixels = px(0.1);

fn count(text: RopeSlice) -> usize {
    text.byte_len().div_ceil(BLOCK).max(1)
}

fn boundary(text: RopeSlice, i: usize) -> usize {
    if i == 0 {
        return 0;
    }
    let len = text.byte_len();
    let mut at = i * BLOCK;
    if at >= len {
        return len;
    }
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    // Align on a real line when possible. Split minified single-line
    // documents for display only, keeping their original line number.
    let row = text.line_of_byte(at);
    let start = text.byte_of_line(row);
    if at - start < BLOCK / 2 {
        return start;
    }
    if row < text.line_len() {
        let next = text.byte_of_line(row + 1);
        if next < len && next - at < BLOCK / 2 {
            return next;
        }
    }
    if !text.is_grapheme_boundary(at) {
        at -= text
            .byte_slice(..at)
            .graphemes()
            .next_back()
            .map_or(0, |g| g.len());
    }
    at
}

fn block_of(text: RopeSlice, at: usize) -> usize {
    let i = (at / BLOCK).min(count(text).saturating_sub(1));
    if at < boundary(text, i) {
        i - 1
    } else if i + 1 < count(text) && at >= boundary(text, i + 1) {
        i + 1
    } else {
        i
    }
}

/// The layout blocks of a file, cut to a range of whole lines.
pub(super) fn blocks(text: &Rope, bytes: Range<usize>) -> impl Iterator<Item = Range<usize>> + '_ {
    let text = text.byte_slice(..);
    let last = block_of(text, bytes.end.saturating_sub(1).max(bytes.start));
    (block_of(text, bytes.start)..=last)
        .map(move |i| boundary(text, i).max(bytes.start)..boundary(text, i + 1).min(bytes.end))
}

// One region per visible run between folds. Each has its own layout blocks, so
// an edit only moves the regions below it. Offsets stay in original file bytes.
struct Region {
    bytes: Range<usize>,
    item: usize,
}

#[derive(Default)]
struct Regions(Vec<Region>);

impl Regions {
    fn rebuild(&mut self, text: &Rope, folds: &[Fold]) -> usize {
        self.0.clear();
        if folds.is_empty() {
            return count(text.byte_slice(..));
        }
        let mut item = 0;
        let mut start = 0;
        let mut add = |bytes: Range<usize>| {
            let blocks = bytes.len().div_ceil(BLOCK);
            self.0.push(Region { bytes, item });
            item += blocks;
        };
        for fold in folds {
            if fold.header >= start {
                add(start..fold.hidden.start);
                start = fold.hidden.end;
            }
        }
        if start < text.byte_len() {
            add(start..text.byte_len());
        }
        item
    }

    fn at(&self, at: usize) -> Option<&Region> {
        self.0.get(
            self.0
                .partition_point(|r| r.bytes.start <= at)
                .wrapping_sub(1),
        )
    }

    /// Whether no fold hides a position.
    fn shows(&self, text: &Rope, at: usize) -> bool {
        self.at(at)
            .is_none_or(|r| at < r.bytes.end || at == text.byte_len() && at == r.bytes.end)
    }

    fn item(&self, text: &Rope, at: usize) -> usize {
        match self.at(at) {
            None => block_of(text.byte_slice(..), at),
            Some(r) => r.item + block_of(text.byte_slice(r.bytes.clone()), at - r.bytes.start),
        }
    }

    fn range(&self, text: &Rope, item: usize) -> Range<usize> {
        let (bytes, block) = if self.0.is_empty() {
            (0..text.byte_len(), item)
        } else {
            let region = &self.0[self.0.partition_point(|r| r.item <= item) - 1];
            (region.bytes.clone(), item - region.item)
        };
        let part = text.byte_slice(bytes.clone());
        bytes.start + boundary(part, block)..bytes.start + boundary(part, block + 1)
    }

    /// The bytes of a line in the layout block of a position.
    fn part(&self, buf: &Buffer, at: usize) -> Range<usize> {
        let text = buf.text.file();
        let block = self.range(text, self.item(text, at));
        let line = buf.whole_line(at);
        line.start.max(block.start)..line.end.min(block.end)
    }

    /// The part of a line above or below that of the caret, without folded ones.
    /// Nothing is above the start, below the end or below a fold at the end.
    fn step(&self, buf: &Buffer, up: bool) -> Range<usize> {
        let len = buf.text.len();
        let hidden = |at| buf.folds.iter().find(|f| f.hides(at, len));
        let part = self.part(buf, buf.head);
        if up {
            let mut at = part.start;
            while at > 0
                && let Some(fold) = hidden(at - 1)
            {
                at = fold.hidden.start;
            }
            if at == 0 {
                return 0..0;
            }
            self.part(buf, at - 1)
        } else {
            let mut at = part.end;
            while let Some(fold) = hidden(at) {
                if fold.hidden.end == len {
                    return buf.head..buf.head;
                }
                at = fold.hidden.end;
            }
            at..self.part(buf, at).end
        }
    }
}

/// Where Up or Down leads from `head`. `index` is the closest place in the row
/// that it enters. `row` tells how the row that shows a place lies to that one.
/// The end of a wrapped row and the start of the next one are the same byte, and
/// the caret shows in only one of the two. A long line goes on in the next block
/// in the same way. Only the ends of the text stop a step.
fn land(
    text: &Text,
    head: usize,
    up: bool,
    index: usize,
    row: impl Fn(usize) -> Option<Ordering>,
) -> usize {
    let near = match row(index) {
        Some(Ordering::Less) => text.next(index),
        Some(Ordering::Greater) => text.previous(index),
        _ => index,
    };
    let index = if row(near) == Some(Ordering::Equal) {
        near
    } else if up {
        near.min(index)
    } else {
        // No caret shows in a row with a single character.
        near.max(index)
    };
    if up {
        index.min(text.previous(head))
    } else {
        index.max(text.next(head))
    }
}

struct Painted {
    base: usize,
    len: usize,
    layout: TextLayout,
}

pub(super) struct Viewport {
    rows: ListState,
    regions: Regions,
    frames: Rc<RefCell<Vec<Painted>>>,
    width: Rc<Cell<Pixels>>,
    style: Style,
}

#[derive(Clone, PartialEq)]
pub(super) struct Style {
    pub gutter: Pixels,
    pub face: Font,
    pub font: Pixels,
    pub line: Pixels,
    pub nowrap: bool,
    pub marker: u32,
}

impl Viewport {
    fn new(text: &Rope, style: Style) -> Self {
        let rows = ListState::new(0, ListAlignment::Top, px(120.));
        let n = count(text.byte_slice(..));
        // Initial height estimate is replaced by actual layout as we scroll.
        let lines = text.line_of_byte(text.byte_len()) + 1;
        rows.reset_with_uniform_height(n, style.line * (lines as f32 / n as f32).max(1.));
        Self {
            rows,
            regions: Regions::default(),
            style,
            frames: Default::default(),
            width: Default::default(),
        }
    }

    /// The width left for text beside the gutter in the last painted pane.
    pub(super) fn column(&self, gutter: Pixels) -> Option<Pixels> {
        let width = self.rows.viewport_bounds().size.width - px(2. * PADDING) - gutter;
        (width > px(0.)).then_some(width)
    }

    pub(super) fn needs_layout(&self) -> bool {
        self.frames.borrow().is_empty()
    }

    /// The first line on the screen, once it was painted.
    fn first(&self) -> Option<usize> {
        let top = self.rows.viewport_bounds().top() + px(10.);
        let frames = self.frames.borrow();
        let frame = frames.iter().find(|f| f.layout.bounds().bottom() > top)?;
        let bounds = frame.layout.bounds();
        let at = frame
            .layout
            .index_for_position(gpui::point(bounds.left(), top.max(bounds.top())))
            .unwrap_or_else(|i| i);
        Some(frame.base + at.min(frame.len))
    }

    /// Show other lines after a fold opened or closed. The first line stays in
    /// place, or its header if a fold now hides it. After an edit the known
    /// regions belong to the text before it.
    pub(super) fn refold(&mut self, buf: &Buffer, edited: bool) {
        let text = buf.text.file();
        let top = self.rows.logical_scroll_top();
        let last = self.rows.item_count().saturating_sub(1);
        let old = (!edited).then(|| self.regions.range(text, top.item_ix.min(last)).start);
        let first = self.first().or(old).unwrap_or(buf.head);
        let first = first.min(text.byte_len());
        self.frames.borrow_mut().clear();
        let n = self.regions.rebuild(text, &buf.folds);
        let lines = if self.regions.0.is_empty() {
            text.line_of_byte(text.byte_len()) + 1
        } else {
            self.regions
                .0
                .iter()
                .map(|region| {
                    let range = &region.bytes;
                    text.line_of_byte(range.end) - text.line_of_byte(range.start)
                        + usize::from(range.end == text.byte_len())
                })
                .sum()
        };
        self.rows
            .reset_with_uniform_height(n, self.style.line * (lines as f32 / n as f32).max(1.));
        let shown = match self.regions.at(first) {
            Some(region) if !self.regions.shows(text, first) => region.bytes.end - 1,
            _ => first,
        };
        let item_ix = self.regions.item(text, shown);
        let start = self.regions.range(text, item_ix).start;
        let offset_in_item = if (Some(start), shown) == (old, first) {
            top.offset_in_item
        } else {
            self.style.line * (text.line_of_byte(shown) - text.line_of_byte(start)) as f32
        };
        self.rows.scroll_to(ListOffset {
            item_ix,
            offset_in_item,
        });
        self.width.set(px(0.));
    }

    pub(super) fn edited(&mut self, buf: &Buffer) {
        let text = buf.text.file();
        let mut next = Regions::default();
        let new = next.rebuild(text, &buf.folds);
        if next.0.len() != self.regions.0.len() {
            return self.refold(buf, true);
        }
        self.regions = next;
        self.frames.borrow_mut().clear();
        let old = self.rows.item_count();
        if old != new {
            self.rows.splice(new.min(old)..old, new.saturating_sub(old));
        }
        let item = self.regions.item(text, buf.head);
        self.rows
            .remeasure_items(item.saturating_sub(1)..(item + 2).min(new));
    }
}

impl Draft {
    /// Line, byte column and the top of the view.
    pub(crate) fn place(&self) -> (usize, usize, Option<ListOffset>) {
        let text = &self.buffer.text;
        let row = text.line(self.buffer.head);
        let column = self.buffer.head - text.line_start(row).unwrap();
        let top = self
            .viewport
            .as_ref()
            .map(|view| view.rows.logical_scroll_top())
            // The file can change again before the next frame.
            .or(self.top);
        (row + 1, column, top)
    }

    /// Show the same rows again after the file was read, even if the caret is
    /// outside the view.
    pub(crate) fn restore_top(&mut self, top: Option<ListOffset>) {
        if top.is_some() {
            self.top = top;
            self.reveal = false;
        }
    }

    pub(super) fn layout_at(&self, p: Point<Pixels>) -> Option<(usize, TextLayout, usize)> {
        if let Some(view) = &self.viewport {
            let frames = view.frames.borrow();
            let block = frames
                .iter()
                .find(|f| f.layout.bounds().bottom() > p.y)
                .or_else(|| frames.last())?;
            Some((block.base, block.layout.clone(), block.len))
        } else {
            Some((0, self.layout.clone()?, self.buffer.text.len()))
        }
    }

    pub(super) fn position(&self, index: usize) -> Option<(Point<Pixels>, Pixels)> {
        if let Some(view) = &self.viewport {
            let frames = view.frames.borrow();
            let f = frames
                .iter()
                .rev()
                .find(|f| index >= f.base && index <= f.base + f.len)?;
            Some((
                f.layout.position_for_index(index - f.base)?,
                f.layout.line_height(),
            ))
        } else {
            let layout = self.layout.as_ref()?;
            Some((layout.position_for_index(index)?, layout.line_height()))
        }
    }

    /// The motion of an arrow key. Left goes on in a line that starts at the right, also
    /// inside its Latin words. Backspace and Delete follow the text instead. Only a layout
    /// with such letters is a reason to look for the line. A hidden password has none.
    pub(super) fn arrow(&self, motion: Motion) -> Motion {
        let shown = match &self.viewport {
            Some(view) => (view.frames.borrow().iter()).any(|frame| frame.layout.has_rtl()),
            None => self.layout.as_ref().is_some_and(TextLayout::has_rtl),
        };
        if !shown || self.stage.is_some() {
            return motion;
        }
        let line = match &self.viewport {
            Some(view) => view.regions.part(&self.buffer, self.buffer.head),
            None => self.buffer.whole_line(self.buffer.head),
        };
        // The layout asks the same about the same text.
        if gpui::starts_from_right(&mark_directions(&self.buffer.text.slice(line))) {
            motion.mirrored()
        } else {
            motion
        }
    }

    /// The caret position one display row up or down and its wanted distance
    /// from the left edge. GPUI paints only blocks inside the view, so there is no
    /// layout past its edge or around a caret that was scrolled away.
    pub(super) fn vertical(&self, up: bool, window: &Window) -> Option<(usize, Pixels)> {
        let head = self.buffer.head;
        if let Some(stage) = &self.stage {
            return Some(stage.glyphs.as_ref()?.step(head, up, self.wanted));
        }
        let mut wanted = self.wanted;
        let caret = self.position(head);
        if let Some((mut point, height)) = caret {
            let left = self.layout_at(point)?.1.bounds().left();
            let x = *wanted.get_or_insert(point.x - left);
            point.x = left + x + ROUNDING;
            point.y += height * if up { -0.5 } else { 1.5 };
            if self.viewport.as_ref().is_none_or(|view| {
                view.frames.borrow().iter().any(|f| {
                    let bounds = f.layout.bounds();
                    (bounds.top()..bounds.bottom()).contains(&point.y)
                })
            }) {
                let index = self.find(point, |layout, p| {
                    layout.caret_for_position(p).unwrap_or_else(|end| end)
                })?;
                let (base, _, len) = self.layout_at(point)?;
                let text = &self.buffer.text;
                let row = |at| {
                    let goes_on = at == base + len
                        && at < text.len()
                        && !matches!(text.byte(at), b'\r' | b'\n');
                    if goes_on {
                        return Some(Ordering::Greater);
                    }
                    let (top, height) = self.position(at)?;
                    Some(if top.y + height <= point.y {
                        Ordering::Less
                    } else if top.y > point.y {
                        Ordering::Greater
                    } else {
                        Ordering::Equal
                    })
                };
                return Some((land(text, head, up, index, row), x));
            }
        }
        let (index, x) = self.vertical_unpainted(up, wanted, window)?;
        if let Some((_, height)) = caret
            && index != head
        {
            // Bring one row of the next block into view instead of a new page.
            let rows = &self.viewport.as_ref()?.rows;
            rows.scroll_by(if up { -height } else { height });
        }
        Some((index, x))
    }

    /// Move the rows and the caret by the height of the view, less one row.
    pub(super) fn move_page(
        &mut self,
        up: bool,
        extend: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = &self.viewport else {
            return;
        };
        let (list, line) = (view.rows.clone(), view.style.line);
        let visible = (list.viewport_bounds().size.height / line) as usize;
        let rows = visible.saturating_sub(1).max(1);
        let top = list.logical_scroll_top();
        self.move_rows(up, rows, extend, window, cx);
        // Steps past the painted blocks have scrolled too.
        list.scroll_to(top);
        list.scroll_by(line * if up { -(rows as f32) } else { rows as f32 });
    }

    /// The same as `vertical` where no layout is. Shape only the lines around the
    /// step. A caret in a painted block leaves its line, since a block is painted
    /// as a whole.
    fn vertical_unpainted(
        &self,
        up: bool,
        wanted: Option<Pixels>,
        window: &Window,
    ) -> Option<(usize, Pixels)> {
        let view = self.viewport.as_ref()?;
        let (head, height) = (self.buffer.head, view.style.line);
        let mut x = wanted.unwrap_or_default();
        let mut within = None;
        // The end of a painted block can belong to the next one.
        let text = self.buffer.text.file();
        let block = view.regions.range(text, view.regions.item(text, head));
        if wanted.is_none() || !view.frames.borrow().iter().any(|f| f.base == block.start) {
            let part = view.regions.part(&self.buffer, head);
            let line = self.shape(part.clone(), window)?;
            let at = line
                .position_for_index(head - part.start, height)
                .unwrap_or_default();
            x = wanted.unwrap_or(at.x);
            let row = (at.y / height).round() as usize;
            let next = if up {
                row.checked_sub(1)
            } else {
                Some(row + 1).filter(|row| *row <= line.wrap_boundaries().len())
            };
            within = next.map(|row| (part, line, row));
        }
        let (part, line, row) = if let Some(within) = within {
            within
        } else {
            let part = view.regions.step(&self.buffer, up);
            if part == (head..head) {
                return Some((head, x));
            }
            let line = self.shape(part.clone(), window)?;
            let row = if up { line.wrap_boundaries().len() } else { 0 };
            (part, line, row)
        };
        let point = gpui::point(x + ROUNDING, height * (row as f32 + 0.5));
        let index = line.caret_for_position(point, height).unwrap_or_else(|i| i);
        let text = &self.buffer.text;
        let index = self.caret_boundary(text.floor_char_boundary(part.start + index));
        let row = |at: usize| {
            if at == part.end && at < text.len() && !part.is_empty() {
                return Some(Ordering::Greater);
            }
            let top = line.position_for_index(at.checked_sub(part.start)?, height)?;
            Some(((top.y / height).round() as usize).cmp(&row))
        };
        Some((land(text, head, up, index, row), x))
    }

    /// Lay out a part of a line as a block does.
    fn shape(&self, part: Range<usize>, window: &Window) -> Option<WrappedLine> {
        let view = self.viewport.as_ref()?;
        let style = &view.style;
        let width = if style.nowrap {
            None
        } else {
            Some(view.column(style.gutter)?)
        };
        let line = self.buffer.text.slice(part);
        let line = mark_directions(line.trim_end_matches(['\r', '\n'])).into_owned();
        let run = TextRun {
            len: line.len(),
            font: style.face.clone(),
            color: Default::default(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let lines = window
            .text_system()
            .shape_text(line.into(), style.font, &[run], width, None)
            .ok()?;
        lines.into_iter().next()
    }

    /// The lines around the caret for a screen reader. The range moves in steps,
    /// so that reading on does not change the text every time.
    fn spoken_lines(&self) -> crate::speech::Text {
        const STEP: usize = 100;
        const BYTES: usize = 64 * 1024;
        let rope = self.buffer.text.file();
        let head = self.buffer.head;
        let first = (rope.line_of_byte(head) / STEP).saturating_sub(1) * STEP;
        let start = rope.byte_of_line(first);
        let end = rope.byte_of_line((first + 3 * STEP).min(rope.line_len()));
        // One line can hold a whole file.
        let start = start.max(
            self.buffer
                .text
                .floor_char_boundary(head.saturating_sub(BYTES)),
        );
        let end = end.min(self.buffer.text.floor_char_boundary(head + BYTES));
        let selection = self.buffer.selection();
        let place = |at: usize| at.clamp(start, end) - start;
        crate::speech::Text::field(
            &rope.byte_slice(start..end).to_string(),
            Some(place(head)),
            place(selection.start)..place(selection.end),
        )
    }

    pub(super) fn render_file(
        &mut self,
        style: Style,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.layout = None;
        // A caret in a visible line needs no search through all folds.
        let hidden = !self.buffer.folds.is_empty()
            && (!self.buffer.extra.is_empty()
                || self.viewport.as_ref().is_none_or(|view| {
                    let text = self.buffer.text.file();
                    !view.regions.shows(text, self.buffer.head)
                        || !view.regions.shows(text, self.buffer.anchor)
                }));
        let opened = hidden && self.buffer.reveal_folds();
        self.refresh_outline(cx);
        let fixed = self.fixed.is_some();
        if fixed {
            self.fixed = Some(Box::new(self.buffer.copy()));
        }
        let rope = self.buffer.text.file();
        let new = self.viewport.is_none();
        let view = self
            .viewport
            .get_or_insert_with(|| Box::new(Viewport::new(rope, style.clone())));
        // A file that was read again keeps its folds.
        if opened || new && !self.buffer.folds.is_empty() {
            view.refold(&self.buffer, false);
        }
        if let Some(top) = self.top.take() {
            view.rows.scroll_to(top);
        }
        if view.style != style {
            view.rows.remeasure();
            view.width.set(px(0.));
            view.style = style.clone();
            self.wanted = None;
        }
        let rows = view.rows.clone();
        let reveal = std::mem::take(&mut self.reveal);
        let target = view.regions.item(rope, self.buffer.head);
        let to_target = ListOffset {
            item_ix: target,
            offset_in_item: px(0.),
        };
        let top = rows.logical_scroll_top().item_ix;
        let mut check = None;
        if reveal && target != top {
            match rows.bounds_for_item(target) {
                // An edit or a fold drops the height of the caret's block, which
                // can still be on the screen. Scroll only if it is not painted.
                None if (top..top + 64).contains(&target) => {
                    check = Some(view.regions.range(rope, target).start);
                }
                Some(b) if b.intersects(&rows.viewport_bounds()) => {}
                _ => rows.scroll_to(to_target),
            }
        }
        let visible = if reveal {
            self.buffer.head
        } else {
            view.regions
                .range(
                    rope,
                    rows.logical_scroll_top().item_ix.min(rows.item_count() - 1),
                )
                .start
        };
        self.code
            .as_mut()
            .unwrap()
            .refresh(&self.buffer.text, visible, false, cx);
        if !view.regions.0.is_empty() {
            // Folds can put lines on the screen that are far apart in the file.
            // Move in steps, like the window around the first one.
            let count = rows.item_count();
            let first = rows.logical_scroll_top().item_ix.min(count - 1) / 32 * 32;
            let last = (first + 160).min(count);
            let ends =
                view.regions.range(rope, first).start..view.regions.range(rope, last - 1).end;
            let blocks = (first..last).map(|i| view.regions.range(rope, i));
            let code = self.code.as_mut().unwrap();
            code.refresh_far(rope, (ends, count), blocks, cx);
        } else {
            self.code.as_mut().unwrap().clear_far();
        }
        view.frames = Default::default();
        let frames = view.frames.clone();
        let list_state = rows.clone();
        let width = view.width.clone();
        let focus = self.focus.clone();
        let entity = cx.entity();
        let Style {
            gutter: _,
            face,
            font,
            line,
            nowrap,
            marker,
        } = style;
        let colors = cx.global::<crate::theme::Preferences>().code();
        let input = div()
            .id("file-viewport")
            .role(gpui::Role::MultilineTextInput)
            .aria_label(crate::i18n::tr("Editor"))
            .when(window.is_a11y_active(), |s| {
                let text = self.spoken_lines();
                s.a11y_synthetic_children(move |tree| text.expose(tree))
            })
            .when(!self.menu.get(), |s| s.track_focus(&self.focus))
            .relative()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .w_full()
            .overflow_hidden()
            .border_1()
            .border_color(if self.focus.is_focused(window) {
                gpui::rgba((marker << 8) | 0x99)
            } else {
                rgb(0x334457)
            })
            .rounded_md()
            .cursor_text()
            .font(face)
            .text_size(font)
            .line_height(line)
            .text_color(rgb(colors.foreground.0))
            .on_hover(cx.listener(|draft, over: &bool, _, cx| {
                draft.code.as_mut().unwrap().hover = *over;
                cx.notify();
            }))
            .map(|d| Self::input_events(d, cx))
            .child(
                div()
                    .id("file-horizontal")
                    .size_full()
                    .track_scroll(&self.scroll)
                    .when(nowrap, |d| d.overflow_x_scroll())
                    .child(
                        list(
                            rows.clone(),
                            cx.processor(move |draft, i, _, cx| {
                                draft.block(i, reveal && target == i, cx)
                            }),
                        )
                        .h_full()
                        .w_full()
                        .when(nowrap, |d| d.min_w(width.get()))
                        .px(px(PADDING))
                        .py_2(),
                    ),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), w, cx| {
                        if let Some(base) = check
                            && !frames.borrow().iter().any(|f| f.base == base)
                        {
                            list_state.scroll_to(to_target);
                            let draft = entity.clone();
                            w.on_next_frame(move |_, cx| {
                                draft.update(cx, |draft, cx| {
                                    draft.reveal = true;
                                    cx.notify();
                                });
                            });
                        }
                        // Without it no text arrives, and no composition starts.
                        if !fixed {
                            w.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx);
                        }
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            );
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .child(input)
            .children(crate::scrollbar::vertical((&rows, &self.scroll), cx))
            .children(crate::scrollbar::horizontal(&self.scroll, cx))
            .into_any_element()
    }

    fn block(&self, i: usize, reveal: bool, cx: &Context<Self>) -> AnyElement {
        let view = self.viewport.as_ref().unwrap();
        let rope = self.file();
        let Range { start: base, end } = view.regions.range(rope, i);
        let mut text = rope.byte_slice(base..end).to_string();
        if end < rope.byte_len() && text.ends_with('\n') {
            text.pop();
            if text.ends_with('\r') {
                text.pop();
            }
        }
        let len = text.len();
        text.push(' ');
        let gutter_info = self.gutter(base, end);
        let style = &view.style;
        let marker = style.marker;
        let text = mark_directions(&text).into_owned();
        let styled = self.styled_code(text, base, &[], cx);
        let layout = styled.layout().clone();
        let styled = super::wrap::text(styled, base, cx);
        let background = self.line_background(&layout, base..base + len);
        let frames = view.frames.clone();
        let rows = view.rows.clone();
        let width = view.width.clone();
        let focus = self.focus.clone();
        let scroll = self.scroll.clone();
        let last = self.last_caret.clone();
        let head = self.buffer.head;
        let extra = self.buffer.carets(base, base + len);
        let active = head >= base && (head < end || (end == rope.byte_len() && head == end));
        let gutter = style.gutter;
        let nowrap = style.nowrap;
        let unfold = self.fold_marker(end, len, layout.clone(), cx);
        let arrows = layout.clone();
        let clip = scroll.clone();
        let gutter_info = Rc::new(gutter_info);
        let prepared = gutter_info.clone();
        let cursor = canvas(
            move |_, window, _| {
                let bounds = arrows.bounds();
                let left = bounds.left() - clip.offset().x;
                prepared.arrows(&arrows, clip.bounds(), left, window)
            },
            move |_, arrows, window, cx| {
                let bounds = layout.bounds();
                let clip = scroll.bounds();
                let left = bounds.left() - scroll.offset().x;
                let mut y = px(-1.);
                if nowrap
                    && let Some(longest) = layout
                        .line_layouts()
                        .iter()
                        .map(|line| line.size(layout.line_height()).width)
                        .max()
                    && longest + gutter + px(30.) > width.get()
                {
                    width.set(longest + gutter + px(30.));
                    window.request_animation_frame();
                }
                if focus.is_focused(window) {
                    super::multi::paint(&extra, &layout, marker, window);
                }
                if active && let Some(origin) = layout.position_for_index((head - base).min(len)) {
                    y = origin.y;
                    let caret = Bounds::new(origin, size(px(2.), layout.line_height()));
                    if focus.is_focused(window) {
                        window.paint_quad(fill(caret, rgb(marker)));
                    }
                    if last.replace(Some(caret)) != Some(caret) {
                        window.invalidate_character_coordinates();
                    }
                    if reveal {
                        let dy = (caret.top() - clip.top()).min(px(0.))
                            + (caret.bottom() - clip.bottom()).max(px(0.));
                        if dy != px(0.) {
                            rows.scroll_by(dy);
                            window.request_animation_frame();
                        }
                        if nowrap {
                            let dx = (left - caret.left()).max(px(0.))
                                + (clip.right() - px(6.) - caret.right()).min(px(0.));
                            if dx != px(0.) {
                                let mut off = scroll.offset();
                                off.x += dx;
                                scroll.set_offset(off);
                                window.request_animation_frame();
                            }
                        }
                    }
                }
                let strip = Bounds::new(
                    gpui::point(clip.left(), bounds.top()),
                    size(clip.size.width, bounds.size.height),
                );
                if let Err(e) = code::paint_gutter(
                    &layout,
                    clip.intersect(&strip),
                    left,
                    y,
                    &gutter_info,
                    window,
                    cx,
                )
                .and_then(|()| code::paint_arrows(&arrows, left, window, cx))
                {
                    eprintln!("Cannot draw line numbers: {e}");
                }
                frames.borrow_mut().push(Painted { base, len, layout });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        div()
            .relative()
            .w_full()
            .pl(gutter)
            .when(nowrap, |d| d.whitespace_nowrap())
            .when(!nowrap, |d| d.whitespace_normal())
            .children(background)
            .child(styled)
            .children(unfold)
            .child(cursor)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeded_find_copy_and_fold_preserve_file_positions() {
        use super::super::{Found, Motion};
        let tokens = ["猫", "👩‍💻", "e\u{301}", "abc", "\t"];
        let motions = [
            Motion::Left,
            Motion::Right,
            Motion::LineStart,
            Motion::LineEnd,
        ];
        for seed in 1..=64 {
            let mut pick = crate::seeded(seed);
            let markdown = pick(2) == 0;
            let mut input = String::from("# 猫\r\n\t👩‍💻e\u{301}\r\n\r\n");
            for _ in 0..pick(48) + 1 {
                input.push_str(["", "\t", "\t\t", "## "][pick(4)]);
                for _ in 0..pick(8) {
                    input.push_str(tokens[pick(tokens.len())]);
                }
                input.push_str(["\n", "\r\n"][pick(2)]);
            }
            let query = tokens[pick(tokens.len())];
            input.push_str(query);
            eprintln!("seed={seed} markdown={markdown} query={query:?} input={input:?}");
            let text = Rope::from(input.as_str());
            let mut buf = Buffer {
                text: Text::File(text.clone()),
                ..Default::default()
            };
            let find = Found {
                pattern: regex::Regex::new(query).unwrap(),
                scope: None,
                revision: 0,
            };
            let hits = find.within(&text, 0..input.len() + 1, &(0..0));
            let expected: Vec<_> = input
                .match_indices(query)
                .map(|(i, s)| (i..i + s.len(), false))
                .collect();
            assert_eq!(hits, expected);
            for _ in 0..8 {
                let hit = buf.find_text(query, pick(2) == 0).unwrap();
                assert_eq!(&input[hit.clone()], query);
                buf.set_selection(hit);
                let end = hits[pick(hits.len())].0.end;
                let motion = motions[pick(motions.len())];
                buf.head = buf.target(end, motion);
                assert_eq!(buf.copy_multi(), input[buf.selection()]);
            }

            buf.fold_all(markdown);
            assert!(!buf.folds.is_empty());
            assert!(input.get(buf.selection()).is_some());
            for fold in &buf.folds {
                assert!(input.is_char_boundary(fold.header));
                assert!(fold.header < fold.hidden.start);
                assert!(
                    input
                        .get(fold.hidden.clone())
                        .is_some_and(|s| !s.is_empty())
                );
            }
            let mut regions = Regions::default();
            let mut visible = |buf: &Buffer| {
                let text = buf.text.file();
                let count = regions.rebuild(text, &buf.folds);
                let mut rows = String::new();
                for i in 0..count {
                    rows.push_str(&buf.text.slice(regions.range(text, i)));
                }
                rows
            };
            assert!(visible(&buf).len() < input.len());
            buf.folds.clear();
            assert_eq!(visible(&buf), input);
        }
    }

    #[test]
    fn folds_skip_whole_blocks_and_preserve_byte_positions_within_a_block() {
        let text = Rope::from(
            ("first\n    body\nsecond\n    inside\n".to_owned()
                + &"        你好🙂\n".repeat(9000)
                + "last")
                .as_str(),
        );
        let at = |i| text.byte_of_line(i);
        let mut regions = Regions::default();
        let folds = [
            Fold {
                header: 0,
                hidden: at(1)..at(2),
            },
            Fold {
                header: at(2),
                hidden: at(3)..at(9004),
            },
            Fold {
                header: at(3),
                hidden: at(4)..at(9004),
            },
        ];
        let count = regions.rebuild(&text, &folds);
        assert!(count <= 4);
        let mut visible = String::new();
        for i in 0..count {
            let bytes = regions.range(&text, i);
            assert_eq!(regions.item(&text, bytes.start), i);
            visible.push_str(&text.byte_slice(bytes).to_string());
        }
        assert_eq!(visible, "first\nsecond\nlast");
        assert!(regions.rebuild(&text, &[]) > 50);
    }

    #[test]
    fn moving_past_unpainted_blocks_visits_every_line_and_skips_folds() {
        let source: String = (0..300).map(|i| format!("第{i:03}行 value\r\n")).collect();
        let mut b = Buffer {
            text: Text::File(Rope::from(source.as_str())),
            ..Default::default()
        };
        let mut regions = Regions::default();
        regions.rebuild(b.text.file(), &b.folds);
        let step = |b: &mut Buffer, regions: &Regions, up| {
            b.head = regions.step(b, up).start;
        };
        let at = |b: &Buffer, line| b.text.line_start(line).unwrap();
        for line in 1..=250 {
            step(&mut b, &regions, false);
            assert_eq!(b.head, at(&b, line));
        }
        for line in (0..250).rev() {
            step(&mut b, &regions, true);
            assert_eq!(b.head, at(&b, line));
        }
        step(&mut b, &regions, true);
        assert_eq!(b.head, 0);
        let start = |line| b.text.line_start(line).unwrap();
        let fold = Fold {
            header: start(0),
            hidden: start(1)..start(299),
        };
        b.folds.push(fold);
        regions.rebuild(b.text.file(), &b.folds);
        step(&mut b, &regions, false);
        assert_eq!(b.text.line(b.head), 299);
        step(&mut b, &regions, true);
        assert_eq!(b.head, 0);
        b.head = b.text.len();
        step(&mut b, &regions, false);
        assert_eq!(b.head, b.text.len());

        // A single long line continues in the next block.
        let mut b = Buffer {
            text: Text::File(Rope::from("x".repeat(3 * BLOCK).as_str())),
            ..Default::default()
        };
        regions.rebuild(b.text.file(), &b.folds);
        step(&mut b, &regions, false);
        assert_eq!(b.head, BLOCK);
        step(&mut b, &regions, true);
        assert_eq!(b.head, 0);
    }

    #[test]
    fn every_step_in_a_long_wrapped_line_makes_progress() {
        // At these widths the last row of a block has one character or only the
        // space that each block adds.
        for columns in [30, 64, 89, 128] {
            let len = 3 * BLOCK;
            let text = Text::File(Rope::from("x".repeat(len).as_str()));
            let rows = BLOCK / columns + 1;
            let shown = |at: usize| {
                let block = (at / BLOCK).min(2);
                block * rows + (at - block * BLOCK).saturating_sub(1) / columns
            };
            let step = |head: usize, up: bool, column: usize| {
                let from = shown(head);
                let target = if up {
                    from.checked_sub(1)
                } else {
                    Some(from + 1)
                };
                let Some(target) = target.filter(|row| *row < 3 * rows) else {
                    return land(&text, head, up, if up { 0 } else { len }, |_| {
                        Some(Ordering::Equal)
                    });
                };
                let base = target / rows * BLOCK;
                let index = base + (target % rows * columns + column.min(columns)).min(BLOCK);
                land(&text, head, up, index, |at| {
                    if at == base + BLOCK && at < len {
                        return Some(Ordering::Greater);
                    }
                    Some(shown(at).cmp(&target))
                })
            };
            for column in [0, 1, 5, columns] {
                for (up, mut head, end) in [(false, 0, len), (true, len, 0)] {
                    let mut steps = 0;
                    while head != end {
                        let next = step(head, up, column);
                        assert!(if up { next < head } else { next > head });
                        head = next;
                        steps += 1;
                    }
                    assert!((3 * rows - 6..3 * rows + 6).contains(&steps), "{steps}");
                    assert_eq!(step(head, up, column), end);
                }
            }
        }
    }

    #[test]
    fn layout_blocks_keep_unicode_and_line_ends_intact() {
        for unit in ["a\r\n", "中文🙂e\u{301}", "abc\t\n😄\r\n.", "x"] {
            let input = unit.repeat(INLINE / unit.len() + 8);
            let whole = Rope::from(input.as_str());
            let rope = whole.byte_slice(..);
            let mut rebuilt = String::new();
            for i in 0..count(rope) {
                let start = boundary(rope, i);
                let end = boundary(rope, i + 1);
                assert!(rope.is_grapheme_boundary(start));
                assert_eq!(block_of(rope, start), i);
                assert_eq!(block_of(rope, end - 1), i);
                rebuilt.push_str(&rope.byte_slice(start..end).to_string());
            }
            assert_eq!(rebuilt, input);
            assert_eq!(block_of(rope, rope.byte_len()), count(rope) - 1);
        }
    }

    #[test]
    fn editing_across_blocks_preserves_composition_and_undo_after_a_jump() {
        let start = INLINE - 2;
        let s = "x".repeat(start) + "中🙂hello\r\n" + &"tail\n".repeat(50000);
        let mut b = Buffer {
            text: Text::File(Rope::from(s.as_str())),
            ..Default::default()
        };
        let emoji = start + "中".len();
        assert_eq!(
            b.text.bytes_for_utf16(start + 1..start + 2),
            emoji..emoji + 4
        );
        b.set_selection(start..emoji + 4);
        b.preedit(None, "ni", None);
        b.input(None, "你");
        assert_eq!(&*b.text.slice(start..start + 3), "你");
        let end = b.text.len();
        b.set_selection(end..end);
        b.input(None, "z");
        assert!(b.undo());
        assert!(b.undo());
        assert_eq!(b.selection(), start..emoji + 4);
        assert_eq!(b.text.file().to_string(), s);
        assert!(b.redo());
        assert_eq!(b.text.line_start(1), Some(start + "你hello\r\n".len()));
    }
}
