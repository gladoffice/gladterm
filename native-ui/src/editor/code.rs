//! File editing shares the draft's selection, IME and undo behavior.
use super::{Buffer, Draft};
use crate::views::data::syntax;
use gpui::{
    App, AppContext, Bounds, Context, HighlightStyle, Pixels, SharedString, Styled, StyledText,
    Task, TextAlign, TextLayout, Window, canvas, combine_highlights, fill, font, point, px, rgb,
    size,
};
use std::{ops::Range, sync::Arc, time::Duration};

pub(super) struct Code {
    pub(super) caret: std::cell::Cell<Option<(usize, usize, usize)>>,
    changes: Arc<[(Range<usize>, usize)]>,
    filename: String,
    language: Option<&'static str>,
    active: &'static str,
    source: Arc<str>,
    base: usize,
    header: String,
    spans: Vec<(Range<usize>, crate::theme::syntax::Ink)>,
    task: Option<Task<()>>,
    _preferences: gpui::Subscription,
}

pub(super) struct Gutter {
    first: (usize, bool),
    last: usize,
    changes: Arc<[(Range<usize>, usize)]>,
}

impl Gutter {
    fn paint_changes(&self, row: usize, bounds: Bounds<Pixels>, light: bool, w: &mut Window) {
        let changes = &self.changes;
        if changes.is_empty() {
            return;
        }
        let i = changes.partition_point(|(range, _)| range.end <= row && range.start < row);
        let Some((lines, removed)) = changes.get(i) else {
            return;
        };
        let color = match (light, *removed == 0) {
            (true, true) => 0x188245,
            (false, true) => 0x52c77b,
            (true, false) => 0xb57700,
            (false, false) => 0xe9b949,
        };
        if lines.contains(&row) {
            w.paint_quad(fill(bounds, rgb(color)));
        } else if lines.is_empty() && (lines.start == row || row == self.last) {
            let y = if lines.start == row {
                bounds.top()
            } else {
                bounds.bottom() - px(3.)
            };
            let tick = Bounds::new(point(bounds.left() - px(2.), y), size(px(7.), px(3.)));
            w.paint_quad(fill(tick, rgb(if light { 0xc53538 } else { 0xf36c70 })));
        }
    }
}

pub(super) fn gutter_width(
    lines: usize,
    family: SharedString,
    font_size: Pixels,
    window: &Window,
) -> Pixels {
    let digits = (lines.ilog10() + 1).max(2);
    let system = window.text_system();
    let digit = system
        .advance(system.resolve_font(&font(family)), font_size, '0')
        .map_or(font_size, |advance| advance.width);
    (digit * digits as f32).ceil() + px(16.)
}

pub(super) fn paint_gutter(
    layout: &TextLayout,
    view: Bounds<Pixels>,
    left: Pixels,
    caret_y: Pixels,
    gutter: &Gutter,
    window: &mut Window,
    cx: &mut App,
) -> anyhow::Result<()> {
    let colors = cx.global::<crate::theme::Preferences>().code();
    let first = gutter.first;
    let style = window.text_style();
    let height = layout.line_height();
    // Cover horizontally scrolled text under the fixed line numbers.
    if left > layout.bounds().left() {
        let gutter = Bounds::new(view.origin, size(left - view.left(), view.size.height));
        window.paint_quad(fill(gutter, rgb(colors.background.0)));
    }
    let divider = Bounds::new(
        point(left - px(8.), view.top()),
        size(px(1.), view.size.height),
    );
    window.paint_quad(fill(divider, style.color.opacity(0.16)));
    let mut y = layout.bounds().top();
    // GPUI lays out one block per logical line, including empty lines.
    for (i, line) in layout.line_layouts().iter().enumerate() {
        if y >= view.bottom() {
            break;
        }
        let next = y + line.size(height).height;
        if next > view.top() {
            gutter.paint_changes(
                first.0 + i,
                Bounds::new(point(left - px(9.), y), size(px(3.), next - y)),
                colors.background.is_light(),
                window,
            );
        }
        if y + height > view.top() && (i != 0 || !first.1) {
            let label = (first.0 + i + 1).to_string();
            let mut run = style.to_run(label.len());
            let active = (y..next).contains(&caret_y);
            run.color = rgb(if active {
                colors.active_line_number.0
            } else {
                colors.line_number.0
            })
            .into();
            let number =
                window
                    .text_system()
                    .shape_line(label.into(), line.font_size(), &[run], None);
            let origin = point(left - px(16.) - number.width(), y);
            number.paint(origin, height, TextAlign::Left, None, window, cx)?;
        }
        y = next;
    }
    Ok(())
}

impl Draft {
    pub(crate) fn set_git_changes(
        &mut self,
        changes: Arc<[(Range<usize>, usize)]>,
        cx: &mut Context<Self>,
    ) {
        self.code.as_mut().unwrap().changes = changes;
        cx.notify();
    }

    pub(super) fn gutter(&self, first: (usize, bool)) -> Gutter {
        Gutter {
            first,
            last: self.file().line_of_byte(self.file().byte_len()),
            changes: self.code.as_ref().unwrap().changes.clone(),
        }
    }

