//! A local editor. Nothing here knows how to send data to a terminal.
use crate::{
    fonts::Face,
    i18n::{Language, tr, translate},
    platform::{input::is_command, text::copied},
};
use gpui::{
    App, Bounds, ClipboardEntry, ClipboardItem, Context, Edges, ElementInputHandler,
    EntityInputHandler, FocusHandle, HighlightStyle, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, Pixels, Point, ScrollHandle, TextLayout, UTF16Selection, Window, canvas, div,
    fill, prelude::*, px, rgb, size,
};
use std::{borrow::Cow, cell::Cell, ops::Range, rc::Rc};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use super::selection_highlight;
#[path = "editor/code.rs"]
mod code;
#[path = "editor/comment.rs"]
mod comment;
#[path = "editor/fold.rs"]
mod fold;
#[path = "editor/found.rs"]
mod found;
#[path = "editor/motion.rs"]
mod motion;
#[path = "editor/multi.rs"]
mod multi;
#[path = "editor/navigation.rs"]
mod navigation;
pub(crate) use navigation::{Column, near_column};
#[path = "editor/stage.rs"]
mod stage;
#[path = "editor/storage.rs"]
mod storage;
#[path = "editor/suggestions.rs"]
mod suggestions;
#[path = "editor/undo.rs"]
mod undo;
#[path = "editor/viewport.rs"]
mod viewport;
#[path = "editor/wrap.rs"]
mod wrap;
pub(crate) use code::Snapshot;
pub(crate) use fold::Folding;
pub(crate) use found::Found;
use motion::Motion;
pub(crate) use stage::Stage;
use storage::Text;
use suggestions::Suggestions;
pub(crate) use wrap::splits_operator;

/// The user pasted a picture. A draft holds text only.
pub(crate) struct PictureRefused;

impl gpui::EventEmitter<PictureRefused> for Draft {}

struct Composition {
    range: Range<usize>,
    replaced: String,
    before: (usize, usize),
}

#[derive(Default)]
struct Buffer {
    text: Text,
    mark: Option<Composition>,
    history: undo::History,
    // Positions within the editor are always UTF-8 byte offsets.
    extra: Vec<Range<usize>>,
    folds: Vec<fold::Fold>,
    anchor: usize,
    head: usize,
}

// Keep code identifiers intact and never split a displayed character.
fn word_at(text: &str, index: usize) -> Range<usize> {
    #[derive(PartialEq)]
    enum Class {
        Identifier,
        Space,
        Symbol,
    }
    if index == text.len() || text[index..].starts_with(['\r', '\n']) {
        return index..index;
    }
    let line = text[..index].rfind(['\r', '\n']).map_or(0, |i| i + 1);
    let mut start = line;
    let mut previous = Class::Symbol;
    for (offset, cluster) in text[line..].grapheme_indices(true) {
        let at = line + offset;
        if cluster.starts_with(['\r', '\n']) {
            return start..at;
        }
        let class = if cluster.starts_with(|c: char| c.is_alphanumeric() || c == '_') {
            Class::Identifier
        } else if cluster.starts_with(char::is_whitespace) {
            Class::Space
        } else {
            Class::Symbol
        };
        if class == Class::Symbol || class != previous {
            if at > index {
                return start..at;
            }
            start = at;
        }
        previous = class;
    }
    start..text.len()
}

impl Buffer {
    /// The same file and view of it, without a history or a composition.
    fn copy(&self) -> Self {
        Self {
            text: Text::File(self.text.file().clone()),
            extra: self.extra.clone(),
            folds: self.folds.clone(),
            anchor: self.anchor,
            head: self.head,
            ..Self::default()
        }
    }

    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.head.max(self.anchor)
    }

    fn set_selection(&mut self, r: Range<usize>) {
        self.anchor = r.start;
        self.head = r.end;
    }

    fn previous(&self) -> usize {
        self.text.previous(self.head)
    }

    fn utf16(&self, bytes: Range<usize>) -> Range<usize> {
        self.text.utf16(bytes.start)..self.text.utf16(bytes.end)
    }

    fn replace(&mut self, range: Option<Range<usize>>, new: &str) {
        if !self.extra.is_empty() && range.is_none() {
            self.batch(multi::Batch::Insert(new), false);
            return;
        }
        let target = self
            .mark
            .as_ref()
            .map(|m| m.range.clone())
            .or(range)
            .unwrap_or_else(|| self.selection());
        let caret = target.start + new.len();
        self.change(target, new, caret, false);
    }

    fn replace_all(&mut self, text: &str) {
        self.replace(Some(0..self.text.len()), text);
    }

    fn input(&mut self, range: Option<Range<usize>>, text: &str) {
        if text.is_empty() && self.mark.is_some() {
            self.cancel_composition();
        } else if !self.extra.is_empty()
            && range.as_ref().is_none_or(|r| {
                self.mark
                    .as_ref()
                    .map_or_else(|| *r == self.selection(), |m| *r == m.range)
            })
        {
            self.batch(
                multi::Batch::Insert(text),
                self.mark.is_none() && text.chars().count() == 1,
            );
        } else if range.is_none() && self.mark.is_none() && text.chars().count() == 1 {
            let target = self.selection();
            let caret = target.start + text.len();
            self.change(target, text, caret, true);
        } else {
            self.replace(range, text);
        }
    }

    fn preedit(&mut self, range: Option<Range<usize>>, new: &str, relative: Option<Range<usize>>) {
        if new.is_empty() {
            self.cancel_composition();
            return;
        }
        self.history.typing = None;
        let (target, replaced, before) = if let Some(mark) = self.mark.take() {
            (range.unwrap_or(mark.range), mark.replaced, mark.before)
        } else {
            let target = range.unwrap_or_else(|| self.selection());
            let replaced = self.text.slice(target.clone()).into_owned();
            (target, replaced, (self.anchor, self.head))
        };
        let inserted = target.start..target.start + new.len();
        self.replace_range(target, new);
        self.set_selection(inserted.end..inserted.end);
        if let Some(selected) = relative {
            let r = from_utf16(new, selected);
            self.set_selection(inserted.start + r.start..inserted.start + r.end);
        }
        self.mark = Some(Composition {
            range: inserted,
            replaced,
            before,
        });
    }

    fn cancel_composition(&mut self) {
        if let Some(mark) = self.mark.take() {
            self.replace_range(mark.range, &mark.replaced);
            (self.anchor, self.head) = mark.before;
        }
    }

    fn settled(&self) -> Cow<'_, str> {
        let text = self.text.input();
        match &self.mark {
            None => text.into(),
            Some(mark) => {
                let (before, after) = (&text[..mark.range.start], &text[mark.range.end..]);
                [before, &mark.replaced, after].concat().into()
            }
        }
    }

    fn reset_selection(&mut self) {
        self.history.typing = None;
        self.cancel_composition();
        self.extra.clear();
        self.anchor = self.head;
    }
}

