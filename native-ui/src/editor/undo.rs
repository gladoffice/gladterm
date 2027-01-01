//! Keep only the text touched by an edit.
use super::{Buffer, Draft};
use std::{
    collections::VecDeque,
    ops::Range,
    time::{Duration, Instant},
};

const MAX_EDITS: usize = 128;
const MAX_BYTES: usize = 1024 * 1024;

/// The bytes before and after an edit. They are the same if it is undone.
#[derive(Clone, Copy)]
struct Same {
    before: usize,
    after: usize,
}

impl Same {
    fn around(range: &Range<usize>, len: usize) -> Self {
        Self {
            before: range.start,
            after: len - range.end,
        }
    }

    fn both(self, other: Self) -> Self {
        Self {
            before: self.before.min(other.before),
            after: self.after.min(other.after),
        }
    }

    /// Where a range is now. None if the edit touched it.
    fn moved(self, range: Range<usize>, old: usize, new: usize) -> Option<Range<usize>> {
        if range.end <= self.before {
            return Some(range);
        }
        let tail = old - range.start;
        (tail <= self.after).then(|| new - tail..new - tail + range.len())
    }
}

#[derive(Clone)]
enum Change {
    Input {
        start: usize,
        removed: String,
        inserted: String,
    },
    // Rope clones share all untouched nodes, even for whole-file undo.
    File {
        tree: crop::Rope,
        revision: u64,
        touched: usize,
        same: Same,
    },
}

#[derive(Clone)]
struct Edit {
    change: Change,
    before: (usize, usize),
    after: (usize, usize),
}

impl Edit {
    fn bytes(&self) -> usize {
        match &self.change {
            Change::Input {
                removed, inserted, ..
            } => removed.len() + inserted.len(),
            Change::File { touched, .. } => *touched,
        }
    }
}

#[derive(Default, Clone)]
pub(super) struct History {
    past: VecDeque<Edit>,
    future: Vec<Edit>,
    bytes: usize,
    pub(super) typing: Option<Instant>,
    revision: u64,
    next: u64,
    /// The last edit and the revision before it.
    last: Option<(u64, Same)>,
}

impl History {
    fn file_change(&mut self, tree: crop::Rope, touched: usize, same: Same) -> Change {
        let revision = self.revision;
        self.last = Some((revision, same));
        self.next += 1;
        self.revision = self.next;
        Change::File {
            tree,
            revision,
            touched,
            same,
        }
    }

    fn record(&mut self, edit: Edit, typing: bool, append: bool) {
        let last = self.typing.take();
        let size = edit.bytes();
        if size > MAX_BYTES && matches!(edit.change, Change::Input { .. }) {
            *self = Self::default();
            return;
        }
        for item in self.future.drain(..) {
            self.bytes -= item.bytes();
        }
        self.bytes += size;
        let mut merged = false;
        if typing
            && append
            && last.is_some_and(|t| t.elapsed() < Duration::from_secs(1))
            && let Some(previous) = self.past.back_mut()
            && previous.after.1 == edit.before.1
            && previous.bytes() + size <= MAX_BYTES
        {
            match (&mut previous.change, &edit.change) {
                (Change::Input { inserted, .. }, Change::Input { inserted: new, .. }) => {
                    inserted.push_str(new)
                }
                (Change::File { touched, same, .. }, Change::File { same: new, .. }) => {
                    *touched += size;
                    *same = same.both(*new);
                }
                _ => unreachable!(),
            }
            previous.after = edit.after;
            merged = true;
        }
        if !merged {
            self.past.push_back(edit);
        }
        self.typing = typing.then(Instant::now);
        while self.past.len() > MAX_EDITS || (self.bytes > MAX_BYTES && self.past.len() > 1) {
            self.bytes -= self.past.pop_front().unwrap().bytes();
        }
    }
}

impl Draft {
    pub(crate) fn can_undo_replacement(&self, text: &str) -> bool {
        self.text().len() + text.len() <= MAX_BYTES
    }

    /// Only committed file edits cross into another view. Input methods may
    /// have a private preedit at either end, and each view owns its selection.
    pub(crate) fn follow_file(&mut self, other: &gpui::Entity<Self>, cx: &mut gpui::Context<Self>) {
        let reveal = self.reveal;
        self.buffer.follow_file(&other.read(cx).buffer);
        self.changed(cx);
        self.reveal = reveal;
    }

