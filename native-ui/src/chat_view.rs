//! A read-only projection of a validated plugin document. Text positions refer
//! to this document only. Neither wrapping nor inline controls create PTY cells.
mod adapter;
mod buttons;
mod chat;
#[path = "editor.rs"]
mod editor;
mod form;
mod layout;
mod links;
mod original;
pub(crate) use adapter::PermissionKeys;
pub(crate) use form::{FormView, Lookup};
pub(crate) use original::OriginalPrompt;
pub(crate) use pictures::lasting_folder;
mod paint;
mod patches;
mod pictures;
mod sections;
mod twice;
pub(crate) mod unread;
use crate::speech::Spoken;
use buttons::{Control, Cursor};
use gladterm_plugin::{Composer, Section, SectionKind};
use layout::{Layout, Place, Row};

use crate::i18n::tr;
use crate::{
    Client,
    platform::transcript::picture::Picture,
    worker::{
        Block, Conversation,
        rich::{self, Gutter, Ink, Line, Marker, Slot},
    },
};
pub(crate) use editor::{
    Column, Draft, Folding, Found, PictureRefused, Snapshot, Stage, TextEdit, near_column,
    splits_operator,
};
use gpui::{
    App, Bounds, Context, Div, Entity, FocusHandle, FontWeight, HighlightStyle, ListAlignment,
    ListOffset, ListState, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point,
    SharedString, StyledText, TextLayout, Window, div, list, point, prelude::*, px, rgb,
};
use std::{borrow::Cow, cell::Cell, ops::Range, rc::Rc, time::Instant};
use unicode_general_category::{GeneralCategory, get_general_category};

// Persian words and combined emoji need these between two characters.
const JOIN: char = '\u{200d}';
const JOIN_LETTERS: char = '\u{200c}';

// Scotland's flag is a black flag followed by invisible tags that spell gbsct.
const FLAG: char = '\u{1f3f4}';

/// Count the tags after a black flag, but only if they complete a region code.
/// Longer or unfinished runs could hide text.
fn flag_tags(rest: impl Iterator<Item = char>) -> usize {
    let mut count = 0;
    for ch in rest {
        match ch {
            '\u{e0030}'..='\u{e0039}' | '\u{e0061}'..='\u{e007a}' if count < 7 => count += 1,
            '\u{e007f}' if count > 2 => return count + 1,
            _ => break,
        }
    }
    0
}

/// Fonts can draw private-use icons, emoji newer than our Unicode tables and
/// a few format characters, such as Arabic number signs. Those count as visible.
fn invisible(ch: char) -> bool {
    use GeneralCategory::*;
    match get_general_category(ch) {
        Control | LineSeparator | ParagraphSeparator | SpaceSeparator => true,
        Format => !matches!(
            ch,
            '\u{600}'..='\u{605}'
                | '\u{6dd}'
                | '\u{70f}'
                | '\u{890}'..='\u{891}'
                | '\u{8e2}'
                | '\u{110bd}'
                | '\u{110cd}'
                | '\u{13430}'..='\u{1343f}'
        ),
        // Reserved for invisible characters, or never assigned to any.
        Unassigned => {
            matches!(
                ch,
                '\u{2065}' | '\u{fdd0}'..='\u{fdef}' | '\u{fff0}'..='\u{fff8}' | '\u{e0000}'..='\u{e0fff}'
            ) || u32::from(ch) & 0xfffe == 0xfffe
        }
        _ => false,
    }
}

/// The longest message that Chat sends.
pub(crate) const MAX_MESSAGE: usize = 65536;

pub fn check_paste(text: &str, multiline: bool) -> Result<(), &'static str> {
    if text.len() > MAX_MESSAGE {
        return Err("Enter a non-empty message up to 64 KiB.");
    }
    // Only checked multiline prompts get interior LF. Never add a
    // terminator or pass an embedded bracketed-paste terminator.
    if multiline && text.ends_with('\n') {
        return Err("Remove the trailing newline before reviewing your prompt.");
    }
    let mut chars = text.chars();
    let mut valid = !text.is_empty();
    while valid && let Some(ch) = chars.next() {
        if ch == FLAG {
            let tags = flag_tags(chars.clone());
            chars.by_ref().take(tags).for_each(drop);
        }
        valid =
            matches!(ch, ' ' | JOIN | JOIN_LETTERS) || (multiline && ch == '\n') || !invisible(ch);
    }
    if !valid {
        return Err(if multiline {
            "Remove controls and invisible separators before pasting."
        } else {
            "Use one printable line. Remove newlines, controls and invisible separators."
        });
    }
    Ok(())
}

/// Text copied from web pages and terminals often carries no-break spaces, color
/// codes and other characters nobody can see. Keep what check_paste accepts,
/// including everything visible, and drop the rest.
pub fn clean_paste(text: &str) -> String {
    use GeneralCategory::*;
    let normalized = text.replace("\r\n", "\n");
    let mut out = String::with_capacity(normalized.len());
    let mut chars = normalized.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\n' | '\r' | '\u{85}' => out.push('\n'),
            '\t' => out.push_str("    "),
            JOIN | JOIN_LETTERS if out.ends_with(|c: char| !c.is_ascii()) => out.push(ch),
            FLAG => {
                out.push(ch);
                let tags = flag_tags(chars.clone());
                out.extend(chars.by_ref().take(tags));
            }
            // Remove a whole CSI sequence, or its visible tail would remain.
            '\x1b' if chars.next_if_eq(&'[').is_some() => {
                while chars.next_if(|c| matches!(c, ' '..='?')).is_some() {}
                chars.next_if(|c| matches!(c, '@'..='~'));
            }
            _ => match get_general_category(ch) {
                LineSeparator | ParagraphSeparator => out.push('\n'),
                SpaceSeparator => out.push(' '),
                _ if invisible(ch) => {}
                _ => out.push(ch),
            },
        }
    }
    out.truncate(out.trim_end_matches('\n').len());
    // An invisible first character must not turn a message into a command.
    if out.starts_with(['!', '/']) && !text.starts_with(['!', '/']) {
        return text.to_owned();
    }
    out
}

pub(crate) type Span = (Range<usize>, HighlightStyle);

/// Lay the styles of `top` over those of `base`. Both are sorted and disjoint.
/// `gpui::combine_highlights` does not define which style wins.
pub(crate) fn over(
    base: impl IntoIterator<Item = Span>,
    top: impl IntoIterator<Item = Span>,
) -> Vec<Span> {
    let mut out = Vec::new();
    let mut base = base.into_iter().filter(|(range, _)| !range.is_empty());
    let mut next = base.next();
    for (range, style) in top {
        let mut at = range.start;
        while let Some((below, old)) = next.take_if(|(below, _)| below.start < range.end) {
            let end = if below.start < range.start {
                let end = below.end.min(range.start);
                out.push((below.start..end, old));
                end
            } else {
                if at < below.start {
                    out.push((at..below.start, style));
                }
                at = below.end.min(range.end);
                out.push((below.start..at, old.highlight(style)));
                at
            };
            next = if end < below.end {
                Some((end..below.end, old))
            } else {
                base.next()
            };
        }
        if at < range.end {
            out.push((at..range.end, style));
        }
    }
    out.extend(next);
    out.extend(base);
    out
}

#[test]
fn the_upper_style_wins_wherever_two_overlap() {
    let ink = |color| HighlightStyle {
        color: Some(rgb(color).into()),
        ..Default::default()
    };
    let (word, mark) = (ink(1), ink(2));
    let base = [(0..4, word), (6..9, word), (9..12, word)];
    let top = [(2..7, mark), (8..9, mark), (14..15, mark)];
    let expected = [
        (0..2, word),
        (2..4, mark),
        (4..6, mark),
        (6..7, mark),
        (7..8, word),
        (8..9, mark),
        (9..12, word),
        (14..15, mark),
    ];
    assert_eq!(over(base.clone(), top), expected);
    assert_eq!(over(base.clone(), []), base);
}

pub(crate) fn selection_highlight(light: bool) -> HighlightStyle {
    HighlightStyle {
        background_color: Some(rgb(0x346490).into()),
        color: light.then(|| rgb(0xffffff).into()),
        ..Default::default()
    }
}

fn selected_text(text: String, selected: Range<usize>, light: bool) -> StyledText {
    StyledText::new(text)
        .with_highlights((!selected.is_empty()).then(|| (selected, selection_highlight(light))))
}

#[derive(Debug, PartialEq)]
enum Fragment {
    Text,
    Marker(Marker),
    Slot(Slot),
}

/// What draws a text. Its links are a part of it.
fn fragments(block: &Block, marks: &[(Range<usize>, Ink)]) -> Vec<(Range<usize>, Fragment)> {
    let mut result = Vec::new();
    let mut end = 0;
    // Markdown markers precede all prose and links in a paragraph.
    for (range, ink) in marks {
        let part = match ink {
            Ink::Marker(marker) => Fragment::Marker(*marker),
            Ink::Slot(slot) => Fragment::Slot(*slot),
            _ => break,
        };
        if end < range.start {
            result.push((end..range.start, Fragment::Text));
        }
        result.push((range.clone(), part));
        end = range.end;
    }
    if end < block.text.len() {
        result.push((end..block.text.len(), Fragment::Text));
    }
    result
}