fn from_utf16(text: &str, units: Range<usize>) -> Range<usize> {
    let offset = |target| {
        let mut count = 0;
        for (i, ch) in text.char_indices() {
            if count >= target {
                return i;
            }
            count += ch.len_utf16();
        }
        text.len()
    };
    offset(units.start)..offset(units.end.max(units.start))
}

// A second line would be out of sight in a one-row field.
fn join_lines(text: &str) -> String {
    text.trim_end_matches(['\r', '\n'])
        .replace("\r\n", " ")
        .replace(['\r', '\n'], " ")
}

#[test]
fn text_pasted_into_a_one_row_field_stays_on_one_line() {
    assert_eq!(join_lines("host.example\r\n"), "host.example");
    assert_eq!(join_lines("a\r\nb\nc"), "a b c");
}

fn field_labels<'a>(
    label: &'a str,
    placeholder: &'a str,
    language: Option<Language>,
) -> (&'a str, &'a str) {
    let text = |key| language.map_or(key, |lang| translate(lang, key));
    let hint = text(placeholder);
    (if label.is_empty() { hint } else { text(label) }, hint)
}

pub(crate) struct Draft {
    pub focus: FocusHandle,
    lender: Option<FocusHandle>,
    /// An open menu has the keys. Only one element may claim the focus.
    pub menu: std::cell::Cell<bool>,
    /// Keep the end of the field free for a button that the owner draws there.
    pub button_room: std::cell::Cell<bool>,
    pub composer: Option<gladterm_plugin::Composer>,
    buffer: Buffer,
    /// A file that is only for reading, as it was in the last frame. Every edit
    /// ends in `changed`, which brings it back.
    fixed: Option<Box<Buffer>>,
    /// No Editor is around this code to open its own menu.
    alone: bool,
    suggestions: Suggestions,
    code: Option<Box<code::Code>>,
    unmarked_since_render: bool,
    /// The left button went down in this text. A file or tab that somebody
    /// drags over it selects nothing.
    pressed: bool,
    /// How far from the left edge Up and Down look for the caret. A shorter row
    /// does not change it. Everything else that moves the caret clears it.
    wanted: Option<Pixels>,
    layout: Option<TextLayout>,
    viewport: Option<Box<viewport::Viewport>>,
    /// Set while something else draws the text.
    stage: Option<stage::Staged>,
    top: Option<gpui::ListOffset>,
    last_caret: Rc<Cell<Option<Bounds<Pixels>>>>,
    scroll: ScrollHandle,
    reveal: bool,
    pane: Option<gpui::Size<Pixels>>,
    grow: bool,
    pub(crate) single_line: bool,
    /// Keep line breaks in a field of single lines, such as a commit message or
    /// replacement. It grows if its composer asks for more rows.
    pub(crate) keep_breaks: bool,
    pub(crate) path: bool,
    /// Show a button that clears the text.
    clearable: bool,
    localized: bool,
    /// A password, and whether it is shown. A button switches that.
    secret: Option<bool>,
    field_face: Face,
    /// The card below the field, if it is dark in a light theme, too.
    pub(crate) card: Option<crate::theme::UiColors>,
}

#[derive(Clone, Copy)]
pub(crate) enum TextEdit {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
}

/// Each column counts as wide as the font is high. Two neighboring rows of a line
/// hold more than the columns of one, wherever the words wrap. `width` is the room
/// for text and `height` that of the whole box.
fn fits(text: &str, width: f32, height: f32, font: f32) -> bool {
    let columns = (width / font) as usize;
    let rows = |line: &str| {
        line.width()
            .max(line.chars().count())
            .div_ceil(columns / 2)
            .max(1)
    };
    // Several characters become a line break in the box.
    let text = crate::chat_view::clean_paste(text);
    columns > 1 && text.split('\n').map(rows).sum::<usize>() as f32 * (font + 6.) + 18. <= height
}

impl Draft {
    const FIELD_PADDING: f32 = 7.;
    /// The most that a growing field takes, and what it leaves for the rest.
    const TALLEST: f32 = 200.;
    const REST: f32 = 270.;

    pub(crate) fn field_height(cx: &App) -> Pixels {
        crate::theme::ui_text(cx) + px(6. + 2. * (Self::FIELD_PADDING + 1.))
    }

    /// A one-row field in the interface font. Long text scrolls sideways.
    pub fn field(label: impl Into<String>, placeholder: impl Into<String>, cx: &App) -> Self {
        let mut field = Self::new(cx);
        field.single_line = true;
        field.composer = Some(gladterm_plugin::Composer {
            label: label.into(),
            placeholder: placeholder.into(),
            rows: 1,
            monospace: false,
            side: false,
        });
        field
    }

    /// The label and placeholder are interface keys. Resolve them on each render.
    pub(crate) fn localized(mut self) -> Self {
        self.localized = true;
        self
    }

    /// Add a button at the end of a one-row field that clears it.
    pub(crate) fn clearable(mut self) -> Self {
        self.clearable = true;
        self
    }

