//! Extra selections are sorted, disjoint byte ranges in the committed rope.
//! IME preedit stays private to the primary selection until commit.
use super::{Buffer, Context, Draft, Range, TextLayout, Window, motion::Motion};
use gpui::{Bounds, fill, px, rgb, size};

pub(super) enum Batch<'a> {
    Insert(&'a str),
    Newline,
    /// Delete one of these for each selection.
    Delete(Vec<Range<usize>>),
}

impl Buffer {
    pub(super) fn sorted_selections(&self) -> Vec<Range<usize>> {
        let mut ranges = self.extra.clone();
        let primary = self.selection();
        ranges.insert(ranges.partition_point(|r| r.start < primary.start), primary);
        ranges
    }

    fn add_primary(&mut self, next: Range<usize>) {
        let old = self.selection();
        self.extra
            .insert(self.extra.partition_point(|r| r.start < old.start), old);
        self.set_selection(next);
    }

    pub(super) fn toggle_cursor(&mut self, at: usize) {
        let contains = |r: &Range<usize>| (r.start..=r.end).contains(&at);
        if contains(&self.selection()) {
            if let Some(next) = self.extra.pop() {
                self.set_selection(next);
            }
        } else if let Some(i) = self.extra.iter().position(contains) {
            self.extra.remove(i);
        } else {
            self.add_primary(at..at);
        }
    }

    fn select_occurrence(&mut self, all: bool) {
        let current = self.selection();
        if current.is_empty() {
            let mut word = self.text.word(self.head);
            if word.is_empty() && self.head > 0 {
                word = self.text.word(self.previous());
            }
            self.extra.clear();
            self.set_selection(word);
        } else if !all {
            let query = self.text.slice(current.clone());
            let Some(next) = self.find_text(&query, false) else {
                return;
            };
            let overlaps = |r: &Range<usize>| {
                r.start < next.end && (r.end > next.start || r.start == next.start)
            };
            if !overlaps(&current) && !self.extra.iter().any(overlaps) {
                self.add_primary(next);
            }
        }
    }

    pub(super) fn copy_multi(&self) -> String {
        self.sorted_selections()
            .into_iter()
            .filter(|range| !range.is_empty())
            .map(|range| self.text.slice(range))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Delete at every caret, or return false after opening folds there.
    pub(super) fn delete(&mut self, motion: Motion) -> bool {
        let selections = self.sorted_selections();
        let deletion = |range: &Range<usize>| {
            if !range.is_empty() {
                return range.clone();
            }
            let to = self.target(range.start, motion);
            range.start.min(to)..range.start.max(to)
        };
        let ranges: Vec<_> = selections.iter().map(deletion).collect();
        if !self.folds.is_empty() {
            let carets = selections.iter().zip(&ranges);
            let carets = carets.filter(|(selection, _)| selection.is_empty());
            let carets: Vec<_> = carets.map(|(_, range)| range.clone()).collect();
            if self.reveal(&carets) {
                return false;
            }
        }
        if let [range] = &ranges[..] {
            self.replace(Some(range.clone()), "");
        } else {
            self.batch(Batch::Delete(ranges), false);
        }
        true
    }

    pub(super) fn batch(&mut self, action: Batch<'_>, typing: bool) {
        self.cancel_composition();
        let primary = self.selection();
        let mut tree = self.text.file().clone();
        let mut next = Vec::with_capacity(self.extra.len() + 1);
        let mut head = 0;
        let mut touched = 0;
        let mut ranges: Vec<(Range<usize>, bool)> = Vec::with_capacity(self.extra.len() + 1);
        for (i, mut range) in self.sorted_selections().into_iter().enumerate() {
            let mut active = range == primary;
            if let Batch::Delete(deleted) = &action {
                range = deleted[i].clone();
            }
            // Cursors may delete the same text, or text around a selection.
            while let Some((last, was_active)) = ranges.pop_if(|(last, _)| last.end > range.start) {
                range = last.start.min(range.start)..last.end.max(range.end);
                active |= was_active;
            }
            ranges.push((range, active));
        }
        let all = ranges[0].0.start..ranges[ranges.len() - 1].0.end;
        for (range, active) in ranges {
            let newline;
            let insert = match action {
                Batch::Insert(text) => text,
                Batch::Newline => {
                    newline = self.line_break(range.start);
                    &newline
                }
                Batch::Delete(_) => "",
            };
            let start = tree.byte_len() - (self.text.len() - range.start);
            if range.len() != insert.len() || self.text.file().byte_slice(range.clone()) != insert {
                tree.replace(start..start + range.len(), insert);
                touched += range.len() + insert.len();
            }
            let at = start + insert.len();
            if active {
                head = at;
            }
            next.push(at..at);
        }
        next.dedup();
        next.retain(|r| r.start != head);
        if touched > 0 {
            self.commit_batch(tree, all, (head, head), touched, typing);
        } else {
            self.set_selection(head..head);
        }
        self.extra = next;
    }

    pub(super) fn visible_extra(&self, base: usize, end: usize) -> &[Range<usize>] {
        if self.mark.is_some() {
            return &[];
        }
        let start = self.extra.partition_point(|r| r.end < base);
        let stop = self.extra.partition_point(|r| r.start <= end);
        &self.extra[start..stop]
    }

    pub(super) fn carets(&self, base: usize, end: usize) -> Vec<usize> {
        self.visible_extra(base, end)
            .iter()
            .filter(|r| r.end <= end)
            .map(|r| r.end - base)
            .collect()
    }
}

pub(super) fn paint(carets: &[usize], layout: &TextLayout, marker: u32, window: &mut Window) {
    for &at in carets {
        if let Some(origin) = layout.position_for_index(at) {
            let caret = Bounds::new(origin, size(px(2.), layout.line_height()));
            window.paint_quad(fill(caret, rgb(marker)));
        }
    }
}

impl Draft {
    pub(crate) fn select_occurrence(&mut self, all: bool, w: &Window, cx: &mut Context<Self>) {
        self.buffer.select_occurrence(all);
        self.selection_changed(w, cx);
    }

