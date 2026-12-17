//! Keep only the text touched by an edit. A search query gets its own Buffer.
use super::{Buffer, Draft};
use std::{
    collections::VecDeque,
    ops::Range,
    time::{Duration, Instant},
};

const MAX_EDITS: usize = 128;
const MAX_BYTES: usize = 1024 * 1024;

struct Edit {
    start: usize,
    removed: String,
    inserted: String,
    before: (usize, usize),
    caret: usize,
}

impl Edit {
    fn bytes(&self) -> usize {
        self.removed.len() + self.inserted.len()
    }
}

#[derive(Default)]
pub(super) struct History {
    past: VecDeque<Edit>,
    future: Vec<Edit>,
    bytes: usize,
    pub(super) typing: Option<Instant>,
}

impl History {
    fn record(
        &mut self,
        start: usize,
        removed: &str,
        inserted: &str,
        before: (usize, usize),
        caret: usize,
        typing: bool,
    ) {
        let last = self.typing.take();
        if removed == inserted {
            return;
        }
        let bytes = removed.len() + inserted.len();
        if bytes > MAX_BYTES {
            *self = Self::default();
            return;
        }
        for edit in self.future.drain(..) {
            self.bytes -= edit.bytes();
        }
        self.bytes += bytes;
        if typing
            && removed.is_empty()
            && last.is_some_and(|t| t.elapsed() < Duration::from_secs(1))
            && let Some(edit) = self.past.back_mut()
            && edit.caret == start
            && edit.bytes() + bytes <= MAX_BYTES
        {
            edit.inserted.push_str(inserted);
            edit.caret = caret;
        } else {
            self.past.push_back(Edit {
                start,
                removed: removed.to_owned(),
                inserted: inserted.to_owned(),
                before,
                caret,
            });
        }
        self.typing = typing.then(Instant::now);
        while self.past.len() > MAX_EDITS || self.bytes > MAX_BYTES {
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
}

impl Buffer {
    pub(super) fn change(&mut self, range: Range<usize>, text: &str, caret: usize, typing: bool) {
        let mark = self.mark.take();
        // Preedit is temporary. Undo the whole commit back to the original selection.
        let (removed, before) = match &mark {
            Some(m) => (m.replaced.as_str(), m.before),
            None => (&self.text[range.clone()], (self.anchor, self.head)),
        };
        self.history
            .record(range.start, removed, text, before, caret, typing);
        self.text.replace_range(range, text);
        self.set_selection(caret..caret);
    }

    pub(super) fn undo(&mut self) -> bool {
        self.history.typing = None;
        let Some(edit) = self.history.past.pop_back() else {
            return false;
        };
        self.text
            .replace_range(edit.start..edit.start + edit.inserted.len(), &edit.removed);
        (self.anchor, self.head) = edit.before;
        self.history.future.push(edit);
        true
    }

    pub(super) fn redo(&mut self) -> bool {
        self.history.typing = None;
        let Some(edit) = self.history.future.pop() else {
            return false;
        };
        self.text
            .replace_range(edit.start..edit.start + edit.removed.len(), &edit.inserted);
        self.set_selection(edit.caret..edit.caret);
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
        assert_eq!(b.text, "台🙂你好!");
        assert!(b.undo());
        assert_eq!(b.text, "台🙂abc!");
        assert_eq!((b.anchor, b.head), selection);
        b.preedit(None, "x", None);
        b.input(None, "");
        assert_eq!((b.anchor, b.head), selection);
        assert!(b.redo());
        assert_eq!(b.text, "台🙂你好!");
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
        assert_eq!(b.text, "new");
        assert!(b.undo());
        assert_eq!(b.text, "old");
        assert_eq!(b.selection(), 0..3);
        b.input(None, "字");
        assert!(!b.redo());
        assert_eq!(b.text, "字");
    }

    #[test]
    fn limits_evict_old_edits_and_reclaim_discarded_redo_text() {
        let mut b = Buffer::default();
        for _ in 0..=MAX_EDITS {
            b.replace(None, "a");
        }
        while b.undo() {}
        assert_eq!(b.text, "a");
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
        assert!(b.text.ends_with('z'));
    }
}
