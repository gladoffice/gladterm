//! File editing shares the draft's selection, IME and undo behavior.
#[path = "code/structure.rs"]
mod structure;
use super::{Buffer, Draft};
use crate::chat_view::over;
use crate::views::data::syntax;
use gpui::{
    App, AppContext, Bounds, Context, CursorStyle, HighlightStyle, Hitbox, HitboxBehavior, Pixels,
    SharedString, Styled, StyledText, Task, TextAlign, TextLayout, TextSystem, Window, canvas,
    fill, font, point, px, rgb, size,
};
use std::{ops::Range, sync::Arc, time::Duration};

pub(super) struct Code {
    pub(super) caret: std::cell::Cell<Option<(usize, usize, usize)>>,
    changes: Arc<[(Range<usize>, usize)]>,
    structure: structure::Structure,
    filename: String,
    language: Option<&'static str>,
    active: &'static str,
    source: Arc<str>,
    base: usize,
    header: String,
    spans: Vec<(Range<usize>, crate::theme::syntax::Ink)>,
    task: Option<Task<()>>,
    pub(super) pending_fold: Option<Task<()>>,
    pub(super) outline: super::fold::Outline,
    far: Vec<Far>,
    /// The bytes and the number of blocks for which `far` was made.
    far_key: Option<(Range<usize>, usize)>,
    length: usize,
    pub(super) hover: bool,
    pub(super) found: Option<super::Found>,
    _preferences: gpui::Subscription,
}

/// A visible block outside of the window that `Code` colors.
struct Far {
    base: usize,
    source: Arc<str>,
    spans: Vec<(Range<usize>, crate::theme::syntax::Ink)>,
}

impl Far {
    /// Whether this still is the text at its place. The colors of other text
    /// could end inside a character.
    fn is_current(&self, text: &crop::Rope) -> bool {
        let end = self.base + self.source.len();
        end <= text.byte_len()
            && text.is_char_boundary(self.base)
            && text.is_char_boundary(end)
            && text.byte_slice(self.base..end) == *self.source
    }
}

/// The distances of the arrows and of the divider from the text.
pub(super) const ARROW: Pixels = px(26.);
pub(super) const NUMBERS: Pixels = px(8.);

pub(super) struct Gutter {
    first: (usize, bool),
    last: usize,
    changes: Arc<[(Range<usize>, usize)]>,
    source: Arc<str>,
    base: usize,
    start: usize,
    indent: usize,
    candidates: Option<super::fold::Candidates>,
    collapsed: Vec<usize>,
}

/// An arrow beside a line number. The hitbox is the area that takes a click.
pub(super) struct Arrow {
    closed: bool,
    hitbox: Hitbox,
}

impl Gutter {
    /// Find the arrows of the visible lines before painting, for the cursor.
    pub(super) fn arrows(
        &self,
        layout: &TextLayout,
        view: Bounds<Pixels>,
        left: Pixels,
        window: &mut Window,
    ) -> Vec<Arrow> {
        let mut arrows = Vec::new();
        if self.candidates.is_none() && self.collapsed.is_empty() {
            return arrows;
        }
        let height = layout.line_height();
        let mut y = layout.bounds().top();
        for (i, line) in layout.line_layouts().iter().enumerate() {
            if y >= view.bottom() {
                break;
            }
            let row = self.first.0 + i;
            if y + height > view.top() && (i != 0 || !self.first.1) {
                let closed = self.collapsed.binary_search(&row).is_ok();
                if closed || self.candidates.as_ref().is_some_and(|c| c.contains(row)) {
                    let area = Bounds::new(point(left - ARROW, y), size(ARROW - NUMBERS, height));
                    arrows.push(Arrow {
                        closed,
                        hitbox: window.insert_hitbox(area, HitboxBehavior::Normal),
                    });
                }
            }
            y += line.size(height).height;
        }
        arrows
    }

    fn paint_changes(&self, row: usize, bounds: Bounds<Pixels>, light: bool, w: &mut Window) {
        if let Some((mark, color)) = change_mark(&self.changes, row, self.last, bounds, light) {
            w.paint_quad(fill(mark, rgb(color)));
        }
    }
}

