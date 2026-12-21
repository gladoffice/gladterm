//! Keep only the text touched by an edit. A search query gets its own Buffer.
use super::{Buffer, Draft};
use std::{
    collections::VecDeque,
    ops::Range,
    time::{Duration, Instant},
};

const MAX_EDITS: usize = 128;
const MAX_BYTES: usize = 1024 * 1024;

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
}

impl History {
    fn file_change(&mut self, tree: crop::Rope, touched: usize) -> Change {
        let revision = self.revision;
        self.next += 1;
        self.revision = self.next;
        Change::File {
            tree,
            revision,
            touched,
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
                (Change::File { touched, .. }, Change::File { .. }) => *touched += size,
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
    /// Only committed file edits cross into another view. Input methods may
    /// have a private preedit at either end, and each view owns its selection.
    pub(crate) fn follow_file(&mut self, other: &gpui::Entity<Self>, cx: &mut gpui::Context<Self>) {
        let reveal = self.reveal;
        self.buffer.follow_file(&other.read(cx).buffer);
        self.changed(cx);
        self.reveal = reveal;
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
    fn follow_file(&mut self, other: &Self) {
        let mut tree = other.text.file().clone();
        if let Some(mark) = &other.mark {
            tree.replace(mark.range.clone(), &mark.replaced);
        }
        let preedit = self.mark.as_ref().map(|mark| {
            (
                self.text.slice(mark.range.clone()).into_owned(),
                mark.range.start,
            )
        });
        self.cancel_composition();
        self.extra.clear();
        self.folds.clear();
        self.text = super::Text::File(tree);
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
        self.anchor = valid(self.anchor);
        self.head = valid(self.head);
        if let Some((text, start)) = preedit {
            let at = valid(start);
            self.preedit(Some(at..at), &text, None);
        }
    }

    // All the markers in a selection belong to one undo step.
    pub(super) fn commit_file(&mut self, tree: crop::Rope, after: (usize, usize), touched: usize) {
        self.commit_batch(tree, after, touched, false);
    }

    pub(super) fn commit_batch(
        &mut self,
        tree: crop::Rope,
        after: (usize, usize),
        touched: usize,
        typing: bool,
    ) {
        self.extra.clear();
        let before = (self.anchor, self.head);
        let change = self.history.file_change(self.text.file().clone(), touched);
        self.history.record(
            Edit {
                change,
                before,
                after,
            },
            typing,
            before.0 == before.1,
        );
        self.folds.clear();
        self.text = super::Text::File(tree);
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
                if let Some(mark) = mark {
                    tree.replace(mark.range, &mark.replaced);
                } else if range.len() == text.len() && r.byte_slice(range.clone()) == text {
                    self.set_selection(caret..caret);
                    return;
                }
                self.history.file_change(tree, range.len() + text.len())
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
            Change::File { tree, revision, .. } => {
                let super::Text::File(current) = &mut self.text else {
                    unreachable!()
                };
                self.folds.clear();
                std::mem::swap(current, tree);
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