    /// Hide the text of a one-row field until a button shows it.
    pub(crate) fn secret(mut self) -> Self {
        self.secret = Some(false);
        self
    }

    fn hidden(&self) -> bool {
        self.secret == Some(false)
    }

    /// The text as anybody may see it. Every byte keeps its place.
    fn visible_text(&self) -> Cow<'_, str> {
        let text = self.buffer.text.input();
        if self.hidden() {
            "*".repeat(text.len()).into()
        } else {
            text.into()
        }
    }

    pub fn pane_field(placeholder: impl Into<String>, cx: &App) -> Self {
        let mut field = Self::field("", placeholder, cx);
        field.field_face = Face::Pane;
        field
    }

    /// A one-row field for hosts, commands and other terminal text.
    pub fn terminal_field(
        label: impl Into<String>,
        placeholder: impl Into<String>,
        cx: &App,
    ) -> Self {
        let mut field = Self::field(label, placeholder, cx);
        field.field_face = Face::Terminal;
        field
    }

    pub fn new(cx: &App) -> Self {
        Self {
            focus: cx.focus_handle(),
            lender: None,
            menu: Default::default(),
            button_room: Default::default(),
            composer: None,
            buffer: Buffer::default(),
            fixed: None,
            alone: false,
            suggestions: Suggestions::default(),
            code: None,
            unmarked_since_render: false,
            layout: None,
            viewport: None,
            stage: None,
            pressed: false,
            wanted: None,
            top: None,
            last_caret: Rc::default(),
            scroll: ScrollHandle::new(),
            reveal: false,
            pane: None,
            grow: false,
            single_line: false,
            keep_breaks: false,
            path: false,
            clearable: false,
            localized: false,
            secret: None,
            field_face: Face::Interface,
            card: None,
        }
    }

    pub fn text(&self) -> &str {
        self.buffer.text.input()
    }

    /// The text without what an input method is still composing.
    pub(crate) fn settled(&self) -> Cow<'_, str> {
        self.buffer.settled()
    }

    pub fn set_pane(&mut self, pane: gpui::Size<Pixels>, grow: bool) -> bool {
        self.grow = grow;
        self.reveal |= self.pane != Some(pane);
        self.pane = Some(pane);
        self.side(pane.width)
    }

    /// Whether the message box shows all of this text without scrolling.
    pub(crate) fn shows_whole(&self, text: &str, cx: &App) -> bool {
        // Without the border and the padding of the last frame.
        let width = f32::from(self.scroll.bounds().size.width) - 26.;
        let height = self.pane.map_or(0., |pane| f32::from(pane.height)) - Self::REST;
        let font = Face::Input.size(cx.global::<crate::theme::Preferences>());
        fits(text, width, height.min(Self::TALLEST), font)
    }

    fn side(&self, width: Pixels) -> bool {
        width >= px(1040.) && self.composer.as_ref().is_some_and(|c| c.side)
    }

    pub fn configure(
        &mut self,
        composer: Option<gladterm_plugin::Composer>,
        cx: &mut Context<Self>,
    ) {
        self.composer = composer;
        self.changed(cx);
    }

    pub fn composing(&self) -> bool {
        self.buffer.mark.is_some()
    }

    /// Also take the text that is typed while something else has the focus.
    pub(crate) fn lend(&mut self, lender: Option<FocusHandle>, cx: &mut Context<Self>) {
        if self.lender != lender {
            self.lender = lender;
            cx.notify();
        }
    }

    pub(crate) fn lent(&self) -> bool {
        self.lender.is_some()
    }

    /// Whether typed text belongs here. The first one from elsewhere brings the
    /// focus with it.
    fn takes(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !window.is_window_active() && !text.is_empty() {
            return false;
        }
        if self.focus.is_focused(window) {
            return true;
        }
        let lent = self.lender.as_ref().is_some_and(|f| f.is_focused(window))
            && !text.is_empty()
            && !text.contains(char::is_control);
        if lent {
            self.reset(cx);
            window.focus(&self.focus, cx);
        }
        lent
    }

    pub(crate) fn canceling_composition(&self) -> bool {
        self.unmarked_since_render || self.composing()
    }

    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.suggestions.dismiss();
        self.buffer.reset_selection();
        if let Some(code) = &mut self.code {
            code.refresh(&self.buffer.text, self.buffer.head, true, cx);
        }
        self.layout = None;
        self.wanted = None;
        self.last_caret.set(None);
        cx.notify();
    }

    pub fn insert(&mut self, text: &str, cx: &mut Context<Self>) {
        let Some(text) = self.admit(None, text) else {
            return;
        };
        self.buffer.replace(None, text);
        self.changed(cx);
    }

    /// Insert text that starts on a line of its own.
    pub fn insert_line(&mut self, text: &str, cx: &mut Context<Self>) {
        let start = self.buffer.selection().start;
        let inside = start > 0 && self.buffer.text.byte(start - 1) != b'\n';
        self.insert(&format!("{}{text}", if inside { "\n" } else { "" }), cx);
    }

    fn one_line(&self) -> bool {
        self.single_line && !self.keep_breaks
    }

    pub fn append(&mut self, text: &str, cx: &mut Context<Self>) {
        let end = self.buffer.text.len();
        if !self.buffer.text.is_empty() && self.buffer.text.byte(end - 1) != b'\n' {
            self.buffer.replace(Some(end..end), &format!("\n{text}"));
        } else {
            self.buffer.replace(Some(end..end), text);
        }
        self.changed(cx);
    }

    pub(crate) fn select_prefix(
        &mut self,
        end: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.buffer.anchor = 0;
        self.move_to(end, true, window, cx);
    }

    pub fn set_text(&mut self, text: String, cx: &mut Context<Self>) {
        let end = text.len();
        self.buffer = Buffer {
            text: Text::Input(text),
            anchor: end,
            head: end,
            ..Buffer::default()
        };
        self.changed(cx);
    }

    pub fn transform(&mut self, text: &str, cx: &mut Context<Self>) {
        self.buffer.replace_all(text);
        self.changed(cx);
    }

    /// Undo brings the text back.
    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        if !self.composing() {
            self.transform("", cx);
        }
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        if let Some(fixed) = &self.fixed {
            self.buffer = fixed.copy();
            return;
        }
        if let Some(code) = &mut self.code {
            code.refresh(&self.buffer.text, self.buffer.head, true, cx);
        } else {
            self.refresh_commands(cx);
        }
        self.layout = None;
        self.wanted = None;
        if let Some(viewport) = &mut self.viewport {
            viewport.edited(&self.buffer);
        }
        if let Some(stage) = &mut self.stage {
            stage.glyphs = None;
        }
        self.reveal = true;
        cx.notify();
    }

    // GPUI reports positions in front of LF, including inside a CRLF pair.
    fn caret_boundary(&self, index: usize) -> usize {
        let text = &self.buffer.text;
        if index > 0
            && index < text.len()
            && text.byte(index - 1) == b'\r'
            && text.byte(index) == b'\n'
        {
            index - 1
        } else {
            index
        }
    }

    fn hit(&self, p: Point<Pixels>) -> Option<usize> {
        if let Some(stage) = &self.stage {
            return Some(stage.glyphs.as_ref()?.hit(p));
        }
        let (base, layout, len) = self.layout_at(p)?;
        let index = base + layout.caret_for_position(p).unwrap_or_else(|i| i).min(len);
        Some(self.caret_boundary(self.buffer.text.floor_char_boundary(index)))
    }

    /// The end of a selection on the left or right, as it shows within one row.
    fn end_toward(&self, selection: &Range<usize>, motion: Motion) -> usize {
        let place = |at| self.position(at).map(|(point, _)| point);
        let motion = match (place(selection.start), place(selection.end)) {
            (Some(start), Some(end)) if start.y == end.y && start.x != end.x => {
                if start.x < end.x {
                    motion
                } else {
                    motion.mirrored()
                }
            }
            _ => self.buffer.arrow(motion),
        };
        if motion == Motion::Left {
            selection.start
        } else {
            selection.end
        }
    }

    fn move_to(&mut self, index: usize, extend: bool, window: &Window, cx: &mut Context<Self>) {
        self.buffer.extra.clear();
        if !extend {
            self.buffer.anchor = index;
        }
        self.buffer.head = index;
        self.suggestions.dismiss();
        self.selection_changed(window, cx);
    }

    fn move_rows(
        &mut self,
        up: bool,
        rows: usize,
        extend: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let mut target = None;
        for _ in 0..rows {
            let Some((index, wanted)) = self.vertical(up, window) else {
                break;
            };
            target = Some(wanted);
            self.wanted = target;
            if std::mem::replace(&mut self.buffer.head, index) == index {
                break;
            }
        }
        if target.is_some() {
            self.move_to(self.buffer.head, extend, window, cx);
            self.wanted = target;
        }
    }

    fn select_to(&mut self, p: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        if self.focus.is_focused(window)
            && self.buffer.mark.is_none()
            && let Some(index) = self.hit(p)
        {
            self.move_to(index, true, window, cx);
        }
    }

    pub(crate) fn has_selection(&self) -> bool {
        !self.buffer.selection().is_empty()
    }

    pub(crate) fn edit(&mut self, command: TextEdit, window: &mut Window, cx: &mut Context<Self>) {
        match command {
            TextEdit::Undo => {
                if self.buffer.undo() {
                    self.changed(cx);
                }
            }
            TextEdit::Redo => {
                if self.buffer.redo() {
                    self.changed(cx);
                }
            }
            TextEdit::SelectAll => self.select_prefix(self.buffer.text.len(), window, cx),
            TextEdit::Paste => {
                let Some(item) = cx.read_from_clipboard() else {
                    return;
                };
                if let Some(text) = item.text() {
                    if self.one_line() {
                        self.insert(&join_lines(&text), cx);
                    } else if self.code.is_some() {
                        self.buffer.paste_code(None, &text);
                        self.changed(cx);
                    } else {
                        self.insert(&text, cx);
                    }
                } else if item
                    .entries()
                    .iter()
                    .any(|entry| matches!(entry, ClipboardEntry::Image(_)))
                {
                    cx.emit(PictureRefused);
                }
            }
            TextEdit::Copy | TextEdit::Cut if self.hidden() => {}
            TextEdit::Copy | TextEdit::Cut => {
                if !self.buffer.extra.is_empty() {
                    let text = self.buffer.copy_multi();
                    if !text.is_empty()
                        && copied(ClipboardItem::new_string(text), cx)
                        && matches!(command, TextEdit::Cut)
                    {
                        self.buffer.batch(multi::Batch::Insert(""), false);
                        self.changed(cx);
                    }
                    return;
                }
                let range = self.buffer.selection();
                let (text, range) = if !range.is_empty() {
                    (self.buffer.text.slice(range.clone()).into_owned(), range)
                } else if self.code.is_some() && !self.buffer.text.is_empty() {
                    self.buffer.clipboard_line()
                } else {
                    return;
                };
                if copied(ClipboardItem::new_string(text), cx) && matches!(command, TextEdit::Cut) {
                    self.buffer.replace(Some(range), "");
                    self.changed(cx);
                }
            }
        }
    }

    fn delete(&mut self, motion: Motion, cx: &mut Context<Self>) {
        if self.buffer.delete(motion) {
            self.changed(cx);
        } else {
            self.reveal = true;
            self.folds_changed(cx);
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.buffer.mark.is_some() {
            return;
        }
        if self.suggestion_key(event, window, cx) {
            cx.stop_propagation();
            return;
        }
        let k = &event.keystroke;
        let key = k.key.as_str();
        let selection = self.buffer.selection();
        let extend = k.modifiers.shift;
        let shortcut = gpui::Modifiers::secondary_key(cx);
        let motion = motion::of(k, cfg!(target_os = "macos"));
        match (is_command(event, cx), key) {
            _ if let Some((motion, delete)) = motion => {
                if delete {
                    self.delete(motion, cx);
                } else {
                    let index = match motion {
                        Motion::Left | Motion::Right if !extend && !selection.is_empty() => {
                            self.end_toward(&selection, motion)
                        }
                        _ => (self.buffer).target(self.buffer.head, self.buffer.arrow(motion)),
                    };
                    self.move_to(index, extend, window, cx);
                }
            }
            (true, _)
                if self.code.is_some()
                    && ((key == "/" && k.modifiers == shortcut)
                        || (k.key_char.as_deref() == Some("/")
                            && k.modifiers == (shortcut | gpui::Modifiers::shift()))) =>
            {
                window.prevent_default();
                if !event.is_held
                    && self
                        .buffer
                        .toggle_comment(self.code.as_ref().unwrap().comment_language())
                {
                    self.changed(cx);
                }
            }
            (true, "z") if k.modifiers == shortcut => self.edit(TextEdit::Undo, window, cx),
            (true, _)
                if (key == "z" && k.modifiers == (shortcut | gpui::Modifiers::shift()))
                    || (key == "y" && k.modifiers == gpui::Modifiers::control()) =>
            {
                self.edit(TextEdit::Redo, window, cx)
            }
            (true, "a") => self.edit(TextEdit::SelectAll, window, cx),
            (true, "v") => self.edit(TextEdit::Paste, window, cx),
            (true, "c") => self.edit(TextEdit::Copy, window, cx),
            (true, "x") => self.edit(TextEdit::Cut, window, cx),
            (true, "home") if self.code.is_some() => self.move_to(0, extend, window, cx),
            (true, "end") if self.code.is_some() => {
                self.move_to(self.buffer.text.len(), extend, window, cx)
            }
            (false, "tab") if self.code.is_some() && k.modifiers == gpui::Modifiers::default() => {
                self.insert("\t", cx)
            }
            (false, "enter") if self.code.is_some() => {
                self.buffer.split_code_line();
                self.changed(cx);
            }
            (false, "enter") if self.one_line() => return,
            (false, "enter") => self.insert("\n", cx),
            (false, "escape") if !self.buffer.extra.is_empty() => {
                self.buffer.extra.clear();
                self.selection_changed(window, cx);
            }
            (false, "up" | "down") => {
                self.move_rows(key == "up", 1, extend, window, cx);
            }
            // Chat scrolls its messages with these keys.
            (false, "pageup" | "pagedown")
                if self.code.is_some()
                    && !k.modifiers.control
                    && !k.modifiers.alt
                    && !k.modifiers.platform =>
            {
                self.move_page(key == "pageup", extend, window, cx);
            }
            _ => return, // Ordinary text comes exclusively through EntityInputHandler.
        }
        let laid_out = self.layout.is_some()
            || self.viewport.as_ref().is_some_and(|v| !v.needs_layout())
            || self.stage.as_ref().is_some_and(|s| s.glyphs.is_some());
        if !laid_out {
            window.notify_text_input_changed(&self.focus);
        }
        cx.stop_propagation();
    }
}

