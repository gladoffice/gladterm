//! Only shape the blocks near the viewport. Block boundaries are derived
//! from the rope, so inserting a line does not rebuild a document-wide map.
use super::{Buffer, Draft, code};
use crop::Rope;
use gpui::{
    AnyElement, Bounds, Context, ElementInputHandler, Font, ListAlignment, ListOffset, ListState,
    Pixels, Point, StyledText, TextLayout, Window, canvas, div, fill, list, prelude::*, px, rgb,
    size,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub(super) const INLINE: usize = 64 * 1024;
const BLOCK: usize = 2048;

fn count(text: &Rope) -> usize {
    text.byte_len().div_ceil(BLOCK)
}

fn boundary(text: &Rope, i: usize) -> usize {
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

fn block_of(text: &Rope, at: usize) -> usize {
    let i = (at / BLOCK).min(count(text).saturating_sub(1));
    if at < boundary(text, i) {
        i - 1
    } else if i + 1 < count(text) && at >= boundary(text, i + 1) {
        i + 1
    } else {
        i
    }
}

struct Painted {
    base: usize,
    len: usize,
    layout: TextLayout,
}

pub(super) struct Viewport {
    rows: ListState,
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
        let n = count(text);
        // Initial height estimate is replaced by actual layout as we scroll.
        let lines = text.line_of_byte(text.byte_len()) + 1;
        rows.reset_with_uniform_height(n, style.line * (lines as f32 / n as f32).max(1.));
        Self {
            rows,
            style,
            frames: Default::default(),
            width: Default::default(),
        }
    }

    pub(super) fn needs_layout(&self) -> bool {
        self.frames.borrow().is_empty()
    }

    pub(super) fn edited(&mut self, buf: &Buffer) {
        let text = buf.text.file();
        self.frames.borrow_mut().clear();
        let old = self.rows.item_count();
        let new = count(text);
        if old != new {
            self.rows.splice(new.min(old)..old, new.saturating_sub(old));
        }
        if new > 0 {
            let item = block_of(text, buf.head);
            self.rows
                .remeasure_items(item.saturating_sub(1)..(item + 2).min(new));
        }
    }
}

impl Draft {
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

    pub(super) fn render_file(
        &mut self,
        style: Style,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.layout = None;
        let rope = self.buffer.text.file();
        let view = self
            .viewport
            .get_or_insert_with(|| Box::new(Viewport::new(rope, style.clone())));
        if view.style != style {
            view.rows.remeasure();
            view.width.set(px(0.));
            view.style = style.clone();
        }
        let rows = view.rows.clone();
        let reveal = std::mem::take(&mut self.reveal);
        let target = block_of(rope, self.buffer.head);
        if reveal
            && rows
                .bounds_for_item(target)
                .is_none_or(|b| !b.intersects(&rows.viewport_bounds()))
        {
            rows.scroll_to(ListOffset {
                item_ix: target,
                offset_in_item: px(0.),
            });
        }
        let visible = if reveal {
            self.buffer.head
        } else {
            boundary(rope, rows.logical_scroll_top().item_ix)
        };
        self.code
            .as_mut()
            .unwrap()
            .refresh(&self.buffer.text, visible, false, cx);
        view.frames = Default::default();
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
            .track_focus(&self.focus)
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
                        .px_3()
                        .py_2(),
                    ),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), w, cx| {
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
            .children(crate::scrollbar::vertical(&rows, cx))
            .into_any_element()
    }

    fn block(&self, i: usize, reveal: bool, cx: &Context<Self>) -> AnyElement {
        let view = self.viewport.as_ref().unwrap();
        let rope = self.file();
        let base = boundary(rope, i);
        let end = boundary(rope, i + 1);
        let mut text = rope.byte_slice(base..end).to_string();
        if end < rope.byte_len() && text.ends_with('\n') {
            text.pop();
            if text.ends_with('\r') {
                text.pop();
            }
        }
        let len = text.len();
        text.push(' ');
        let first = (
            rope.line_of_byte(base),
            base > 0 && rope.byte(base - 1) != b'\n',
        );
        let colors = cx.global::<crate::theme::Preferences>().code();
        let style = &view.style;
        let marker = style.marker;
        let styled = if let Some(mark) = &self.buffer.mark {
            let range = mark.range.start.max(base)..mark.range.end.min(base + len);
            StyledText::new(text).with_highlights((!range.is_empty()).then(|| {
                (
                    range.start - base..range.end - base,
                    gpui::HighlightStyle {
                        underline: Some(gpui::UnderlineStyle {
                            thickness: px(1.),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                )
            }))
        } else {
            self.code
                .as_ref()
                .unwrap()
                .styled(text, self.buffer.selection(), base, colors)
        };
        let layout = styled.layout().clone();
        let background = self.line_background(&layout, base..base + len);
        let frames = view.frames.clone();
        let rows = view.rows.clone();
        let width = view.width.clone();
        let focus = self.focus.clone();
        let scroll = self.scroll.clone();
        let last = self.last_caret.clone();
        let head = self.buffer.head;
        let active = head >= base && (head < end || (end == rope.byte_len() && head == end));
        let gutter = style.gutter;
        let nowrap = style.nowrap;
        let cursor = canvas(
            |_, _, _| (),
            move |_, (), window, cx| {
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
                if let Err(e) =
                    code::paint_gutter(&layout, clip.intersect(&strip), left, y, first, window, cx)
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
            .child(cursor)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::super::Text;
    use super::*;

    #[test]
    fn layout_blocks_keep_unicode_and_line_ends_intact() {
        for unit in ["a\r\n", "中文🙂e\u{301}", "abc\t\n😄\r\n.", "x"] {
            let input = unit.repeat(INLINE / unit.len() + 8);
            let rope = Rope::from(input.as_str());
            let mut rebuilt = String::new();
            for i in 0..count(&rope) {
                let start = boundary(&rope, i);
                let end = boundary(&rope, i + 1);
                assert!(rope.is_grapheme_boundary(start));
                assert_eq!(block_of(&rope, start), i);
                assert_eq!(block_of(&rope, end - 1), i);
                rebuilt.push_str(&rope.byte_slice(start..end).to_string());
            }
            assert_eq!(rebuilt, input);
            assert_eq!(block_of(&rope, rope.byte_len()), count(&rope) - 1);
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
