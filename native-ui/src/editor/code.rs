//! File editing shares the draft's selection, IME and undo behavior.
use super::{Buffer, Draft};
use crate::views::data::{BYTES, syntax};
use gpui::{
    App, AppContext, Bounds, Context, HighlightStyle, Pixels, SharedString, StyledText, Task,
    TextAlign, TextLayout, Window, combine_highlights, fill, font, point, px, rgb, size,
};
use std::{ops::Range, sync::Arc, time::Duration};

pub(super) struct Code {
    filename: String,
    language: Option<&'static str>,
    active: &'static str,
    source: Arc<str>,
    spans: Vec<(Range<usize>, crate::theme::syntax::Ink)>,
    task: Option<Task<()>>,
    _preferences: gpui::Subscription,
}

pub(super) fn gutter_width(
    text: &str,
    family: SharedString,
    font_size: Pixels,
    window: &Window,
) -> Pixels {
    let lines = text.matches('\n').count() + 1;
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
    window: &mut Window,
    cx: &mut App,
) -> anyhow::Result<()> {
    let colors = cx.global::<crate::theme::Preferences>().code();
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
        if y + height > view.top() {
            let label = (i + 1).to_string();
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
    pub fn code(
        text: String,
        filename: String,
        focus: gpui::FocusHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut draft = Self::new(cx);
        draft.focus = focus;
        draft.buffer.text = text;
        draft.code = Some(Box::new(Code {
            filename,
            language: None,
            active: syntax::PLAIN,
            source: Arc::default(),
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
        code.schedule(cx);
        cx.notify();
    }
}

impl Buffer {
    pub(super) fn split_code_line(&mut self) {
        let start = self.selection().start;
        let prefix = self.text[..start].rsplit('\n').next().unwrap();
        let indent = &prefix[..prefix.len() - prefix.trim_start_matches([' ', '\t']).len()];
        let crlf = self
            .text
            .split_once('\n')
            .is_some_and(|(first, _)| first.ends_with('\r'));
        let newline = if crlf { "\r\n" } else { "\n" };
        self.replace(None, &format!("{newline}{indent}"));
    }
}

impl Code {
    pub(super) fn refresh(&mut self, text: &str, cx: &mut Context<Draft>) {
        let prefix = &text[..text.floor_char_boundary(BYTES)];
        if self.task.is_some() && prefix == self.source.as_ref() {
            return;
        }
        rebase(&mut self.spans, &self.source, prefix);
        self.source = Arc::from(prefix);
        self.schedule(cx);
    }

    fn schedule(&mut self, cx: &mut Context<Draft>) {
        // Replacing the task cancels delivery of spans for a previous revision.
        let source = self.source.clone();
        let filename = self.filename.clone();
        let language = self.language;
        let job = cx.background_spawn(async move {
            async_io::Timer::after(Duration::from_millis(70)).await;
            let active = language.unwrap_or_else(|| syntax::detect(&filename, &source));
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

    pub(super) fn styled(
        &self,
        text: String,
        selected: Range<usize>,
        colors: crate::theme::library::Code,
    ) -> StyledText {
        let runs = self.spans.iter().map(|(range, ink)| {
            (
                range.clone(),
                HighlightStyle::from(colors.syntax.paint(*ink, colors.background.is_light())),
            )
        });
        let overlay = if selected.is_empty() {
            let start = text[..selected.start].rfind('\n').map_or(0, |i| i + 1);
            let end = text[selected.start..]
                .find('\n')
                .map_or(text.len(), |i| selected.start + i);
            (
                start..end,
                HighlightStyle {
                    background_color: Some(rgb(colors.current_line.0).into()),
                    ..Default::default()
                },
            )
        } else {
            (
                selected,
                HighlightStyle {
                    color: Some(rgb(colors.selected_text.0).into()),
                    background_color: Some(rgb(colors.selection.0).into()),
                    ..Default::default()
                },
            )
        };
        StyledText::new(text).with_highlights(combine_highlights(runs, [overlay]))
    }
}

#[test]
fn rust_highlights_track_edited_unicode_and_tabs() {
    let mut buffer = super::Buffer::default();
    buffer.replace(None, "fn main() {}");
    buffer.replace(Some(0..0), "// 你好\r\n\t");
    for _ in 0..2 {
        let spans = syntax::spans("main.rs", &buffer.text);
        assert!(spans.iter().any(|(r, _)| &buffer.text[r.clone()] == "fn"));
        assert!(buffer.undo());
    }
}

#[test]
fn enter_carries_indent_and_line_endings_into_the_new_line() {
    let mut buffer = Buffer::default();
    buffer.replace(None, "fn main() {\r\n\t// 你好");
    buffer.split_code_line();
    assert_eq!(buffer.text, "fn main() {\r\n\t// 你好\r\n\t");
    assert!(buffer.undo());
    assert_eq!(buffer.text, "fn main() {\r\n\t// 你好");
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