/// Where and in which color a line's strip shows that Git sees a change.
fn change_mark(
    changes: &[(Range<usize>, usize)],
    row: usize,
    last: usize,
    bounds: Bounds<Pixels>,
    light: bool,
) -> Option<(Bounds<Pixels>, u32)> {
    let i = changes.partition_point(|(range, _)| range.end <= row && range.start < row);
    let (lines, removed) = changes.get(i)?;
    let color = match (light, *removed == 0) {
        (true, true) => 0x188245,
        (false, true) => 0x52c77b,
        (true, false) => 0xb57700,
        (false, false) => 0xe9b949,
    };
    if lines.contains(&row) {
        Some((bounds, color))
    } else if lines.is_empty() && (lines.start == row || row == last) {
        let y = if lines.start == row {
            bounds.top()
        } else {
            bounds.bottom() - px(3.)
        };
        let tick = Bounds::new(point(bounds.left() - px(2.), y), size(px(7.), px(3.)));
        Some((tick, if light { 0xc53538 } else { 0xf36c70 }))
    } else {
        None
    }
}

/// The open file for a picture of it. The rope makes this cheap to copy.
pub(crate) struct Snapshot {
    pub text: crop::Rope,
    pub language: &'static str,
    pub gutter: Pixels,
    /// The width of the text column in the pane, if it was painted.
    pub column: Option<Pixels>,
    changes: Arc<[(Range<usize>, usize)]>,
    indent: usize,
}

impl Snapshot {
    #[cfg(test)]
    pub fn sample(
        text: &str,
        language: &'static str,
        gutter: Pixels,
        column: Option<Pixels>,
    ) -> Self {
        Self {
            text: text.into(),
            language,
            gutter,
            column,
            changes: Arc::default(),
            indent: 4,
        }
    }

    /// Byte ranges to lay out one at a time, split exactly like the view.
    pub fn blocks(&self, bytes: Range<usize>) -> impl Iterator<Item = Range<usize>> + '_ {
        super::viewport::blocks(&self.text, bytes)
    }

    pub fn guides<'a>(&self, line: &'a str) -> impl Iterator<Item = usize> + 'a {
        structure::guides(line, self.indent)
    }

    pub fn change_mark(
        &self,
        row: usize,
        bounds: Bounds<Pixels>,
        light: bool,
    ) -> Option<(Bounds<Pixels>, u32)> {
        let last = self.text.line_of_byte(self.text.byte_len());
        change_mark(&self.changes, row, last, bounds, light)
    }
}

impl Draft {
    pub(crate) fn snapshot(&self, cx: &App) -> Snapshot {
        let code = self.code.as_ref().unwrap();
        let prefs = cx.global::<crate::theme::Preferences>();
        let font = px(crate::fonts::Face::Editor.size(prefs));
        let family = prefs.editor_family.clone();
        let gutter = gutter_width(self.line_count(), family, font, cx.text_system());
        Snapshot {
            text: self.file().clone(),
            language: code.comment_language(),
            gutter,
            column: self.viewport.as_ref().and_then(|v| v.column(gutter)),
            changes: code.changes.clone(),
            indent: code.structure.indent,
        }
    }

    /// The lines touched by each selection, in order and without overlaps.
    pub(crate) fn selected_lines(&self) -> Vec<Range<usize>> {
        let selection = self.buffer.selection();
        selected_lines(self.file(), self.buffer.extra.iter().chain([&selection]))
    }
}

fn selected_lines<'a>(
    text: &crop::Rope,
    ranges: impl Iterator<Item = &'a Range<usize>>,
) -> Vec<Range<usize>> {
    let mut selected: Vec<_> = ranges
        .filter(|r| !r.is_empty())
        .map(|r| {
            let last = text.line_of_byte(r.end);
            // A selection up to the start of a line does not include it.
            let end = last + usize::from(text.byte_of_line(last) < r.end);
            text.line_of_byte(r.start)..end
        })
        .collect();
    selected.sort_unstable_by_key(|r| r.start);
    let mut lines: Vec<Range<usize>> = Vec::new();
    for r in selected {
        match lines.last_mut() {
            Some(previous) if r.start <= previous.end => previous.end = previous.end.max(r.end),
            _ => lines.push(r),
        }
    }
    lines
}