impl EntityInputHandler for Draft {
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let bytes = self.buffer.text.bytes_for_utf16(r);
        *actual = Some(self.buffer.utf16(bytes.clone()));
        Some(self.buffer.text.slice(bytes).into_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.buffer.utf16(self.buffer.selection()),
            reversed: self.buffer.head < self.buffer.anchor,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.buffer.history.typing = None;
        self.wanted = None;
        self.buffer.extra.clear();
        self.buffer
            .set_selection(self.buffer.text.bytes_for_utf16(range));
        self.suggestions.dismiss();
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.buffer.text.utf16(self.buffer.text.len()))
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.buffer
            .mark
            .as_ref()
            .map(|m| self.buffer.utf16(m.range.clone()))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // GPUI X11 unmarks before mouse-down on an active composition.
        // Only a separate IME commit should include that text in a review.
        self.unmarked_since_render |= self.composing();
        self.buffer.cancel_composition();
        window.notify_text_input_changed(&self.focus);
        self.changed(cx);
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.takes(text, window, cx) {
            return;
        }
        let bytes = range.map(|r| self.buffer.text.bytes_for_utf16(r));
        match self.admit(bytes.as_ref(), text) {
            Some(text) => self.buffer.input(bytes, text),
            None => self.buffer.cancel_composition(),
        }
        window.notify_text_input_changed(&self.focus);
        self.changed(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.takes(text, window, cx) {
            return;
        }
        let bytes = range.map(|r| self.buffer.text.bytes_for_utf16(r));
        crate::observe_preedit(text, cx);
        self.buffer.preedit(bytes, text, selected);
        window.notify_text_input_changed(&self.focus);
        self.changed(cx);
    }

