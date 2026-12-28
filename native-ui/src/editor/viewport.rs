//! Only shape the blocks near the viewport. Block boundaries are derived
//! from the rope, so inserting a line does not rebuild a document-wide map.
use super::{Buffer, Draft, code, fold::Fold};
use crate::views::mark_directions;
use crop::{Rope, RopeSlice};
use gpui::{
    AnyElement, Bounds, Context, ElementInputHandler, Font, ListAlignment, ListOffset, ListState,
    Pixels, Point, TextLayout, TextRun, Window, canvas, div, fill, list, prelude::*, px, rgb, size,
};
use std::{
    cell::{Cell, RefCell},
    ops::Range,
    rc::Rc,
};
use unicode_segmentation::UnicodeSegmentation;

#[cfg(test)]
const INLINE: usize = 64 * 1024;
const BLOCK: usize = 2048;
// On either side of the line numbers and text.
const PADDING: f32 = 12.;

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

    /// Move to the next visible line without a layout. `row` is the start of
    /// the caret's display row. Lines split across blocks move by one block.
    fn step(&self, buf: &Buffer, row: usize, up: bool) -> usize {
        let text = buf.text.file();
        let head = buf.head;
        let block = self.range(text, self.item(text, head));
        let line = buf.whole_line(head);
        let row = row.max(block.start);
        let hidden = |at| buf.folds.iter().find(|f| f.hides(at, text.byte_len()));
        let target = if up {
            let mut at = block.start.max(line.start);
            while at > 0
                && let Some(fold) = hidden(at - 1)
            {
                at = fold.hidden.start;
            }
            if at == 0 {
                return 0;
            }
            let start = buf.whole_line(at - 1).start;
            start.max(self.range(text, self.item(text, at - 1)).start)
        } else {
            let mut at = block.end.min(line.end);
            while let Some(fold) = hidden(at) {
                if fold.hidden.end == text.byte_len() {
                    return head;
                }
                at = fold.hidden.end;
            }
            at
        };
        let end = buf
            .whole_line(target)
            .end
            .min(self.range(text, self.item(text, target)).end);
        let column = text.byte_slice(row..head).graphemes().count();
        let line = text.byte_slice(target..end).to_string();
        let line = line.trim_end_matches(['\r', '\n']);
        target
            + line
                .grapheme_indices(true)
                .nth(column)
                .map_or(line.len(), |(i, _)| i)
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

    /// The caret position one display row up or down. GPUI paints only blocks
    /// inside the view, so there is no layout past its edge or around a caret
    /// that was scrolled away.
    pub(super) fn vertical(&self, up: bool, window: &Window) -> Option<usize> {
        if let Some(stage) = &self.stage {
            return Some(stage.glyphs.as_ref()?.step(self.buffer.head, up));
        }
        let caret = self.position(self.buffer.head);
        if let Some((mut point, height)) = caret {
            point.y += height * if up { -0.5 } else { 1.5 };
            if self.viewport.as_ref().is_none_or(|view| {
                view.frames.borrow().iter().any(|f| {
                    let bounds = f.layout.bounds();
                    (bounds.top()..bounds.bottom()).contains(&point.y)
                })
            }) {
                return self.hit(point);
            }
        }
        let view = self.viewport.as_ref()?;
        let line = self.buffer.whole_line(self.buffer.head).start;
        let row = caret
            .and_then(|(mut point, height)| {
                point.y += height * 0.5;
                point.x = self.layout_at(point)?.1.bounds().left();
                self.hit(point)
            })
            .map_or(line, |row| row.clamp(line, self.buffer.head));
        let mut index = view.regions.step(&self.buffer, row, up);
        if up
            && row > 0
            && let Some((point, _)) = caret
            && let Some(above) = self.wrapped_above(point, window)
        {
            index = above;
        }
        if let Some((_, height)) = caret
            && index != self.buffer.head
        {
            // Bring one row of the next block into view instead of a new page.
            view.rows.scroll_by(if up { -height } else { height });
        }
        Some(index)
    }

    /// Up from the first row of a block enters the last row of a wrapped line
    /// that has no layout yet. Shape only that line to find the position.
    fn wrapped_above(&self, caret: Point<Pixels>, window: &Window) -> Option<usize> {
        let view = self.viewport.as_ref()?;
        let style = &view.style;
        if style.nowrap {
            return None;
        }
        let text = self.buffer.text.file();
        // Column zero gives the start of the line.
        let start = view.regions.step(&self.buffer, self.buffer.head, true);
        let block = view.regions.range(text, view.regions.item(text, start));
        let end = self.buffer.whole_line(start).end.min(block.end);
        let line = text.byte_slice(start..end).to_string();
        let line = mark_directions(line.trim_end_matches(['\r', '\n'])).into_owned();
        let bounds = self.layout_at(caret)?.1.bounds();
        let run = TextRun {
            len: line.len(),
            font: style.face.clone(),
            color: Default::default(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let width = Some(bounds.size.width);
        let lines = window
            .text_system()
            .shape_text(line.into(), style.font, &[run], width, None)
            .ok()?;
        let line = lines.first()?;
        let row = line.wrap_boundaries().len();
        if row == 0 {
            return None;
        }
        let point = gpui::point(caret.x - bounds.left(), style.line * (row as f32 + 0.5));
        let index = line
            .closest_index_for_position(point, style.line)
            .unwrap_or_else(|i| i);
        Some(self.caret_boundary(self.buffer.text.floor_char_boundary(start + index)))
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
                        w.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx);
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
    use super::super::Text;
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
    fn moving_past_unpainted_blocks_keeps_the_column_and_skips_folds() {
        let source: String = (0..300).map(|i| format!("第{i:03}行 value\r\n")).collect();
        let mut b = Buffer {
            text: Text::File(Rope::from(source.as_str())),
            ..Default::default()
        };
        let mut regions = Regions::default();
        regions.rebuild(b.text.file(), &b.folds);
        let step = |b: &mut Buffer, regions: &Regions, up| {
            b.head = regions.step(b, b.whole_line(b.head).start, up);
        };
        let at = |b: &Buffer, line| b.text.line_start(line).unwrap() + "第00".len();
        b.head = at(&b, 0);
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
