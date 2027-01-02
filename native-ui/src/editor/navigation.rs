//! Positions in a file refer to logical lines, independent of wrapping.
use super::{Buffer, Draft, storage::LONG};
use gpui::{Context, Window};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

/// Counted from 0. Project search and links report bytes, a command counts
/// characters.
#[derive(Clone, Copy)]
pub(crate) enum Column {
    Bytes(usize),
    Characters(usize),
}

/// The byte of a column that counts displayed characters, from 0. Columns more
/// than `LONG` bytes into a line count UTF-16 units instead. The caller gives
/// the whole line or more than `LONG` bytes of it.
pub(crate) fn near_column(line: &str, column: usize) -> Option<usize> {
    let ends = line.graphemes(true).scan(0, |end, cluster| {
        *end += cluster.len();
        Some(*end)
    });
    [0].into_iter()
        .chain(ends)
        .nth(column)
        .filter(|at| *at <= LONG)
        .or((line.len() <= LONG).then_some(line.len()))
}

impl Buffer {
    // Count displayed characters near the start of a line. Beyond that, take the
    // rope's UTF-16 offset instead of walking megabytes for each caret position.
    fn line_column(&self) -> (usize, usize) {
        self.line_column_at(self.head)
    }

    fn line_column_at(&self, at: usize) -> (usize, usize) {
        let row = self.text.line(at);
        let start = self.text.line_start(row).unwrap();
        let size = at - start;
        let units = self.text.utf16(at) - self.text.utf16(start);
        let width = if units == size || size > LONG {
            units
        } else if let super::Text::File(rope) = &self.text {
            rope.byte_slice(start..at).graphemes().count()
        } else {
            self.text.input()[start..at].graphemes(true).count()
        };
        (row + 1, width + 1)
    }

    /// The start of a line and of its line break, with the first line as 1.
    fn line_span(&self, line: usize) -> Option<Range<usize>> {
        let start = self.line_start(line)?;
        let text = &self.text;
        let end = text.line_start(line).unwrap_or(text.len());
        let breaks = text.slice(text.floor_char_boundary(end.saturating_sub(2)).max(start)..end);
        let size = if breaks.ends_with("\r\n") {
            2
        } else {
            usize::from(breaks.ends_with('\n'))
        };
        Some(start..end - size)
    }

    /// The opposite of `line_column`. A column after the end means the end.
    fn offset_of(&self, line: usize, column: usize) -> Option<usize> {
        let span = self.line_span(line)?;
        let column = column.saturating_sub(1);
        let near = self.text.floor_char_boundary(span.start + 2 * LONG);
        let near = self.text.slice(span.start..near.min(span.end));
        if let Some(i) = near_column(&near, column) {
            return Some(span.start + i);
        }
        let units = self.text.utf16(span.start).saturating_add(column);
        let at = self.text.bytes_for_utf16(units..units).start;
        Some(at.min(span.end))
    }

    pub(super) fn line_start(&self, line: usize) -> Option<usize> {
        self.text.line_start(line.checked_sub(1)?)
    }

    pub(super) fn whole_line(&self, hit: usize) -> Range<usize> {
        self.text.whole_line(hit)
    }

    pub(super) fn clipboard_line(&self) -> (String, Range<usize>) {
        let mut line = self.whole_line(self.head);
        let mut text = self.text.slice(line.clone()).into_owned();
        if !text.ends_with('\n') && line.start > 0 {
            // The final line shares its separator with the preceding line.
            let prefix = self.text.slice(self.text.previous(line.start)..line.start);
            line.start -= if prefix.ends_with("\r\n") { 2 } else { 1 };
            if text.is_empty() {
                text.push_str(&prefix);
            }
        }
        (text, line)
    }

    pub(super) fn selected_rows(&self) -> std::ops::RangeInclusive<usize> {
        self.rows(self.selection())
    }

    pub(super) fn rows(&self, range: Range<usize>) -> std::ops::RangeInclusive<usize> {
        let start = self.text.line(range.start);
        let last = if range.is_empty() {
            start
        } else {
            self.text.line(self.text.floor_char_boundary(range.end - 1))
        };
        start..=last
    }

    fn line_reference(&self, hit: usize) -> (usize, usize) {
        let rows = self.selected_rows();
        let (start, last) = rows.into_inner();
        if last == start {
            let line = self.text.line(hit) + 1;
            (line, line)
        } else {
            (start + 1, last + 1)
        }
    }