    fn bounds_for_range(
        &mut self,
        r: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let index = self.buffer.text.bytes_for_utf16(r).start;
        if let Some(glyphs) = self.stage.as_ref().and_then(|stage| stage.glyphs.as_ref()) {
            return Some(glyphs.caret(index));
        }
        if let Some((origin, height)) = self.position(index) {
            return Some(Bounds::new(origin, size(px(2.), height)));
        }
        // XIM can ask synchronously before the next layout.
        self.last_caret.get().or(Some(bounds))
    }

    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let index = self.hit(p)?;
        Some(self.buffer.utf16(0..index).end)
    }
}

impl Draft {
    fn input_events(
        input: gpui::Stateful<gpui::Div>,
        cx: &Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        input
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, w, cx| {
                    w.prevent_default();
                    if !this.canceling_composition() {
                        w.focus(&this.focus, cx);
                        if !this.has_selection()
                            && let Some(i) = this.hit(event.position)
                        {
                            this.move_to(i, false, w, cx);
                        }
                        let selected = this.has_selection();
                        let fixed = this.fixed.is_some();
                        let actions = crate::context_menu::Actions::new(
                            event.position,
                            vec![
                                ("Cut", "Ctrl+X", selected.then_some(TextEdit::Cut)),
                                ("Copy", "Ctrl+C", selected.then_some(TextEdit::Copy)),
                                ("Paste", "Ctrl+V", Some(TextEdit::Paste)),
                                (
                                    "Select all",
                                    "Ctrl+A",
                                    (!this.buffer.text.is_empty()).then_some(TextEdit::SelectAll),
                                ),
                            ]
                            .into_iter()
                            .filter(|(name, ..)| !fixed || !matches!(*name, "Cut" | "Paste"))
                            .collect(),
                        );
                        let own = this.code.is_some() && !this.alone;
                        crate::tabs::input_menu::open(own, actions, w, cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.pressed = true;
                    window.focus(&this.focus, cx);
                    if this.buffer.mark.is_none()
                        && let Some(index) = this.hit(event.position)
                    {
                        if this.code.is_some()
                            && let Some((_, layout, _)) = this.layout_at(event.position)
                            && event.position.x
                                < layout.bounds().left() - this.scroll.offset().x - code::NUMBERS
                            && event.position.y >= layout.bounds().top()
                            && event.position.y < layout.bounds().bottom()
                        {
                            let left = layout.bounds().left() - this.scroll.offset().x;
                            if event.position.x >= left - code::ARROW
                                && this
                                    .position(this.buffer.whole_line(index).start)
                                    .is_some_and(|(p, h)| {
                                        (p.y..p.y + h).contains(&event.position.y)
                                    })
                                && this.toggle_fold(index, window, cx)
                            {
                                return;
                            }
                            let line = this.buffer.whole_line(index);
                            this.buffer.anchor = line.end;
                            this.move_to(line.start, true, window, cx);
                        } else if this.code.is_some() && event.modifiers.alt {
                            this.buffer.toggle_cursor(index);
                            this.selection_changed(window, cx);
                        } else if (this.code.is_some() || this.stage.is_some())
                            && event.click_count == 2
                            && !event.modifiers.shift
                        {
                            let word = this.buffer.text.word(index);
                            this.buffer.anchor = word.start;
                            this.move_to(word.end, true, window, cx);
                        } else {
                            this.move_to(index, event.modifiers.shift, window, cx);
                        }
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                this.pressed &= event.dragging();
                if this.pressed && !(event.modifiers.alt && this.code.is_some()) {
                    this.select_to(event.position, window, cx);
                }
            }))
            .capture_any_mouse_up(cx.listener(|this, _, _, _| this.pressed = false))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.pressed = false),
            )
    }
}

