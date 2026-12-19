//! Keep only the text touched by an edit. A search query gets its own Buffer.
use super::{Buffer, Draft};
use std::{
    collections::VecDeque,
    ops::Range,
    time::{Duration, Instant},
};

const MAX_EDITS: usize = 128;
const MAX_BYTES: usize = 1024 * 1024;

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

#[derive(Default)]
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
    pub(crate) fn can_undo(&self) -> bool {
        !self.buffer.history.past.is_empty()
    }
    pub(crate) fn can_redo(&self) -> bool {
        !self.buffer.history.future.is_empty()
    }
    pub(crate) fn revision(&self) -> u64 {
        self.buffer.history.revision
    }
    pub(crate) fn snapshot(&mut self) -> (crop::Rope, u64) {
        // A save is a boundary between typing groups, even if it is still running.
        self.buffer.history.typing = None;
        (self.file().clone(), self.revision())
    }
}

impl Buffer {
    // All the markers in a selection belong to one undo step.
    pub(super) fn commit_file(&mut self, tree: crop::Rope, after: (usize, usize), touched: usize) {
        let before = (self.anchor, self.head);
        let change = self.history.file_change(self.text.file().clone(), touched);
        self.history.record(
            Edit {
                change,
                before,
                after,
            },
            false,
            false,
        );
        self.text = super::Text::File(tree);
        (self.anchor, self.head) = after;
    }

    pub(super) fn change(&mut self, range: Range<usize>, text: &str, caret: usize, typing: bool) {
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
        self.text.replace_range(range, text);
        self.set_selection(caret..caret);
    }

    fn restore(&mut self, edit: &mut Edit, undo: bool) {
        match &mut edit.change {
            Change::File { tree, revision, .. } => {
                let super::Text::File(current) = &mut self.text else {
                    unreachable!()
                };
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