    // Paint behind the glyphs so empty lines and the space after the last
    // character get the same background, independent of the text's width.
    pub(super) fn line_background(
        &self,
        layout: &TextLayout,
        block: Range<usize>,
    ) -> Option<gpui::Canvas<()>> {
        if self.code.is_none() || self.has_selection() {
            return None;
        }
        let text = self.file();
        let row = text.line_of_byte(self.buffer.head);
        let start = text.byte_of_line(row);
        // A very long logical line can continue across virtualized blocks.
        if start > block.end || (start < block.start && text.line_of_byte(block.start) != row) {
            return None;
        }
        let index = start.saturating_sub(block.start);
        let scroll = self.scroll.clone();
        let layout = layout.clone();
        Some(
            canvas(
                |_, _, _| (),
                move |_, (), window, cx| {
                    let Some(origin) = layout.position_for_index(index) else {
                        return;
                    };
                    let Some(line) = layout.line_layout_for_index(index) else {
                        return;
                    };
                    let view = scroll.bounds();
                    let left = layout.bounds().left() - scroll.offset().x;
                    let height = line.size(layout.line_height()).height;
                    let width = view.right() - left - px(1.);
                    if width > px(0.) {
                        let band = Bounds::new(point(left, origin.y), size(width, height));
                        let color = cx.global::<crate::theme::Preferences>().code().current_line;
                        window.paint_quad(fill(band.intersect(&view), rgb(color.0)));
                    }
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
    }

    pub fn code(
        text: crop::Rope,
        filename: String,
        focus: gpui::FocusHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut draft = Self::new(cx);
        draft.focus = focus;
        draft.buffer.text = super::Text::File(text);
        draft.code = Some(Box::new(Code {
            caret: Default::default(),
            changes: Arc::default(),
            filename,
            language: None,
            active: syntax::PLAIN,
            source: Arc::default(),
            base: 0,
            header: String::new(),
            spans: Vec::new(),
            task: None,
            _preferences: cx.observe_global::<crate::theme::Preferences>(|draft, cx| {
                draft.reveal = true;
                cx.notify();
            }),
        }));
        draft.changed(cx);
        draft
    }

    pub(crate) fn rename_code(&mut self, name: String, cx: &mut Context<Self>) {
        let code = self.code.as_mut().unwrap();
        if code.filename != name {
            code.filename = name;
            if code.language.is_none() {
                self.set_code_language(None, cx);
            }
        }
    }

    pub(crate) fn code_language(&self) -> (Option<&'static str>, &'static str) {
        let code = self.code.as_ref().unwrap();
        (code.language, code.active)
    }

    pub(crate) fn set_code_language(
        &mut self,
        language: Option<&'static str>,
        cx: &mut Context<Self>,
    ) {
        let code = self.code.as_mut().unwrap();
        code.language = language;
        code.spans.clear();
        code.schedule(false, cx);
        cx.notify();
    }
}

impl Buffer {
    pub(super) fn split_code_line(&mut self) {
        let start = self.selection().start;
        let rope = self.text.file();
        let line = rope.byte_of_line(rope.line_of_byte(start));
        let indent: String = rope
            .byte_slice(line..start)
            .chars()
            .take_while(|c| matches!(c, ' ' | '\t'))
            .collect();
        let end = rope.byte_of_line(1.min(rope.line_len()));
        let crlf = end >= 2 && rope.byte(end - 2) == b'\r' && rope.byte(end - 1) == b'\n';
        let newline = if crlf { "\r\n" } else { "\n" };
        self.replace(None, &format!("{newline}{indent}"));
    }
}

impl Code {
    // The highlighting job may still be pending just after opening a file or
    // switching languages. Resolve this command against the current header.
    pub(super) fn comment_language(&self) -> &'static str {
        self.language
            .unwrap_or_else(|| syntax::detect(&self.filename, &self.header))
    }

    pub(super) fn refresh(
        &mut self,
        text: &super::Text,
        at: usize,
        edited: bool,
        cx: &mut Context<Draft>,
    ) {
        // Keep context on either side of the visible blocks. Move this window
        // in steps so ordinary scrolling doesn't submit a new parse per frame.
        if edited {
            self.caret.set(None);
        }
        const STEP: usize = 32 * 1024;
        let base = text.floor_char_boundary((at / STEP).saturating_sub(1) * STEP);
        if !edited && self.base == base {
            return;
        }
        let end = text.floor_char_boundary(base + 4 * STEP);
        let source = text.slice(base..end);
        let header = text.slice(0..text.floor_char_boundary(1024));
        if self.base != base {
            self.spans.clear();
        } else if self.task.is_some() && self.source.as_ref() == source && self.header == header {
            return;
        } else {
            rebase(&mut self.spans, &self.source, &source);
        }
        self.header = header.into_owned();
        self.base = base;
        self.source = Arc::from(source.as_ref());
        self.schedule(self.task.is_some(), cx);
    }

    fn schedule(&mut self, debounce: bool, cx: &mut Context<Draft>) {
        // Replacing the task cancels delivery of spans for a previous revision.
        let source = self.source.clone();
        let filename = self.filename.clone();
        let language = self.language;
        let header = self.header.clone();
        let job = cx.background_spawn(async move {
            // Opening a file and explicitly changing its language need no typing delay.
            if debounce {
                async_io::Timer::after(Duration::from_millis(70)).await;
            }
            let active = language.unwrap_or_else(|| syntax::detect(&filename, &header));
            (active, syntax::highlight(active, &source))
        });
        self.task = Some(cx.spawn(async move |this, cx| {
            let (active, spans) = job.await;
            let _ = this.update(cx, |draft, cx| {
                let code = draft.code.as_mut().unwrap();
                code.active = active;
                code.spans = spans;
                cx.notify();
            });
        }));
    }
}

impl Draft {
    pub(super) fn styled_code(
        &self,
        text: String,
        start_byte: usize,
        breaks: &[usize],
        cx: &App,
    ) -> StyledText {
        let code = self.code.as_ref().unwrap();
        let colors = cx.global::<crate::theme::Preferences>().code();
        let end_byte = start_byte + text.len() - breaks.len();
        // Only the paint copy has a newline for each soft wrap.
        let display = |range: Range<usize>| {
            let at = |i| i + breaks.partition_point(|&b| b <= i);
            at(range.start)..at(range.end)
        };
        if let Some(mark) = &self.buffer.mark {
            let range = mark.range.start.max(start_byte)..mark.range.end.min(end_byte);
            return StyledText::new(text).with_highlights((!range.is_empty()).then(|| {
                (
                    display(range.start - start_byte..range.end - start_byte),
                    HighlightStyle {
                        color: Some(rgb(colors.cursor.0).into()),
                        underline: Some(gpui::UnderlineStyle {
                            thickness: px(1.),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                )
            }));
        }
        let selected = self.buffer.selection();
        let start = code
            .spans
            .partition_point(|(range, _)| range.end + code.base <= start_byte);
        let runs = code.spans[start..]
            .iter()
            .take_while(|(range, _)| range.start + code.base < end_byte)
            .map(|(range, ink)| {
                (
                    display(
                        (range.start + code.base).saturating_sub(start_byte)
                            ..(range.end + code.base).min(end_byte) - start_byte,
                    ),
                    HighlightStyle::from(colors.syntax.paint(*ink, colors.background.is_light())),
                )
            });
        let selection = selected.start.max(start_byte)..selected.end.min(end_byte);
        if selection.is_empty() {
            return StyledText::new(text).with_highlights(runs);
        }
        let overlay = (
            display(selection.start - start_byte..selection.end - start_byte),
            HighlightStyle {
                color: Some(rgb(colors.selected_text.0).into()),
                background_color: Some(rgb(colors.selection.0).into()),
                ..Default::default()
            },
        );
        StyledText::new(text).with_highlights(combine_highlights(runs, [overlay]))
    }
}

#[test]
fn rust_highlights_track_edited_unicode_and_tabs() {
    let mut buffer = super::Buffer::default();
    buffer.replace(None, "fn main() {}");
    buffer.replace(Some(0..0), "// 你好\r\n\t");
    for _ in 0..2 {
        let spans = syntax::spans("main.rs", buffer.text.input());
        assert!(
            spans
                .iter()
                .any(|(r, _)| &buffer.text.input()[r.clone()] == "fn")
        );
        assert!(buffer.undo());
    }
}

#[test]
fn enter_carries_indent_and_line_endings_into_the_new_line() {
    let mut buffer = Buffer {
        text: super::Text::File(crop::Rope::new()),
        ..Default::default()
    };
    buffer.replace(None, "fn main() {\r\n\t// 你好");
    buffer.split_code_line();
    assert_eq!(
        buffer.text.file().to_string(),
        "fn main() {\r\n\t// 你好\r\n\t"
    );
    assert!(buffer.undo());
    assert_eq!(buffer.text.file().to_string(), "fn main() {\r\n\t// 你好");
}

// Keep colors on unchanged text while typing. Discard tokens touched by the edit.
fn rebase<T>(spans: &mut Vec<(Range<usize>, T)>, old: &str, new: &str) {
    let start = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    let suffix = old
        .bytes()
        .rev()
        .zip(new.bytes().rev())
        .take(old.len().min(new.len()) - start)
        .take_while(|(a, b)| a == b)
        .count();
    spans.retain_mut(|(range, _)| {
        if range.start >= old.len() - suffix {
            range.start = range.start + new.len() - old.len();
            range.end = range.end + new.len() - old.len();
            true
        } else {
            range.end <= start
        }
    });
}

#[test]
fn unchanged_colors_survive_typing_without_splitting_unicode() {
    let before = "fn 甲() { 123 }";
    let after = "fn 用户() { 123 }";
    let mut spans = vec![(0..2, 1), (3..6, 2), (11..14, 3)];
    rebase(&mut spans, before, after);
    assert_eq!(spans, [(0..2, 1), (14..17, 3)]);
    assert_eq!(&after[spans[1].0.clone()], "123");
    rebase(&mut spans, after, before);
    assert_eq!(spans, [(0..2, 1), (11..14, 3)]);
}