impl Render for Draft {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.unmarked_since_render = false;
        if self.stage.is_some() {
            return self.render_stage(cx);
        }
        let mut theme = *crate::theme::Theme::get(cx);
        if let Some(card) = self.card.filter(|_| theme.input.is_light()) {
            theme.input = crate::theme::Color(card.control);
            theme.accent = crate::theme::Color(card.accent);
        }
        let light = theme.input.is_light();
        let marker = if light && theme.accent.is_light() {
            theme.accent.mix(crate::theme::Color(0x082439), 65).0
        } else {
            theme.accent.0
        };
        let prefs = cx.global::<crate::theme::Preferences>();
        if self.code.is_some() {
            let font = px(Face::Editor.size(prefs));
            let gutter = code::gutter_width(
                self.line_count(),
                prefs.editor_family.clone(),
                font,
                window.text_system(),
            );
            return self.render_file(
                viewport::Style {
                    gutter,
                    face: Face::Editor.font(prefs),
                    font,
                    line: font + px(6.),
                    nowrap: !prefs.editor_wrap,
                    marker: prefs.code().cursor.0,
                },
                window,
                cx,
            );
        }
        let buf = &self.buffer;
        let editor = self.composer.as_ref();
        let viewport = self.pane.unwrap_or_else(|| window.viewport_size());
        let side = self.side(viewport.width);
        let path = self.path;
        let single = self.single_line;
        let rows = editor.map_or(3, |c| c.rows);
        let lines = if single { self.line_count() } else { 1 };
        let rows = if single {
            // Grow with the lines up to the requested height, usually one row.
            rows.min(u8::try_from(lines).unwrap_or(u8::MAX))
        } else {
            rows
        };
        let choices = self.suggestions.visible_rows(viewport.height);
        let menu_height = if choices == 0 {
            px(0.)
        } else {
            px(16. + 32. * choices as f32)
        };
        let face = if self.grow {
            Face::Input
        } else if editor.is_some_and(|c| c.monospace) {
            Face::Terminal
        } else {
            self.field_face
        };
        let font = face.size(prefs);
        let line = font + 6.;
        // The outer height includes both borders and both padding edges.
        let padding = if rows == 1 { Self::FIELD_PADDING } else { 8. };
        let inset = 2. * (padding + 1.);
        let space = (viewport.height - px(Self::REST) - menu_height).max(px(inset + line));
        let height = px(inset + line * f32::from(rows)).min(space);
        // A trailing space reserves one caret box on the last (possibly empty) line.
        let text = if path && !buf.text.is_empty() {
            // Path overflow should only measure the visible path. The right
            // padding leaves room for the caret at the end.
            buf.text.input().to_owned()
        } else {
            format!("{} ", self.visible_text())
        };
        let styled = {
            let highlight = if let Some(mark) = &buf.mark {
                Some((
                    mark.range.clone(),
                    HighlightStyle {
                        color: Some(rgb(marker).into()),
                        underline: Some(gpui::UnderlineStyle {
                            thickness: px(1.),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                ))
            } else {
                self.has_selection()
                    .then(|| (buf.selection(), selection_highlight(light)))
            };
            prefs.input_text(crate::views::mark_directions(&text).into_owned(), highlight)
        };
        let layout = styled.layout().clone();
        self.layout = Some(layout.clone());
        let index = buf.head;
        let focus = self.focus.clone();
        let lender = self.lender.clone();
        let entity = cx.entity();
        let scroll = self.scroll.clone();
        let reveal = std::mem::take(&mut self.reveal);
        let drawn = scroll.offset().x;
        let clipped = path && scroll.max_offset().x > px(0.);
        let at_end = index == buf.text.len();
        let last_caret = self.last_caret.clone();
        let cursor = canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                let typed_in = lender
                    .filter(|lender| lender.is_focused(window))
                    .unwrap_or_else(|| focus.clone());
                window.handle_input(&typed_in, ElementInputHandler::new(bounds, entity), cx);
                let active = focus.is_focused(window);
                if (active || single)
                    && let Some(origin) = layout.position_for_index(index)
                {
                    let caret = Bounds::new(origin, size(px(2.), layout.line_height()));
                    let view = scroll.bounds();
                    if active {
                        window.paint_quad(fill(caret, rgb(marker)));
                    }
                    if last_caret.replace(Some(caret)) != Some(caret) {
                        window.invalidate_character_coordinates();
                    }
                    if path && (!active || at_end) {
                        // Follow the final component through pane resizes, but
                        // leave Home, selection and editing free to reveal the caret.
                        let end = -scroll.max_offset().x;
                        let mut offset = scroll.offset();
                        if offset.x != end {
                            offset.x = end;
                            scroll.set_offset(offset);
                            window.request_animation_frame();
                        } else if clipped != (end < px(0.)) || drawn != end {
                            window.request_animation_frame();
                        }
                    } else if reveal {
                        let beside = if single { px(6.) } else { px(0.) };
                        let mut by = stage::nudge(
                            view,
                            caret.extend(Edges {
                                left: beside,
                                right: beside,
                                ..Default::default()
                            }),
                        );
                        if !single {
                            by.x = px(0.);
                        }
                        if by != Point::default() {
                            scroll.set_offset(scroll.offset() + by);
                            window.request_animation_frame();
                        }
                    }
                } else {
                    last_caret.set(None);
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        let (label, placeholder) = editor.map_or_else(
            || (tr("Editor"), ""),
            |c| {
                field_labels(
                    &c.label,
                    &c.placeholder,
                    self.localized.then(Language::current),
                )
            },
        );
        let input = div()
            .id("draft")
            .role(if self.hidden() {
                gpui::Role::PasswordInput
            } else if single {
                gpui::Role::TextInput
            } else {
                gpui::Role::MultilineTextInput
            })
            .aria_label(label.to_owned())
            .when(window.is_a11y_active(), |s| {
                let caret = Some(buf.head);
                let text = crate::speech::Text::field(&self.visible_text(), caret, buf.selection());
                s.a11y_synthetic_children(move |tree| text.expose(tree))
                    .when(editor.is_some(), |s| {
                        s.aria_placeholder(crate::platform::shortcuts::words(
                            placeholder.to_owned(),
                        ))
                    })
            })
            .when(!self.menu.get(), |s| s.track_focus(&self.focus))
            .track_scroll(&self.scroll)
            .when(side, |s| s.flex_1().min_h_0())
            .when(!side, |s| {
                if self.grow {
                    // Let GPUI measure actual wrapped text, including preedit.
                    // Keep the transcript visible and scroll long drafts locally.
                    s.min_h(height)
                        .max_h(space.min(px(Self::TALLEST)).max(height))
                } else {
                    s.h(height)
                }
            })
            .font(face.font(prefs))
            .w_full()
            .overflow_y_scroll()
            .text_size(px(font))
            .line_height(px(line))
            .text_color(rgb(theme.input.ink(0xe5edfa)))
            .bg(rgb(theme.input.0))
            .border_1()
            .border_color(if self.grow && self.focus.is_focused(window) {
                gpui::rgba((marker << 8) | 0x99)
            } else {
                rgb(0x334457)
            })
            .rounded_md()
            .px_3()
            .when(self.button_room.get(), |s| s.pr(px(30.)))
            .py(px(padding))
            .cursor_text()
            .whitespace_normal()
            .when(self.grow, |s| s.flex().flex_col())
            .when(single, |s| {
                s.flex()
                    .flex_row()
                    .py_0()
                    // Centered text would start above the reachable top.
                    .map(|s| {
                        if lines > usize::from(rows) {
                            s.items_start()
                        } else {
                            s.items_center()
                        }
                    })
                    .whitespace_nowrap()
                    .overflow_x_scroll()
            })
            .when(clipped && !self.focus.is_focused(window), |s| {
                s.tooltip(crate::tabs::tip(buf.text.input().to_owned()))
            })
            .map(|s| Self::input_events(s, cx))
            .child(
                div()
                    .relative()
                    .map(|s| {
                        if single && !buf.text.is_empty() {
                            s.flex_none()
                        } else {
                            s.w_full()
                        }
                    })
                    // Auto margins center a short draft but leave the top
                    // reachable once wrapped text exceeds the viewport.
                    .when(self.grow, |s| s.flex_none().my(gpui::auto()))
                    .child(styled)
                    .when(editor.is_some() && buf.text.is_empty(), |s| {
                        s.child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .right_0()
                                .truncate()
                                .text_color(rgb(if light { 0x536779 } else { 0x899cb5 }))
                                .child(placeholder.to_owned()),
                        )
                    })
                    .child(cursor),
            )
            .when(clipped && !self.focus.is_focused(window), |s| {
                s.child(
                    div()
                        .absolute()
                        .top_0()
                        // It stays at the edge while the text is scrolled.
                        .left(-self.scroll.offset().x)
                        .h_full()
                        .pl_3()
                        .flex()
                        .items_center()
                        .bg(rgb(theme.input.0))
                        .child("…"),
                )
            });
        let extra = if let Some(shown) = self.secret {
            Some(if shown {
                (tr("Hide password"), crate::icon!("eye-off", 14.))
            } else {
                (tr("Show password"), crate::icon!("eye", 14.))
            })
        } else {
            (self.clearable).then(|| (tr("Clear"), crate::icon!("x", 14.)))
        };
        let input = if let Some((label, icon)) = extra {
            let ui = theme.ui();
            // The button has its own room, so that text never runs under it.
            div()
                .flex()
                .items_center()
                .bg(rgb(theme.input.0))
                .border_1()
                .border_color(rgb(0x334457))
                .rounded_md()
                .child(input.border_0().h(height - px(2.)).flex_1().min_w_0())
                .when(!buf.text.is_empty() || self.secret.is_some(), |s| {
                    s.child(
                        crate::button::button("field-button", label)
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(22.))
                            .mr_1()
                            .rounded_md()
                            .text_color(rgb(if light { 0x536779 } else { 0x899cb5 }))
                            .hover(|s| s.bg(rgb(ui.hover)).text_color(rgb(ui.text)))
                            .tooltip(crate::tabs::tip(label))
                            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                            .on_click(cx.listener(|this, _, w, cx| {
                                if let Some(shown) = &mut this.secret {
                                    *shown = !*shown;
                                    cx.notify();
                                } else {
                                    this.clear(w, cx);
                                }
                            }))
                            .child(icon),
                    )
                })
                .into_any_element()
        } else {
            input.into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .when(side, |s| s.flex_1())
            .when_some(self.suggestion_panel(choices, cx), |s, menu| s.child(menu))
            .child(input)
            .children(crate::scrollbar::vertical(&self.scroll, cx))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_placeholder_and_spoken_label_follow_the_language() {
        let hint = "Filter names";
        let labels = |language| field_labels("", hint, language);
        assert_eq!(labels(Some(Language::En)), (hint, hint));
        assert_eq!(
            labels(Some(Language::De)),
            ("Namen filtern", "Namen filtern")
        );
        assert_eq!(labels(None), (hint, hint));
    }

    #[test]
    fn double_click_respects_identifiers_graphemes_and_path_separators() {
        let text = "src/foo_bar2.rs\r\n  中文，cafe\u{301}-👩‍💻!";
        for (needle, expected) in [
            ("src", "src"),
            ("/", "/"),
            ("_", "foo_bar2"),
            ("2", "foo_bar2"),
            (".", "."),
            ("rs", "rs"),
            ("  ", "  "),
            ("文", "中文"),
            ("，", "，"),
            ("\u{301}", "cafe\u{301}"),
            ("💻", "👩‍💻"),
            ("!", "!"),
        ] {
            assert_eq!(&text[word_at(text, text.find(needle).unwrap())], expected);
        }
    }

    #[test]
    fn empty_transform_preserves_the_draft_and_earlier_edits_for_undo() {
        let mut b = Buffer::default();
        b.replace(None, "original");
        b.replace_all("/upper ");
        b.replace_all("");
        assert!(b.text.is_empty());
        assert!(b.undo());
        assert_eq!(b.text.input(), "/upper ");
        assert!(b.undo());
        assert_eq!(b.text.input(), "original");
    }

    #[test]
    fn preedit_replaces_selection_after_astral_character() {
        let mut b = Buffer::default();
        b.replace(None, "台🙂abc!");
        b.set_selection(from_utf16(b.text.input(), 3..6));
        b.preedit(None, "ni", Some(2..2));
        assert_eq!(b.text.input(), "台🙂ni!");
        assert_eq!(b.utf16(b.selection()), 5..5);
        b.preedit(None, "nihao", None);
        b.replace(None, "你好");
        assert_eq!(b.text.input(), "台🙂你好!");
        assert_eq!(b.utf16(b.selection()), 5..5);
        assert!(b.mark.is_none());
    }

    #[test]
    fn a_text_fits_only_if_every_row_does() {
        // Nine rows of 20 columns, which can be half empty.
        let fits_here = |text: &str| fits(text, 280., 200., 14.);
        for (text, most) in [("a", 90_usize), ("字", 45), ("a\n", 9), ("a\r\u{2028}", 5)] {
            // The box drops line breaks at the end.
            let text = |n| format!("{}b", text.repeat(n - 1));
            assert!(fits_here(&text(most)), "{most}");
            assert!(!fits_here(&text(most + 1)), "{most}");
        }
        assert!(!fits_here(&"WWWWWWWWWWW ".repeat(15)));
        let text = "a".repeat(80);
        assert!(fits_here(&text));
        // A narrow pane, a low one, a large font and a box without a frame.
        assert!(!fits(&text, 140., 200., 14.));
        assert!(!fits(&text, 280., 100., 14.));
        assert!(!fits(&text, 280., 200., 28.));
        assert!(!fits(&text, -26., 200., 14.));
    }

    #[test]
    fn preedit_is_not_part_of_the_settled_text() {
        let mut b = Buffer::default();
        b.replace(None, "A🙂Z");
        b.set_selection(1..5);
        b.preedit(None, "ni", None);
        b.preedit(None, "nihao", None);
        assert_eq!((b.text.input(), &*b.settled()), ("AnihaoZ", "A🙂Z"));
        b.replace(None, "你好");
        assert_eq!(b.settled(), "A你好Z");
    }

    #[test]
    fn cancelled_preedit_restores_selected_text() {
        let mut b = Buffer::default();
        b.replace(None, "A🙂Z");
        b.set_selection(1..5);
        b.preedit(None, "ni", None);
        b.preedit(None, "nihao", None);
        b.preedit(None, "", None);
        assert_eq!(b.text.input(), "A🙂Z");
        assert_eq!(b.selection(), 1..5);
    }

    #[test]
    fn backspace_removes_one_grapheme_and_reset_cancels_only_preedit() {
        let mut b = Buffer::default();
        b.replace(None, "Cafe\u{301}👩‍💻");
        b.anchor = b.previous();
        b.replace(None, "");
        assert_eq!(b.text.input(), "Cafe\u{301}");
        b.preedit(None, "pin", None);
        b.reset_selection();
        assert_eq!(b.text.input(), "Cafe\u{301}");
        b.anchor = b.previous();
        b.replace(None, "");
        assert_eq!(b.text.input(), "Caf");
    }
}