    pub(super) fn selection_changed(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.buffer.history.typing = None;
        self.wanted = None;
        self.reveal = true;
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::super::Text;
    use super::*;

    fn file(text: &str) -> Buffer {
        Buffer {
            text: Text::File(crop::Rope::from(text)),
            ..Default::default()
        }
    }

    #[test]
    fn occurrences_wrap_and_commit_ime_once_without_losing_crlf_or_undo() {
        let mut b = file("cat cat\r\ncat");
        b.set_selection(4..4);
        for _ in 0..4 {
            b.select_occurrence(false);
        }
        assert_eq!(b.copy_multi(), "cat\ncat\ncat");
        b.preedit(None, "mao", None);
        b.input(None, "猫");
        assert_eq!(b.text.file(), "猫 猫\r\n猫");
        assert_eq!(b.carets(0, b.text.len()), vec![7, 12]);
        assert!(b.undo());
        assert_eq!(b.text.file(), "cat cat\r\ncat");
        assert!(b.redo());
        assert_eq!(b.text.file(), "猫 猫\r\n猫");
    }

    #[test]
    fn additional_cursors_toggle_and_type_as_one_undo_group() {
        let mut b = file("a\nb");
        b.toggle_cursor(2);
        b.toggle_cursor(0);
        assert!(b.extra.is_empty());
        b.toggle_cursor(0);
        b.input(None, "x");
        b.input(None, "y");
        assert_eq!(b.text.file(), "xya\nxyb");
        assert!(b.undo());
        assert_eq!(b.text.file(), "a\nb");
        assert!(b.extra.is_empty());
    }

    #[test]
    fn split_lines_keep_each_cursors_indentation_and_merge_colliding_deletions() {
        let mut b = file("  a\r\n\tb");
        b.set_selection(3..3);
        b.toggle_cursor(7);
        b.split_code_line();
        assert_eq!(b.text.file(), "  a\r\n  \r\n\tb\r\n\t");
        let mut b = file("e\u{301}猫");
        b.toggle_cursor(3);
        assert!(b.delete(Motion::Left));
        assert_eq!(b.text.file(), "猫");
        assert!(b.extra.is_empty());
        assert_eq!(b.head, 0);
    }

    #[test]
    fn deleting_a_grapheme_around_another_selection_consumes_both() {
        let family = "👨\u{200d}👩\u{200d}👧";
        let mut b = file(&format!("{family}!"));
        b.set_selection(7..11);
        assert_eq!(&*b.text.slice(b.selection()), "👩");
        b.toggle_cursor(0);
        assert!(b.delete(Motion::Right));
        assert_eq!(b.text.file(), "!");
        assert!(b.extra.is_empty());
        assert!(b.undo());
        assert_eq!(b.text.file().to_string(), format!("{family}!"));
    }
}