    /// Only for reading, and not in an Editor.
    pub(crate) fn fixed(mut self) -> Self {
        self.fixed = Some(Box::new(self.buffer.copy()));
        self.alone = true;
        self
    }

    /// The user can edit it from now on.
    pub(crate) fn release(&mut self) {
        self.fixed = None;
    }

    /// Show another version of a file that is only for reading. The selection,
    /// folds and rows stay where the text is the same.
    pub(crate) fn show_version(&mut self, text: crop::Rope, cx: &mut gpui::Context<Self>) {
        let reveal = self.reveal;
        self.fixed = None;
        self.buffer.follow_file(&Buffer {
            text: super::Text::File(text),
            ..Buffer::default()
        });
        self.changed(cx);
        self.reveal = reveal;
        self.fixed = Some(Box::new(self.buffer.copy()));
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.buffer.history.past.is_empty()
    }
    pub(crate) fn can_redo(&self) -> bool {
        !self.buffer.history.future.is_empty()
    }
    pub(crate) fn revision(&self) -> u64 {
        self.buffer.history.revision
    }
    pub(crate) fn finish_typing(&mut self) {
        // A save is a boundary between typing groups, even if it is still running.
        self.buffer.history.typing = None;
    }
}

impl Buffer {
    pub(super) fn follow_file(&mut self, other: &Self) {
        let mut tree = other.text.file().clone();
        if let Some(mark) = &other.mark {
            tree.replace(mark.range.clone(), &mark.replaced);
        }
        let preedit = self.mark.as_ref().map(|mark| {
            let Range { start, end } = mark.range;
            let place = |at: usize| at.clamp(start, end) - start;
            (
                self.text.slice(start..end).into_owned(),
                start..start + mark.replaced.len(),
                (place(self.anchor), place(self.head)),
            )
        });
        let composing = preedit.is_some();
        self.cancel_composition();
        // A comparison cannot tell which of two equal words went away.
        let last = other.history.last;
        let same = last.filter(|(revision, _)| *revision == self.history.revision);
        let preedit = preedit.and_then(|(text, old, place)| {
            let new = same?
                .1
                .moved(old.clone(), self.text.len(), tree.byte_len())?;
            Some((text, old, new, place))
        });
        self.extra.clear();
        self.swap_file(tree);
        self.history.clone_from(&other.history);
        self.history.typing = None;
        let valid = |at| {
            let mut at = self.text.floor_char_boundary(at);
            if !self.text.file().is_grapheme_boundary(at) {
                at -= self
                    .text
                    .file()
                    .byte_slice(..at)
                    .graphemes()
                    .next_back()
                    .map_or(0, |g| g.len());
            }
            at
        };
        let shift = match &preedit {
            Some((_, old, new, _)) => new.start.wrapping_sub(old.start),
            None => 0,
        };
        self.anchor = valid(self.anchor.wrapping_add(shift));
        self.head = valid(self.head.wrapping_add(shift));
        if let Some((text, old, new, (anchor, head))) = preedit {
            let new = if old.is_empty() {
                let at = valid(new.start);
                at..at
            } else {
                new
            };
            let start = new.start;
            self.preedit(Some(new), &text, None);
            (self.anchor, self.head) = (start + anchor, start + head);
        } else if composing {
            // Something replaced the selected text, so the next input must not.
            self.anchor = self.head;
        }
    }

    // All the markers in a selection belong to one undo step.
    pub(super) fn commit_file(
        &mut self,
        tree: crop::Rope,
        range: Range<usize>,
        after: (usize, usize),
        touched: usize,
    ) {
        self.commit_batch(tree, range, after, touched, false);
    }

    /// All edits are in the range of the old text.
    pub(super) fn commit_batch(
        &mut self,
        tree: crop::Rope,
        range: Range<usize>,
        after: (usize, usize),
        touched: usize,
        typing: bool,
    ) {
        self.extra.clear();
        let before = (self.anchor, self.head);
        let old = self.text.file().clone();
        let same = Same::around(&range, old.byte_len());
        let change = self.history.file_change(old, touched, same);
        self.history.record(
            Edit {
                change,
                before,
                after,
            },
            typing,
            before.0 == before.1,
        );
        self.swap_file(tree);
        (self.anchor, self.head) = after;
    }