pub(super) fn gutter_width(
    lines: usize,
    family: SharedString,
    font_size: Pixels,
    system: &TextSystem,
) -> Pixels {
    let digits = (lines.ilog10() + 1).max(2);
    let digit = system
        .advance(system.resolve_font(&font(family)), font_size, '0')
        .map_or(font_size, |advance| advance.width);
    (digit * digits as f32).ceil() + px(30.)
}

pub(super) fn paint_gutter(
    layout: &TextLayout,
    view: Bounds<Pixels>,
    left: Pixels,
    caret_y: Pixels,
    gutter: &Gutter,
    window: &mut Window,
    cx: &mut App,
) -> anyhow::Result<()> {
    let colors = cx.global::<crate::theme::Preferences>().code();
    let first = gutter.first;
    let style = window.text_style();
    let height = layout.line_height();
    // Cover horizontally scrolled text under the fixed line numbers.
    if left > layout.bounds().left() {
        let gutter = Bounds::new(view.origin, size(left - view.left(), view.size.height));
        window.paint_quad(fill(gutter, rgb(colors.background.0)));
    }
    let divider = Bounds::new(
        point(left - NUMBERS, view.top()),
        size(px(1.), view.size.height),
    );
    window.paint_quad(fill(divider, style.color.opacity(0.16)));
    let bounds = layout.bounds();
    let mut y = bounds.top();
    let mut at = gutter.start;
    // GPUI lays out one block per logical line, including empty lines.
    for (i, line) in layout.line_layouts().iter().enumerate() {
        if y >= view.bottom() {
            break;
        }
        let next = y + line.size(height).height;
        // Use the shaped glyphs, including tab advances and proportional
        // fonts. A wrapped continuation starts under the text, not the indent.
        let show_label = y + height > view.top() && (i != 0 || !first.1);
        if show_label
            && let Some(prefix) = at
                .checked_sub(gutter.base)
                .and_then(|start| gutter.source.get(start..))
        {
            let stop = line.wrap_boundaries().first().map_or(line.len(), |wrap| {
                line.runs()[wrap.run_ix].glyphs[wrap.glyph_ix].index
            });
            let mut glyphs = line.runs().iter().flat_map(|run| &run.glyphs);
            for index in structure::guides(prefix, gutter.indent).take_while(|&i| i < stop) {
                let Some(glyph) = glyphs.find(|glyph| glyph.index >= index) else {
                    break;
                };
                let x = bounds.left() + glyph.position.x;
                if x >= view.right() {
                    break;
                }
                if x >= left {
                    let guide = Bounds::new(point(x.ceil(), y), size(px(1.), height));
                    window.paint_quad(fill(guide.intersect(&view), style.color.opacity(0.14)));
                }
            }
        }
        at += line.len() + 1;
        if next > view.top() {
            gutter.paint_changes(
                first.0 + i,
                Bounds::new(point(left - px(9.), y), size(px(3.), next - y)),
                colors.background.is_light(),
                window,
            );
        }
        if show_label {
            let row = first.0 + i;
            let label = (row + 1).to_string();
            let mut run = style.to_run(label.len());
            let active = (y..next).contains(&caret_y);
            run.color = rgb(if active {
                colors.active_line_number.0
            } else {
                colors.line_number.0
            })
            .into();
            let number =
                window
                    .text_system()
                    .shape_line(label.into(), line.font_size(), &[run], None);
            let origin = point(left - px(30.) - number.width(), y);
            number.paint(origin, height, TextAlign::Left, None, window, cx)?;
        }
        y = next;
    }
    Ok(())
}