/// The text closest to a point, with its start and its place. Text that was not
/// drawn has none and is skipped.
fn nearest(
    spans: &[(usize, TextLayout)],
    p: Point<Pixels>,
) -> Option<(usize, &TextLayout, Bounds<Pixels>)> {
    let drawn = spans
        .iter()
        .filter_map(|(start, layout)| Some((*start, layout, layout.drawn_bounds()?)));
    drawn.min_by_key(|(_, _, b)| {
        let dy = (b.top() - p.y).max(p.y - b.bottom()).max(px(0.));
        let dx = (b.left() - p.x).max(p.x - b.right()).max(px(0.));
        (dy, dx)
    })
}

#[test]
fn text_that_was_not_drawn_takes_no_click() {
    let spans = [(0, StyledText::new("1.").layout().clone())];
    assert!(nearest(&spans, point(px(1.), px(1.))).is_none());
}

fn paragraph(style: &str, prefs: &crate::theme::Preferences) -> Div {
    let code = matches!(style, "added" | "removed" | "code");
    let face = if code {
        crate::fonts::Face::Terminal
    } else {
        crate::fonts::Face::Chat
    };
    let body = face.size(prefs);
    let row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .w_full()
        .flex_none()
        .min_h(px(24.))
        .line_height(px(body + 9.))
        .font(face.font(prefs))
        .text_size(px(body))
        .text_color(rgb(0xd0dbe9))
        .px_3()
        .py_1()
        .rounded_md();
    match style {
        "title" => row
            .pb_3()
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(0xf2f6ff)),
        "label" => row
            .pt_4()
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(0x92a8c7)),
        "accent" => row
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(crate::SKY))
            .bg(rgb(0x113551)),
        "added" => row.text_color(rgb(0x94e9c2)).bg(rgb(0x153630)),
        "removed" => row.text_color(rgb(0xffacb3)).bg(rgb(0x38232e)),
        "code" => row.text_color(rgb(0xb6c8e3)),
        _ => row,
    }
}

type Position = (usize, usize); // visible row index, UTF-8 byte in its block

// The ellipsis stands for the whole omitted suffix, regardless of its byte length.
fn status_byte(text: &str, shown: &str, index: usize) -> usize {
    if text != shown && index >= shown.strip_suffix('…').unwrap_or(shown).len() {
        text.len()
    } else {
        index
    }
}

fn status_click(text: &str, (row, at): Position, count: usize) -> Selection {
    use unicode_segmentation::UnicodeSegmentation;
    let range = match count {
        1 => at..at,
        2 => text
            .split_word_bound_indices()
            .rfind(|(start, _)| *start <= at)
            .map_or(at..at, |(start, word)| start..start + word.len()),
        _ => 0..text.len(),
    };
    Selection {
        anchor: (row, range.start),
        head: (row, range.end),
    }
}

#[derive(Clone)]
enum Source {
    Message(usize, Rc<Layout>),
    Status(Rc<Vec<SharedString>>),
}

#[derive(Clone, Copy)]
struct Selection {
    anchor: Position,
    head: Position,
}

impl Selection {
    /// The selection after an update that leaves every selected row as it was.
    /// The rows can move when older ones go away.
    fn after(&self, old: (&[Block], &Layout), new: (&[Block], &Layout)) -> Option<Self> {
        let moved = |(row, byte): Position| {
            let row = match old.1.place(old.0, row) {
                Some(place) => new.1.find(new.0, &place)?,
                None => row,
            };
            Some((row, byte))
        };
        let next = Self {
            anchor: moved(self.anchor)?,
            head: moved(self.head)?,
        };
        let rows = |s: &Self| s.anchor.0.min(s.head.0)..s.anchor.0.max(s.head.0) + 1;
        let (before, after) = (rows(self), rows(&next));
        (before.len() == after.len()
            && after.end <= new.1.len(new.0.len())
            && before.zip(after).all(|(a, b)| {
                match (old.1.visible(old.0, a), new.1.visible(new.0, b)) {
                    (Some(a), Some(b)) => layout::same_text(a, b),
                    (a, b) => a.is_none() && b.is_none(),
                }
            }))
        .then_some(next)
    }

    fn within(&self, row: usize, span: Range<usize>) -> Range<usize> {
        let local = |(i, offset): Position| {
            if i < row {
                0
            } else if i > row {
                span.len()
            } else {
                offset.clamp(span.start, span.end) - span.start
            }
        };
        local(self.anchor.min(self.head))..local(self.anchor.max(self.head))
    }

    fn status_text(&self, rows: &[SharedString]) -> Option<String> {
        let (first, start) = self.anchor.min(self.head);
        let (last, end) = self.anchor.max(self.head);
        let mut text = String::new();
        for (i, row) in rows.get(first..=last)?.iter().enumerate() {
            if i > 0 {
                text.push('\n');
            }
            let from = if i == 0 { start } else { 0 };
            let to = if first + i == last { end } else { row.len() };
            text.push_str(row.get(from..to)?);
        }
        Some(text)
    }

    // A counter or spinner before the selection can change its byte offset.
    fn keep_status(&mut self, rows: &[SharedString], text: &str) -> bool {
        if self.status_text(rows).as_deref() == Some(text) {
            return true;
        }
        let row = self.anchor.0;
        if row != self.head.0 || text.is_empty() {
            return false;
        }
        let Some(line) = rows.get(row) else {
            return false;
        };
        let Some(start) = line.find(text) else {
            return false;
        };
        if line.rfind(text) != Some(start) {
            return false;
        }
        let end = start + text.len();
        (self.anchor.1, self.head.1) = if self.anchor < self.head {
            (start, end)
        } else {
            (end, start)
        };
        true
    }

    /// Name the speakers when the selection covers more than one message.
    /// Text from a single message stays exact, such as a command or code.
    fn text(&self, blocks: &[Block], layout: &Layout, agent: Option<&str>) -> String {
        if self.anchor == self.head {
            return String::new();
        }
        let start = self.anchor.0.min(self.head.0);
        let end = self.anchor.0.max(self.head.0);
        let mut parts: Vec<(Option<usize>, Vec<Cow<str>>)> = Vec::new();
        for row in start..=end {
            let Row::Text { section, .. } = layout.row(row) else {
                continue;
            };
            let block = layout.visible(blocks, row).unwrap();
            let range = self.within(row, 0..block.text.len());
            // A drag can end at the very start of the next message.
            let inside = parts.last().is_some_and(|(last, _)| *last == section);
            let outside = range.is_empty() && !block.text.is_empty() && !inside;
            if block.style == "separator" || outside {
                continue;
            }
            let mut line = Cow::from(&block.text[range]);
            // A row of a table stays one line, also with line breaks in a cell.
            if block.style.starts_with("table") && line.contains('\n') {
                line = line.replace('\n', " ").into();
            }
            match parts.last_mut() {
                Some((last, lines)) if *last == section => lines.push(line),
                _ => parts.push((section, vec![line])),
            }
        }
        let agent = agent.filter(|_| parts.len() > 1);
        let texts = parts.iter().map(|(section, lines)| {
            let text = lines.join("\n");
            let id = section.map_or("", |i| layout.sections[i].id.as_str());
            match agent {
                Some(_) if id.starts_with("user-") => format!("{}:\n{text}", tr("You")),
                Some(agent) if id.starts_with("message-") => format!("{agent}:\n{text}"),
                _ => text,
            }
        });
        let gap = if agent.is_some() { "\n\n" } else { "\n" };
        texts.collect::<Vec<_>>().join(gap)
    }
}

/// Rows below the top at which Chat asks for earlier ones.
const NEAR_TOP: usize = 40;

/// What a hidden Chat remembers of its conversation.
struct Kept {
    pages: usize,
    unread: usize,
    /// The first row on screen and how far it is scrolled. None at the end.
    top: Option<(Place, Pixels)>,
    selection: Option<KeptSelection>,
    views: Vec<layout::KeptView>,
}

struct KeptSelection {
    anchor: (Place, usize),
    head: (Place, usize),
    text: String,
}

#[derive(Clone, Copy, PartialEq)]
enum EditorMode {
    Hidden,
    Local,
}

#[derive(Default)]
struct Unread {
    count: usize,
    /// How many of them Chat took out of the last document.
    gone: usize,
    first: Option<usize>,
}

impl Unread {
    fn shown(&self) -> usize {
        self.count.saturating_sub(self.gone)
    }

    /// A message of the document that comes next does not show.
    fn lose(&mut self, section: usize) {
        match &mut self.first {
            Some(first) if section < *first => *first -= 1,
            _ => self.gone += 1,
        }
        if self.shown() == 0 {
            self.first = None;
        }
    }

    fn update(&mut self, old: &Conversation, new: &Conversation, away: bool, sections: &[Section]) {
        if new.left(old.session) || new.messages < old.messages {
            self.count = 0;
        } else if new.messages > old.messages {
            if away {
                self.count += new.messages - old.messages;
            } else {
                self.count = 0;
            }
        }
        self.gone = 0;
        self.first = self.count.checked_sub(1).and_then(|n| {
            sections
                .iter()
                .enumerate()
                .rev()
                .filter(|(_, s)| s.id.starts_with("message-") || s.id.starts_with("user-"))
                .nth(n)
                .map(|(i, _)| i)
        });
    }
}

