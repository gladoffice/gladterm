//! Press the buttons of messages with the keyboard. The list draws only the rows
//! on screen, so the messages keep the focus and one of their buttons is
//! current. That button has the ring, and a screen reader follows it.
use super::{Block, ChatView, Client, Layout, Place, Rc, Row, Section};
use crate::context_menu::Target;
use crate::i18n::tr;
use crate::theme::{Preferences, Theme};
use crate::worker::{
    Wanted,
    rich::{self, Gutter},
};
use crate::{Mode, Projection};
use gladterm_plugin::SectionKind;
use gpui::{
    AnyElement, App, Bounds, ClipboardItem, Context, Div, HitboxBehavior, KeyDownEvent, Modifiers,
    MouseDownEvent, MouseMoveEvent, Pixels, Point, Role, Stateful, Window, canvas, div, point,
    prelude::*, px, rgb,
};
use std::{cell::Cell, ops::Range, path::PathBuf};

/// A button of a message. The number is the first byte of its link.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Control {
    Fold,
    View,
    Copy,
    Quote,
    Open(usize),
    /// A link that opens nothing.
    CopyLink(usize),
    CopyCode,
    Patch,
    /// The number is its place below the text.
    Picture(usize),
}

/// The current message, or one of its buttons. A message is at its header.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Cursor {
    pub row: usize,
    pub control: Option<Control>,
}

/// Where the cursor is, and the messages before it.
pub(super) type KeptCursor = Option<(Place, Option<Control>, Vec<String>)>;

/// Rows get their real height when they are drawn, so scrolling to one can take
/// a few frames.
const TRIES: u8 = 5;

pub(super) fn is_work(section: &Section) -> bool {
    section.id.starts_with(crate::worker::calls::ID)
}

pub(super) fn is_tool(section: &Section) -> bool {
    matches!(section.kind, SectionKind::Activity { .. }) && !is_work(section)
}

impl Control {
    pub(super) fn of_link(text: &str, start: usize) -> Self {
        if crate::grid::web_url(text).is_some() || crate::worker::chat_file(text).is_some() {
            Self::Open(start)
        } else {
            Self::CopyLink(start)
        }
    }
}

/// The links of a row as they are drawn. A table splits one at a line break.
pub(super) fn links(block: &Block, table: bool) -> Vec<Range<usize>> {
    let mut found = vec![];
    for range in rich::links(block) {
        if !table {
            found.push(range);
            continue;
        }
        let mut start = range.start;
        for piece in block.text[range].split(['\n', '\t']) {
            if !piece.is_empty() {
                found.push(start..start + piece.len());
            }
            start += piece.len() + 1;
        }
    }
    found
}

/// The next button in a circle. From the message itself, the first or last one.
pub(super) fn next(all: &[(usize, Control)], at: Cursor, back: bool) -> Option<Cursor> {
    let now = all
        .iter()
        .position(|&(row, control)| (row, Some(control)) == (at.row, at.control));
    let index = match (now, back) {
        (Some(i), false) => (i + 1) % all.len(),
        (Some(i), true) => (i + all.len() - 1) % all.len(),
        (None, false) => 0,
        (None, true) => all.len().checked_sub(1)?,
    };
    let &(row, control) = all.get(index)?;
    Some(Cursor {
        row,
        control: Some(control),
    })
}

/// Record where the current button, or the header of the message, is drawn.
pub(super) fn probe(spot: Rc<Cell<Option<Bounds<Pixels>>>>) -> impl IntoElement {
    canvas(move |bounds, _, _| spot.set(Some(bounds)), |_, _, _, _| ())
        .absolute()
        .top_0()
        .left_0()
        .size_full()
}

/// The code of a fence without the indentation that only puts it into a list item.
fn code_text(fence: &str, code: &[Block]) -> String {
    let lines = code.iter().map(|line| rich::unindent(fence, &line.text));
    lines.collect::<Vec<_>>().join("\n")
}

