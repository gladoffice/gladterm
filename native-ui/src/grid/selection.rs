//! Selections count physical rows from the start of the output, including rows
//! that a full history has dropped, while rendering and application mouse protocols continue to use viewport coordinates.
use super::{Cell, Client, Drag, Frame, Grid, Run, Span};
use crate::{
    theme::Preferences,
    wire::{Copied, Transcript},
};
use gpui::{AppContext, ClipboardItem, Context, Window};
use std::{
    collections::BTreeMap,
    ops::Range,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
};

impl Frame {
    pub(crate) fn top(&self) -> usize {
        self.evicted
            .saturating_add(self.history)
            .saturating_sub(self.offset)
    }

    pub(super) fn absolute(&self, (row, col): Cell) -> Cell {
        (self.top() + row, col)
    }
}

// Only endpoints need cell data. Lines between them can be retained as
// plain text, without the per-glyph style runs of a busy terminal.
enum Row {
    Cells(Arc<[Run]>, bool),
    Text(String, bool),
}

#[derive(Default)]
pub(super) struct Saved {
    rows: BTreeMap<usize, Row>,
}

fn columns((a, b): Span, row: usize, width: usize) -> Range<usize> {
    let ((y0, x0), (y1, x1)) = (a.min(b), a.max(b));
    if !(y0..=y1).contains(&row) {
        return 0..0;
    }
    (if row == y0 { x0 } else { 0 })..(if row == y1 { x1 + 1 } else { width })
}

pub(super) fn append(text: &mut String, runs: &[Run], range: Range<usize>) {
    let mut column = range.start;
    for Run(x, s, _, _, _, width, _) in runs {
        if x + width <= range.start || *x >= range.end {
            continue;
        }
        text.extend(std::iter::repeat_n(' ', x.saturating_sub(column)));
        if s.is_ascii() && s.len() == *width {
            text.push_str(&s[range.start.saturating_sub(*x)..(range.end - x).min(*width)]);
        } else {
            text.push_str(s);
        }
        column = x + width;
    }
}

impl Grid {
    pub(super) fn clear_selection(&mut self) {
        self.anchor = None;
        self.drag = None;
        self.selection = None;
        self.saved = None;
    }

    pub(super) fn follow_selection(&mut self, old: &Frame, new: &Frame) {
        let Some((a, b)) = self.selection.or_else(|| self.anchor.map(Drag::anchor)) else {
            return;
        };
        if old.cols != new.cols
            || old.rows != new.rows
            || new.history < old.history
            || old.mode("alt") != new.mode("alt")
        {
            return self.clear_selection();
        }
        let from = old.top();
        let to = new.top();
        let selected = a.0.min(b.0)..=a.0.max(b.0);
        // Keep a selection when unrelated rows redraw. Never copy a changed
        // line under an old highlight, including a changed soft wrap.
        for row in (from.max(to)..from.min(to) + old.rows).filter(|r| selected.contains(r)) {
            if old.lines[row - from] != new.lines[row - to]
                || old.wraps.contains(&(row - from)) != new.wraps.contains(&(row - to))
            {
                return self.clear_selection();
            }
        }
        if from == to {
            return;
        }
        let saved = self.saved.get_or_insert_with(Default::default);
        let mut saved = saved.borrow_mut();
        let anchor = self.anchor.map(Drag::anchor).unwrap_or((a, b));
        for (i, runs) in old.lines.iter().enumerate() {
            let row = from + i;
            if (to..to + new.rows).contains(&row) {
                continue;
            }
            let wrap = old.wraps.contains(&i);
            let line = if [a.0, b.0, anchor.0.0, anchor.1.0].contains(&row) {
                Row::Cells(runs.clone(), wrap)
            } else {
                let mut text = String::new();
                append(&mut text, runs, 0..old.cols);
                Row::Text(text, wrap)
            };
            saved.rows.insert(row, line);
        }
        // Rows dropped from full history can only return in this selection.
        let ends = [a.0, b.0, anchor.0.0, anchor.1.0];
        let kept = ends.into_iter().min().unwrap()..=ends.into_iter().max().unwrap();
        saved
            .rows
            .retain(|row, _| *row >= new.evicted || kept.contains(row));
        for row in to..to + new.rows {
            let Some(kept) = saved.rows.remove(&row).filter(|_| selected.contains(&row)) else {
                continue;
            };
            let line = &new.lines[row - to];
            let (same, wrap) = match kept {
                Row::Cells(runs, wrap) => (*line == runs, wrap),
                Row::Text(old, wrap) => {
                    let mut text = String::new();
                    append(&mut text, line, 0..new.cols);
                    // Only a row that wraps keeps the spaces at its end in a copy.
                    let end = if wrap { '\n' } else { ' ' };
                    (
                        text.trim_end_matches(end) == old.trim_end_matches(end),
                        wrap,
                    )
                }
            };
            if !same || new.wraps.contains(&(row - to)) != wrap {
                drop(saved);
                return self.clear_selection();
            }
        }
        // Wheel updates can arrive without a pointer event. Extend the drag
        // to the content now under the stationary pointer until mouse-up.
        if let Some(drag) = self.drag {
            self.selection = drag.selection(new, self.metrics, self.pointer);
        }
    }