pub(super) fn paint_arrows(
    arrows: &[Arrow],
    left: Pixels,
    window: &mut Window,
    cx: &mut App,
) -> anyhow::Result<()> {
    let colors = cx.global::<crate::theme::Preferences>().code();
    for Arrow { closed, hitbox } in arrows {
        let (name, data) = if *closed {
            (
                "chevron-right",
                include_bytes!("../../../assets/lucide/chevron-right.svg").as_slice(),
            )
        } else {
            (
                "chevron-down",
                include_bytes!("../../../assets/lucide/chevron-down.svg").as_slice(),
            )
        };
        let top = hitbox.bounds.top() + (hitbox.bounds.size.height - px(16.)) / 2.;
        let bounds = Bounds::new(point(left - ARROW, top), size(px(16.), px(16.)));
        let color = if *closed || hitbox.bounds.contains(&window.mouse_position()) {
            colors.active_line_number
        } else {
            colors.line_number
        };
        window.set_cursor_style(CursorStyle::PointingHand, hitbox);
        window.paint_svg(
            bounds,
            name.into(),
            Some(data),
            Default::default(),
            rgb(color.0).into(),
            cx,
        )?;
    }
    Ok(())
}

impl Draft {
    pub(crate) fn set_git_changes(
        &mut self,
        changes: Arc<[(Range<usize>, usize)]>,
        cx: &mut Context<Self>,
    ) {
        self.code.as_mut().unwrap().changes = changes;
        cx.notify();
    }

    pub(super) fn gutter(&self, start: usize, end: usize) -> Gutter {
        let code = self.code.as_ref().unwrap();
        let rope = self.file();
        let (base, source, _) = code.excerpt(rope, start..end);
        Gutter {
            first: (
                rope.line_of_byte(start),
                start > 0 && rope.byte(start - 1) != b'\n',
            ),
            last: rope.line_of_byte(rope.byte_len()),
            changes: code.changes.clone(),
            source: source.clone(),
            base,
            start,
            indent: code.structure.indent,
            candidates: code.hover.then(|| self.candidates()),
            collapsed: self.buffer.folds[self.buffer.folds.partition_point(|f| f.header < start)..]
                .iter()
                .take_while(|f| f.header < end)
                .map(|f| rope.line_of_byte(f.header))
                .collect(),
        }
    }