#[test]
fn copied_code_leaves_the_indentation_of_its_list_item() {
    let code = ["   def f():", "", "       return 1", " x", "\ty"];
    let code = code.map(|text| Block {
        text: text.into(),
        style: "code".into(),
        links: vec![],
    });
    assert_eq!(
        code_text("   ```python", &code),
        "def f():\n\n    return 1\nx\n\ty"
    );
    assert_eq!(code_text("```", &code[..1]), "   def f():");
    assert_eq!(code_text("\t```", &code), "def f():\n\n   return 1\nx\ny");
}

/// What to do with the whole text of a message.
#[derive(Clone)]
enum Take {
    /// The number of the copy.
    Copy(u64),
    Quote,
}

impl ChatView {
    /// Whether a message shows its buttons. They keep their room.
    pub(super) fn shows_buttons(&self, index: usize, prefs: &Preferences) -> bool {
        let cursor = self.cursor.filter(|_| self.reading);
        prefs.chat_buttons
            || self.hovered == Some(index)
            || self.tapped.as_ref() == Some(&self.layout.sections[index].id)
            || self.layout.alternate(index)
            || cursor.and_then(|c| self.layout.section(c.row)) == Some(index)
    }

    /// Follow the pointer over the messages. Rows also move below a pointer that
    /// rests, so each frame looks again.
    pub(super) fn pointer_watch(&self, cx: &Context<Client>) -> impl IntoElement + use<> {
        let client = cx.weak_entity();
        let tapped = client.clone();
        canvas(
            |bounds, w, _| w.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, w, cx| {
                let look = move |w: &mut Window, cx: &mut App| {
                    let over = hitbox.is_hovered(w) && w.is_window_hovered();
                    let y = over.then(|| w.mouse_position().y);
                    let _ = client.update(cx, |client, cx| {
                        let reader = &mut client.conversation;
                        let hovered = y.and_then(|y| reader.message_at(y));
                        if reader.hovered != hovered {
                            reader.hovered = hovered;
                            cx.notify();
                        }
                    });
                };
                w.defer(cx, look.clone());
                w.on_mouse_event(move |e: &MouseDownEvent, phase, _, cx| {
                    if phase.capture() {
                        let _ = tapped.update(cx, |client, cx| {
                            let reader = &mut client.conversation;
                            let at = reader.message_at(e.position.y);
                            let id = at.map(|i| &reader.layout.sections[i].id);
                            if reader.tapped.is_some() && reader.tapped.as_ref() != id {
                                reader.tapped = None;
                                cx.notify();
                            }
                        });
                    }
                });
                w.on_mouse_event(move |_: &MouseMoveEvent, phase, w, cx| {
                    if phase.bubble() {
                        look(w, cx);
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// The spoken message with a row at this height.
    fn message_at(&self, y: Pixels) -> Option<usize> {
        let top = self.rows.logical_scroll_top().item_ix;
        let mut rows = (top..self.layout.len(self.blocks.len()))
            .map_while(|row| Some((row, self.rows.bounds_for_item(row)?)));
        let (row, bounds) = rows.find(|(_, bounds)| y < bounds.bottom())?;
        let section = self.layout.section(row).filter(|_| y >= bounds.top());
        section.filter(|&i| super::chat::is_spoken(&self.layout.sections[i]))
    }

    pub(super) fn header_controls(&self, index: usize) -> Vec<Control> {
        let section = &self.layout.sections[index];
        let mut controls = vec![Control::Fold];
        if !self.layout.folded(index) {
            if self.layout.has_source(index) {
                controls.push(Control::View);
            }
            controls.push(Control::Copy);
            if !is_tool(section) && !is_work(section) && self.visible() {
                controls.push(Control::Quote);
            }
        }
        controls
    }

    fn links(&self, row: usize) -> Vec<Range<usize>> {
        let Row::Text { block, section } = self.layout.row(row) else {
            return vec![];
        };
        let gutter = self.layout.line(block, section).and_then(|l| l.gutter);
        let block = self.layout.visible(&self.blocks, row).unwrap();
        links(block, matches!(gutter, Some(Gutter::Table(..))))
    }

    fn link_text(&self, row: usize, start: usize) -> String {
        let mut links = self.links(row).into_iter();
        let range = links.find(|range| range.start == start).unwrap();
        self.layout.visible(&self.blocks, row).unwrap().text[range].to_owned()
    }

    /// The buttons of a row in the order in which they are drawn.
    fn controls(&self, row: usize) -> Vec<Control> {
        let (index, section) = match self.layout.row(row) {
            Row::Header(i) => {
                let mut controls = self.header_controls(i);
                controls.extend((0..self.row_pictures(row).len()).map(Control::Picture));
                return controls;
            }
            Row::Text { block, section } => (block, section),
        };
        let block = self.layout.visible(&self.blocks, row).unwrap();
        if let Some(control) = self.patches.control(index) {
            let mut controls = vec![control];
            controls.extend((0..self.row_pictures(row).len()).map(Control::Picture));
            return controls;
        }
        let mut controls = vec![];
        for range in self.links(row) {
            controls.push(Control::of_link(&block.text[range.clone()], range.start));
        }
        let gutter = self.layout.line(index, section).and_then(|l| l.gutter);
        if block.style == "label" && gutter.is_none() && self.layout.code_below(index) > 0 {
            controls.push(Control::CopyCode);
        }
        controls.extend((0..self.row_pictures(row).len()).map(Control::Picture));
        controls
    }

    /// The first and the last row on screen.
    fn on_screen(&self) -> Option<(usize, usize)> {
        let last = self.layout.len(self.blocks.len()).checked_sub(1)?;
        let top = self.rows.logical_scroll_top().item_ix.min(last);
        let bottom = self.rows.viewport_bounds().bottom();
        let shown = |row: &usize| {
            let bounds = self.rows.bounds_for_item(*row);
            bounds.is_some_and(|b| b.top() < bottom)
        };
        Some((top, (top..=last).take_while(shown).last().unwrap_or(top)))
    }

    /// The message that the keys start from: the current one or the one with the
    /// selection while it is on screen, else one that is.
    fn here(&self) -> Option<Cursor> {
        let (top, last) = self.on_screen()?;
        let section = |row| self.layout.section(row);
        let shown = section(top)?..=section(last)?;
        let current = self.cursor.and_then(|c| section(c.row));
        let selected = self.selection.as_ref().map(|s| s.head.0);
        let index = current
            .filter(|i| shown.contains(i))
            .or_else(|| section(selected.filter(|row| (top..=last).contains(row))?))
            .unwrap_or_else(|| {
                let whole = (top..=last).find_map(|row| match self.layout.row(row) {
                    Row::Header(i) => Some(i),
                    Row::Text { .. } => None,
                });
                match whole {
                    _ if self.at_end() => *shown.end(),
                    Some(i) => i,
                    None => *shown.start(),
                }
            });
        self.message(index)
    }

    fn message(&self, index: usize) -> Option<Cursor> {
        Some(Cursor {
            row: self.layout.span(index)?.start,
            control: None,
        })
    }

    /// Mark the message that the keys start from.
    pub(crate) fn mark(&mut self) {
        self.cursor = self.here();
    }

    /// Before each frame: a button is current only while the messages have the
    /// keyboard, and their mark shows only then.
    pub(crate) fn sync_buttons(&mut self, window: &Window) {
        self.spot.set(None);
        self.reading = self.focus.is_focused(window);
        if !self.reading {
            self.leave_button();
            self.followed = false;
        }
    }

    /// Take the keys that were meant for something that is gone. Without a
    /// current message, Escape does not go on to the draft.
    pub(super) fn catch_keys(&mut self, w: &mut Window, cx: &mut App) {
        self.forget_cursor();
        w.focus(&self.focus, cx);
    }

    /// Keys mean nothing here until the user clicks or marks a message.
    pub(super) fn forget_cursor(&mut self) {
        self.cursor = None;
        self.clicked = false;
    }

    /// Let text that is typed while the messages have the keyboard go to the
    /// draft, together with the keyboard. When something else needs the keyboard
    /// or ends, keys can be on their way to it, wherever the focus is. Only a
    /// click or a mark after that counts.
    pub(crate) fn lend_keys(&mut self, open: bool, taken: bool, cx: &mut App) {
        if std::mem::replace(&mut self.taken, taken) != taken {
            self.forget_cursor();
        }
        let marked = self.clicked || self.cursor.is_some();
        let lends = open && !taken && self.visible() && marked;
        self.editor.update(cx, |draft, cx| {
            draft.lend(lends.then(|| self.focus.clone()), cx);
        });
    }

    fn button_on_screen(&self) -> bool {
        let view = self.rows.viewport_bounds();
        let spot = self.spot.get();
        spot.is_some_and(|b| b.top() < view.bottom() && b.bottom() > view.top())
    }

    /// Go from a button to its message. False if no button was current.
    fn leave_button(&mut self) -> bool {
        let at = self.cursor.filter(|c| c.control.is_some());
        if let Some(index) = at.and_then(|c| self.layout.section(c.row)) {
            self.cursor = self.message(index);
        }
        at.is_some()
    }

    fn step_button(&mut self, back: bool) {
        let at = self.cursor.filter(|c| c.control.is_some());
        if at.is_none() {
            self.followed = self.rows.is_following_tail();
        }
        let Some(at) = at.or_else(|| self.here()) else {
            return;
        };
        let index = self.layout.section(at.row);
        if let Some(rows) = index.and_then(|index| self.layout.span(index)) {
            let all: Vec<_> = rows
                .flat_map(|row| self.controls(row).into_iter().map(move |c| (row, c)))
                .collect();
            self.cursor = next(&all, at, back);
        }
    }

    fn step_message(&mut self, back: bool) {
        let Some(at) = self.here().and_then(|c| self.layout.section(c.row)) else {
            return;
        };
        // The first key only shows where the keyboard is.
        let index = match (self.cursor, back) {
            (None, _) => at,
            (_, true) => at.saturating_sub(1),
            (_, false) => (at + 1).min(self.layout.sections.len() - 1),
        };
        self.cursor = self.message(index);
        self.followed = false;
    }

    /// Remember the current button before the rows change.
    pub(super) fn kept_cursor(&self) -> KeptCursor {
        let cursor = self.cursor?;
        let place = self.layout.place(&self.blocks, cursor.row)?;
        let before = &self.layout.sections[..self.layout.index(&place)?];
        let before = before.iter().map(|s| s.id.clone()).collect();
        Some((place, cursor.control, before))
    }

    /// Return to the button, or to its message if the button is gone. Without
    /// that message, go to the one before it.
    pub(super) fn restore_cursor(&mut self, kept: KeptCursor) {
        self.cursor = kept.and_then(|(place, control, before)| {
            let row = self.layout.follow(&self.blocks, &place);
            let row = row.filter(|&row| control.is_none_or(|c| self.controls(row).contains(&c)));
            if let Some(row) = row {
                return Some(Cursor { row, control });
            }
            self.message(self.layout.nearest(&place, &before))
        });
    }

    /// Draw a button of a message. The current one has the ring.
    pub(super) fn control(
        &self,
        button: Stateful<Div>,
        row: usize,
        control: Control,
        cx: &App,
    ) -> Stateful<Div> {
        let current = Cursor {
            row,
            control: Some(control),
        };
        if self.cursor != Some(current) {
            return button;
        }
        crate::button::ring(button, cx)
            .aria_active_descendant()
            .child(probe(self.spot.clone()))
    }

    /// Whether the keyboard is on the message with this header.
    pub(super) fn on_message(&self, row: usize) -> bool {
        self.reading && self.cursor == Some(Cursor { row, control: None })
    }

    /// Mark the rows of the current message while the messages have the keyboard.
    pub(super) fn marked(&self, row: usize, line: AnyElement, cx: &App) -> AnyElement {
        let cursor = self.cursor.filter(|_| self.reading);
        let current = cursor.and_then(|c| self.layout.section(c.row));
        if current.is_none() || current != self.layout.section(row) {
            return line;
        }
        div()
            .relative()
            .w_full()
            .child(line)
            .when(self.on_message(row), |s| s.child(probe(self.spot.clone())))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(px(3.))
                    .bg(rgb(Theme::get(cx).ui().accent)),
            )
            .into_any()
    }

    /// Scroll toward the current button or message. Returns whether to look
    /// again once the list is drawn.
    fn reveal(&self) -> bool {
        let Some(cursor) = self.cursor else {
            return false;
        };
        let view = self.rows.viewport_bounds();
        match self.spot.get() {
            Some(at) if at.top() < view.top() || at.size.height > view.size.height => {
                let distance = at.top() - view.top();
                self.rows.scroll_by(distance);
                distance != px(0.)
            }
            Some(at) if at.bottom() > view.bottom() => {
                self.rows.scroll_by(at.bottom() - view.bottom());
                true
            }
            Some(_) => false,
            None => {
                let row = self.rows.bounds_for_item(cursor.row);
                let drawn = |b: Bounds<Pixels>| b.top() < view.bottom() && b.bottom() > view.top();
                if !row.is_some_and(drawn) {
                    self.rows.pause_following_tail();
                    self.rows.scroll_to_reveal_item(cursor.row);
                }
                true
            }
        }
    }
}

impl Layout {
    fn user_message(&self, at: usize, back: bool) -> Option<usize> {
        let user = |i: &usize| self.sections[*i].id.starts_with("user-");
        if back {
            (0..at).rev().find(user)
        } else {
            (at + 1..self.sections.len()).find(user)
        }
    }

    /// The message that a row belongs to.
    pub(super) fn section(&self, row: usize) -> Option<usize> {
        if row >= self.len(0) {
            return None;
        }
        match self.row(row) {
            Row::Header(index) => Some(index),
            Row::Text { section, .. } => section,
        }
    }
}

impl Client {
    pub(crate) fn jump_user_message(&mut self, back: bool, w: &mut Window, cx: &mut Context<Self>) {
        let reader = &mut self.conversation;
        reader.previous_from = None;
        if let Some(at) = reader.here().and_then(|c| reader.layout.section(c.row)) {
            self.jump_from(at, back, w, cx);
        }
    }

    pub(crate) fn resume_jump(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let reader = &mut self.conversation;
        if let Some(id) = reader.previous_from.take()
            && let Some(at) = reader.layout.sections.iter().position(|s| s.id == id)
        {
            self.jump_from(at, true, w, cx);
        }
    }

    fn jump_from(&mut self, at: usize, back: bool, w: &mut Window, cx: &mut Context<Self>) {
        let reader = &mut self.conversation;
        let Some(index) = reader.layout.user_message(at, back) else {
            if back
                && let Some(chat) = &self.chat
                && chat.state.more
            {
                reader.previous_from = Some(reader.layout.sections[at].id.clone());
                reader.request_pages(chat.state.pages + 1);
            }
            return;
        };
        let Some(cursor) = reader.message(index) else {
            return;
        };
        reader.cursor = Some(cursor);
        reader.followed = false;
        reader.rows.scroll_to(gpui::ListOffset {
            item_ix: cursor.row,
            offset_in_item: px(0.),
        });
        w.focus(&reader.focus, cx);
        cx.notify();
    }

    /// Give the keyboard to the messages.
    pub(super) fn enter_messages(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.conversation.mark();
        w.focus(&self.conversation.focus().clone(), cx);
        cx.notify();
    }

    /// Let the bars of a pane reach its messages as one stop.
    pub(super) fn reach_messages(
        &self,
        messages: Stateful<Div>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        if !crate::button::reaching() {
            return messages;
        }
        crate::button::reach(messages.role(Role::Group).aria_label(tr("Chat"))).on_click(
            cx.listener(|client, e: &gpui::ClickEvent, w, cx| {
                if matches!(e, gpui::ClickEvent::Keyboard(_)) {
                    client.enter_messages(w, cx);
                }
            }),
        )
    }

    /// What a key does while the messages have the keyboard. None of them can
    /// send or approve anything. Returns whether the key was used.
    pub(crate) fn message_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let original = self.original_active();
        let reader = &mut self.conversation;
        if !reader.focus.is_focused(w) || reader.blocks.is_empty() {
            return false;
        }
        let plain = e.keystroke.modifiers == Modifiers::default();
        let shift = e.keystroke.modifiers == Modifiers::shift();
        let control = reader.cursor.and_then(|c| Some((c.row, c.control?)));
        match e.keystroke.key.as_str() {
            "tab" if plain || shift => reader.step_button(shift),
            "left" | "right" if plain => reader.step_button(e.keystroke.key == "left"),
            "up" | "down" if plain => reader.step_message(e.keystroke.key == "up"),
            "enter" | "space" if plain && control.is_some() => {
                let (row, control) = control.unwrap();
                if e.is_held {
                    return true;
                }
                // Somebody scrolled away from it. Show what the key would press.
                if !reader.revealing && !reader.button_on_screen() {
                    self.reveal_button(TRIES, w, cx);
                    return true;
                }
                // The button can take the keyboard to the draft or an editor.
                let source = reader.layout.clone();
                self.swallow_held = true;
                self.press_control(&source, row, control, w, cx);
                match control {
                    // The rows below the header are new.
                    Control::Fold | Control::View => {
                        self.conversation.spot.set(None);
                        self.reveal_next(TRIES, w, cx);
                    }
                    _ => {}
                }
                return true;
            }
            // It presses buttons, so it is no text here.
            "space" if reader.cursor.is_some() => return true,
            // After a click in the text no message is current.
            "escape" if plain && reader.cursor.is_some() => {
                if !e.is_held {
                    // Somebody who scrolled away reads something else.
                    let near = reader.revealing || reader.button_on_screen();
                    let follow = std::mem::take(&mut reader.followed) && near;
                    if !reader.leave_button() {
                        if original {
                            w.focus(&self.focus, cx);
                        } else if reader.visible() {
                            reader.focus_input(w, cx);
                        } else {
                            return false;
                        }
                    }
                    if follow {
                        reader.follow_chat();
                    }
                    self.swallow_held = true;
                    cx.notify();
                }
                return true;
            }
            "menu" if plain => {
                self.keyboard_menu(w, cx);
                return true;
            }
            "f10" if shift => {
                self.keyboard_menu(w, cx);
                return true;
            }
            _ => return false,
        }
        self.conversation.spot.set(None);
        self.reveal_button(TRIES, w, cx);
        true
    }

    fn keyboard_menu(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let reader = &self.conversation;
        let view = reader.rows.viewport_bounds();
        let at = reader.spot.get().map_or(view.origin, |b| {
            let y = b.bottom().max(view.top()).min(view.bottom());
            point(b.left(), y)
        });
        if let Some(Cursor {
            row,
            control: Some(Control::Picture(number)),
        }) = reader.cursor
        {
            self.picture_menu(row, number, at, w, cx);
        } else if let Some(Cursor {
            row,
            control: Some(control @ (Control::Open(_) | Control::CopyLink(_))),
        }) = reader.cursor
        {
            let source = reader.layout.clone();
            self.link_menu(&source, row, control, at, w, cx);
        }
        if self.menu.is_none() {
            self.selection_menu(Target::Text, at, w, cx);
        }
    }

    fn reveal_button(&mut self, tries: u8, w: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        self.conversation.revealing = tries > 0 && self.conversation.reveal();
        if self.conversation.revealing {
            self.reveal_next(tries - 1, w, cx);
        }
    }

    /// Look at the place of the button once the list is drawn.
    fn reveal_next(&mut self, tries: u8, w: &mut Window, cx: &mut Context<Self>) {
        self.conversation.revealing = true;
        // The first callback runs before the list is drawn again.
        cx.on_next_frame(w, move |_, w, cx| {
            cx.on_next_frame(w, move |client, w, cx| {
                client.reveal_button(tries, w, cx);
            });
        });
    }

    fn take_message(&mut self, text: String, take: Take, w: &mut Window, cx: &mut Context<Self>) {
        match take {
            // Something newer in the clipboard stays there.
            Take::Copy(number) if !crate::grid::is_last_copy(number) => {}
            Take::Copy(_) => {
                if !crate::platform::text::copied(ClipboardItem::new_string(text), cx) {
                    return self.status("The clipboard is busy. Copy again.", cx);
                }
                self.status("Message copied.", cx);
            }
            Take::Quote => {
                if let Err(e) = self.conversation.insert_quote(&text, w, cx) {
                    self.status(e, cx);
                }
            }
        }
    }

    /// The menu of a link, and of the text that is selected.
    pub(super) fn link_menu(
        &mut self,
        source: &Rc<Layout>,
        row: usize,
        control: Control,
        at: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let reader = &self.conversation;
        if let Control::Open(start) | Control::CopyLink(start) = control
            && Rc::ptr_eq(source, &reader.layout)
            && reader.controls(row).contains(&control)
        {
            let link = reader.link_text(row, start);
            self.selection_menu(Target::Link(link), at, w, cx);
        }
    }

    /// Press a button of a message, with the mouse or the keyboard.
    pub(super) fn press_control(
        &mut self,
        source: &Rc<Layout>,
        row: usize,
        control: Control,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let reader = &mut self.conversation;
        // A live update can replace the rows between painting and pressing.
        if !Rc::ptr_eq(source, &reader.layout) || !reader.controls(row).contains(&control) {
            return;
        }
        let join = |blocks: &[Block]| {
            let texts: Vec<_> = blocks.iter().map(|b| b.text.as_str()).collect();
            texts.join("\n")
        };
        match (control, source.row(row)) {
            (Control::Fold, Row::Header(i)) => {
                reader.change_view(cx, |layout, len| layout.toggle(i, len));
            }
            (Control::View, Row::Header(i)) => {
                reader.change_view(cx, |layout, len| layout.switch_view(i, len));
            }
            (Control::Copy | Control::Quote, Row::Header(i)) => {
                let s = &source.sections[i];
                let text = join(&reader.blocks[s.start..s.start + s.count]);
                let take = match control {
                    Control::Copy => Take::Copy(crate::grid::begin_copy()),
                    _ => Take::Quote,
                };
                let state = self.chat.as_ref().map(|chat| chat.state);
                let partial = state.and_then(|s| s.partial).filter(|_| i == 0);
                let Some(place) = state.map(|state| state.place()) else {
                    return self.take_message(text, take, w, cx);
                };
                let wanted = if let Some(serial) = partial {
                    Wanted::Message(serial)
                } else if s.id.starts_with("user-") {
                    // The view can cut a long one.
                    let sent = self.chat.as_ref().unwrap().sent_text(&s.id, &text);
                    if let Some(sent) = sent.map(str::to_owned) {
                        return self.take_message(sent, take, w, cx);
                    }
                    Wanted::Prompt {
                        id: s.id.clone(),
                        shown: text.clone(),
                    }
                } else {
                    return self.take_message(text, take, w, cx);
                };
                let reply = match &self.mode {
                    Mode::Chat(Projection::Events {
                        channel: Some(channel),
                        ..
                    }) => channel.whole(wanted).ok(),
                    _ => None,
                };
                cx.spawn_in(w, async move |this, cx| {
                    let whole = match reply {
                        Some(reply) => reply.recv().await.ok().flatten(),
                        None => None,
                    };
                    let _ = this.update_in(cx, |this, w, cx| {
                        // The user can be somewhere else by now.
                        let chat = this.chat.as_ref().filter(|_| this.in_chat());
                        if chat.is_none_or(|chat| chat.state.moved(place)) {
                            return;
                        }
                        match whole {
                            Some(whole) => this.take_message(whole, take, w, cx),
                            None => this.status(crate::worker::BUSY, cx),
                        }
                    });
                })
                .detach();
            }
            (Control::Patch, Row::Text { block, .. }) => {
                reader.toggle_patch(block, &self.mode, cx);
            }
            (Control::CopyCode, Row::Text { block, .. }) => {
                let code = block + 1..block + 1 + source.code_below(block);
                let text = code_text(&reader.blocks[block].text, &reader.blocks[code]);
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.status("Code copied.", cx);
            }
            (Control::CopyLink(start), _) => {
                cx.write_to_clipboard(ClipboardItem::new_string(reader.link_text(row, start)));
                self.status("Copied visible text to clipboard.", cx);
            }
            (Control::Picture(number), _) => {
                let picture = reader.row_pictures(row)[number].clone();
                if self.has_pictures(cx) {
                    self.open_picture(picture, true, cx);
                }
            }
            (Control::Open(start), Row::Text { block, .. }) => {
                let text = reader.link_text(row, start);
                let sections = source.sections.iter();
                let below = sections.skip_while(|s| s.start + s.count <= block);
                let live = self.chat.as_ref().and_then(|chat| chat.live.as_ref());
                let folder = live.and_then(|live| live.folder(below.map(|s| &*s.id)));
                let folder = folder.map(PathBuf::from);
                if let Some(url) = crate::grid::web_url(&text) {
                    cx.open_url(url.as_str());
                } else if let Some((path, line, column)) = crate::worker::chat_file(&text) {
                    if self.in_chat() && self.local_terminal(cx) && !self.view.watching() {
                        self.open_chat_path(path.into_owned().into(), line, column, folder, cx);
                    } else {
                        self.status(
                            "Cannot read the working folder. Choose a running local terminal.",
                            cx,
                        );
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_reading_jumps_over_replies_and_folded_notices_without_wrapping() {
        let sections = ["user-0", "message-1", "notice-2", "user-1", "message-4"]
            .into_iter()
            .enumerate()
            .map(|(start, id)| Section {
                id: id.into(),
                title: String::new(),
                kind: SectionKind::Card,
                start,
                count: 1,
            })
            .collect();
        let blocks = ["Explain", "Here", "Notice", "Show me", "Example"].map(|text| Block {
            text: text.into(),
            style: "body".into(),
            links: vec![],
        });
        let lines = blocks
            .iter()
            .map(|_| crate::worker::rich::Line::default())
            .collect();
        let layout = Layout::default().project(&[], &blocks, sections, lines);
        let jump = |from, back| {
            let target = layout.user_message(from, back)?;
            let row = layout.span(target)?.start;
            Some(layout.visible(&blocks, row + 1)?.text.as_str())
        };
        assert_eq!(jump(4, true), Some("Show me"));
        assert_eq!(jump(3, true), Some("Explain"));
        assert_eq!(jump(0, true), None);
        assert_eq!(jump(0, false), Some("Show me"));
        assert_eq!(jump(3, false), None);

        // The message with the keyboard can go away.
        let place = layout.place(&blocks, layout.span(3).unwrap().start);
        let place = place.unwrap();
        let before: Vec<_> = (layout.sections[..3].iter())
            .map(|s| s.id.clone())
            .collect();
        let left = |gone: &[usize]| {
            let mut next = layout.clone();
            let mut i = 0;
            next.sections.retain(|_| (!gone.contains(&i), i += 1).0);
            next.sections[next.nearest(&place, &before)].id.clone()
        };
        assert_eq!(left(&[0]), "user-1");
        assert_eq!(left(&[3]), "notice-2");
        assert_eq!(left(&[2, 3, 4]), "message-1");
        assert_eq!(left(&[0, 1, 2, 3]), "message-4");
    }
}