    pub(super) fn change(&mut self, range: Range<usize>, text: &str, caret: usize, typing: bool) {
        self.extra.clear();
        let mark = self.mark.take();
        let before = mark.as_ref().map_or((self.anchor, self.head), |m| m.before);
        let change = match &self.text {
            super::Text::Input(s) => {
                let removed = mark.map_or_else(|| s[range.clone()].to_owned(), |m| m.replaced);
                if removed == text {
                    self.text.replace_range(range, text);
                    self.set_selection(caret..caret);
                    return;
                }
                Change::Input {
                    start: range.start,
                    removed,
                    inserted: text.into(),
                }
            }
            super::Text::File(r) => {
                let mut tree = r.clone();
                let same = Same::around(&range, r.byte_len());
                if let Some(mark) = mark {
                    tree.replace(mark.range, &mark.replaced);
                } else if range.len() == text.len() && r.byte_slice(range.clone()) == text {
                    self.set_selection(caret..caret);
                    return;
                }
                self.history
                    .file_change(tree, range.len() + text.len(), same)
            }
        };
        self.history.record(
            Edit {
                change,
                before,
                after: (caret, caret),
            },
            typing,
            range.is_empty() && range.start == before.1,
        );
        self.replace_range(range, text);
        self.set_selection(caret..caret);
    }

    fn restore(&mut self, edit: &mut Edit, undo: bool) {
        self.extra.clear();
        match &mut edit.change {
            Change::File {
                tree,
                revision,
                same,
                ..
            } => {
                *tree = self.swap_file(tree.clone());
                self.history.last = Some((self.history.revision, *same));
                std::mem::swap(&mut self.history.revision, revision);
            }
            Change::Input {
                start,
                removed,
                inserted,
            } => {
                let (from, to) = if undo {
                    (inserted, removed)
                } else {
                    (removed, inserted)
                };
                self.text.replace_range(*start..*start + from.len(), to);
            }
        }
        (self.anchor, self.head) = if undo { edit.before } else { edit.after };
    }

    pub(super) fn undo(&mut self) -> bool {
        self.history.typing = None;
        let Some(mut edit) = self.history.past.pop_back() else {
            return false;
        };
        self.restore(&mut edit, true);
        self.history.future.push(edit);
        true
    }