    // Paint behind the glyphs so empty lines and the space after the last
    // character get the same background, independent of the text's width.
    pub(super) fn line_background(
        &self,
        layout: &TextLayout,
        block: Range<usize>,
    ) -> Option<gpui::Canvas<()>> {
        if self.code.is_none() || self.has_selection() {
            return None;
        }
        let text = self.file();
        let row = text.line_of_byte(self.buffer.head);
        let start = text.byte_of_line(row);
        // A very long logical line can continue across virtualized blocks.
        if start > block.end || (start < block.start && text.line_of_byte(block.start) != row) {
            return None;
        }
        let index = start.saturating_sub(block.start);
        let scroll = self.scroll.clone();
        let layout = layout.clone();
        Some(
            canvas(
                |_, _, _| (),
                move |_, (), window, cx| {
                    let Some(origin) = layout.position_for_index(index) else {
                        return;
                    };
                    let Some(line) = layout.line_layout_for_index(index) else {
                        return;
                    };
                    let view = scroll.bounds();
                    let left = layout.bounds().left() - scroll.offset().x;
                    let height = line.size(layout.line_height()).height;
                    let width = view.right() - left - px(1.);
                    if width > px(0.) {
                        let band = Bounds::new(point(left, origin.y), size(width, height));
                        let color = cx.global::<crate::theme::Preferences>().code().current_line;
                        window.paint_quad(fill(band.intersect(&view), rgb(color.0)));
                    }
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
    }

    pub fn code(
        text: crop::Rope,
        filename: String,
        focus: gpui::FocusHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut draft = Self::new(cx);
        draft.focus = focus;
        draft.buffer.text = super::Text::File(text);
        draft.code = Some(Box::new(Code {
            caret: Default::default(),
            changes: Arc::default(),
            structure: Default::default(),
            filename,
            language: None,
            active: syntax::PLAIN,
            source: Arc::default(),
            base: 0,
            header: String::new(),
            spans: Vec::new(),
            task: None,
            pending_fold: None,
            outline: Default::default(),
            far: Vec::new(),
            far_key: None,
            length: 0,
            hover: false,
            found: None,
            _preferences: cx.observe_global::<crate::theme::Preferences>(|draft, cx| {
                draft.reveal = true;
                cx.notify();
            }),
        }));
        draft.changed(cx);
        draft
    }

    pub(crate) fn rename_code(&mut self, name: String, cx: &mut Context<Self>) {
        let code = self.code.as_mut().unwrap();
        if code.filename != name {
            code.filename = name;
            if code.language.is_none() {
                self.set_code_language(None, cx);
            }
        }
    }

    pub(crate) fn code_language(&self) -> (Option<&'static str>, &'static str) {
        let code = self.code.as_ref().unwrap();
        (code.language, code.active)
    }

    pub(crate) fn set_code_language(
        &mut self,
        language: Option<&'static str>,
        cx: &mut Context<Self>,
    ) {
        let code = self.code.as_mut().unwrap();
        code.pending_fold.take();
        code.language = language;
        code.spans.clear();
        for far in &mut code.far {
            far.spans.clear();
        }
        code.schedule(false, cx);
        cx.notify();
    }
}

impl Buffer {
    pub(super) fn split_code_line(&mut self) {
        if !self.extra.is_empty() {
            self.batch(super::multi::Batch::Newline, false);
            return;
        }
        self.replace(None, &self.line_break(self.selection().start));
    }

    /// The line ending of this file, taken from its first line.
    fn newline(&self) -> Option<&'static str> {
        let rope = self.text.file();
        let end = rope.byte_of_line(1.min(rope.line_len()));
        if end == 0 || rope.byte(end - 1) != b'\n' {
            None
        } else if end >= 2 && rope.byte(end - 2) == b'\r' {
            Some("\r\n")
        } else {
            Some("\n")
        }
    }

    /// Text from another program follows the line endings of this file.
    pub(super) fn paste_code(&mut self, range: Option<Range<usize>>, text: &str) {
        let text = match self.newline() {
            Some("\n") => text.replace("\r\n", "\n"),
            Some(newline) => text.replace("\r\n", "\n").replace('\n', newline),
            None => text.to_owned(),
        };
        self.replace(range, &text);
    }

    pub(super) fn line_break(&self, start: usize) -> String {
        let rope = self.text.file();
        let line = rope.byte_of_line(rope.line_of_byte(start));
        let indent: String = rope
            .byte_slice(line..start)
            .chars()
            .take_while(|c| matches!(c, ' ' | '\t'))
            .collect();
        let newline = self.newline().unwrap_or("\n");
        format!("{newline}{indent}")
    }
}

impl Code {
    // The highlighting job may still be pending just after opening a file or
    // switching languages. Resolve this command against the current header.
    pub(super) fn comment_language(&self) -> &'static str {
        self.language
            .unwrap_or_else(|| syntax::detect(&self.filename, &self.header))
    }

    pub(super) fn refresh(
        &mut self,
        text: &super::Text,
        at: usize,
        edited: bool,
        cx: &mut Context<Draft>,
    ) {
        // Keep context on either side of the visible blocks. Move this window
        // in steps so ordinary scrolling doesn't submit a new parse per frame.
        if edited {
            self.pending_fold.take();
            self.outline.edited(text.len(), at);
            self.move_far(text.len(), at);
            self.caret.set(None);
        }
        const STEP: usize = 32 * 1024;
        let base = text.floor_char_boundary((at / STEP).saturating_sub(1) * STEP);
        if !edited && self.base == base {
            return;
        }
        let end = text.floor_char_boundary(base + 4 * STEP);
        let source = text.slice(base..end);
        let header = text.slice(0..text.floor_char_boundary(1024));
        if self.base != base {
            self.spans.clear();
        } else if self.task.is_some() && self.source.as_ref() == source && self.header == header {
            return;
        } else {
            rebase(&mut self.spans, &self.source, &source);
        }
        self.header = header.into_owned();
        self.base = base;
        self.source = Arc::from(source.as_ref());
        self.schedule(self.task.is_some(), cx);
    }

    /// The colored text that holds a block, with its place in the file.
    #[allow(clippy::type_complexity)]
    fn excerpt(
        &self,
        text: &crop::Rope,
        block: Range<usize>,
    ) -> (
        usize,
        &Arc<str>,
        &[(Range<usize>, crate::theme::syntax::Ink)],
    ) {
        let window = block.start >= self.base && block.end <= self.base + self.source.len();
        if (!window || self.spans.is_empty())
            && let Ok(i) = self.far.binary_search_by_key(&block.start, |far| far.base)
            // Painting drops the line break or adds a space at the end.
            && self.far[i].source.len().abs_diff(block.len()) <= 1
            && self.far[i].is_current(text)
        {
            let far = &self.far[i];
            return (far.base, &far.source, &far.spans);
        }
        (self.base, &self.source, &self.spans)
    }

    /// Color visible blocks beyond the window, each on its own. The text
    /// between them is folded and stays unread.
    pub(super) fn refresh_far(
        &mut self,
        text: &crop::Rope,
        key: (Range<usize>, usize),
        blocks: impl Iterator<Item = Range<usize>>,
        cx: &mut Context<Draft>,
    ) {
        let window = self.base + self.source.len();
        if key.0.end <= window {
            self.clear_far();
            return;
        }
        if self.far_key.as_ref() == Some(&key) {
            return;
        }
        self.far_key = Some(key);
        self.length = text.byte_len();
        let old = std::mem::take(&mut self.far);
        let mut room = 64 * 1024;
        for block in blocks.filter(|block| block.end > window) {
            if block.len() > room {
                break;
            }
            room -= block.len();
            let source = text.byte_slice(block.clone()).to_string();
            let known = old
                .binary_search_by_key(&block.start, |far| far.base)
                .ok()
                .filter(|i| *old[*i].source == source);
            self.far.push(Far {
                base: block.start,
                source: source.into(),
                spans: known.map_or_else(Vec::new, |i| old[i].spans.clone()),
            });
        }
        self.schedule(self.task.is_some(), cx);
    }

    pub(super) fn clear_far(&mut self) {
        self.far.clear();
        self.far_key = None;
    }

    /// Keep the colors below an edit in place until the next frame. `caret` is
    /// the end of the new text.
    fn move_far(&mut self, length: usize, caret: usize) {
        self.far_key = None;
        let old = std::mem::replace(&mut self.length, length);
        for far in &mut self.far {
            if far.base > caret.saturating_sub(length.saturating_sub(old)) {
                far.base = (far.base + length).saturating_sub(old);
            }
        }
    }

    fn schedule(&mut self, debounce: bool, cx: &mut Context<Draft>) {
        // Replacing the task cancels delivery of spans for a previous revision.
        self.structure.invalidate();
        let source = self.source.clone();
        let filename = self.filename.clone();
        let language = self.language;
        let header = self.header.clone();
        let far: Vec<_> = self.far.iter().map(|far| far.source.clone()).collect();
        let job = cx.background_spawn(async move {
            // Opening a file and explicitly changing its language need no typing delay.
            if debounce {
                async_io::Timer::after(Duration::from_millis(70)).await;
            }
            let active = language.unwrap_or_else(|| syntax::detect(&filename, &header));
            let spans = syntax::highlight(active, &source);
            let structure = structure::Structure::parse(&source, &spans);
            let far: Vec<_> = far.iter().map(|s| syntax::highlight(active, s)).collect();
            (active, spans, structure, far)
        });
        self.task = Some(cx.spawn(async move |this, cx| {
            let (active, spans, structure, far) = job.await;
            let _ = this.update(cx, |draft, cx| {
                let code = draft.code.as_mut().unwrap();
                code.active = active;
                code.spans = spans;
                code.structure = structure;
                for (block, spans) in code.far.iter_mut().zip(far) {
                    block.spans = spans;
                }
                cx.notify();
            });
        }));
    }
}

impl Draft {
    pub(super) fn styled_code(
        &self,
        text: String,
        start_byte: usize,
        breaks: &[usize],
        cx: &App,
    ) -> StyledText {
        let code = self.code.as_ref().unwrap();
        let colors = cx.global::<crate::theme::Preferences>().code();
        let end_byte = start_byte + text.len() - breaks.len();
        // Only the paint copy has a newline for each soft wrap.
        let display = |range: Range<usize>| {
            let at = |i| i + breaks.partition_point(|&b| b <= i);
            at(range.start)..at(range.end)
        };
        if let Some(mark) = &self.buffer.mark {
            let range = mark.range.start.max(start_byte)..mark.range.end.min(end_byte);
            return StyledText::new(text).with_highlights((!range.is_empty()).then(|| {
                (
                    display(range.start - start_byte..range.end - start_byte),
                    HighlightStyle {
                        color: Some(rgb(colors.cursor.0).into()),
                        underline: Some(gpui::UnderlineStyle {
                            thickness: px(1.),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                )
            }));
        }
        let selected = self.buffer.selection();
        let (base, _, spans) = code.excerpt(self.file(), start_byte..end_byte);
        let start = spans.partition_point(|(range, _)| range.end + base <= start_byte);
        let runs = spans[start..]
            .iter()
            .take_while(move |(range, _)| range.start + base < end_byte)
            .map(|(range, ink)| {
                (
                    display(
                        (range.start + base).saturating_sub(start_byte)
                            ..(range.end + base).min(end_byte) - start_byte,
                    ),
                    HighlightStyle::from(colors.syntax.paint(*ink, colors.background.is_light())),
                )
            });
        // An edit moves the text below a searched selection. Enter ends it.
        let found = code.found.as_ref();
        let found = found.filter(|f| f.scope.is_none() || f.revision == self.revision());
        let found = found.map_or_else(Vec::new, |found| {
            found.within(self.file(), start_byte..end_byte, &selected)
        });
        let current = found.iter().any(|(_, current)| *current);
        let found = found.into_iter().map(|(range, current)| {
            let (background, text) = colors.background.search_match(current);
            (
                display(range.start - start_byte..range.end - start_byte),
                HighlightStyle {
                    color: Some(rgb(text).into()),
                    background_color: Some(rgb(background).into()),
                    ..Default::default()
                },
            )
        });
        let runs = over(runs, found);
        let extra = self.buffer.visible_extra(start_byte, end_byte);
        if selected.is_empty()
            && extra.is_empty()
            && let Some(pair) = code
                .structure
                .matching(&code.source, code.base, self.buffer.head)
            && pair
                .iter()
                .any(|r| (start_byte..end_byte).contains(&r.start))
        {
            let matches = pair
                .into_iter()
                .filter(|r| (start_byte..end_byte).contains(&r.start))
                .map(|r| {
                    // A soft break immediately after the delimiter belongs
                    // to the next row and should not receive its background.
                    let at = r.start - start_byte;
                    let painted = at + breaks.partition_point(|&b| b <= at);
                    (
                        painted..painted + r.len(),
                        HighlightStyle {
                            color: Some(rgb(colors.cursor.0).into()),
                            background_color: Some(rgb(colors.selection.0).into()),
                            ..Default::default()
                        },
                    )
                });
            return StyledText::new(text).with_highlights(over(runs, matches));
        }
        let selection = if current {
            // The current match has a color of its own.
            start_byte..start_byte
        } else {
            selected.start.max(start_byte)..selected.end.min(end_byte)
        };
        if selection.is_empty() && extra.is_empty() {
            return StyledText::new(text).with_highlights(runs);
        }
        let split = extra.partition_point(|r| r.start < selected.start);
        let overlays = extra[..split]
            .iter()
            .chain([&selection])
            .chain(&extra[split..])
            .filter_map(|range| {
                let r = range.start.max(start_byte)..range.end.min(end_byte);
                (!r.is_empty()).then(|| {
                    (
                        display(r.start - start_byte..r.end - start_byte),
                        HighlightStyle {
                            color: Some(rgb(colors.selected_text.0).into()),
                            background_color: Some(rgb(colors.selection.0).into()),
                            ..Default::default()
                        },
                    )
                })
            });
        StyledText::new(text).with_highlights(over(runs, overlays))
    }
}

#[test]
fn rust_highlights_track_edited_unicode_and_tabs() {
    let mut buffer = super::Buffer::default();
    buffer.replace(None, "fn main() {}");
    buffer.replace(Some(0..0), "// 你好\r\n\t");
    for _ in 0..2 {
        let spans = syntax::spans("main.rs", buffer.text.input());
        assert!(
            spans
                .iter()
                .any(|(r, _)| &buffer.text.input()[r.clone()] == "fn")
        );
        assert!(buffer.undo());
    }
}

#[test]
fn enter_carries_indent_and_line_endings_into_the_new_line() {
    let mut buffer = Buffer {
        text: super::Text::File(crop::Rope::new()),
        ..Default::default()
    };
    buffer.replace(None, "fn main() {\r\n\t// 你好");
    buffer.split_code_line();
    assert_eq!(
        buffer.text.file().to_string(),
        "fn main() {\r\n\t// 你好\r\n\t"
    );
    assert!(buffer.undo());
    assert_eq!(buffer.text.file().to_string(), "fn main() {\r\n\t// 你好");
}

#[test]
fn pasted_lines_take_the_line_endings_of_the_file() {
    for (file, pasted, expected) in [
        ("a\r\n", "x\ny\r\nz", "x\r\ny\r\nza\r\n"),
        ("a\n", "x\r\ny", "x\nya\n"),
        ("a", "x\r\ny", "x\r\nya"),
    ] {
        let mut buffer = Buffer {
            text: super::Text::File(crop::Rope::from(file)),
            ..Default::default()
        };
        buffer.paste_code(None, pasted);
        assert_eq!(buffer.text.file().to_string(), expected);
    }
}

// Keep colors on unchanged text while typing. Discard tokens touched by the edit.
fn rebase<T>(spans: &mut Vec<(Range<usize>, T)>, old: &str, new: &str) {
    let start = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    let suffix = old
        .bytes()
        .rev()
        .zip(new.bytes().rev())
        .take(old.len().min(new.len()) - start)
        .take_while(|(a, b)| a == b)
        .count();
    spans.retain_mut(|(range, _)| {
        if range.start >= old.len() - suffix {
            range.start = range.start + new.len() - old.len();
            range.end = range.end + new.len() - old.len();
            true
        } else {
            range.end <= start
        }
    });
}

#[test]
fn colors_beyond_the_window_need_the_same_text() {
    let far = |base, source: &str| Far {
        base,
        source: source.into(),
        spans: Vec::new(),
    };
    let text = crop::Rope::from("a\nlet b; // 中文\n");
    let block = far(2, "let b; // 中文\n");
    assert!(block.is_current(&text));
    // One more letter before the comment, at the same place and length.
    let edited = crop::Rope::from("a\nlet xb; // 中文\n");
    assert!(!block.is_current(&edited));
    assert!(!far(2, "let b; // 中\n").is_current(&edited));
    assert!(!far(13, "文").is_current(&text));
    assert!(!far(2, "let b; // 中文\nmore").is_current(&text));
}

#[test]
fn unchanged_colors_survive_typing_without_splitting_unicode() {
    let before = "fn 甲() { 123 }";
    let after = "fn 用户() { 123 }";
    let mut spans = vec![(0..2, 1), (3..6, 2), (11..14, 3)];
    rebase(&mut spans, before, after);
    assert_eq!(spans, [(0..2, 1), (14..17, 3)]);
    assert_eq!(&after[spans[1].0.clone()], "123");
    rebase(&mut spans, after, before);
    assert_eq!(spans, [(0..2, 1), (11..14, 3)]);
}

#[test]
#[allow(clippy::single_range_in_vec_init)]
fn selected_lines_skip_a_line_that_is_only_reached_and_join_cursors() {
    let text = "one\ntwo\nthree\nfour";
    let lines = |ranges: &[Range<usize>]| selected_lines(&crop::Rope::from(text), ranges.iter());
    assert!(lines(&[2..2]).is_empty());
    assert_eq!(lines(&[0..4]), [0..1]);
    assert_eq!(lines(&[2..5]), [0..2]);
    assert_eq!(lines(&[14..18, 0..1, 1..2]), [0..1, 3..4]);
    assert_eq!(lines(&[0..text.len()]), [0..4]);
}
