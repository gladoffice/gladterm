//! Hide whole logical lines, never bytes in the document. Folding scans the file
//! in the background. Painting reads only the visible lines.
#[path = "fold/rules.rs"]
mod rules;
use super::{Buffer, Draft, Text, code};
use crate::i18n::{msg, tr};
use crop::Rope;
use gladterm_control::Action;
use gpui::{
    AppContext, AvailableSpace, Context, IntoElement, MouseButton, Role, Task, TextLayout, Window,
    canvas, div, point, prelude::*, px, rgb, size,
};
pub(super) use rules::Fold;
use std::{ops::Range, sync::Arc, time::Duration};

/// What to fold or unfold. Lines count from 1. Without a line, the caret tells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Folding {
    Fold(Option<usize>),
    Unfold(Option<usize>),
    FoldAll,
    UnfoldAll,
    /// Fold the blocks from this level down and open the ones above.
    Level(usize),
}

impl Folding {
    pub(crate) fn from_action(action: Action) -> Option<Self> {
        Some(match action {
            Action::Fold => Self::Fold(None),
            Action::Unfold => Self::Unfold(None),
            Action::FoldAll => Self::FoldAll,
            Action::UnfoldAll => Self::UnfoldAll,
            Action::FoldLevel1 => Self::Level(1),
            Action::FoldLevel2 => Self::Level(2),
            Action::FoldLevel3 => Self::Level(3),
            _ => return None,
        })
    }
}

/// Where the blocks of a Markdown file start. A visible line cannot tell
/// whether it is inside a fence. The first look at the arrows starts the scan,
/// and a pause after an edit repeats it.
#[derive(Default)]
pub(super) struct Outline {
    headers: Option<Arc<Vec<u32>>>,
    /// The length of the file with these headers.
    length: usize,
    fresh: bool,
    task: Option<Task<()>>,
}

impl Outline {
    /// Move the arrows with the text until the next scan. The caret is at the
    /// end of the new text.
    pub(super) fn edited(&mut self, length: usize, caret: usize) {
        self.fresh = false;
        self.task = None;
        let old = std::mem::replace(&mut self.length, length);
        let Some(headers) = &mut self.headers else {
            return;
        };
        let start = caret.saturating_sub(length.saturating_sub(old));
        let end = start + old.saturating_sub(length);
        if old != length {
            Arc::make_mut(headers).retain_mut(|header| {
                let at = *header as usize;
                if at > start {
                    *header = (at + length).saturating_sub(old) as u32;
                }
                at <= start || at >= end
            });
        }
    }
}

/// The lines that can show an arrow.
pub(super) enum Candidates {
    Code(Rope),
    Markdown(Rope, Option<Arc<Vec<u32>>>),
}

impl Candidates {
    pub(super) fn contains(&self, row: usize) -> bool {
        match self {
            Self::Code(text) => rules::candidate(text, row),
            Self::Markdown(text, headers) => headers.as_ref().is_some_and(|headers| {
                row < text.line_len()
                    && headers
                        .binary_search(&(text.byte_of_line(row) as u32))
                        .is_ok()
            }),
        }
    }
}

impl Buffer {
    // Expose the line break at either edge of a fold before editing any caret.
    pub(super) fn reveal_delete(&mut self, motion: super::Motion) -> bool {
        let n = self.folds.len();
        if n == 0 {
            return false;
        }
        let ranges: Vec<_> = self
            .sorted_selections()
            .into_iter()
            .filter(Range::is_empty)
            .map(|r| self.deletion(r.start, motion))
            .collect();
        self.folds.retain(|fold| {
            let i = ranges.partition_point(|r| r.end < fold.hidden.start);
            !ranges
                .get(i)
                .is_some_and(|r| r.end == fold.hidden.start || fold.hidden.contains(&r.start))
        });
        self.folds.len() != n
    }

    pub(super) fn fold_at(&self, header: usize) -> Result<usize, usize> {
        self.folds.binary_search_by_key(&header, |f| f.header)
    }