    pub(super) fn find_text(&self, query: &str, previous: bool) -> Option<Range<usize>> {
        if query.is_empty() {
            return None;
        }
        let range = self.selection();
        let find = |span: Range<usize>| {
            let mut cursor = if previous { span.end } else { span.start };
            // Overlap by the length of the query so a match can cross a block.
            while if previous {
                cursor > span.start
            } else {
                cursor < span.end
            } {
                let left = if previous {
                    self.text.floor_char_boundary(
                        cursor.saturating_sub(65536 + query.len()).max(span.start),
                    )
                } else {
                    cursor
                };
                let right = if previous {
                    cursor
                } else {
                    self.text
                        .floor_char_boundary((cursor + 65536 + query.len()).min(span.end))
                };
                let part = self.text.slice(left..right);
                if let Some(i) = if previous {
                    part.rfind(query)
                } else {
                    part.find(query)
                } {
                    return Some(left + i);
                }
                if left == span.start && previous || right == span.end && !previous {
                    break;
                }
                cursor = self.text.floor_char_boundary(if previous {
                    left + query.len() + 3
                } else {
                    right - query.len()
                });
            }
            None
        };
        let start = find(if previous {
            0..range.start
        } else {
            range.end..self.text.len()
        })
        .or_else(|| find(0..self.text.len()))?;
        Some(start..start + query.len())
    }
}

impl Draft {
    pub(crate) fn line_column(&self) -> (usize, usize) {
        let cache = &self.code.as_ref().unwrap().caret;
        let head = self.buffer.head;
        if let Some((at, line, column)) = cache.get()
            && at == head
        {
            return (line, column);
        }
        let (line, column) = self.buffer.line_column();
        cache.set(Some((head, line, column)));
        (line, column)
    }

    pub(crate) fn line_column_at(&self, at: usize) -> (usize, usize) {
        self.buffer.line_column_at(at)
    }

    /// The bytes of a line without its break.
    pub(crate) fn line_span(&self, line: usize) -> Option<Range<usize>> {
        self.buffer.line_span(line)
    }

    /// The byte at a line and column as the status bar counts them.
    pub(crate) fn offset_of(&self, line: usize, column: usize) -> Option<usize> {
        self.buffer.offset_of(line, column)
    }

    pub(crate) fn caret_line_reference(&self) -> (usize, usize) {
        self.buffer.line_reference(self.buffer.head)
    }

    pub(crate) fn line_reference_at(
        &self,
        point: gpui::Point<gpui::Pixels>,
    ) -> Option<(usize, usize)> {
        Some(self.buffer.line_reference(self.letter(point)?))
    }

    pub(crate) fn find_selection(&self) -> Option<String> {
        let span = self.buffer.selection();
        if span.is_empty() || self.buffer.text.line(span.start) != self.buffer.text.line(span.end) {
            return None;
        }
        let selected = self.buffer.text.slice(span).into_owned();
        (!selected.contains('\r')).then_some(selected)
    }

    pub(crate) fn line_count(&self) -> usize {
        self.buffer.text.line(self.buffer.text.len()) + 1
    }

    pub(crate) fn file(&self) -> &crop::Rope {
        self.buffer.text.file()
    }

    /// Clamp stale locations to the line.
    pub(crate) fn jump_to_location(&mut self, line: usize, column: Column, cx: &mut Context<Self>) {
        // The file can be shorter than when the location was recorded.
        let line = line.min(self.line_count());
        let Some(start) = self.buffer.line_start(line) else {
            return;
        };
        let text = &self.buffer.text;
        let end = text.line_start(line).map_or(text.len(), |next| next - 1);
        let at = match column {
            Column::Bytes(column) => {
                text.floor_char_boundary(start.saturating_add(column).min(end))
            }
            Column::Characters(column) => self
                .buffer
                .offset_of(line, column.saturating_add(1))
                .unwrap_or(end),
        };
        self.buffer.history.typing = None;
        self.wanted = None;
        self.buffer.extra.clear();
        self.buffer.head = self.caret_boundary(at);
        self.buffer.anchor = self.buffer.head;
        self.reveal = true;
        cx.notify();
    }

    pub(crate) fn go_to_line(&mut self, line: usize, w: &Window, cx: &mut Context<Self>) -> bool {
        let Some(start) = self.buffer.line_start(line) else {
            return false;
        };
        self.move_to(start, false, w, cx);
        true
    }