    pub(super) fn redo(&mut self) -> bool {
        self.history.typing = None;
        let Some(mut edit) = self.history.future.pop() else {
            return false;
        };
        self.restore(&mut edit, false);
        self.history.past.push_back(edit);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_editors_share_commits_and_undo_but_keep_their_own_caret_and_preedit() {
        let file = || Buffer {
            text: super::super::Text::File(crop::Rope::from("first\nsecond")),
            ..Default::default()
        };
        let mut left = file();
        let mut right = file();
        right.set_selection(1..3);
        left.set_selection(6..12);
        left.preedit(None, "wen", None);
        right.follow_file(&left);
        assert_eq!(right.text.file(), "first\nsecond");
        assert_eq!(right.selection(), 1..3);
        left.input(None, "文");
        right.follow_file(&left);
        assert_eq!(right.text.file(), "first\n文");
        assert_eq!(right.selection(), 1..3);
        assert!(right.undo());
        left.follow_file(&right);
        assert_eq!(left.text.file(), "first\nsecond");
        assert_eq!(left.head, "first\n文".len());
        assert!(left.redo());
        assert_eq!(left.text.file(), "first\n文");
    }

    #[test]
    fn an_edit_in_another_view_keeps_what_a_composition_replaces() {
        let file = |text: &str| Buffer {
            text: super::super::Text::File(crop::Rope::from(text)),
            ..Default::default()
        };
        for (edit, committed, canceled) in [
            ((13..13, " four"), "one 二 three four", 4..7),
            ((0..0, "zero "), "zero one 二 three", 9..12),
            ((4..4, "two "), "one two 二 three", 8..11),
        ] {
            let mut left = file("one two three");
            left.set_selection(4..7);
            left.preedit(None, "er", Some(1..1));
            let mut right = file("one two three");
            right.replace(Some(edit.0), edit.1);
            left.follow_file(&right);
            let word = left.mark.as_ref().unwrap().range.clone();
            assert_eq!(left.selection(), word.start + 1..word.start + 1);
            // Undo in the other view is an edit too.
            right.undo();
            left.follow_file(&right);
            right.redo();
            left.follow_file(&right);
            left.input(None, "二");
            assert_eq!(left.text.file(), committed);
            assert!(left.undo());
            assert_eq!(left.text.file(), right.text.file());
            assert_eq!(left.selection(), canceled);
        }
        // These start with the same bytes.
        let mut left = file("中");
        left.set_selection(0..3);
        left.preedit(None, "guo", None);
        let mut right = file("中");
        right.replace(Some(0..0), "丰");
        left.follow_file(&right);
        left.input(None, "国");
        assert_eq!(left.text.file(), "丰国");
    }

    #[test]
    fn an_edit_of_the_replaced_text_in_another_view_ends_the_composition() {
        let file = |text: &str| Buffer {
            text: super::super::Text::File(crop::Rope::from(text)),
            ..Default::default()
        };
        // Equal text stands there afterwards, but it is not the selected one.
        for (edit, steps) in [((0..4, ""), 1), ((0..3, "bar"), 1), ((7..7, "!"), 2)] {
            let mut left = file("foo foo");
            left.set_selection(0..3);
            left.preedit(None, "er", None);
            let mut right = file("foo foo");
            for _ in 0..steps {
                right.replace(Some(edit.0.clone()), edit.1);
            }
            left.follow_file(&right);
            assert!(left.mark.is_none() && left.selection().is_empty());
            assert_eq!(left.text.file(), right.text.file());
        }
    }

    #[test]
    fn cancelled_preedit_keeps_redo_and_commit_restores_backwards_selection() {
        let mut b = Buffer::default();
        b.replace(None, "台🙂abc!");
        b.anchor = "台🙂abc".len();
        b.head = "台🙂".len();
        let selection = (b.anchor, b.head);
        b.preedit(None, "ni", None);
        b.preedit(None, "nihao", None);
        b.input(None, "你好");
        assert_eq!(b.text.input(), "台🙂你好!");
        assert!(b.undo());
        assert_eq!(b.text.input(), "台🙂abc!");
        assert_eq!((b.anchor, b.head), selection);
        b.preedit(None, "x", None);
        b.input(None, "");
        assert_eq!((b.anchor, b.head), selection);
        assert!(b.redo());
        assert_eq!(b.text.input(), "台🙂你好!");
        assert_eq!(b.head, "台🙂你好".len());
    }

    #[test]
    fn typing_replaces_the_selection_in_one_step_and_branches_after_undo() {
        let mut b = Buffer::default();
        b.replace(None, "old");
        b.set_selection(0..3);
        for c in ["n", "e", "w"] {
            b.input(None, c);
        }
        b.replace(None, "!");
        assert!(b.undo());
        assert_eq!(b.text.input(), "new");
        assert!(b.undo());
        assert_eq!(b.text.input(), "old");
        assert_eq!(b.selection(), 0..3);
        b.input(None, "字");
        assert!(!b.redo());
        assert_eq!(b.text.input(), "字");
    }

    #[test]
    fn limits_evict_old_edits_and_reclaim_discarded_redo_text() {
        let mut b = Buffer::default();
        for _ in 0..=MAX_EDITS {
            b.replace(None, "a");
        }
        while b.undo() {}
        assert_eq!(b.text.input(), "a");
        let page = "x".repeat(MAX_BYTES / 2);
        b.replace(None, &page);
        b.replace(None, &page);
        assert!(b.undo());
        b.replace(None, &page);
        b.replace(None, "b");
        while b.undo() {}
        assert_eq!(b.text.len(), page.len() + 1);
        b.replace(None, &"z".repeat(MAX_BYTES + 1));
        assert!(!b.undo());
        assert!(!b.redo());
        b.replace(None, "c");
        assert!(b.undo());
        assert!(b.text.input().ends_with('z'));
    }
}