    /// Keep disjoint folds in place as the user types elsewhere. Editing a
    /// header or its body opens it.
    pub(super) fn replace_range(&mut self, range: Range<usize>, value: &str) {
        if !self.folds.is_empty() {
            let starts = range.start == 0 || self.text.byte(range.start - 1) == b'\n';
            let line = value.bytes().last().map_or(starts, |last| last == b'\n');
            rules::shift(&mut self.folds, &range, value.len(), starts, line);
        }
        self.text.replace_range(range, value);
    }

    /// Take another version of the file and return the old one. Folds stay in
    /// the parts that did not change.
    pub(super) fn swap_file(&mut self, tree: Rope) -> Rope {
        rules::follow(&mut self.folds, self.text.file(), &tree);
        let Text::File(old) = std::mem::replace(&mut self.text, Text::File(tree)) else {
            unreachable!()
        };
        old
    }

    #[cfg(test)]
    pub(super) fn fold_all(&mut self, markdown: bool) {
        let blocks = rules::blocks(self.text.file(), markdown);
        self.collapse(blocks.into_iter().map(|b| b.fold).collect());
    }

    /// Fold more blocks. A caret inside moves to the header.
    fn collapse(&mut self, folds: Vec<Fold>) {
        let inside = |fold: &&Fold| {
            fold.hides(self.head, self.text.len()) || fold.hides(self.anchor, self.text.len())
        };
        let outer = folds.iter().find(inside).map(|fold| fold.header);
        if let Some(header) = outer.or((!self.extra.is_empty()).then_some(self.head)) {
            self.extra.clear();
            self.set_selection(header..header);
        }
        if self.folds.is_empty() {
            self.folds = folds;
            return;
        }
        for fold in folds {
            if let Err(i) = self.fold_at(fold.header) {
                self.folds.insert(i, fold);
            }
        }
    }

    /// Open the folds in which a selection starts or ends. One that spans a
    /// whole fold leaves it closed.
    pub(super) fn reveal_folds(&mut self) -> bool {
        let old = self.folds.len();
        self.folds.retain(|fold| {
            let i = self.extra.partition_point(|r| r.end < fold.hidden.start);
            let from = self.extra.partition_point(|r| r.start < fold.hidden.start);
            !fold.hides(self.head, self.text.len())
                && !fold.hidden.contains(&self.anchor)
                && !self
                    .extra
                    .get(from)
                    .is_some_and(|r| fold.hidden.contains(&r.start))
                && !self
                    .extra
                    .get(i)
                    .is_some_and(|r| fold.hides(r.end, self.text.len()))
        });
        self.folds.len() != old
    }
}

impl Draft {
    /// Whether the blocks are those of Markdown.
    fn markdown(&self) -> bool {
        self.code.as_ref().unwrap().comment_language() == "Markdown"
    }

    pub(super) fn candidates(&self) -> Candidates {
        let text = self.file().clone();
        if self.code_language().1 == "Markdown" {
            Candidates::Markdown(text, self.code.as_ref().unwrap().outline.headers.clone())
        } else {
            Candidates::Code(text)
        }
    }

    /// Find the headers of a Markdown file while its arrows can be seen.
    pub(super) fn refresh_outline(&mut self, cx: &mut Context<Self>) {
        let markdown = self.code_language().1 == "Markdown";
        let code = self.code.as_mut().unwrap();
        let outline = &mut code.outline;
        if !markdown || !code.hover || outline.fresh || outline.task.is_some() {
            return;
        }
        let text = self.buffer.text.file().clone();
        let wait = outline.headers.is_some();
        let length = text.byte_len();
        let scan = cx.background_spawn(async move {
            if wait {
                async_io::Timer::after(Duration::from_millis(100)).await;
            }
            let blocks = rules::blocks(&text, true).into_iter();
            blocks.map(|block| block.fold.header as u32).collect()
        });
        outline.task = Some(cx.spawn(async move |this, cx| {
            let headers = Arc::new(scan.await);
            let _ = this.update(cx, |draft, cx| {
                let outline = &mut draft.code.as_mut().unwrap().outline;
                outline.headers = Some(headers);
                outline.length = length;
                outline.fresh = true;
                cx.notify();
            });
        }));
    }