pub struct ChatView {
    unread: Unread,
    patches: patches::Patches,
    pictures: crate::worker::Pictures,
    twice: twice::Twice,
    /// Files that had another time than in their message when the user opened them.
    newer: std::collections::HashMap<Picture, std::time::SystemTime>,
    /// Looks for the file of the picture that was clicked last.
    opening: Option<gpui::Task<()>>,
    /// The loader has previews of this view.
    pictures_open: bool,
    blocks: Vec<Block>,
    layout: Rc<Layout>,
    /// Changes when a row can mean another message than before.
    document: usize,
    rows: ListState,
    /// How many pages of the conversation the reader task should show.
    pages: usize,
    wanted: Option<async_channel::Sender<usize>>,
    /// Message to jump back from when its preceding prompt is on an earlier page.
    previous_from: Option<String>,
    /// The rows above a place at the top were not measured before.
    settling: bool,
    mode: EditorMode,
    selection: Option<Selection>,
    status_selection: Option<(Selection, String)>,
    kept: Option<Kept>,
    focus: FocusHandle,
    cursor: Option<Cursor>,
    /// The user clicked the messages. Keys that come after that are not left
    /// over from something else.
    clicked: bool,
    /// A form, a request or the original prompt needed the keyboard.
    taken: bool,
    /// The messages have the keyboard.
    reading: bool,
    /// Chat followed the end when a button became current.
    followed: bool,
    /// Chat still scrolls to the current button.
    revealing: bool,
    /// Where the last frame drew the current button or message, if it did.
    spot: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The message under the pointer. Its buttons show.
    hovered: Option<usize>,
    /// The message whose hidden buttons were tapped, until a tap elsewhere.
    tapped: Option<String>,
    /// When a key put a quote into the draft. Enter does not send it at once.
    pub(crate) quoted: Option<Instant>,
    /// A command filled the draft after the last press on Send.
    pub(crate) refilled: bool,
    pub(crate) editor: Entity<Draft>,
    /// Prompts Claude has not read yet.
    queue: Vec<String>,
    /// The transcript already lists a prompt when Claude queues it.
    queue_listed: bool,
}

/// Whether every message keeps its place and new ones only follow.
fn continues(old: &[Section], new: &[Section]) -> bool {
    !old.is_empty()
        && old.len() <= new.len()
        && old.iter().zip(new).all(|(old, new)| old.id == new.id)
}

/// The finished sections after `last`. Without `idle` the final one still
/// grows. A long reply can push `last` off the page. Then only the newest
/// finished one is new for certain.
fn unread_sections(sections: &[Section], last: Option<&str>, idle: bool) -> Range<usize> {
    let end = sections.len() - usize::from(!idle && !sections.is_empty());
    let start = last.map_or(0, |last| {
        let known = sections.iter().position(|s| s.id == last);
        known.map_or(end.saturating_sub(1), |at| at + 1)
    });
    start.min(end)..end
}

fn is_user(section: &Section) -> bool {
    section.id.starts_with("user-")
}

/// The section that was read last. If the user went back to before it, that is
/// the last one that is still there. Messages of the user have other numbers.
fn last_read<'a>(sections: &'a [Section], last: &'a str) -> Option<&'a str> {
    let number = |id: &str| id.rsplit('-').next()?.parse::<usize>().ok();
    let mut others = sections.iter().filter(|s| !is_user(s));
    let taken_back = !sections.is_empty()
        && (others.clone()).all(|s| number(&s.id).is_some_and(|n| Some(n) < number(last)));
    if taken_back {
        others.next_back().map(|s| &*s.id)
    } else {
        Some(last)
    }
}

impl ChatView {
    pub fn new(cx: &mut App) -> Self {
        Self {
            unread: Unread::default(),
            pictures: Default::default(),
            twice: Default::default(),
            newer: Default::default(),
            opening: None,
            pictures_open: false,
            patches: patches::Patches::default(),
            blocks: vec![],
            layout: Rc::default(),
            document: 0,
            rows: ListState::new(0, ListAlignment::Top, px(100.)),
            pages: 1,
            wanted: None,
            previous_from: None,
            settling: false,
            mode: EditorMode::Hidden,
            selection: None,
            status_selection: None,
            kept: None,
            focus: cx.focus_handle(),
            cursor: None,
            clicked: false,
            taken: false,
            reading: false,
            followed: false,
            revealing: false,
            spot: Rc::default(),
            hovered: None,
            tapped: None,
            quoted: None,
            refilled: false,
            editor: cx.new(|cx| Draft::new(cx)),
            queue: vec![],
            queue_listed: false,
        }
    }

    /// `hidden` counts the lines missing at the start of the first message.
    pub fn document(
        &mut self,
        blocks: Vec<Block>,
        sections: Vec<Section>,
        lines: Vec<Line>,
        hidden: usize,
        edit_source: Option<String>,
        edits: std::collections::HashMap<usize, String>,
    ) {
        if self.layout.shows(&self.blocks, &blocks, &sections, hidden) {
            return self.edit_calls(edit_source, edits);
        }
        if !continues(&self.layout.sections, &sections) {
            self.document += 1;
        }
        let mut layout = self.layout.project(&self.blocks, &blocks, sections, lines);
        layout.hidden = hidden;
        layout.open_edits(&edits, blocks.len());
        let count = layout.len(blocks.len());
        let cursor = self.kept_cursor();
        if self.cursor.is_some_and(|c| c.control.is_some()) {
            // New output does not push the current button off the screen.
            self.rows.pause_following_tail();
        }
        let top = self.top_in(&layout, &blocks);
        if count != self.layout.len(self.blocks.len()) {
            self.reflow(count);
        } else {
            self.rows.remeasure_items(0..count);
        }
        // Older rows go away while the conversation grows, or come back for a
        // reader. The text that the user reads stays where it is.
        if let Some(top) = top
            && top.item_ix != self.rows.logical_scroll_top().item_ix
        {
            self.rows.scroll_to(top);
        }
        // A reply that grows below must not end a selection above it.
        self.selection = self
            .selection
            .take()
            .and_then(|s| s.after((&self.blocks, &self.layout), (&blocks, &layout)));
        self.layout = Rc::new(layout);
        self.blocks = blocks;
        self.edit_calls(edit_source, edits);
        self.restore_cursor(cursor);
    }

    /// The first row on screen, unless the view follows the end.
    fn top(&self) -> Option<(Place, Pixels)> {
        if self.rows.is_following_tail() {
            return None;
        }
        let top = self.rows.logical_scroll_top();
        let place = self.layout.place(&self.blocks, top.item_ix)?;
        Some((place, top.offset_in_item))
    }

    /// Where the text at the top of the screen is in the next document.
    fn top_in(&self, next: &Layout, blocks: &[Block]) -> Option<ListOffset> {
        let (place, offset_in_item) = self.top()?;
        let row = self.rows.logical_scroll_top().item_ix;
        // The name above a cut message moves up when its missing lines return.
        // Leave its height empty until the next frame has measured those lines.
        if self.layout.hidden > 0
            && matches!(self.layout.row(row), Row::Header(0))
            && let Some(item_ix) = self
                .layout
                .place(&self.blocks, row + 1)
                .and_then(|text| next.find(blocks, &text))
            && item_ix > 0
            && matches!(next.row(item_ix - 1), Row::Text { .. })
        {
            let name = self.rows.bounds_for_item(row);
            return Some(ListOffset {
                item_ix,
                offset_in_item: offset_in_item - name.map_or(px(0.), |name| name.size.height),
            });
        }
        Some(ListOffset {
            item_ix: next.find(blocks, &place)?,
            offset_in_item,
        })
    }

    /// Show the pages that a hidden Chat had, and ask here for others.
    pub(crate) fn follow_pages(&mut self, wanted: async_channel::Sender<usize>, pages: usize) {
        self.pages = pages;
        self.wanted = Some(wanted);
    }

    pub(crate) fn kept_pages(&self) -> usize {
        self.kept.as_ref().map_or(1, |kept| kept.pages)
    }

    /// Ask for earlier rows near the top, and let go of them at the end.
    pub(crate) fn load_earlier(&mut self, state: &Conversation, window: &Window) {
        if self.rows.logical_scroll_top().offset_in_item >= px(0.) {
            self.settling = false;
        } else if !self.settling {
            self.settling = true;
            window.request_animation_frame();
        } else {
            // The same position, counted from the row that is there now.
            self.rows.scroll_by(-px(f32::MIN_POSITIVE));
            self.settling = false;
        }
        if self.pages != state.pages || self.rows.is_scrollbar_dragging() {
            return;
        }
        let pages = if self.at_end() {
            // Earlier rows can hold a selection, or a click that Shift extends.
            let held = |s: &Selection| {
                s.anchor != s.head || !self.layout.on_last_page(&self.blocks, s.anchor.0)
            };
            if self.selection.as_ref().is_some_and(held) {
                return;
            }
            1
        } else if state.more && self.scrolls() && self.rows.logical_scroll_top().item_ix < NEAR_TOP
        {
            self.pages + 1
        } else {
            return;
        };
        self.request_pages(pages);
    }

