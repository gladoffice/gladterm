//! Hide whole logical lines, never bytes in the document. Only a click scans
//! beyond the visible headers and their first indented line.
use super::{Buffer, Draft};
use crop::Rope;
use gpui::{AppContext, Context, Window};
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Fold {
    pub header: usize,
    pub hidden: Range<usize>,
}

impl Fold {
    pub(super) fn hides(&self, at: usize, eof: usize) -> bool {
        self.hidden.contains(&at) || at == eof && self.hidden.end == at
    }
}

fn indent(bytes: impl Iterator<Item = u8>) -> Option<usize> {
    let mut column = 0;
    for byte in bytes {
        match byte {
            b' ' => column += 1,
            b'\t' => column += 4 - column % 4,
            b'\n' | b'\r' => column = 0,
            _ => return Some(column),
        }
    }
    None
}

pub(super) fn candidate(text: &Rope, row: usize) -> bool {
    // Limit hover work even when the remaining file is all whitespace.
    const LOOKAHEAD: usize = 2048;
    if row + 1 >= text.line_len() {
        return false;
    }
    let Some(depth) = indent(text.line(row).bytes().take(LOOKAHEAD)) else {
        return false;
    };
    indent(text.line_slice(row + 1..).bytes().take(LOOKAHEAD)).is_some_and(|next| next > depth)
}

fn block(text: &Rope, row: usize) -> Option<Fold> {
    let depth = indent(text.line(row).bytes())?;
    let mut last = row;
    for (offset, line) in text.line_slice(row + 1..).lines().enumerate() {
        if let Some(current) = indent(line.bytes()) {
            if current <= depth {
                break;
            }
            last = row + 1 + offset;
        }
    }
    (last > row).then(|| Fold {
        header: text.byte_of_line(row),
        hidden: text.byte_of_line(row + 1)..text.byte_of_line(last + 1),
    })
}

impl Buffer {
    pub(super) fn fold_at(&self, header: usize) -> Result<usize, usize> {
        self.folds.binary_search_by_key(&header, |f| f.header)
    }

    /// Keep disjoint folds in place as the user types elsewhere. Editing a
    /// header or its body opens it. A whole-document swap resets local folds.
    pub(super) fn replace_range(&mut self, range: Range<usize>, value: &str) {
        self.folds.retain_mut(|f| {
            if range.end < f.header {
                let shift = |at: usize| at - range.len() + value.len();
                f.header = shift(f.header);
                f.hidden = shift(f.hidden.start)..shift(f.hidden.end);
                true
            } else {
                range.start >= f.hidden.end
            }
        });
        self.text.replace_range(range, value);
    }

    fn collapse(&mut self, fold: Fold) {
        let inside = |at| fold.hides(at, self.text.len());
        if inside(self.head) || inside(self.anchor) || !self.extra.is_empty() {
            self.extra.clear();
            self.set_selection(fold.header..fold.header);
        }
        let i = self.fold_at(fold.header).unwrap_err();
        self.folds.insert(i, fold);
    }

    pub(super) fn reveal_folds(&mut self) -> bool {
        let old = self.folds.len();
        self.folds.retain(|fold| {
            let i = self.extra.partition_point(|r| r.end < fold.hidden.start);
            !fold.hides(self.head, self.text.len())
                && !self
                    .extra
                    .get(i)
                    .is_some_and(|r| fold.hides(r.end, self.text.len()))
        });
        self.folds.len() != old
    }
}

impl Draft {
    pub(super) fn toggle_fold(
        &mut self,
        at: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let text = self.file();
        let row = text.line_of_byte(at);
        let header = text.byte_of_line(row);
        if let Ok(i) = self.buffer.fold_at(header) {
            self.buffer.folds.remove(i);
            self.code.as_mut().unwrap().pending_fold.take();
            self.folds_changed(cx);
        } else if candidate(text, row) {
            let text = text.clone();
            let focus = self.focus.clone();
            let window = window.window_handle();
            let scan = cx.background_spawn(async move { block(&text, row) });
            self.code.as_mut().unwrap().pending_fold = Some(cx.spawn(async move |this, cx| {
                if let Some(fold) = scan.await {
                    let _ = this.update(cx, |draft, cx| {
                        draft.buffer.collapse(fold);
                        draft.folds_changed(cx);
                    });
                    let _ = window.update(cx, |_, w, _| w.notify_text_selection_changed(&focus));
                }
            }));
        } else {
            return false;
        }
        true
    }

    // Expose the line break before deleting it at either edge of a fold.
    pub(super) fn reveal_delete(&mut self, range: &Range<usize>, cx: &mut Context<Self>) -> bool {
        let n = self.buffer.folds.len();
        self.buffer
            .folds
            .retain(|fold| range.end != fold.hidden.start && !fold.hidden.contains(&range.start));
        if self.buffer.folds.len() == n {
            return false;
        }
        self.reveal = true;
        self.folds_changed(cx);
        true
    }

    fn folds_changed(&mut self, cx: &mut Context<Self>) {
        self.buffer.history.typing = None;
        if let Some(viewport) = &mut self.viewport {
            viewport.refold(&self.buffer);
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::super::Text;
    use super::*;

    #[test]
    fn nested_folding_preserves_logical_positions_and_undo() {
        let original = "first\r\nparent:\r\n\tchild:\r\n\r\n\t\t你好🙂\r\n\tnext\r\n\r\nend";
        let text = Rope::from(original);
        let inner = block(&text, 2).unwrap();
        let outer = block(&text, 1).unwrap();
        assert_eq!(text.byte_slice(inner.hidden.clone()), "\r\n\t\t你好🙂\r\n");
        assert_eq!(outer.hidden.end, text.byte_of_line(6));
        assert!(candidate(&text, 2));
        assert!(!candidate(&text, 3));
        assert!(!candidate(&text, 4));
        let mut buf = Buffer {
            text: Text::File(text),
            ..Default::default()
        };
        buf.collapse(inner.clone());
        buf.collapse(outer);
        buf.input(None, "new\n");
        assert_eq!(buf.folds[1].header, inner.header + 4);
        buf.folds.remove(0);
        let hit = buf.find_text("你好", false).unwrap();
        buf.set_selection(hit);
        assert!(buf.reveal_folds());
        assert_eq!(buf.text.slice(buf.selection()), "你好");
        assert!(buf.undo());
        assert_eq!(buf.text.file(), original);
    }
}