    /// Fold or unfold the block that starts at a line with an arrow.
    pub(super) fn toggle_fold(
        &mut self,
        at: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let row = self.file().line_of_byte(at);
        let header = self.file().byte_of_line(row);
        if self.buffer.fold_at(header).is_ok() {
            self.fold(Folding::Unfold(Some(row + 1)), window, cx);
        } else if self.candidates().contains(row) {
            self.fold(Folding::Fold(Some(row + 1)), window, cx);
        } else {
            return false;
        }
        true
    }

    /// Unfold at once. Fold after a scan, unless the text changes before.
    pub(crate) fn fold(&mut self, what: Folding, window: &Window, cx: &mut Context<Self>) {
        self.code.as_mut().unwrap().pending_fold.take();
        let text = self.file().clone();
        let markdown = self.markdown();
        let head = self.buffer.head;
        let row = |line: usize| Some(line - 1).filter(|row| *row < text.line_len());
        let scan = match what {
            Folding::Unfold(line) => {
                let row = line.map_or_else(|| Some(text.line_of_byte(head)), row);
                let header = row.map(|row| text.byte_of_line(row));
                if let Some(Ok(i)) = header.map(|header| self.buffer.fold_at(header)) {
                    self.buffer.folds.remove(i);
                    self.reveal |= line.is_none();
                    self.folds_changed(cx);
                }
                return;
            }
            Folding::UnfoldAll => {
                if !self.buffer.folds.is_empty() {
                    self.buffer.folds.clear();
                    self.folds_changed(cx);
                }
                return;
            }
            Folding::Fold(Some(line)) => {
                let Some(row) = row(line) else {
                    return;
                };
                cx.background_spawn(async move {
                    rules::block_at(&text, row, markdown).into_iter().collect()
                })
            }
            Folding::Fold(None) => {
                let folded = self.buffer.folds.clone();
                cx.background_spawn(async move {
                    let fold = rules::block_around(&text, head, markdown, &folded);
                    fold.into_iter().collect()
                })
            }
            Folding::FoldAll | Folding::Level(_) => {
                let level = if let Folding::Level(level) = what {
                    level
                } else {
                    0
                };
                cx.background_spawn(async move {
                    let blocks = rules::blocks(&text, markdown).into_iter();
                    let blocks = blocks.filter(|b| b.level >= level);
                    blocks.map(|block| block.fold).collect::<Vec<Fold>>()
                })
            }
        };
        let focus = self.focus.clone();
        let window = window.window_handle();
        let task = cx.spawn(async move |this, cx| {
            let folds = scan.await;
            let _ = this.update(cx, |draft, cx| {
                // This task ends here. Let it finish.
                if let Some(task) = draft.code.as_mut().unwrap().pending_fold.take() {
                    task.detach();
                }
                match what {
                    Folding::Fold(None) => draft.reveal = true,
                    Folding::FoldAll | Folding::Level(_) => draft.buffer.folds.clear(),
                    _ => {}
                }
                draft.buffer.collapse(folds);
                draft.folds_changed(cx);
            });
            let _ = window.update(cx, |_, w, _| w.notify_text_selection_changed(&focus));
        });
        self.code.as_mut().unwrap().pending_fold = Some(task);
    }

    /// Whether a scan for `fold` still runs.
    pub(crate) fn folding(&self) -> bool {
        self.code.as_ref().unwrap().pending_fold.is_some()
    }

    pub(crate) fn folds(&self) -> usize {
        self.buffer.folds.len()
    }

    pub(crate) fn folded(&self, line: usize) -> bool {
        self.buffer
            .line_start(line)
            .is_some_and(|at| self.buffer.fold_at(at).is_ok())
    }