    pub(crate) fn file_selection(&self) -> Range<usize> {
        self.buffer.selection()
    }

    pub(crate) fn apply_search(
        &mut self,
        selection: Range<usize>,
        change: Option<(crop::Rope, Range<usize>, usize)>,
        extra: Vec<Range<usize>>,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((tree, span, touched)) = change {
            self.buffer
                .commit_file(tree, span, (selection.start, selection.end), touched);
            self.changed(cx);
            w.notify_text_selection_changed(&self.focus);
        } else {
            self.buffer.anchor = selection.start;
            self.move_to(selection.end, true, w, cx);
            self.buffer.extra = extra;
        }
    }

    /// Insert text at a byte or at the cursor. Selected text stays.
    pub(crate) fn insert_code(
        &mut self,
        at: Option<usize>,
        text: &str,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        let at = at.unwrap_or(self.buffer.head);
        self.buffer.paste_code(Some(at..at), text);
        self.changed(cx);
        w.notify_text_selection_changed(&self.focus);
    }

    /// Check or clear the box at a byte, `[ ]` or `[x]`. The cursor stays.
    pub(crate) fn check_task(&mut self, at: usize, cx: &mut Context<Self>) -> bool {
        let done = self.buffer.check_task(at);
        if done {
            let reveal = self.reveal;
            self.changed(cx);
            self.reveal = reveal;
        }
        done
    }

    pub(crate) fn find_text(
        &mut self,
        query: &str,
        previous: bool,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(range) = self.buffer.find_text(query, previous) else {
            return false;
        };
        self.buffer.anchor = range.start;
        self.move_to(range.end, true, w, cx);
        true
    }
}