    pub(crate) fn range(&self, frame: &Frame, row: usize) -> Range<usize> {
        let Some(span) = self.selection else {
            return 0..0;
        };
        let mut range = columns(span, frame.top() + row, frame.cols);
        // Touching any cell of a multi-cell grapheme selects the entire span.
        for Run(x, text, _, _, _, width, _) in frame.lines[row].iter() {
            if *width > 1
                && (!text.is_ascii() || text.len() != *width)
                && *x < range.end
                && x + width > range.start
            {
                range.start = range.start.min(*x);
                range.end = range.end.max(x + width);
            }
        }
        range
    }

    pub(super) fn selected(&self, frame: &Frame) -> Option<String> {
        let saved = self.saved.as_ref().map(|s| s.borrow());
        Self::collect(frame, self.selection?, frame.top(), saved.as_deref())
    }

    pub(super) fn span_text(frame: &Frame, span: Span) -> String {
        // Word hints are always relative to the visible frame.
        Self::collect(frame, span, 0, None).unwrap()
    }

    fn collect(frame: &Frame, (a, b): Span, top: usize, saved: Option<&Saved>) -> Option<String> {
        let mut text = String::new();
        let end = a.0.max(b.0);
        for row in a.0.min(b.0)..=end {
            let at = text.len();
            let range = columns((a, b), row, frame.cols);
            let wrap = if (top..top + frame.rows).contains(&row) {
                append(&mut text, &frame.lines[row - top], range);
                frame.wraps.contains(&(row - top))
            } else {
                match saved?.rows.get(&row)? {
                    Row::Cells(runs, wrap) => {
                        append(&mut text, runs, range);
                        *wrap
                    }
                    Row::Text(line, wrap) => {
                        text.push_str(line);
                        *wrap
                    }
                }
            };
            if row == end || !wrap {
                text.truncate(at + text[at..].trim_end_matches(' ').len());
                if row < end {
                    text.push('\n');
                }
            }
        }
        Some(text)
    }
}