    /// Take the folds of the same file before it was read again.
    pub(crate) fn keep_folds(&mut self, old: &Self) {
        let mut folds = old.buffer.folds.clone();
        rules::follow(&mut folds, old.file(), self.file());
        self.buffer.folds = folds;
    }

    pub(super) fn folds_changed(&mut self, cx: &mut Context<Self>) {
        self.buffer.history.typing = None;
        if let Some(viewport) = &mut self.viewport {
            viewport.refold(&self.buffer, false);
        }
        cx.notify();
    }

    /// The button after a folded line that ends at `end` in the file and at
    /// `len` in its layout.
    pub(super) fn fold_marker(
        &self,
        end: usize,
        len: usize,
        layout: TextLayout,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let folds = &self.buffer.folds;
        let i = folds.binary_search_by_key(&end, |f| f.hidden.start).ok()?;
        let Fold { header, hidden } = folds[i].clone();
        let text = self.file();
        let hidden = text.line_of_byte(hidden.end) - text.line_of_byte(hidden.start)
            + usize::from(text.byte(hidden.end - 1) != b'\n');
        let color = cx.global::<crate::theme::Preferences>().code().foreground.0;
        let marker = div()
            .id(("unfold", header))
            .role(Role::Button)
            .aria_label(tr("Unfold"))
            .px_1()
            .rounded(px(4.))
            .cursor_pointer()
            .text_color(rgb(color))
            .bg(gpui::rgba((color << 8) | 0x24))
            .hover(|s| s.bg(gpui::rgba((color << 8) | 0x48)))
            .child(crate::icon!("ellipsis", 14.))
            .tooltip(crate::tabs::tip(msg("Hidden lines: {}", &[&hidden])))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |draft, _, w, cx| {
                    cx.stop_propagation();
                    w.prevent_default();
                    if !draft.composing() {
                        w.focus(&draft.focus, cx);
                        draft.toggle_fold(header, w, cx);
                    }
                }),
            );
        let scroll = self.scroll.clone();
        let mut marker = marker.into_any_element();
        Some(
            canvas(
                move |_, window, cx| {
                    let end = layout.position_for_index(len)?;
                    let at = end + point(px(6.), (layout.line_height() - px(14.)) / 2.);
                    // The line numbers cover text that is scrolled to the side.
                    if at.x < layout.bounds().left() - scroll.offset().x - code::NUMBERS {
                        return None;
                    }
                    let space = size(AvailableSpace::MinContent, AvailableSpace::MinContent);
                    marker.prepaint_as_root(at, space, window, cx);
                    Some(marker)
                },
                |_, marker, window, cx| {
                    if let Some(mut marker) = marker {
                        marker.paint(window, cx);
                    }
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(text: &Rope, markdown: bool) -> Vec<Fold> {
        let blocks = rules::blocks(text, markdown).into_iter();
        blocks.map(|b| b.fold).collect()
    }

    fn buffer(text: &Rope) -> Buffer {
        Buffer {
            text: Text::File(text.clone()),
            ..Default::default()
        }
    }

    #[test]
    fn deleting_at_extra_carets_reveals_both_folds_before_editing() {
        let text = Rope::from("first:\n  a\nsecond:\n  b\nlast");
        let mut b = buffer(&text);
        b.fold_all(false);
        assert_eq!(b.folds.len(), 2);
        b.set_selection(6..6);
        b.toggle_cursor(text.byte_of_line(3) - 1);
        b.toggle_cursor(text.byte_of_line(4));
        assert!(b.reveal_delete(super::super::Motion::Right));
        assert!(b.folds.is_empty());
        assert_eq!(b.text.file(), &text);
        assert!(!b.reveal_delete(super::super::Motion::Right));
    }

    #[test]
    fn nested_folding_preserves_logical_positions_and_undo() {
        let original = "first\r\nparent:\r\n\tchild:\r\n\r\n\t\t你好🙂\r\n\tnext\r\n\r\nend";
        let text = Rope::from(original);
        let folds = all(&text, false);
        let inner = folds[1].clone();
        assert_eq!(text.byte_slice(inner.hidden.clone()), "\r\n\t\t你好🙂\r\n");
        let mut buf = buffer(&text);
        buf.collapse(vec![inner.clone()]);
        buf.collapse(folds);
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

    #[test]
    fn undo_and_another_view_keep_folds_away_from_the_edit() {
        let text = Rope::from("# a\none\n# b\ntwo\n# c\nthree\n");
        let mut left = buffer(&text);
        let mut right = buffer(&text);
        left.collapse(all(&text, true));
        right.collapse(all(&text, true));
        // Open the second heading and edit its text.
        left.folds.remove(1);
        let at = text.byte_of_line(3);
        left.replace(Some(at..at), "你好\n");
        assert_eq!(left.folds.len(), 2);
        right.follow_file(&left);
        assert_eq!(right.folds, left.folds);
        assert!(left.undo());
        assert_eq!(left.folds.len(), 2);
        assert!(
            left.folds
                .iter()
                .all(|fold| all(&text, true).contains(fold))
        );
        assert!(left.redo());
        assert_eq!(left.folds, right.folds);
        // Lines above a header leave its block folded.
        left.replace(Some(0..0), "new\n");
        assert_eq!((left.folds.len(), left.folds[0].header), (2, 4));
    }

    #[test]
    fn folding_moves_a_hidden_caret_to_the_outer_header() {
        let text = Rope::from("x\n# a\n## b\ntext\n");
        let mut buf = buffer(&text);
        buf.head = text.byte_len() - 2;
        buf.anchor = buf.head;
        buf.collapse(all(&text, true));
        assert_eq!(buf.selection(), 2..2);
        assert_eq!(buf.folds.len(), 2);
    }

    #[test]
    fn text_after_an_unfinished_last_line_opens_its_fold() {
        let text = Rope::from("# a\none\n# c\nthree");
        let longer = Rope::from("# a\none\n# c\nthree\nfour");
        let mut buf = buffer(&text);
        buf.collapse(all(&text, true));
        let mut typed = buffer(&text);
        typed.folds = buf.folds.clone();
        buf.swap_file(longer.clone());
        typed.replace_range(text.byte_len()..text.byte_len(), "\nfour");
        assert_eq!(buf.folds, all(&longer, true)[..1]);
        assert_eq!(typed.folds, buf.folds);
        // With a line break at the end, the block stays folded.
        let text = Rope::from("# c\nthree\n");
        let mut buf = buffer(&text);
        buf.collapse(all(&text, true));
        buf.swap_file(Rope::from("# c\nthree\n# d\nfour"));
        assert_eq!(buf.folds, all(&text, true));
    }

    #[test]
    fn a_selection_opens_the_folds_of_both_its_ends() {
        let text = Rope::from("# a\none\n# b\ntwo\n# c\nthree\n");
        let mut buf = buffer(&text);
        buf.collapse(all(&text, true));
        // From "ne" to the start of the last heading, over all of b.
        buf.set_selection(5..16);
        assert!(buf.reveal_folds());
        assert_eq!(buf.folds, all(&text, true)[1..]);
        assert!(!buf.reveal_folds());
        // The same for one more selection, from "wo" to the last heading.
        buf.set_selection(0..0);
        buf.extra.push(13..16);
        assert!(buf.reveal_folds());
        assert_eq!(buf.folds, all(&text, true)[2..]);
    }

    #[test]
    fn arrows_move_with_the_text_until_the_next_scan() {
        let mut outline = Outline {
            headers: Some(Arc::new(vec![0, 10, 20])),
            length: 30,
            ..Default::default()
        };
        // Typed three bytes at 5. Then deleted ten from there.
        outline.edited(33, 8);
        assert_eq!(**outline.headers.as_ref().unwrap(), [0, 13, 23]);
        outline.edited(23, 5);
        assert_eq!(**outline.headers.as_ref().unwrap(), [0, 13]);
    }
}