    fn request_pages(&mut self, pages: usize) {
        if pages != self.pages
            && let Some(wanted) = &self.wanted
            && wanted.try_send(pages).is_ok()
        {
            self.pages = pages;
        }
    }

    fn at_end(&self) -> bool {
        self.rows.is_following_tail() || self.rows.is_scrolled_to_end() == Some(true)
    }

    fn scrolls(&self) -> bool {
        self.rows.max_offset_for_scrollbar().y > px(0.)
    }

    pub(crate) fn arrivals(
        &mut self,
        old: &Conversation,
        new: &Conversation,
        sections: &[Section],
        initial: bool,
    ) {
        let away = if initial {
            self.unread.count = self.kept.as_ref().map_or(0, |kept| kept.unread);
            // A tab left before its first load has nothing to compare with.
            self.kept.is_some() && !old.status.is_empty()
        } else {
            !self.at_end()
        };
        if new.left(old.session) {
            self.previous_from = None;
            // Another conversation can use the same numbers.
            self.selection = None;
            self.cursor = None;
            self.kept = None;
            if Rc::make_mut(&mut self.layout).forget_views(self.blocks.len()) {
                self.reflow(self.layout.len(self.blocks.len()));
            }
        }
        self.unread.update(old, new, away, sections);
    }

    /// Chat leaves out this section of the document that comes next.
    pub(crate) fn lose(&mut self, section: usize) {
        self.unread.lose(section);
    }

    /// Someone who sends wants to see the message and its reply.
    pub(crate) fn sent(&mut self) {
        self.previous_from = None;
        let first = self.unread.first.and_then(|i| self.layout.span(i));
        if let Some(rows) = first {
            self.rows.remeasure_items(rows.start..rows.start + 1);
        }
        self.unread = Unread::default();
        self.selection.take_if(|s| s.anchor == s.head);
        self.follow_chat();
    }

    /// Scroll the messages by keyboard. The composer keeps Home and End.
    pub(crate) fn scroll_key(&self, key: &str, window: &Window, cx: &App) -> bool {
        let reading = self.focus.is_focused(window);
        let draft = self.editor.read(cx);
        if !reading && (!self.editing(window, cx) || draft.composing() || draft.choosing_command())
        {
            return false;
        }
        // Two lines stay on screen.
        let page = (self.rows.viewport_bounds().size.height - px(48.)).max(px(48.));
        match key {
            "pageup" => self.rows.scroll_by(-page),
            "pagedown" if self.rows.is_following_tail() => {}
            "pagedown" => self.rows.scroll_by(page),
            "home" if reading => self.rows.scroll_to(ListOffset {
                item_ix: 0,
                offset_in_item: px(0.),
            }),
            "end" if reading => self.follow_chat(),
            _ => return false,
        }
        true
    }

    /// Remember the place and the selection before a hidden Chat lets go of
    /// its document. One that still loads keeps what it remembered before.
    pub(crate) fn keep_place(&mut self) {
        if self.blocks.is_empty() && self.kept.is_some() {
            return;
        }
        let place = |(row, byte): Position| Some((self.layout.place(&self.blocks, row)?, byte));
        let selection = self.selection.as_ref().and_then(|s| {
            Some(KeptSelection {
                anchor: place(s.anchor)?,
                head: place(s.head)?,
                text: s.text(&self.blocks, &self.layout, None),
            })
        });
        self.kept = Some(Kept {
            pages: self.pages,
            unread: self.unread.count,
            top: self.top(),
            selection,
            views: self.layout.kept_views(&self.blocks),
        });
    }

    /// Return to the remembered place in a new document, or go to its end.
    pub(crate) fn return_to_place(&mut self) {
        let kept = self.kept.take();
        if let Some(kept) = kept.as_ref().filter(|kept| !kept.views.is_empty()) {
            Rc::make_mut(&mut self.layout).restore_views(&self.blocks, &kept.views);
            self.reflow(self.layout.len(self.blocks.len()));
        }
        let find = |place: &Place| self.layout.find(&self.blocks, place);
        let top = kept.as_ref().and_then(|kept| {
            if let Some((place, offset)) = &kept.top
                && let Some(row) = find(place)
            {
                return Some((row, *offset));
            }
            // Start at the first arrival, loading older pages if it is above this one.
            (self.unread.count > kept.unread && self.unread.shown() > 0).then(|| {
                let first = self.unread.first.and_then(|i| self.layout.span(i));
                (first.map_or(0, |rows| rows.start), px(0.))
            })
        });
        let position = |(place, byte): &(Place, usize)| {
            let row = find(place)?;
            let text = &self.layout.visible(&self.blocks, row)?.text;
            text.is_char_boundary(*byte).then_some((row, *byte))
        };
        let selection = kept.and_then(|kept| {
            let kept = kept.selection.filter(|s| !s.text.is_empty())?;
            let selection = Selection {
                anchor: position(&kept.anchor)?,
                head: position(&kept.head)?,
            };
            let same = selection.text(&self.blocks, &self.layout, None) == kept.text;
            same.then_some(selection)
        });
        if self.status_selection.is_none() {
            self.selection = selection;
        }
        self.follow_chat();
        if let Some((item_ix, offset_in_item)) = top {
            self.rows.scroll_to(ListOffset {
                item_ix,
                offset_in_item,
            });
        }
    }

    pub fn local_draft(
        &mut self,
        open: bool,
        layout: Option<Composer>,
        window: Option<&mut Window>,
        cx: &mut Context<Client>,
    ) {
        let mode = if open {
            EditorMode::Local
        } else {
            EditorMode::Hidden
        };
        let composer = open.then(|| {
            layout.unwrap_or_else(|| Composer {
                label: tr("Local reply").into(),
                placeholder: tr("Quote a card or write a reply. Enter adds a line.").into(),
                rows: 5,
                monospace: false,
                side: true,
            })
        });
        self.configure(mode, composer, window, cx);
    }

    fn configure(
        &mut self,
        mode: EditorMode,
        composer: Option<Composer>,
        window: Option<&mut Window>,
        cx: &mut Context<Client>,
    ) {
        if self.editor.read(cx).composer != composer {
            self.editor
                .update(cx, |draft, cx| draft.configure(composer, cx));
        }
        if self.mode != mode {
            if mode == EditorMode::Hidden {
                self.editor.update(cx, Draft::reset);
            }
            self.mode = mode;
            if let Some(window) = window {
                self.focus_input(window, cx);
            }
        }
        cx.notify();
    }

    pub fn remeasure(&self) {
        self.rows
            .remeasure_items(0..self.layout.len(self.blocks.len()));
    }

    fn reflow(&self, count: usize) {
        let follow = self.rows.is_following_tail();
        let top = self.rows.logical_scroll_top();
        self.rows
            .reset_with_uniform_height(count, crate::scrollbar::CHAT_ROW_HEIGHT);
        if !follow {
            self.rows.scroll_to(top);
        }
    }

    pub fn reset(&mut self, cx: &mut Context<Client>) {
        self.previous_from = None;
        self.unread = Unread::default();
        self.patches = patches::Patches::default();
        self.pictures.clear();
        self.newer.clear();
        self.close_pictures(cx);
        self.blocks = Vec::new();
        self.layout = Rc::default();
        self.document += 1;
        if self.editor.read(cx).composer.is_some() {
            self.editor
                .update(cx, |draft, cx| draft.configure(None, cx));
        }
        self.rows.set_follow_mode(gpui::FollowMode::Normal);
        self.rows.reset(0);
        self.pages = 1;
        self.wanted = None;
        self.selection = None;
        self.status_selection = None;
        self.forget_cursor();
        self.mode = EditorMode::Hidden;
        self.editor.update(cx, |draft, cx| {
            draft.set_commands(None, cx);
            draft.reset(cx);
        });
    }

    pub fn transformed(&mut self, before: &str, text: String, cx: &mut App) -> bool {
        self.editor.update(cx, |draft, cx| {
            if draft.composing() || draft.text() != before {
                return false;
            }
            draft.transform(&text, cx);
            true
        })
    }

    pub fn add_to_draft(&mut self, text: &str, window: &mut Window, cx: &mut App) {
        self.editor.update(cx, |draft, cx| {
            draft.append(text, cx);
            window.focus(&draft.focus, cx);
            window.notify_text_input_changed(&draft.focus);
        });
    }

    pub(crate) fn focus_input(&self, window: &mut Window, cx: &mut App) {
        let target = if self.visible() {
            &self.editor.read(cx).focus
        } else {
            &self.focus
        };
        window.focus(&target.clone(), cx);
    }
    /// The focus of the messages. The composer has its own.
    pub(crate) fn focus(&self) -> &FocusHandle {
        &self.focus
    }
    pub(crate) fn text_focused(&self, window: &Window, cx: &App) -> bool {
        self.editor.read(cx).focus.is_focused(window)
    }
    pub fn visible(&self) -> bool {
        self.mode != EditorMode::Hidden
    }

