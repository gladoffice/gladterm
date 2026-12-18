//! Positions in a file refer to logical lines, independent of wrapping.
use super::{Buffer, Draft};
use gpui::{Context, Window};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

impl Buffer {
    fn line_column(&self) -> (usize, usize) {
        let before = &self.text[..self.head];
        let line = before.matches('\n').count() + 1;
        let column = before.rsplit('\n').next().unwrap().graphemes(true).count() + 1;
        (line, column)
    }

    fn line_start(&self, line: usize) -> Option<usize> {
        match line {
            0 => None,
            1 => Some(0),
            _ => self
                .text
                .match_indices('\n')
                .nth(line - 2)
                .map(|(i, _)| i + 1),
        }
    }

    pub(super) fn whole_line(&self, hit: usize) -> Range<usize> {
        let start = self.text[..hit].rfind('\n').map_or(0, |i| i + 1);
        let end = self.text[hit..]
            .find('\n')
            .map_or(self.text.len(), |i| hit + i + 1);
        start..end
    }

    pub(super) fn clipboard_line(&self) -> (String, Range<usize>) {
        let mut line = self.whole_line(self.head);
        let mut text = self.text[line.clone()].to_owned();
        if !text.ends_with('\n') && line.start > 0 {
            // The final line shares its separator with the preceding line.
            let prefix = &self.text[..line.start];
            line.start -= if prefix.ends_with("\r\n") { 2 } else { 1 };
            if text.is_empty() {
                text.push_str(&prefix[line.start..]);
            }
        }
        (text, line)
    }

    fn line_reference(&self, hit: usize) -> (usize, usize) {
        let range = self.selection();
        let selection = &self.text[range.clone()];
        // Ending at column one leaves that line outside the selection.
        let breaks = selection
            .strip_suffix('\n')
            .unwrap_or(selection)
            .matches('\n')
            .count();
        let start = if breaks > 0 { range.start } else { hit };
        let first = self.text[..start].matches('\n').count() + 1;
        (first, first + breaks)
    }

    fn find_text(&self, query: &str, previous: bool) -> Option<Range<usize>> {
        if query.is_empty() {
            return None;
        }
        let range = self.selection();
        let start = if previous {
            self.text[..range.start]
                .rfind(query)
                .or_else(|| self.text.rfind(query))
        } else {
            self.text[range.end..]
                .find(query)
                .map(|i| range.end + i)
                .or_else(|| self.text.find(query))
        }?;
        Some(start..start + query.len())
    }
}

impl Draft {
    pub(crate) fn line_column(&self) -> (usize, usize) {
        self.buffer.line_column()
    }

    pub(crate) fn line_reference_at(
        &self,
        point: gpui::Point<gpui::Pixels>,
    ) -> Option<(usize, usize)> {
        Some(self.buffer.line_reference(self.hit(point)?))
    }

    pub(crate) fn selected(&self) -> &str {
        &self.buffer.text[self.buffer.selection()]
    }

    pub(crate) fn go_to_line(&mut self, line: usize, w: &Window, cx: &mut Context<Self>) -> bool {
        let Some(start) = self.buffer.line_start(line) else {
            return false;
        };
        self.move_to(start, false, w, cx);
        true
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_references_exclude_an_unselected_next_line() {
        let mut file = Buffer::default();
        file.replace(None, "首行\r\n\r\n三🙂\nlast");
        let third = file.line_start(3).unwrap();
        let last = file.line_start(4).unwrap();
        assert_eq!(&file.text[file.whole_line(third)], "三🙂\n");
        assert_eq!(&file.text[file.whole_line(last)], "last");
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
        assert_eq!(file.text, "你好\r\n中e\u{301}🙂\r\n");
        let end = file.line_start(3).unwrap();
        file.set_selection(end - 2..end - 2);
        assert_eq!(file.line_column(), (2, 4));
        file.set_selection(end..end);
        file.replace(None, "末");
        assert_eq!(file.text, "你好\r\n中e\u{301}🙂\r\n末");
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
        assert_eq!(file.text, "你🙂\n好🙂");
        assert!(file.undo());
        assert_eq!(&file.text[file.selection()], "你");
    }
}