impl Buffer {
    fn check_task(&mut self, at: usize) -> bool {
        let mut tree = self.text.file().clone();
        let inside = at + 1;
        if self.mark.is_some() || at + 3 > tree.byte_len() {
            return false;
        }
        let state = match [tree.byte(at), tree.byte(inside), tree.byte(at + 2)] {
            [b'[', b'x' | b'X', b']'] => " ",
            [b'[', b' ' | b'\t', b']'] => "x",
            _ => return false,
        };
        tree.replace(inside..inside + 1, state);
        self.commit_file(tree, inside..inside + 1, (self.anchor, self.head), 1);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{super::Text, *};

    #[test]
    fn a_task_changes_alone_and_undoes_alone() {
        let source = "- [ ] 一🙂\r\n- [X] two";
        let mut file = Buffer {
            text: Text::File(source.into()),
            anchor: 3,
            head: 3,
            ..Buffer::default()
        };
        let second = source.find("[X").unwrap();
        for at in [0, 3, second + 1, source.len() - 2, source.len()] {
            assert!(!file.check_task(at));
        }
        assert!(file.check_task(2) && file.check_task(second));
        assert_eq!(file.text.file().to_string(), "- [x] 一🙂\r\n- [ ] two");
        assert_eq!((file.anchor, file.head), (3, 3));
        assert!(file.undo());
        assert_eq!(file.text.file().to_string(), "- [x] 一🙂\r\n- [X] two");
        assert!(file.undo() && !file.undo());
        assert_eq!(file.text.file().to_string(), source);
    }

    #[test]
    fn line_references_exclude_an_unselected_next_line() {
        let mut file = Buffer::default();
        file.replace(None, "首行\r\n\r\n三🙂\nlast");
        let third = file.line_start(3).unwrap();
        let last = file.line_start(4).unwrap();
        assert_eq!(&file.text.input()[file.whole_line(third)], "三🙂\n");
        assert_eq!(&file.text.input()[file.whole_line(last)], "last");
        file.set_selection(file.whole_line(third));
        assert_eq!(file.line_reference(0), (1, 1));
        file.set_selection(file.line_start(2).unwrap()..last);
        assert_eq!(file.line_reference(0), (2, 3));
        file.set_selection(0..file.text.len());
        assert_eq!(file.line_reference(third), (1, 4));
    }

    #[test]
    fn jump_to_a_crlf_line_and_edit_the_empty_last_line() {
        let mut file = Buffer::default();
        file.replace(None, "你好\r\ne\u{301}🙂\r\n");
        assert_eq!(file.line_start(0), None);
        assert_eq!(file.line_start(4), None);
        let start = file.line_start(2).unwrap();
        file.set_selection(start..start);
        assert_eq!(file.line_column(), (2, 1));
        file.replace(None, "中");
        assert_eq!(file.text.input(), "你好\r\n中e\u{301}🙂\r\n");
        let end = file.line_start(3).unwrap();
        file.set_selection(end - 2..end - 2);
        assert_eq!(file.line_column(), (2, 4));
        file.set_selection(end..end);
        file.replace(None, "末");
        assert_eq!(file.text.input(), "你好\r\n中e\u{301}🙂\r\n末");
    }

    #[test]
    fn a_line_and_column_lead_back_to_the_same_place() {
        let mut file = Buffer::default();
        file.replace(None, "你好\r\n\r\ne\u{301}🙂x\nlast");
        for (line, column) in [(1, 1), (1, 3), (2, 1), (3, 1), (3, 2), (3, 4), (4, 5)] {
            let at = file.offset_of(line, column).unwrap();
            assert_eq!(file.line_column_at(at), (line, column));
        }
        assert_eq!(file.offset_of(1, 9), file.offset_of(1, 3));
        assert_eq!(file.offset_of(5, 1), None);
        assert_eq!(file.line_span(1), Some(0.."你好".len()));
        assert_eq!(file.line_span(2).unwrap().len(), 0);
        assert_eq!(file.line_span(4).unwrap().len(), 4);
    }

    #[test]
    fn very_long_lines_use_indexed_columns_and_bounded_words() {
        let line = "e\u{301}".repeat(2 * 1024 * 1024);
        let mut b = Buffer {
            text: super::super::Text::File(crop::Rope::from(line.as_str())),
            ..Default::default()
        };
        b.head = "e\u{301}".len() * 4;
        assert_eq!(b.line_column(), (1, 5));
        b.head = line.len();
        assert_eq!(b.line_column(), (1, line.chars().count() + 1));
        // A column after a short line is its end, also with wide characters.
        b.text = super::super::Text::File(crop::Rope::from("🙂🙂🙂e\u{301}\nnext"));
        for column in [5, 6, 7, 99] {
            assert_eq!(b.offset_of(1, column), Some(15));
        }
        assert_eq!(b.offset_of(1, 4), Some(12));
        // Go To returns to the column that the status bar shows.
        let line = "a".repeat(LONG - 5) + "e\u{301}🙂🙂XY\nnext";
        b.text = super::super::Text::File(crop::Rope::from(line.as_str()));
        for (at, _) in line.grapheme_indices(true).skip(LONG - 9) {
            b.head = at;
            let (row, column) = b.line_column();
            assert_eq!(b.offset_of(row, column), Some(at));
        }
        assert_eq!(b.offset_of(1, usize::MAX), line.find('\n'));
        let line = "e\u{301}".repeat(2 * 1024 * 1024);
        b.text = super::super::Text::File(crop::Rope::from(line.as_str()));
        let middle = line.len() / 6 * 3;
        let word = b.text.word(middle);
        assert!(word.contains(&middle) && word.len() <= 2 * super::super::storage::LONG);
    }

    #[test]
    fn find_across_utf8_block_boundaries_in_both_directions() {
        let pattern = "开始🙂end";
        let start = 65539;
        let text = "a".repeat(start) + pattern + &"x".repeat(start);
        let mut b = Buffer {
            text: super::super::Text::File(crop::Rope::from(text.as_str())),
            ..Default::default()
        };
        let expected = Some(start..start + pattern.len());
        assert_eq!(b.find_text(pattern, false), expected);
        b.set_selection(text.len()..text.len());
        assert_eq!(b.find_text(pattern, true), expected);
        assert!(b.find_text("末尾", true).is_none());
    }

    #[test]
    fn find_wraps_in_both_directions_and_replaces_the_selected_occurrence() {
        let mut file = Buffer::default();
        file.replace(None, "你🙂\n你🙂");
        file.set_selection(file.find_text("你", false).unwrap());
        assert_eq!(file.line_column(), (1, 2));
        file.set_selection(file.find_text("你", true).unwrap());
        assert_eq!(file.line_column(), (2, 2));
        assert_eq!(file.find_text("不存在", true), None);
        file.replace(None, "好");
        assert_eq!(file.text.input(), "你🙂\n好🙂");
        assert!(file.undo());
        assert_eq!(&file.text.input()[file.selection()], "你");
    }
}