    pub fn composing(&self, cx: &App) -> bool {
        self.editor.read(cx).composing()
    }

    pub fn has_draft(&self, cx: &App) -> bool {
        !self.editor.read(cx).text().is_empty()
    }

    pub fn hidden_draft<'a>(&self, cx: &'a App) -> Option<&'a str> {
        let text = self.editor.read(cx).text();
        (self.mode == EditorMode::Hidden && !text.is_empty()).then_some(text)
    }

    pub(crate) fn clear_sent_draft(&self, sent: &str, cx: &mut App) {
        // The composer can be collapsed while the app confirms submission.
        let draft = self.editor.read(cx);
        if draft.text() == sent && !self.composing(cx) {
            self.editor.update(cx, |draft, cx| {
                draft.set_text(String::new(), cx);
            });
        }
    }

    pub fn editable_text<'a>(&self, cx: &'a App) -> Result<&'a str, &'static str> {
        let text = self.editor.read(cx).text();
        if self.mode == EditorMode::Hidden {
            Err("Use Terminal to interact with this screen.")
        } else if self.composing(cx) {
            Err("Finish composing or press Escape first.")
        } else {
            Ok(text)
        }
    }

    pub(crate) fn selection_text(&self, agent: Option<&str>) -> String {
        if let Some((_, text)) = &self.status_selection {
            return text.clone();
        }
        self.selection
            .as_ref()
            .map(|s| s.text(&self.blocks, &self.layout, agent))
            .unwrap_or_default()
    }

    /// Whether messages have marked text, without collecting it.
    fn has_selection(&self) -> bool {
        self.selection.as_ref().is_some_and(|s| s.anchor != s.head)
    }

    fn quote(&mut self, window: &mut Window, cx: &mut App) -> Result<(), &'static str> {
        let text = self.selection_text(None);
        // It can cover only the end of a line.
        if text.trim().is_empty() {
            return Ok(());
        }
        self.insert_quote(&text, window, cx)
    }

    pub(crate) fn insert_quote(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), &'static str> {
        self.editable_text(cx)?;
        let quote = format!("> {}\n", text.replace('\n', "\n> "));
        self.editor.update(cx, |draft, cx| {
            draft.reset(cx);
            window.focus(&draft.focus, cx);
            draft.insert_line(&quote, cx);
            window.notify_text_input_changed(&draft.focus);
        });
        self.quoted = window.last_input_was_keyboard().then(Instant::now);
        Ok(())
    }

    fn selected_in(&self, source: &Source) -> Option<Selection> {
        match source {
            Source::Message(..) => self.selection,
            Source::Status(_) => self.status_selection.as_ref().map(|s| s.0),
        }
    }

    fn select(&mut self, source: &Source, selection: Selection) {
        self.selection = None;
        self.status_selection = None;
        match source {
            Source::Message(..) => self.selection = Some(selection),
            Source::Status(rows) => {
                self.status_selection = selection.status_text(rows).map(|text| (selection, text));
            }
        }
    }

    fn selectable(
        &self,
        source: Source,
        line: Div,
        spans: Vec<(usize, TextLayout)>,
        cx: &Context<Client>,
    ) -> Div {
        // A projection may be replaced between painting and event dispatch.
        let spans = Rc::new(spans);
        let hit = move |source: &Source, reader: &ChatView, p: Point<Pixels>, clicks: usize| {
            if let Source::Message(_, layout) = source
                && !Rc::ptr_eq(layout, &reader.layout)
            {
                return None;
            }
            // The empty margin to the right selects through the final letter.
            // Copy controls occupy space but never contribute text.
            let (start, layout, b) = nearest(&spans, p)?;
            // Above or below its text a layout ignores the column.
            let p = point(p.x, p.y.min(b.bottom() - px(1.)).max(b.top()));
            let index = crate::platform::text::clicked(layout, p, clicks);
            Some(match source {
                Source::Message(row, _) => (*row, start + index),
                Source::Status(rows) => {
                    let text = &rows[start];
                    let shown = layout.text();
                    let byte = status_byte(text, &shown, index);
                    (start, byte)
                }
            })
        };
        let drag = hit.clone();
        let moving = source.clone();
        line.cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |client, event: &MouseDownEvent, window, cx| {
                    let reader = &mut client.conversation;
                    if !reader.composing(cx)
                        && let Some(pos) = hit(&source, reader, event.position, event.click_count)
                    {
                        // Selecting in the document ends the old selection
                        // in the draft. Quoting must not overwrite it later.
                        reader.editor.update(cx, Draft::reset);
                        window.focus(&reader.focus, cx);
                        // The status line is outside of what this focus tracks.
                        window.prevent_default();
                        let mut selection = Selection {
                            anchor: pos,
                            head: pos,
                        };
                        if event.modifiers.shift
                            && let Some(old) = reader.selected_in(&source)
                        {
                            selection.anchor = old.anchor;
                        } else if let Source::Status(rows) = &source {
                            selection = status_click(&rows[pos.0], pos, event.click_count);
                        }
                        reader.select(&source, selection);
                        reader.clicked = true;
                        reader.cursor = None;
                        reader.followed = false;
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(
                cx.listener(move |client, event: &MouseMoveEvent, window, cx| {
                    let reader = &mut client.conversation;
                    if event.dragging()
                        && !cx.has_active_drag()
                        && reader.focus.is_focused(window)
                        && let Some(pos) = drag(&moving, reader, event.position, 1)
                        && let Some(mut selection) = reader.selected_in(&moving)
                    {
                        selection.head = pos;
                        reader.select(&moving, selection);
                        cx.notify();
                    }
                }),
            )
    }

    /// Who wrote a message, or what a run of tools or a notice is about.
    fn speaker<'a>(&self, section: &'a Section, agent: &'a str) -> &'a str {
        let id = &section.id;
        if id.starts_with(crate::worker::notice::OUTPUT) {
            // Its first line can equal a text of the interface.
            &section.title
        } else if id.starts_with("user-")
            || id.starts_with(crate::worker::notice::ID)
            || id.starts_with(crate::worker::PLAN)
            || id.starts_with(crate::worker::ANSWERS)
        {
            tr(&section.title)
        } else if id.starts_with(crate::worker::calls::ID)
            || matches!(section.kind, SectionKind::Activity { .. })
        {
            &section.title
        } else {
            agent
        }
    }

    /// Replies that are finished and follow the section `last`, and the
    /// section to start after next time.
    pub(crate) fn unread_reply(
        &self,
        last: Option<&str>,
        idle: bool,
        speaker: &str,
    ) -> (Option<String>, Option<String>) {
        let sections = &self.layout.sections;
        let last = last.and_then(|last| last_read(sections, last));
        let new = unread_sections(sections, last, idle);
        // Chat can leave out a message of the user later.
        let Some(newest) = sections[new.clone()].iter().rfind(|s| !is_user(s)) else {
            return (last.map(str::to_owned), None);
        };
        let texts = sections[new]
            .iter()
            .filter(|s| {
                !is_user(s)
                    && !s.id.starts_with(crate::worker::calls::ID)
                    && !matches!(s.kind, SectionKind::Activity { .. })
            })
            .map(|s| {
                let text = self.blocks[s.start..s.start + s.count]
                    .iter()
                    .map(|b| b.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                crate::speech::reply(self.speaker(s, speaker), &text)
            })
            .collect::<Vec<_>>();
        (
            Some(newest.id.clone()),
            (!texts.is_empty()).then(|| texts.join("\n")),
        )
    }

    /// Whether a row is a sentence of the agent. Everything else can hold names,
    /// paths or words of the user, which show every space.
    fn is_prose(&self, index: usize, section: usize, style: &str, gutter: Option<Gutter>) -> bool {
        let s = &self.layout.sections[section];
        gutter.is_none()
            && chat::is_spoken(s)
            && !s.id.starts_with("user-")
            && !self.layout.alternate(section)
            && match style {
                "body" | "title" => true,
                // The name of a file can stand above its code.
                "label" => self.layout.code_below(index) == 0,
                _ => false,
            }
    }

    /// `speaking` is the row at the top while assistive technology is active.
    fn render_row(
        &self,
        (row, tiles): (usize, pictures::Tiles),
        speaking: Option<usize>,
        chat: Option<&crate::chat::Profile>,
        bubbles: &chat::Widths,
        window: &Window,
        cx: &Context<Client>,
    ) -> gpui::AnyElement {
        let (index, section) = match self.layout.row(row) {
            Row::Header(i) => {
                let header = self.message_header(row, i, chat.unwrap(), bubbles, window, cx);
                if tiles.is_empty() {
                    return header;
                }
                return self.picture_strip(row, header, tiles, cx).into_any();
            }
            Row::Text { block, section } => (block, section),
        };
        let block = self.layout.visible(&self.blocks, row).unwrap();
        let decoration = self.layout.line(index, section);
        let marks = decoration.map_or(&[][..], |d| d.spans.as_slice());
        let gutter = decoration.and_then(|d| d.gutter);
        let style = match gutter {
            Some(Gutter::Code(_) | Gutter::Hunk | Gutter::Patch { .. }) => "code",
            _ => &block.style,
        };
        if chat.is_some()
            && let Some(Gutter::Table(columns, widths)) = gutter
        {
            let prefs = cx.global::<crate::theme::Preferences>();
            let room = self.width(section.unwrap(), bubbles, window, prefs) - px(16.);
            let table = self
                .table_row(row, block, marks, (columns, widths), room, cx)
                .when(speaking.is_some(), |s| {
                    s.spoken(block.text.replace('\t', " · "))
                });
            let table = if tiles.is_empty() {
                table.into_any_element()
            } else {
                self.picture_strip(row, table, tiles, cx).into_any_element()
            };
            return self
                .bubble(row, section.unwrap(), table, bubbles, window, cx)
                .into_any();
        }
        let theme = crate::theme::Theme::get(cx);
        // ChatView sections and fenced code paint their own dark backgrounds.
        let light = gutter.is_none()
            && !matches!(style, "added" | "removed")
            && if chat.is_some() {
                let section = section.unwrap();
                chat::surface(&self.layout.sections[section], theme).is_light()
                    && !self.layout.alternate(section)
            } else {
                section.is_none() && style != "accent" && theme.background.is_light()
            };
        let mut line = if chat.is_some() {
            self.message_line(index, section.unwrap(), style, gutter, cx)
        } else {
            paragraph(style, cx.global())
                .when(light, |s| s.text_color(rgb(theme.background.ink(0xd0dbe9))))
        };
        let prefs = cx.global::<crate::theme::Preferences>();
        let prose =
            section.is_some_and(|i| chat.is_some() && self.is_prose(index, i, style, gutter));
        let mut spans = Vec::new();
        // Text after a list or quote marker wraps beside it.
        let mut beside = None;
        let links = rich::links(block);
        for (range, part) in fragments(block, marks) {
            let selected = self
                .selection
                .as_ref()
                .map_or(0..0, |s| s.within(row, range.clone()));
            if let Fragment::Marker(marker) = part {
                let ui = theme.ui();
                let size = f32::from(prefs.chat_size);
                let height = if chat.is_some() {
                    chat::line_height(size)
                } else {
                    size + 9.
                };
                let slot = div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(chat::MARKER))
                    .min_h(px(height))
                    .when(!selected.is_empty(), |s| s.bg(rgb(0x346490)));
                line = line.child(match marker {
                    Marker::Bullet => {
                        slot.child(crate::icon!("circle-fill", 5.).text_color(rgb(ui.muted)))
                    }
                    Marker::Task(done) => slot.child(crate::icons::checkbox(done, ui)),
                    Marker::Quote => slot
                        .self_stretch()
                        .items_stretch()
                        .child(div().w(px(3.)).bg(rgb(ui.accent))),
                    Marker::Rule => slot
                        .flex_1()
                        .child(div().w_full().h(px(1.)).bg(rgb(ui.border))),
                });
                if marker != Marker::Rule {
                    // The number of `> 1. [x]` stands between two markers.
                    line = line.children(beside.take().map(|text: Div| text.flex_none()));
                    beside = Some(div().flex_1().min_w_0().flex().flex_wrap().items_center());
                }
                continue;
            }
            let code = matches!(style, "code" | "added" | "removed");
            let family = prose.then_some(prefs.chat_family.as_str());
            let links = &links::inside(&links, &range);
            let styled = paint::fragment(
                &block.text,
                range.clone(),
                marks,
                links,
                selected,
                light,
                code,
                family,
            );
            spans.push((range.start, styled.layout().clone()));
            let text = div()
                .flex_none()
                .max_w_full()
                .whitespace_normal()
                .when(prose, |s| s.font_features(crate::fonts::Face::prose(prefs)))
                .child(self.linked(row, range.start, styled, links, cx));
            if let Fragment::Slot(slot) = part {
                let text = text.whitespace_nowrap();
                line = line.child(match slot {
                    Slot::Number => text.min_w(chat::number_width(prefs)).flex().justify_end(),
                    Slot::Indent(inset) => {
                        text.w(chat::inset_width(inset, prefs)).overflow_hidden()
                    }
                });
                beside = Some(div().flex_1().min_w_0().flex().flex_wrap().items_center());
                continue;
            }
            match beside.take() {
                Some(rest) => beside = Some(rest.child(text)),
                None => line = line.child(text),
            }
        }
        if let Some(text) = beside {
            line = line.flex_nowrap().items_start().child(text);
        }
        if chat.is_some() && style == "label" && self.layout.code_below(index) > 0 {
            // List rows measure their own box, excluding any outer margin.
            line = div()
                .w_full()
                .pt_2()
                .child(self.code_header(row, index, line, cx));
        }
        // A row with changes is a button, so the pictures are below all of it.
        let (tiles, below) = if self.patches.control(index).is_some() {
            (Vec::new(), tiles)
        } else {
            (tiles, Vec::new())
        };
        if !tiles.is_empty() {
            line = self.picture_strip(row, line, tiles, cx);
        }
        if let Some(around) = decoration.filter(|line| line.inset != Default::default()) {
            let inset = chat::inset_width(around.inset, prefs);
            line = div().w_full().pl(inset).child(line);
        }
        if let Some(section) = section.filter(|_| chat.is_some()) {
            line = self.bubble(row, section, line, bubbles, window, cx);
        }
        let line = self.selectable(Source::Message(row, self.layout.clone()), line, spans, cx);
        let line =
            line.id(("row", row))
                .when(speaking.is_some() && !block.text.trim().is_empty(), |s| {
                    // Only the text at the top can hide the name above it.
                    let cut = speaking == Some(row);
                    let speaker = chat
                        .zip(section)
                        .filter(|_| cut)
                        .map(|(chat, i)| self.speaker(&self.layout.sections[i], &chat.title));
                    s.spoken(block.text.clone())
                        .when_some(speaker, |s, name| s.aria_description(name.to_owned()))
                });
        let line = self.edit_row(row, index, line, cx);
        if below.is_empty() {
            return line;
        }
        self.picture_strip(row, line, below, cx).into_any()
    }

    /// `speaking` while assistive technology is active, `menu` if an open menu
    /// has the keys of the document. `room` is what the margins leave.
    fn scroller(
        &self,
        margin: Pixels,
        room: Pixels,
        speaking: bool,
        menu: bool,
        cx: &Context<Client>,
    ) -> gpui::Stateful<Div> {
        // GPUI borrows the list while it asks for rows.
        let top = self.rows.logical_scroll_top().item_ix;
        // Scrolling brings back what Chat holds. The button is for the rest,
        // and for messages so short that nothing scrolls.
        let still = self.rows.is_following_tail() || !self.scrolls();
        let bubbles = chat::Widths {
            room,
            bubbles: Default::default(),
        };
        div()
            // GPUI retains a press by element ID until release. A replacement
            // document can reuse every row and button index. For a screen
            // reader, a growing document must remain the same one.
            .id(if speaking {
                ("spoken-document", self.document)
            } else {
                ("document", Rc::as_ptr(&self.layout) as usize)
            })
            .on_mouse_down(MouseButton::Right, cx.listener(Client::document_menu))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|client, _, _, _| client.conversation.clicked = true),
            )
            .role(gpui::Role::Log)
            .aria_label(tr("Chat"))
            .line_height(px(20.))
            .when(!menu, |s| s.track_focus(&self.focus))
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .overflow_hidden()
            .child(
                list(
                    self.rows.clone(),
                    cx.processor(move |client, row, window: &mut Window, cx| {
                        let tiles = client.conversation.tiles(row, window, cx);
                        client.want_patch(row, cx);
                        let chat = client.in_chat().then(|| client.chat.as_ref().unwrap());
                        let line = crate::button::out_of_reach(|| {
                            client.conversation.render_row(
                                (row, tiles),
                                window.is_a11y_active().then_some(top),
                                chat.map(|chat| &chat.harness),
                                &bubbles,
                                window,
                                cx,
                            )
                        });
                        let line = client.conversation.marked(row, line, cx);
                        if row > 0
                            || chat.is_none_or(|chat| !chat.state.cut || chat.state.more && !still)
                        {
                            return line;
                        }
                        div()
                            .w_full()
                            .child(chat::earlier(cx))
                            .child(line)
                            .into_any()
                    }),
                )
                .flex_1()
                .px(margin)
                .py_4(),
            )
            .children(crate::scrollbar::vertical(&self.rows, cx))
    }
}
impl Client {
    pub(crate) fn selected_chat_text(&self) -> String {
        let agent = self.chat.as_ref().filter(|_| self.in_chat());
        self.conversation
            .selection_text(agent.map(|chat| chat.harness.title.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_clicks_and_backward_drag_copy_the_program_text() {
        let rows: Vec<SharedString> = vec!["  main  42".into(), "┌──┐".into()];
        let word = status_click(&rows[0], (0, 3), 2);
        assert_eq!(word.status_text(&rows).unwrap(), "main");
        let line = status_click(&rows[1], (1, 3), 3);
        assert_eq!(line.status_text(&rows).unwrap(), "┌──┐");
        let drag = Selection {
            anchor: line.head,
            head: word.head,
        };
        assert_eq!(drag.status_text(&rows).unwrap(), "  42\n┌──┐");
        assert_eq!(drag.within(0, 0..rows[0].len()), 6..rows[0].len());
    }

    #[test]
    fn status_ellipsis_selects_the_hidden_suffix() {
        let text = "along tail";
        for index in [1, 4] {
            let end = status_byte(text, "a…", index);
            assert_eq!(&text[..end], text);
        }
        assert_eq!(status_byte("a…", "a…", 1), 1);
    }

    #[test]
    fn status_selection_follows_an_unchanged_word_and_drops_changed_text() {
        let mut selection = status_click("9 main 12", (0, 3), 2);
        assert!(selection.keep_status(&["9 main 13".into()], "main"));
        assert!(selection.keep_status(&["10 main 14".into()], "main"));
        assert_eq!(selection.anchor, (0, 3));
        assert!(!selection.keep_status(&["10 中文 15".into()], "main"));
        assert!(!selection.keep_status(&[], "main"));
    }

    #[test]
    fn paste_only_accepts_one_printable_line_up_to_8_kib() {
        assert!(check_paste("   中文 🙂 e\u{301}", false).is_ok());
        assert!(check_paste(&"é".repeat(4096), false).is_ok());
        for text in [
            "",
            "a\nb",
            "\x1b[201~",
            "\u{202e}abc",
            "a\u{2028}b",
            "\u{85}",
            &"a".repeat(65537),
        ] {
            assert!(check_paste(text, false).is_err());
        }
    }

    #[test]
    fn codex_multiline_refuses_terminal_controls_and_trailing_enter() {
        assert!(check_paste("中文\nsecond line", true).is_ok());
        for text in ["line\n", "a\rb", "a\n\x1b[201~", "a\t", "a\u{202e}b"] {
            assert!(check_paste(text, true).is_err());
        }
    }

    #[test]
    fn pasted_text_is_cleaned_without_changing_visible_words() {
        for (text, expected) in [
            ("三个按钮。 ·\u{a0}summary", "三个按钮。 · summary"),
            ("\x1b[1;31mred\x1b[0m\tend\r\n", "red    end"),
            ("a\u{2028}b\u{200b}c\u{feff}\u{202e}", "a\nbc"),
            ("a\n\x1b[201~b", "a\nb"),
            ("❯ ⎿ e\u{301} 🙂", "❯ ⎿ e\u{301} 🙂"),
            ("/model\u{a0}opus\n", "/model opus"),
            (
                "می\u{200c}خواهم 👩\u{200d}💻",
                "می\u{200c}خواهم 👩\u{200d}💻",
            ),
            ("a\u{200d}b", "ab"),
            // A flag keeps its tags only when they are complete.
            ("🏴\u{e0067}\u{e0062}x", "🏴x"),
            ("🏴\u{e0067}\u{200b}", "🏴"),
            ("a\u{e0062}\u{e007f}\u{e0fff}\u{ffff}b", "ab"),
        ] {
            assert_eq!(clean_paste(text), expected);
            assert!(check_paste(expected, true).is_ok(), "{expected:?}");
        }
        for text in ["\u{200b}!ls", "\x1b[0m/clear"] {
            assert_eq!(clean_paste(text), text);
            assert!(check_paste(text, true).is_err());
        }
    }

    #[test]
    fn visible_icons_new_emoji_and_flags_survive_sending() {
        for text in [
            "\u{e0b0} main \u{f0001}",
            // Unassigned in Unicode 16.
            "new \u{1fac8}",
            "🏴\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f} flag",
            "\u{600}12",
        ] {
            assert_eq!(clean_paste(text), text);
            assert!(check_paste(text, true).is_ok(), "{text:?}");
        }
        // Tags must not carry hidden text.
        let hidden = format!("🏴{}\u{e007f}", "\u{e0061}".repeat(8));
        assert_eq!(clean_paste(&hidden), "🏴");
        assert!(check_paste(&hidden, true).is_err());
        assert!(check_paste("a\u{202e}b", true).is_err());
    }

    fn sections(ids: &[&str]) -> Vec<Section> {
        ids.iter()
            .enumerate()
            .map(|(start, id)| Section {
                id: (*id).into(),
                title: String::new(),
                kind: SectionKind::Card,
                start,
                count: 1,
            })
            .collect()
    }

    #[test]
    fn a_long_reply_is_read_when_it_ends_even_alone_on_its_page() {
        let read = |ids: &[&str], last, idle| {
            let sections = sections(ids);
            let new = unread_sections(&sections, last, idle);
            sections[new]
                .iter()
                .map(|s| s.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(read(&["a", "b", "c"], Some("a"), false), ["b"]);
        assert_eq!(read(&["a", "b", "c"], Some("a"), true), ["b", "c"]);
        // It grows, fills the page and ends. Then nothing is read again.
        assert!(read(&["c"], Some("b"), false).is_empty());
        assert_eq!(read(&["c"], Some("b"), true), ["c"]);
        assert!(read(&["c"], Some("c"), true).is_empty());
        assert!(read(&["b", "c"], Some("c"), false).is_empty());
        assert!(read(&[], Some("c"), false).is_empty());
    }

    #[test]
    fn going_back_does_not_read_an_old_reply_again() {
        let last = |ids: &[&str], last| last_read(&sections(ids), last).map(str::to_owned);
        let some = |id: &str| Some(id.to_owned());
        let there = ["user-0", "message-1", "user-1", "message-3"];
        assert_eq!(last(&there, "message-3"), some("message-3"));
        assert_eq!(last(&there[..3], "message-3"), some("message-1"));
        assert_eq!(last(&there[..1], "message-3"), None);
        // This one left the page, or the page is not there yet.
        assert_eq!(last(&there[2..], "message-1"), some("message-1"));
        assert_eq!(last(&[], "message-3"), some("message-3"));
    }

    #[test]
    fn the_mark_of_new_messages_moves_when_one_goes_away() {
        let ids = ["user-0", "message-1", "user-1", "user-2", "message-4"];
        let sections = sections(&ids);
        let state = |messages| Conversation {
            messages,
            ..Default::default()
        };
        let marked = |before, gone| {
            let mut unread = Unread::default();
            unread.update(&state(before), &state(5), true, &sections);
            let mut left = ids.to_vec();
            left.remove(gone);
            unread.lose(gone);
            (unread.shown(), unread.first.map(|i| left[i]))
        };
        // The user took it back before the reply, among the new ones or first.
        assert_eq!(marked(4, 2), (1, Some("message-4")));
        assert_eq!(marked(2, 3), (2, Some("user-1")));
        assert_eq!(marked(2, 2), (2, Some("user-2")));
        // Nothing else was new.
        assert_eq!(marked(4, 4), (0, None));
        // The next document has it again until Chat takes it out.
        let mut unread = Unread::default();
        unread.update(&state(4), &state(5), true, &sections);
        unread.lose(2);
        unread.update(&state(5), &state(5), true, &sections);
        assert_eq!((unread.shown(), unread.first), (1, Some(4)));
    }

    #[test]
    fn a_document_continues_only_while_its_messages_keep_their_places() {
        let old = sections(&["user-0", "message-1"]);
        assert!(continues(&old, &old));
        assert!(continues(&old, &sections(&["user-0", "message-1", "x"])));
        for new in [&["user-0"][..], &["user-0", "x", "message-1"], &["x"], &[]] {
            assert!(!continues(&old, &sections(new)), "{new:?}");
        }
        assert!(!continues(&[], &old));
    }

    #[test]
    fn chat_reading_marks_arrivals_until_another_message_at_the_end() {
        let sections = sections(&["user-0", "message-1", "tool-2", "message-3"]);
        let state = |messages| Conversation {
            messages,
            ..Default::default()
        };
        let mut unread = Unread::default();
        unread.update(&state(0), &state(1), false, &sections[..1]);
        assert_eq!(unread.first, None);
        unread.update(&state(1), &state(3), true, &sections);
        assert_eq!((unread.count, unread.first), (2, Some(1)));
        unread.update(&state(3), &state(3), false, &sections[1..]);
        assert_eq!((unread.count, unread.first), (2, Some(0)));
        unread.update(&state(3), &state(4), false, &sections);
        assert_eq!((unread.count, unread.first), (0, None));
    }

    #[test]
    fn chat_reading_finds_the_divider_when_older_messages_load() {
        let sections = sections(&["message-0", "message-1", "message-2"]);
        let old = Conversation {
            session: Some(crate::worker::SessionKey::new("one")),
            messages: 1,
            ..Default::default()
        };
        let new = Conversation { messages: 3, ..old };
        let mut unread = Unread::default();
        unread.update(&old, &new, true, &sections[2..]);
        assert_eq!((unread.count, unread.first), (2, None));
        unread.update(&new, &new, true, &sections);
        assert_eq!((unread.count, unread.first), (2, Some(1)));
        let switched = Conversation {
            session: Some(crate::worker::SessionKey::new("two")),
            ..new
        };
        unread.update(&new, &switched, true, &sections);
        assert_eq!((unread.count, unread.first), (0, None));
    }

    #[test]
    fn copying_several_messages_names_the_speakers() {
        use gladterm_plugin::SectionKind;
        let blocks = ["Hello", "Hi", "there", "ls", "raw notice"].map(|text| Block {
            text: text.into(),
            style: "body".into(),
            links: vec![],
        });
        let sections = [
            ("user-0", 0, 1),
            ("message-1", 1, 2),
            ("user-1", 3, 1),
            ("notice-3", 4, 1),
        ]
        .map(|(id, start, count)| Section {
            id: id.into(),
            title: "Title".into(),
            kind: SectionKind::Card,
            start,
            count,
        });
        let lines = blocks.iter().map(|_| Line::default()).collect();
        // Rows: header, Hello, header, Hi, there, header, ls, folded notice.
        let layout = Layout::default().project(&[], &blocks, sections.into(), lines);
        assert_eq!(layout.len(blocks.len()), 8);
        let copy =
            |anchor, head| Selection { anchor, head }.text(&blocks, &layout, Some("Claude Code"));
        assert_eq!(
            copy((1, 0), (7, 0)),
            "You:\nHello\n\nClaude Code:\nHi\nthere\n\nYou:\nls"
        );
        assert_eq!(copy((4, 5), (3, 0)), "Hi\nthere");
        assert_eq!(copy((3, 0), (6, 0)), "Hi\nthere");
        // The line end before the last position belongs to it in one message.
        assert_eq!(copy((3, 0), (4, 0)), "Hi\n");
    }

    #[test]
    fn a_growing_reply_keeps_the_selection_above_it() {
        let blocks = |texts: &[&str]| -> Vec<Block> {
            let block = |text: &&str| Block {
                text: (*text).into(),
                style: "body".into(),
                links: vec![],
            };
            texts.iter().map(block).collect()
        };
        let layout = Layout::default();
        let old = blocks(&["Hello", "Hi", "th"]);
        let kept = |anchor, head, new: &[&str]| {
            let selection = Selection { anchor, head };
            let new = blocks(new);
            selection.after((&old, &layout), (&new, &layout)).is_some()
        };
        assert!(kept((1, 2), (0, 1), &["Hello", "Hi", "there", "more"]));
        assert!(!kept((0, 1), (2, 1), &["Hello", "Hi", "there"]));
        assert!(!kept((0, 1), (2, 1), &["Hello", "Hi"]));
        // Newer links take the buttons of older ones. The text is the same.
        let mut linked = old.clone();
        linked[0].links = vec![gladterm_plugin::Link::Copy(0, 5)];
        let selection = Selection {
            anchor: (0, 0),
            head: (1, 1),
        };
        let after = selection.after((&linked, &layout), (&old, &layout));
        assert!(after.is_some());
    }

    #[test]
    fn a_place_survives_older_rows_that_go_away_and_a_growing_reply() {
        let document = |messages: &[(&str, &[&str])]| {
            let mut blocks = Vec::new();
            let mut sections = Vec::new();
            for (id, texts) in messages {
                sections.push(Section {
                    id: (*id).into(),
                    title: "Title".into(),
                    kind: SectionKind::Card,
                    start: blocks.len(),
                    count: texts.len(),
                });
                blocks.extend(texts.iter().map(|text| Block {
                    text: (*text).into(),
                    style: "body".into(),
                    links: vec![],
                }));
            }
            let lines = blocks.iter().map(|_| Line::default()).collect();
            let layout = Layout::default().project(&[], &blocks, sections, lines);
            (blocks, layout)
        };
        // Rows: header, a, a, b, header, c, d.
        let old = document(&[("message-1", &["a", "a", "b"]), ("message-2", &["c", "d"])]);
        let new = document(&[("message-1", &["a", "b"]), ("message-2", &["c", "d", "e"])]);
        let moved = |row| new.1.find(&new.0, &old.1.place(&old.0, row).unwrap());
        assert_eq!(
            [0, 1, 2, 3, 4, 5, 6].map(moved),
            [
                Some(0),
                Some(1),
                Some(1),
                Some(2),
                Some(3),
                Some(4),
                Some(5)
            ]
        );
        let selection = Selection {
            anchor: (6, 1),
            head: (3, 0),
        };
        let next = selection.after((&old.0, &old.1), (&new.0, &new.1)).unwrap();
        assert_eq!((next.anchor, next.head), ((5, 1), (2, 0)));
        // The keyboard stays on a row that grows, but a selection ends.
        let old = document(&[("message-2", &["c", "d"])]);
        let new = document(&[("message-1", &["d"]), ("message-2", &["c", "de"])]);
        let place = old.1.place(&old.0, 2).unwrap();
        assert_eq!(new.1.find(&new.0, &place), None);
        assert_eq!(new.1.follow(&new.0, &place), Some(4));
        // A reply that grows and loses its first lines at the same time.
        let old = document(&[("message-2", &["c", "d", "e"])]);
        let new = document(&[("message-2", &["d", "e", "f"])]);
        let place = old.1.place(&old.0, 3).unwrap();
        assert_eq!(new.1.find(&new.0, &place), Some(2));
        // Earlier lines of a cut message come back above equal ones, while its
        // end grows. Only the count of the missing lines tells them apart.
        let mut old = document(&[("message-2", &["x", "", "x", "y"])]);
        old.1.hidden = 3;
        let new = document(&[
            ("message-1", &["x"]),
            ("message-2", &["a", "x", "", "x", "", "x", "y", "z"]),
        ]);
        let moved = |row| new.1.find(&new.0, &old.1.place(&old.0, row).unwrap());
        assert_eq!([0, 1, 2, 3, 4].map(moved), [2, 6, 7, 8, 9].map(Some));
        // Rows that go away again leave nothing to return to.
        let back = |row| old.1.find(&old.0, &new.1.place(&new.0, row).unwrap());
        assert_eq!([4, 6, 9].map(back), [None, Some(1), Some(4)]);
    }

    #[test]
    fn copying_a_table_skips_the_divider_but_keeps_blank_paragraphs() {
        let block = |text: &str, style: &str| Block {
            text: text.into(),
            style: style.into(),
            links: vec![],
        };
        let blocks =
            ["名称 | 状态", "--- | ---", "PTY | 已连接", "", "备注"].map(|s| block(s, "body"));
        let lines = [
            ("名称\t状态", "table-head"),
            ("", "separator"),
            ("PTY\nTTY\t已连接", "table"),
        ]
        .map(|(text, style)| Line {
            display: Some(Box::new(block(text, style))),
            ..Line::default()
        });
        let layout = Layout::default().project(&[], &blocks, vec![], lines.into());
        let selected = Selection {
            anchor: (4, "备注".len()),
            head: (0, 0),
        };
        assert_eq!(
            selected.text(&blocks, &layout, None),
            "名称\t状态\nPTY TTY\t已连接\n\n备注"
        );
        assert_eq!(
            selected.text(&blocks, &Layout::default(), None),
            "名称 | 状态\n--- | ---\nPTY | 已连接\n\n备注"
        );
    }

    #[test]
    fn keys_go_round_the_buttons_of_a_message() {
        let link = |text: &str| Block {
            text: text.into(),
            style: "table".into(),
            links: vec![gladterm_plugin::Link::Copy(1, 6)],
        };
        assert_eq!(buttons::links(&link("aé/b\nc d"), false), vec![1..7]);
        assert_eq!(buttons::links(&link("aé/b\nc d"), true), [1..5, 6..7]);

        let all = [
            (4, Control::Fold),
            (4, Control::Copy),
            (6, Control::Open(2)),
            (6, Control::CopyLink(9)),
        ];
        let at = |row, control| Cursor { row, control };
        let step = |from, back| buttons::next(&all, from, back).map(|c| (c.row, c.control));
        let last = (6, Some(Control::CopyLink(9)));
        assert_eq!(step(at(4, None), false), Some((4, Some(Control::Fold))));
        assert_eq!(step(at(4, None), true), Some(last));
        assert_eq!(
            step(at(4, Some(Control::Copy)), false),
            Some((6, Some(Control::Open(2))))
        );
        assert_eq!(step(at(4, Some(Control::Fold)), true), Some(last));
        assert_eq!(
            step(at(last.0, last.1), false),
            Some((4, Some(Control::Fold)))
        );
        assert_eq!(buttons::next(&[], at(4, None), true), None);
    }

    #[test]
    fn quote_across_copy_buttons_and_paragraphs_excludes_controls() {
        let blocks = [
            Block {
                text: "前🙂abcd".into(),
                style: "body".into(),
                links: vec![
                    gladterm_plugin::Link::Copy(2, 4),
                    gladterm_plugin::Link::Copy(4, 6),
                ],
            },
            Block {
                text: "后缀".into(),
                style: "body".into(),
                links: vec![],
            },
        ];
        assert_eq!(fragments(&blocks[0], &[]), [(0..11, Fragment::Text)]);
        assert_eq!(rich::links(&blocks[0]), [7..9, 9..11]);
        let selected = Selection {
            head: (0, 3),
            anchor: (1, 3),
        };
        assert_eq!(
            selected.text(&blocks, &Layout::default(), None),
            "🙂abcd\n后"
        );
    }
}