impl Saved {
    // A scrollbar jump or a burst of wheel events can skip entire viewports.
    // Reconstruct only skipped rows, using the emulator's own byte boundaries
    // rather than measuring Unicode with the currently selected display font.
    fn fill(&mut self, transcript: &Transcript, evicted: usize, span: Span) {
        let first = span.0.0.min(span.1.0);
        let last = span.0.0.max(span.1.0);
        let mut wraps = transcript.wraps.iter().peekable();
        let mut row = evicted;
        for (i, (_, line)) in transcript.lines.iter().enumerate() {
            let mut start = 0;
            loop {
                let wrap = wraps.peek().is_some_and(|(index, _)| *index == i);
                let end = if wrap {
                    wraps.next().unwrap().1.min(line.len())
                } else {
                    line.len()
                };
                if row >= first
                    && let Some(part) = line.get(start..end)
                {
                    self.rows
                        .entry(row)
                        .or_insert_with(|| Row::Text(part.into(), wrap));
                }
                if row >= last {
                    return;
                }
                row += 1;
                if !wrap {
                    break;
                }
                start = end;
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Destination {
    Primary,
    Clipboard,
    CopyAndClear,
}

/// Counts the copies to the clipboard and to the primary selection in all
/// windows. One that waits for its text must not replace a later one.
struct Copies([AtomicU64; 2]);

static COPIES: Copies = Copies([AtomicU64::new(0), AtomicU64::new(0)]);

impl Copies {
    fn last(&self) -> [u64; 2] {
        [self.0[0].load(Relaxed), self.0[1].load(Relaxed)]
    }

    fn start(&self, primary: bool) -> u64 {
        self.0[usize::from(primary)].fetch_add(1, Relaxed) + 1
    }

    fn is_last(&self, primary: bool, number: u64) -> bool {
        self.last()[usize::from(primary)] == number
    }
}

/// GladTerm replaces the clipboard or the primary selection.
pub(crate) fn note_copy(primary: bool) {
    COPIES.start(primary);
}

/// Copying a picture begins with reading its file. The number shows later
/// whether something newer was copied.
pub(crate) fn begin_copy() -> u64 {
    COPIES.start(false)
}

pub(crate) fn is_last_copy(number: u64) -> bool {
    COPIES.is_last(false, number)
}

/// When a program copied, and the last copies of GladTerm at that time.
pub(crate) type Notice = (std::time::Instant, [u64; 2]);

pub(crate) fn notice() -> Notice {
    (std::time::Instant::now(), COPIES.last())
}

impl Client {
    /// Copy text that the program in the focused pane sent with OSC 52. A tool
    /// such as wl-copy can take the window focus for a moment, so a recent
    /// request waits until the window is active again.
    pub(crate) fn accept_copy(&mut self, window: &Window, cx: &mut Context<Self>) {
        let recent = |at: std::time::Instant| at.elapsed() < std::time::Duration::from_secs(2);
        if !self.active || !window.is_window_active() || self.view.watching() {
            return;
        }
        let Some((at, before)) = self.grid.copied_at.take().filter(|(at, _)| recent(*at)) else {
            return;
        };
        if !cx.global::<Preferences>().program_copy {
            return;
        }
        if let Some(copy) = self.grid.copied.take() {
            let Copied { primary, text } = &*copy;
            let kind = usize::from(*primary);
            if [before[kind], self.grid.program_copies[kind]]
                .iter()
                .any(|number| COPIES.is_last(*primary, *number))
            {
                let item = ClipboardItem::new_string(text.clone());
                if *primary {
                    crate::platform::input::write_primary(item, cx);
                } else {
                    cx.write_to_clipboard(item);
                }
                self.grid.program_copies[kind] = COPIES.last()[kind];
            }
            return;
        }
        let Ok(reply) = self.view.take_copy() else {
            return;
        };
        let hides = self.view.hides();
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(answer)) = reply.recv().await else {
                return;
            };
            let Some(copy) = answer.copy else { return };
            let _ = this.update_in(cx, |page, window, cx| {
                // The window or the setting can have changed. A pane that was
                // hidden since then can have copied something else.
                if page.active && page.view.hides() == hides {
                    page.grid.copied = Some(Rc::new(copy));
                    page.grid.copied_at = Some((at, before));
                    page.accept_copy(window, cx);
                }
            });
        })
        .detach();
    }

    fn publish_selection(&mut self, dest: Destination, text: String, cx: &mut Context<Self>) {
        let item = ClipboardItem::new_string(text);
        if matches!(dest, Destination::Primary) {
            crate::platform::input::write_primary(item, cx);
        } else {
            if !crate::platform::text::copied(item, cx) {
                return self.status("The clipboard is busy. Copy again.", cx);
            }
            if matches!(dest, Destination::CopyAndClear) {
                self.grid.clear_selection();
            }
            self.status("Copied terminal selection.", cx);
        }
    }

    /// The selected text for the command line.
    pub(crate) fn selected_text(&self) -> anyhow::Result<Option<String>> {
        if self.grid.selection.is_none() {
            return Ok(None);
        }
        let text = self.grid.selected(&self.frame).ok_or_else(|| {
            anyhow::anyhow!(
                "The selection reaches rows that this window has not shown. Use terminal read."
            )
        })?;
        Ok(Some(text))
    }

    pub(super) fn copy_selection(&mut self, dest: Destination, cx: &mut Context<Self>) {
        let Some(span) = self.grid.selection else {
            return;
        };
        let primary = matches!(dest, Destination::Primary);
        if let Some(text) = self.grid.selected(&self.frame) {
            return self.publish_selection(dest, text, cx);
        }
        let Some(saved) = &self.grid.saved else {
            return;
        };
        let number = COPIES.start(primary);
        let weak = Rc::downgrade(saved);
        let (seq, evicted) = (self.frame.seq, self.frame.evicted);
        let path = self.route.path().to_owned();
        let instance = self.view.instance.clone();
        let id = self.view.id;
        let read = cx.background_spawn(async move { Transcript::load(&path, &instance, id).await });
        cx.spawn(async move |this, cx| {
            let result = read.await;
            let _ = this.update(cx, |page, cx| {
                let Some(saved) = &page.grid.saved else {
                    return;
                };
                if !COPIES.is_last(primary, number)
                    || page.grid.selection != Some(span)
                    || !weak.ptr_eq(&Rc::downgrade(saved))
                {
                    return;
                }
                let (transcript, evicted) = match result {
                    Ok(t) if t.seq == seq => (t, evicted),
                    Ok(t) if t.seq == page.frame.seq => (t, page.frame.evicted),
                    Ok(_) => {
                        return page.status("Output changed. Select the text again.", cx);
                    }
                    Err(e) => return page.status(e.to_string(), cx),
                };
                saved.borrow_mut().fill(&transcript, evicted, span);
                match page.grid.selected(&page.frame) {
                    Some(text) => page.publish_selection(dest, text, cx),
                    // A full history dropped rows that were never on screen.
                    None => page.status("Output changed. Select the text again.", cx),
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::{X, Y, tests::frame};
    use gpui::{point, px};

    #[test]
    fn stationary_drag_survives_wheel_and_keeps_wide_cells_and_soft_wraps() {
        let mut old = frame();
        old.history = 1;
        old.offset = 1;
        let mut next = old.clone();
        next.offset = 0;
        next.wraps.clear();
        next.lines.rotate_left(1);
        let anchor = Drag::Text((0, 3));
        let mut g = Grid {
            anchor: Some(anchor),
            drag: Some(anchor),
            ..Grid::default()
        };
        g.pointer = point(px(X + g.metrics.cw * 2.), px(Y + g.metrics.ch));
        g.invalidate(&old, &next);
        assert_eq!(g.selected(&next).as_deref(), Some("中e\u{301} go\nho"));
        assert_eq!(g.range(&next, 0), 0..6);
        assert_eq!(g.range(&next, 1), 0..2);
        g.drag = None;
        g.invalidate(&next, &old);
        assert_eq!(g.range(&old, 0), 2..6);
        assert_eq!(g.selected(&old).as_deref(), Some("中e\u{301} go\nho"));
        let mut changed = old.clone();
        changed.lines[0] = vec![].into();
        g.invalidate(&old, &changed);
        assert!(g.selection.is_none() && g.anchor.is_none() && g.saved.is_none());
    }

    #[test]
    fn selection_survives_output_while_scrolled_up_in_a_full_history() {
        let mut old = frame();
        old.history = 4000;
        old.offset = 10;
        let mut next = old.clone();
        next.offset = 11;
        next.evicted = 1;
        assert!(!old.same_grid(&next));
        let anchor = Drag::Text(old.absolute((0, 0)));
        let mut g = Grid {
            anchor: Some(anchor),
            drag: Some(anchor),
            selection: Some((old.absolute((0, 0)), old.absolute((2, 3)))),
            ..Grid::default()
        };
        g.pointer = point(px(X + g.metrics.cw * 4.), px(Y + g.metrics.ch * 2.));
        g.invalidate(&old, &next);
        assert!(g.drag.is_some());
        assert_eq!(g.range(&next, 2), 0..4);
        assert_eq!(g.selected(&next).as_deref(), Some("go中e\u{301} go\nhome"));
    }

    #[test]
    fn a_row_that_changed_out_of_view_ends_the_selection() {
        let mut live = frame();
        live.history = 9;
        let mut past = live.clone();
        past.offset = 9;
        let select = || Grid {
            selection: Some((live.absolute((0, 0)), live.absolute((2, 3)))),
            ..Grid::default()
        };
        let mut same = select();
        same.invalidate(&live, &past);
        same.invalidate(&past, &live);
        assert_eq!(
            same.selected(&live).as_deref(),
            Some("go中e\u{301} go\nhome")
        );
        // Only the row in the middle, or only how it wraps.
        let mut text = live.clone();
        text.lines[1] = live.lines[2].clone();
        let mut wrap = live.clone();
        wrap.wraps.push(1);
        for next in [text, wrap] {
            let mut grid = select();
            grid.invalidate(&live, &past);
            grid.invalidate(&past, &next);
            assert!(grid.selection.is_none());
        }
    }

    #[test]
    fn a_space_at_the_end_of_a_wrapped_row_counts() {
        let mut live = frame();
        live.history = 9;
        live.wraps = vec![0, 1];
        let past = Frame {
            offset: 9,
            ..live.clone()
        };
        let mut next = live.clone();
        next.lines[1] = vec![Run(0, "home ".into(), 0, 0, 0, 5, [None; 2])].into();
        live.lines[1] = vec![Run(0, "home".into(), 0, 0, 0, 4, [None; 2])].into();
        for (next, kept) in [(&live, true), (&next, false)] {
            let mut grid = Grid {
                selection: Some((live.absolute((0, 0)), live.absolute((2, 3)))),
                ..Grid::default()
            };
            let mut saved = Saved::default();
            let row = live.top() + 1;
            saved.rows.insert(row, Row::Text("home".into(), true));
            grid.saved = Some(Rc::new(std::cell::RefCell::new(saved)));
            grid.invalidate(&past, next);
            assert_eq!(grid.selection.is_some(), kept);
        }
    }

    /// The headless platform has no clipboard, so this changes none.
    #[cfg(target_os = "linux")]
    #[test]
    fn every_copy_of_the_window_ends_the_wait_of_an_older_one() {
        let (copy, primary) = (begin_copy(), COPIES.start(true));
        let before = notice().1;
        crate::platform::text::copy_in_a_test("newer");
        assert!(!is_last_copy(copy) && !COPIES.is_last(false, before[0]));
        assert!(COPIES.is_last(true, primary) && COPIES.is_last(true, before[1]));
    }

    #[test]
    fn a_click_does_not_retain_rows_dropped_from_a_full_history() {
        let mut old = frame();
        old.history = 4000;
        let mut g = Grid {
            anchor: Some(Drag::Text(old.absolute((0, 0)))),
            ..Grid::default()
        };
        for evicted in 1..=10_000 {
            let mut next = old.clone();
            next.evicted = evicted;
            g.invalidate(&old, &next);
            old = next;
        }
        assert!(g.saved.unwrap().borrow().rows.len() <= 4001);
    }

    #[test]
    fn a_transcript_starts_after_the_dropped_rows() {
        let transcript = Transcript {
            seq: 1,
            offset: 0,
            lines: vec![(1, "first".into()), (0, "second".into())],
            wraps: vec![],
        };
        let mut saved = Saved::default();
        saved.fill(&transcript, 7, ((7, 0), (8, 2)));
        assert_eq!(saved.rows.keys().copied().collect::<Vec<_>>(), [7, 8]);
    }

    #[test]
    fn shift_anchor_retains_both_directions_across_a_page_jump() {
        let mut past = frame();
        past.history = 5;
        past.offset = 5;
        let mut live = past.clone();
        live.offset = 0;
        let anchor = Drag::Text(live.absolute((0, 3)));
        let mut g = Grid {
            anchor: Some(anchor),
            ..Grid::default()
        };
        g.invalidate(&live, &past);
        let end = point(px(X + g.metrics.cw), px(Y + g.metrics.ch * 2.));
        g.selection = anchor.selection(&past, g.metrics, end);
        assert!(g.selected(&past).is_none());
        let transcript = Transcript {
            seq: 1,
            offset: 5,
            lines: vec![
                (5, "go中e\u{301} go".into()),
                (3, "home".into()),
                (2, "中e\u{301} go".into()),
                (0, "go中e\u{301} go".into()),
                (0, "home".into()),
            ],
            wraps: vec![(0, 8), (2, "中e\u{301} ".len()), (3, 8)],
        };
        g.saved
            .as_ref()
            .unwrap()
            .borrow_mut()
            .fill(&transcript, 0, g.selection.unwrap());
        assert_eq!(
            g.selected(&past).as_deref(),
            Some("ome\n中e\u{301} go\ngo中")
        );
        g.invalidate(&past, &live);
        assert_eq!(g.range(&live, 0), 0..4);
        assert_eq!(
            g.selected(&live).as_deref(),
            Some("ome\n中e\u{301} go\ngo中")
        );
        let mut cleared = live.clone();
        cleared.history = 0;
        g.invalidate(&live, &cleared);
        assert!(g.anchor.is_none() && g.selection.is_none() && g.saved.is_none());
    }
}
