//! File editing shares the draft's selection, IME and undo behavior.
use super::{Buffer, Draft};
use crate::views::data::{Row, highlight};
use gpui::{AppContext, Context, HighlightStyle, Hsla, StyledText, Task, combine_highlights, rgb};
use std::{ops::Range, sync::Arc, time::Duration};

pub(super) struct Code {
    filename: String,
    source: Arc<str>,
    spans: Vec<(Range<usize>, u32)>,
    task: Option<Task<()>>,
}

impl Draft {
    pub fn code(text: String, filename: String, cx: &mut Context<Self>) -> Self {
        let mut draft = Self::new(cx);
        draft.buffer.text = text;
        draft.code = Some(Box::new(Code {
            filename,
            source: Arc::default(),
            spans: Vec::new(),
            task: None,
        }));
        draft.changed(cx);
        draft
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
        let prefix = &text[..text.floor_char_boundary(32768)];
        if prefix == self.source.as_ref() {
            return;
        }
        rebase(&mut self.spans, &self.source, prefix);
        self.source = Arc::from(prefix);
        // Replacing the task cancels delivery of spans for a previous revision.
        let source = self.source.clone();
        let filename = self.filename.clone();
        let job = cx.background_spawn(async move {
            async_io::Timer::after(Duration::from_millis(70)).await;
            syntax_spans(&filename, &source)
        });
        self.task = Some(cx.spawn(async move |this, cx| {
            let spans = job.await;
            let _ = this.update(cx, |draft, cx| {
                draft.code.as_mut().unwrap().spans = spans;
                cx.notify();
            });
        }));
    }

    pub(super) fn styled(&self, text: String, selected: Range<usize>, light: bool) -> StyledText {
        let runs = self.spans.iter().map(|(range, color)| {
            let mut ink = Hsla::from(rgb(*color));
            if light {
                ink.l = 0.25;
            }
            (range.clone(), HighlightStyle::from(ink))
        });
        if selected.is_empty() {
            StyledText::new(text).with_highlights(runs)
        } else {
            let selection = super::super::selection_highlight(light);
            StyledText::new(text).with_highlights(combine_highlights(runs, [(selected, selection)]))
        }
    }
}

fn syntax_spans(filename: &str, text: &str) -> Vec<(Range<usize>, u32)> {
    // Keep tabs and CR bytes intact so highlights refer to editable byte offsets.
    let mut rows: Vec<_> = text.split('\n').map(|s| Row::plain(s.to_owned())).collect();
    highlight(filename, &mut rows);
    let mut spans = Vec::new();
    let mut offset = 0;
    for row in rows {
        for (r, color) in row.spans {
            spans.push((offset + r.start..offset + r.end, color));
        }
        offset += row.text.len() + 1;
    }
    spans
}

#[test]
fn rust_highlights_track_edited_unicode_and_tabs() {
    let mut buffer = super::Buffer::default();
    buffer.replace(None, "fn main() {}");
    buffer.replace(Some(0..0), "// 你好\r\n\t");
    for _ in 0..2 {
        let spans = syntax_spans("main.rs", &buffer.text);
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
fn rebase(spans: &mut Vec<(Range<usize>, u32)>, old: &str, new: &str) {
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
