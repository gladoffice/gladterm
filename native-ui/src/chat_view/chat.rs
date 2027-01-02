//! Shared chat surface. Transcript rows keep the ChatView's selection and copy
//! coordinates; neither the composer nor the live footer is part of that list.
use super::{
    ChatView, Client, Gutter, Row,
    buttons::{Control, is_tool, is_work},
};
use crate::i18n::{msg, tr};
use crate::speech::Spoken;
use crate::theme::{Color, Preferences, Theme};
use crate::worker::rich::{Ink, Inset};
use crate::{
    Handoff, Mode, Projection,
    chat::{Blocker, OPEN_COMPOSER, Profile},
};
use gladterm_plugin::{Block, Section, SectionKind};
use gpui::{
    App, Context, Div, FontWeight, MouseButton, Pixels, StyledText, Window, accesskit::Live, div,
    prelude::*, px, rgb, size,
};
use pulldown_cmark::Alignment;
use std::{cell::RefCell, collections::HashMap};

fn accent_on_dark(accent: Color) -> u32 {
    if accent.is_light() {
        accent.0
    } else {
        accent.mix(Color(0xffffff), 60).0
    }
}

pub(super) fn button_frame(cx: &gpui::App, label: &'static str) -> gpui::Stateful<Div> {
    crate::button::button(label, tr(label))
        .font(crate::fonts::Face::Interface.current(cx))
        .px_2()
        .min_h(px(27.))
        .flex()
        .items_center()
        .rounded_md()
        .text_size(crate::theme::ui_text(cx))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(0x9caec6))
        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
}

fn button(cx: &gpui::App, label: &'static str) -> gpui::Stateful<Div> {
    button_frame(cx, label).hover(|s| s.bg(rgb(0x28374a)).text_color(rgb(0xe6edf7)))
}

pub(super) fn action(cx: &gpui::App, label: &'static str) -> gpui::Stateful<Div> {
    button(cx, label).child(tr(label))
}

/// A square button with a symbol. Its name is the tooltip.
fn symbol_action(cx: &gpui::App, label: &'static str) -> gpui::Stateful<Div> {
    symbol_with_keys(cx, label, "")
}

/// The tooltip also shows the keys that do the same.
fn symbol_with_keys(cx: &gpui::App, label: &'static str, keys: &str) -> gpui::Stateful<Div> {
    let tip = if keys.is_empty() {
        tr(label).to_owned()
    } else {
        format!("{} ({keys})", tr(label))
    };
    let icon = match label {
        "Source" | "Preview" => crate::icon!(own "markdown", 16.),
        "Quote" => crate::icon!("quote", 15.),
        "Stop" => crate::icon!("ban", 16.),
        "Find in conversation" => crate::icon!(own "search", 16.),
        _ => crate::icon!("copy", 15.),
    };
    button(cx, label)
        .flex_none()
        .w(px(27.))
        .px_0()
        .justify_center()
        .tooltip(crate::tabs::tip(tip))
        .child(icon)
}

/// Chat shows the end of a long conversation. Search has the rest.
pub(super) fn earlier(cx: &Context<Client>) -> Div {
    let theme = Theme::get(cx);
    div().w_full().flex().justify_center().pb_2().child(
        button(cx, "Find earlier messages")
            .gap_1()
            .text_color(rgb(theme.chat.ink(0xb6c9df)))
            .child(crate::icons::symbol(
                "search",
                include_bytes!("../../../assets/search.svg"),
                14.,
            ))
            .child(tr("Find earlier messages"))
            .on_click(cx.listener(|client, _, w, cx| client.find_messages(w, cx))),
    )
}

pub(super) fn copy_icon(label: &'static str, id: usize, light: bool) -> gpui::Stateful<Div> {
    crate::button::button((label, id), tr(label))
        .tooltip(crate::tabs::tip(tr(label)))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(24.))
        .rounded_md()
        .text_color(rgb(if light { 0x07598c } else { 0xb3c8e4 }))
        .hover(|s| s.bg(gpui::rgba(0x779dcc30)))
        .child(crate::icon!("copy", 15.))
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
}

pub(super) fn close_button(cx: &gpui::App) -> gpui::Stateful<Div> {
    button(cx, "Close")
        .flex_none()
        .tooltip(crate::tabs::tip(tr("Close")))
        .child(crate::icon!("x", 15.))
}

// Match from the newest prompt back. The same text may have been sent and
// answered before, or be queued more than once.
fn split_queue<'a>(
    queue: &'a [String],
    sections: &[Section],
    blocks: &[Block],
) -> (Vec<usize>, Vec<&'a str>) {
    let mut cards = Vec::new();
    let mut rest = Vec::new();
    for text in queue.iter().rev() {
        let shown = crate::worker::prompt_text(text);
        let card = sections.iter().enumerate().rev().find(|(i, s)| {
            let lines = blocks[s.start..s.start + s.count].iter().map(|b| &*b.text);
            s.id.starts_with("user-")
                && !cards.contains(i)
                && crate::worker::notice::same(&shown, &lines.collect::<Vec<_>>().join("\n"))
        });
        match card {
            Some((i, _)) => cards.push(i),
            None => rest.push(text.as_str()),
        }
    }
    rest.reverse();
    (cards, rest)
}

/// Whether a section is what the user or the agent said. Tools, notices, plans
/// and answers to a question are not.
pub(super) fn is_spoken(section: &Section) -> bool {
    use crate::worker::{ANSWERS, PLAN, calls, notice};
    let others = [notice::ID, PLAN, ANSWERS, calls::ID];
    section.kind == SectionKind::Card && !others.iter().any(|&id| section.id.starts_with(id))
}

/// Whether a message stands on the right, as those of the user do by default.
fn on_right(section: &Section, prefs: &Preferences) -> bool {
    !prefs.chat_one_side && section.id.starts_with("user-")
}

/// The height of a line of ordinary text at this font size.
pub(super) fn line_height(size: f32) -> f32 {
    (size * 1.56).round()
}

/// The place of a list number with its dot. Two digits have room, so 9 and 10
/// stand above each other.
pub(super) fn number_width(prefs: &Preferences) -> Pixels {
    px((f32::from(prefs.chat_size) * 2.2).round())
}

/// The place of a bullet, a checkbox or the bar of a quote.
pub(super) const MARKER: f32 = 22.;

/// How far the text of these list items is from the edge.
pub(super) fn inset_width(inset: Inset, prefs: &Preferences) -> Pixels {
    px(MARKER) * f32::from(inset.bullets) + number_width(prefs) * f32::from(inset.numbers)
}

/// The color behind the text of a section.
pub(super) fn surface(section: &Section, theme: &Theme) -> Color {
    if !is_spoken(section) {
        theme.chat
    } else if section.id.starts_with("user-") {
        theme.message
    } else {
        theme.reply()
    }
}

/// The widths of the messages in one pass of drawing. Each row asks for that of
/// its whole message.
pub(super) struct Widths {
    /// What the list gives to each row.
    pub room: Pixels,
    pub bubbles: RefCell<HashMap<usize, Pixels>>,
}

impl ChatView {
    /// The width of a bubble, which the name and the buttons above it share.
    pub(super) fn width(
        &self,
        section: usize,
        widths: &Widths,
        window: &Window,
        prefs: &Preferences,
    ) -> Pixels {
        let limit = match prefs {
            _ if prefs.chat_wide_bubbles => return widths.room,
            _ if prefs.chat_one_side => widths.room,
            _ => widths.room * 0.85,
        };
        let mut bubbles = widths.bubbles.borrow_mut();
        *bubbles.entry(section).or_insert_with(|| {
            let short = self.short_width(section, window, prefs);
            short.map_or(limit, |width| width.min(limit))
        })
    }

    /// Draw one row of a message as a part of its bubble. Rows are separate in the
    /// list, so each one finds the same width and only the outer ones are round.
    pub(super) fn bubble(
        &self,
        row: usize,
        section: usize,
        line: impl IntoElement,
        widths: &Widths,
        window: &Window,
        cx: &App,
    ) -> Div {
        let s = &self.layout.sections[section];
        if !is_spoken(s) {
            return div().w_full().child(line);
        }
        let prefs = cx.global::<Preferences>();
        let first = matches!(self.layout.row(row - 1), Row::Header(_));
        let last = self.layout.section(row + 1) != Some(section);
        div()
            .w_full()
            .flex()
            .when(on_right(s, prefs), |s| s.justify_end())
            .when(last, |s| s.pb_1())
            .child(
                div()
                    .w(self.width(section, widths, window, prefs))
                    .flex_none()
                    .px_2()
                    .bg(rgb(surface(s, prefs.colors()).0))
                    .when(first, |s| s.pt_2().rounded_t_xl())
                    .when(last, |s| s.pb_2().rounded_b_xl())
                    .child(line),
            )
    }

    /// The width of a short message without lists, code or tables. Others take
    /// all the room.
    fn short_width(&self, section: usize, window: &Window, prefs: &Preferences) -> Option<Pixels> {
        let s = &self.layout.sections[section];
        let blocks = (s.start..s.start + s.count.min(21)).map(|i| (i, &self.blocks[i]));
        let size: usize = blocks.clone().map(|(_, b)| b.text.len()).sum();
        if s.count > 20 || size > 600 || self.layout.alternate(section) {
            return None;
        }
        let pictures = self.section_pictures(section).len();
        let mut widest = match pictures {
            0 => px(0.),
            n => super::pictures::width(n),
        };
        for (i, block) in blocks {
            let line = self.layout.line(i, Some(section));
            let block = line.and_then(|l| l.display.as_deref()).unwrap_or(block);
            let marks = line.map_or(&[][..], |l| &l.spans);
            if block.style != "body"
                || line.is_some_and(|l| l.gutter.is_some() || l.code)
                || !marks.iter().all(|(_, ink)| matches!(ink, Ink::Inline(_)))
            {
                return None;
            }
            let mut font = crate::fonts::Face::Chat.font(prefs);
            if !marks.is_empty() {
                font.weight = FontWeight::BOLD;
            }
            let run = gpui::TextRun {
                len: 0,
                font,
                color: gpui::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let size = px(f32::from(prefs.chat_size));
            let system = window.text_system();
            let run = gpui::TextRun {
                len: block.text.len(),
                ..run
            };
            let text = system.layout_line(&block.text, size, &[run], None).width;
            // Each link has a button to copy it.
            let buttons = super::buttons::links(block, false).len();
            widest = widest.max(text + px(30.) * buttons as f32);
        }
        // The padding of the row and of the bubble, and room for rounding.
        Some(widest.ceil() + px(24. + 16. + 2.))
    }

    pub(crate) fn editing(&self, window: &Window, cx: &App) -> bool {
        self.visible() && self.text_focused(window, cx)
    }

    pub(crate) fn follow_chat(&self) {
        self.rows.set_follow_mode(gpui::FollowMode::Tail);
    }

    /// Whether this changed anything.
    pub(crate) fn set_queue(&mut self, items: Vec<String>, listed: bool) -> bool {
        let new = self.queue != items || self.queue_listed != listed;
        self.queue = items;
        self.queue_listed = listed;
        new
    }

    fn split_queue(&self) -> (Vec<usize>, Vec<&str>) {
        let sections = if self.queue_listed {
            &self.layout.sections[..]
        } else {
            &[]
        };
        split_queue(&self.queue, sections, &self.blocks)
    }

    /// List queued prompts that the transcript does not show yet.
    fn queued(&self, margin: Pixels, cx: &App) -> Option<gpui::Stateful<Div>> {
        let (_, rest) = self.split_queue();
        let theme = Theme::get(cx);
        let muted = theme.chat.ink(0xa9bbd1);
        (!rest.is_empty()).then(|| {
            div()
                .id("queued-prompts")
                .role(gpui::Role::List)
                .aria_label(tr("Queued"))
                .flex_none()
                .max_h(px(150.))
                .overflow_y_scroll()
                .mx(margin)
                .mb_2()
                .flex()
                .flex_col()
                .gap_1()
                .text_size(crate::theme::ui_text(cx))
                .text_color(rgb(muted))
                .children(rest.into_iter().map(|text| {
                    div()
                        .flex()
                        .flex_none()
                        .items_start()
                        .gap_2()
                        .px_3()
                        .py_1()
                        .rounded_lg()
                        .bg(rgb(theme.message.0))
                        .child(crate::icon!("clock", 14.).mt(px(3.)).text_color(rgb(muted)))
                        .child(div().flex_none().child(tr("Queued")))
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .line_clamp(3)
                                .text_color(rgb(theme.message.ink(0xe4efff)))
                                .child(text.trim().to_owned()),
                        )
                }))
        })
    }

    pub(super) fn message_header(
        &self,
        row: usize,
        index: usize,
        h: &Profile,
        widths: &Widths,
        window: &Window,
        cx: &Context<Client>,
    ) -> gpui::AnyElement {
        let section = &self.layout.sections[index];
        let source = self.layout.clone();
        let folded = self.layout.folded(index);
        let user = section.id.starts_with("user-");
        let work = is_work(section);
        let notice = section.id.starts_with(crate::worker::notice::ID)
            || section.id.starts_with(crate::worker::PLAN)
            || section.id.starts_with(crate::worker::ANSWERS);
        let quiet = work || notice;
        let queued = user && !self.queue.is_empty() && self.split_queue().0.contains(&index);
        let theme = Theme::get(cx);
        let prefs = cx.global::<Preferences>();
        let spoken = is_spoken(section);
        let right = on_right(section, prefs);
        let glyph = match section.kind {
            SectionKind::Activity { state } if work => super::sections::activity_glyph(state),
            _ => None,
        };
        let badge = match section.kind {
            SectionKind::Activity { state } if !work => {
                Some(super::sections::activity_badge(state))
            }
            _ => None,
        };
        let tool = is_tool(section);
        let background = if tool { theme.tab } else { theme.chat };
        let title = self.speaker(section, &h.title).to_owned();
        let state = match section.kind {
            SectionKind::Activity { state } => {
                format!("{title} · {}", tr(super::sections::activity_badge(state).0))
            }
            _ => title.clone(),
        };
        let mut bar = div()
            .id(("message", index))
            .when(!tool && !quiet, |s| {
                s.role(gpui::Role::Heading)
                    .aria_level(1)
                    .aria_label(title.clone())
            })
            .when(self.on_message(row), |s| {
                s.when(tool || quiet, |s| {
                    s.role(gpui::Role::Group).aria_label(state.clone())
                })
                .aria_active_descendant()
            })
            .flex()
            .items_center()
            .map(|s| {
                if spoken {
                    // The edges of the bubble. A longer name goes beyond it.
                    s.min_w(self.width(index, widths, window, prefs))
                        .max_w(widths.room)
                        .gap_2()
                        .justify_between()
                } else {
                    s.w_full().gap_1().px_3().min_w_0()
                }
            })
            .when(right, |s| s.flex_row_reverse())
            .when(tool, |s| {
                s.mt_2()
                    .rounded_t_md()
                    .bg(rgb(background.0))
                    .when(folded, |s| s.rounded_b_md())
            })
            .py(px(if quiet {
                0.
            } else if tool {
                4.
            } else {
                8.
            }));
        let heading = div()
            .id("fold-message")
            .role(gpui::Role::Button)
            .aria_label(state)
            .aria_expanded(!folded)
            .cursor_pointer()
            .flex()
            .when(!spoken, |s| s.flex_1())
            .min_w_0()
            .items_center()
            .gap_2()
            .min_h(px(27.))
            .hover(|s| s.text_color(rgb(background.ink(theme.accent.0))))
            .when(!user && !tool && !quiet, |s| s.child(h.mark(21.)))
            .when_some(glyph, |s, (icon, color)| {
                s.child(icon.text_color(rgb(background.ink(color))))
            })
            .when(user, |s| {
                s.child(crate::icon!("circle-user-round", 18.).text_color(rgb(theme.accent.0)))
            })
            .when_some(badge, |s, (label, fg, bg)| {
                s.child(
                    div()
                        .flex_none()
                        .rounded_md()
                        .bg(rgb(bg))
                        .text_color(rgb(fg))
                        .text_size(crate::theme::ui_text(cx))
                        .line_height(px(19.))
                        .px_2()
                        .child(tr(label)),
                )
            })
            .text_size(crate::theme::ui_text(cx))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(background.ink(if quiet { 0x8fa6c3 } else { 0xeff4fc })))
            .child(div().min_w_0().truncate().child(title))
            .when(queued, |s| {
                s.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_1()
                        .font_weight(FontWeight::NORMAL)
                        .text_color(rgb(background.ink(0xa9bbd1)))
                        .child(crate::icon!("clock", 14.))
                        .child(tr("Queued")),
                )
            })
            .child(super::sections::chevron(folded).text_color(rgb(background.ink(0x8fa6c3))))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(move |client, _, w, cx| {
                client.press_control(&source, row, Control::Fold, w, cx);
            }));
        bar = bar.child(self.control(heading, row, Control::Fold, cx));
        let hidden = spoken && !self.shows_buttons(index, prefs);
        let mut buttons = div()
            .relative()
            .flex()
            .flex_none()
            .gap_1()
            .when(hidden, |s| s.opacity(0.));
        for control in self.header_controls(index).into_iter().skip(1) {
            let switched = control == Control::View && self.layout.alternate(index);
            let label = match control {
                Control::View if switched => "Preview",
                Control::View => "Source",
                Control::Quote => "Quote",
                _ => "Copy",
            };
            let source = self.layout.clone();
            let button = symbol_action(cx, label)
                .text_color(rgb(background.ink(0xa6bdd8)))
                .when(switched, |s| s.bg(rgb(0x184362)).text_color(rgb(0xabe4ff)))
                .on_click(cx.listener(move |client, _, w, cx| {
                    client.press_control(&source, row, control, w, cx);
                }));
            buttons = buttons.child(self.control(button, row, control, cx));
        }
        // A finger cannot hover. Its first tap only shows the buttons.
        let buttons = buttons.when(hidden, |s| {
            let id = section.id.clone();
            s.child(div().absolute().inset_0().on_mouse_down(
                MouseButton::Left,
                cx.listener(move |client, _, _, cx| {
                    client.conversation.tapped = Some(id.clone());
                    cx.stop_propagation();
                    cx.notify();
                }),
            ))
        });
        let bar = bar.when(!folded, |s| s.child(buttons));
        let bar = if spoken {
            div()
                .w_full()
                .flex()
                .when(right, |s| s.justify_end())
                .child(bar)
                .into_any_element()
        } else {
            bar.into_any_element()
        };
        if self.unread.first != Some(index) {
            return bar;
        }
        let color = rgb(theme.chat.ink(0x9bdcff));
        let rule = || div().flex_1().h(px(1.)).bg(color);
        div()
            .w_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .text_sm()
                    .text_color(color)
                    .child(rule())
                    .child(crate::speech::text(tr("New messages")))
                    .child(rule()),
            )
            .child(bar)
            .into_any()
    }

    pub(super) fn code_header(
        &self,
        row: usize,
        index: usize,
        line: Div,
        cx: &Context<Client>,
    ) -> Div {
        let source = self.layout.clone();
        let button =
            copy_icon("Copy code", index, false).on_click(cx.listener(move |client, _, w, cx| {
                client.press_control(&source, row, Control::CopyCode, w, cx);
            }));
        line.child(div().flex_1())
            .child(self.control(button, row, Control::CopyCode, cx))
    }

    pub(super) fn table_row(
        &self,
        row: usize,
        b: &super::Block,
        marks: &[(std::ops::Range<usize>, crate::worker::rich::Ink)],
        (alignment, widths): ([Alignment; 8], [u8; 8]),
        room: Pixels,
        cx: &Context<Client>,
    ) -> gpui::Stateful<Div> {
        let prefs = cx.global::<Preferences>();
        let font = f32::from(prefs.chat_size);
        let theme = *prefs.colors();
        let surface = if b.style == "table-head" {
            theme.chat.mix(theme.accent, 13)
        } else {
            theme.chat.mix(theme.foreground, 4)
        };
        let mut cells = div()
            .font(crate::fonts::Face::Chat.font(prefs))
            .flex()
            .w_full()
            .bg(rgb(surface.0))
            .text_color(rgb(surface.ink(0xdce3ee)))
            .when(b.style == "table-head", |s| {
                s.text_color(rgb(surface.ink(0xe4efff)))
                    .font_weight(FontWeight::SEMIBOLD)
            })
            .text_size(px(font))
            .line_height(px(font + 8.))
            .border_b_1()
            .border_color(rgb(theme.ui().border));
        // Columns without room for a letter stand below each other.
        let columns = b.text.split('\t').count();
        let stacked = room < px((font + 24.) * columns as f32);
        if stacked {
            cells = cells.flex_col();
        }
        let mut start = 0;
        let parts = super::fragments(b, &[]);
        for ((text, align), width) in b.text.split('\t').zip(alignment).zip(widths) {
            let end = start + text.len();
            let mut spans = vec![];
            let mut cell = div()
                .when(!stacked, |s| s.flex_1().flex_grow(f32::from(width)))
                .when(start > 0 && !stacked, |s| {
                    s.border_l_1().border_color(rgb(theme.ui().border))
                })
                .min_w_0()
                .flex()
                .flex_wrap()
                .items_center()
                .content_center()
                .when(align == Alignment::Center, |s| s.justify_center())
                .when(align == Alignment::Right, |s| s.justify_end())
                .px_3()
                .py_1();
            for (part, kind) in &parts {
                let range = part.start.max(start)..part.end.min(end);
                if range.is_empty() {
                    continue;
                }
                let mut from = range.start;
                for (n, line) in b.text[range].split('\n').enumerate() {
                    let range = from..from + line.len();
                    from = range.end + 1;
                    if n > 0 {
                        // Takes a whole row, so that the next text starts below it.
                        // A line without text keeps its height.
                        let end = range.start - 1;
                        let empty = end == start || b.text.as_bytes()[end - 1] == b'\n';
                        let height = if empty { font + 8. } else { 0. };
                        cell = cell.child(div().w_full().h(px(height)));
                    }
                    if range.is_empty() {
                        continue;
                    }
                    let selected = self
                        .selection
                        .as_ref()
                        .map_or(0..0, |s| s.within(row, range.clone()));
                    let shaped = super::paint::fragment(
                        &b.text,
                        range.clone(),
                        marks,
                        selected,
                        surface.is_light(),
                        false,
                        None,
                    );
                    spans.push((range.start, shaped.layout().clone()));
                    let item = div()
                        .min_w_0()
                        .max_w_full()
                        .whitespace_normal()
                        .child(shaped);
                    cell = if matches!(kind, super::Fragment::Link(_)) {
                        self.link(row, cell, item, range, surface.is_light(), cx)
                    } else {
                        cell.child(item)
                    };
                }
            }
            if spans.is_empty() {
                let empty = StyledText::new("");
                spans.push((start, empty.layout().clone()));
                cell = cell.child(empty);
            }
            // Each cell takes its own clicks. Text of another one can be nearer.
            let source = super::Source::Message(row, self.layout.clone());
            cells = cells.child(self.selectable(source, cell, spans, cx));
            start = end + 1;
        }
        cells.id(("table-row", row))
    }
    pub(super) fn message_line(
        &self,
        index: usize,
        section: usize,
        style: &str,
        gutter: Option<Gutter>,
        cx: &App,
    ) -> Div {
        let prefs = cx.global::<Preferences>();
        let theme = prefs.colors();
        let body = f32::from(prefs.chat_size);
        let mono = f32::from(prefs.font_size);
        let s = &self.layout.sections[section];
        let surface = surface(s, theme);
        let row = div()
            .font(crate::fonts::Face::Chat.font(prefs))
            .flex()
            .flex_wrap()
            .items_center()
            .w_full()
            .flex_none()
            .px_3()
            .py(px(2.))
            .line_height(px(line_height(body)))
            .text_size(px(body))
            .text_color(rgb(surface.ink(0xdce3ee)));
        let user = s.id.starts_with("user-");
        let row = row.when(user, |s| s.text_color(rgb(theme.message.ink(0xe4efff))));
        if s.id.starts_with(crate::worker::notice::ID) {
            return row.text_color(rgb(surface.ink(0xa9bbd1)));
        }
        if s.id.starts_with(crate::worker::ANSWERS) {
            return if self.blocks[index]
                .text
                .starts_with(crate::worker::calls::ANSWER)
            {
                row.pl_5().font_weight(FontWeight::SEMIBOLD)
            } else {
                row.text_color(rgb(surface.ink(0xa9bbd1)))
            };
        }
        if matches!(s.kind, SectionKind::Activity { .. }) {
            return row
                .bg(rgb(theme.composer.0))
                .rounded_b_md()
                .py_2()
                .font(crate::fonts::Face::Terminal.font(prefs))
                .text_size(px(mono))
                .line_height(px(mono + 6.))
                .text_color(rgb(theme.composer.ink(if style == "removed" {
                    0xffacb3
                } else {
                    0xb4c7df
                })));
        }
        if gutter.is_some() || self.layout.alternate(section) {
            return row
                .bg(rgb(gutter
                    .and_then(super::sections::diff_background)
                    .unwrap_or(0x0b1018)))
                .text_color(rgb(0xdce3ee))
                .text_size(px(mono))
                .line_height(px(mono + 6.))
                .font(crate::fonts::Face::Terminal.font(prefs))
                .min_h(px(24.));
        }
        // The parser hides the closing line of a fence, however it is written.
        let text = &self.blocks[index].text;
        // The user can write one without a fence.
        let closing = !user && text == "```"
            || self
                .layout
                .line(index, Some(section))
                .and_then(|line| line.display.as_ref())
                .is_some_and(|shown| shown.text.is_empty() && shown.style == "body");
        match style {
            "label" if self.layout.code_below(index) > 0 => row
                .py(px(6.))
                .rounded_t_md()
                .bg(rgb(0x202c3c))
                .line_height(px(body + 4.))
                .text_color(rgb(0xb3c8e4)),
            "title" | "label" => row
                .text_size(px(body + if style == "title" { 4. } else { 2. }))
                .pt_3()
                .pb_1()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(surface.ink(0xf4f7fc)))
                .line_height(px(body + 10.)),
            "accent" => row
                .bg(rgb(theme.composer.0))
                .text_color(rgb(theme.composer.ink(0xbacde4))),
            "added" | "removed" | "code" => super::paragraph(style, prefs),
            "separator" => row.h(px(1.)).bg(rgb(0x364459)),
            _ if closing => row.bg(rgb(0x0b1018)).rounded_b_md().h(px(8.)),
            _ if text.is_empty() => row.h(px(8.)),
            _ => row,
        }
    }
}

impl Client {
    /// Chat sends text. The original program takes a picture from the clipboard
    /// itself, and an ACP agent has no other input.
    pub(crate) fn refuse_picture(
        &mut self,
        _: gpui::Entity<super::Draft>,
        _: &super::PictureRefused,
        cx: &mut Context<Self>,
    ) {
        let refused = tr("Chat sends text only. The picture was not added.");
        if self.native_target().is_some() {
            let hint = tr("F6 opens the original terminal and keeps your draft.");
            self.status([refused, hint].join("   ·   "), cx);
        } else {
            self.status(refused, cx);
        }
    }

    fn find_messages(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let find = crate::tabs::Action::Run(gladterm_control::Action::Find);
        self.request(Handoff::Tab(find), w, cx);
    }

    pub(super) fn toggle_adapter(&mut self, cx: &mut Context<Self>) {
        let chat = self.chat.as_mut().unwrap();
        chat.details_open = !chat.details_open;
        cx.notify();
    }

    /// `menu` is the focus that an open menu has taken over.
    pub(crate) fn render_chat(
        &mut self,
        menu: Option<&gpui::FocusHandle>,
        cx: &mut Context<Self>,
    ) -> Div {
        let chat = self.chat.as_ref().unwrap();
        let h = &chat.harness;
        let s = chat.state;
        let pane = self.area.unwrap();
        let theme = *Theme::get(cx);
        let compact = px(pane.w) < crate::theme::ui_width(cx, 560.);
        let side = px(if compact { 8. } else { 24. });
        let prefs = cx.global::<Preferences>();
        let pad = if prefs.full_width {
            px(0.)
        } else {
            px(((pane.w - 840.) / 2.).max(0.))
        };
        let original = self.original_active();
        let preview = self.original_visible();
        let blocker = self.send_blocker();
        let conflict = matches!(blocker, Some(Blocker::OriginalDraft(_)));
        // The user can hide the composer. Then only the prompt itself matters.
        let hidden = matches!(blocker, Some(Blocker::Paused(OPEN_COMPOSER)));
        let blocked = blocker.is_some() && (!hidden || preview);
        let watching = self.view.watching();
        let activity = self.live_activity().unwrap();
        let ui = theme.ui_on(theme.chat);
        let (status, color) = crate::tabs::activity_badge(activity, ui);
        let detail = if self.frame.exit.is_some() {
            "Exited"
        } else if watching {
            "Watching"
        } else if chat.retrying {
            crate::feed::RETRYING
        } else if self.form_visible() {
            "Waiting for your answer"
        } else if blocked
            && !(h.has_helper() && chat.permission_blocks(&self.frame))
            && let Some((seq, Some(advice))) = chat.screen_advice
            && seq == self.frame.seq
        {
            advice
        } else if chat.question.is_some() {
            "Answer in Terminal"
        } else if chat.permission_blocks(&self.frame) {
            if h.has_helper() {
                "Permission required"
            } else {
                "Check permissions in Terminal"
            }
        } else if matches!(
            self.mode,
            crate::Mode::Chat(crate::Projection::Events {
                checking: Some(_),
                ..
            })
        ) {
            "Checking message…"
        } else if chat.other_dialog(&self.frame) {
            "Check Terminal"
        } else if chat.sending {
            "Sending…"
        } else if h.draft_only() && (s.status.is_empty() || s.idle) {
            "Draft only · F6 for Terminal"
        } else if s.status.is_empty() || chat.starting.is_some() {
            "Connecting…"
        } else if original {
            "Original prompt"
        } else if conflict {
            "Draft in Terminal"
        } else if s.idle && blocked && !h.draft_only() {
            "Check Terminal"
        } else if s.idle && s.elsewhere {
            "This conversation is open in another tab"
        } else if activity == crate::overview::State::Ready {
            "Ready"
        } else {
            s.status
        };
        let running = chat
            .live
            .as_ref()
            .is_some_and(|live| live.running && !live.cancelling && !live.readonly);
        let native = self.can_stop();
        let running = running || native;
        let keys = if native || self.service_turn().is_some() {
            "Esc Esc"
        } else {
            ""
        };
        let turn = s.prompts;
        let stop = (chat.live.is_some() && h.is_opencode()).then_some(s.view);
        let paused = blocked && s.idle && !h.draft_only();
        let alert = !watching && (chat.permission_blocks(&self.frame) || conflict || paused);
        let signal = Color(color);
        let detail = tr(detail);
        let chip = theme.chat.mix(signal, 13);
        // Background and text of a label in this bar.
        let tint = |ink: u32, dark: (u32, u32)| {
            if theme.chat.is_light() {
                (theme.chat.mix(Color(ink), 15).0, ink)
            } else {
                dark
            }
        };
        let latest = tint(ui.link, (0x203850, 0x9bdcff));
        let remote = tint(ui.link, (0x184362, 0xbde9ff));
        let stopping = tint(ui.error, (0x3c282d, 0xffb7ac));
        let header = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .px(px(if compact { 10. } else { 20. }))
            .h(px(48.))
            .border_b_1()
            .border_color(rgb(theme.chat.mix(theme.foreground, 12).0))
            .child(h.mark(21.).text_color(rgb(theme.chat.ink(0xe4efff))))
            .when(!compact, |row| {
                row.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(rgb(theme.chat.ink(0xe4efff)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(crate::speech::text(h.title.clone())),
                )
            })
            .when_some(self.route.host(), |row, host| {
                row.child(
                    div()
                        .flex_none()
                        .max_w(px((pane.w * 0.24).min(200.)))
                        .truncate()
                        .px_2()
                        .rounded_md()
                        .bg(rgb(remote.0))
                        .text_color(rgb(remote.1))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(crate::theme::ui_text(cx))
                        .line_height(px(23.))
                        .child(if compact {
                            "SSH".into()
                        } else {
                            format!("SSH  {}", host.target)
                        }),
                )
            })
            .child(
                div()
                    .id("chat-status")
                    .role(gpui::Role::Button)
                    .aria_label(status)
                    .aria_expanded(chat.details_open)
                    .announced(Live::Polite)
                    .tooltip(crate::tabs::tip(tr("Adapter")))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    // The detail beside it gives way first.
                    .map(|s| if compact { s.min_w_0() } else { s.flex_none() })
                    .gap_2()
                    .min_h(px(25.))
                    .px_2()
                    .rounded_full()
                    .bg(rgb(chip.0))
                    .hover(|s| s.bg(rgb(chip.mix(signal, 12).0)))
                    .text_size(crate::theme::ui_text(cx))
                    .text_color(rgb(chip.ink(0xc3daf4)))
                    .child(crate::icon!("circle-fill", 8.).text_color(rgb(signal.0)))
                    .child(div().min_w_0().truncate().child(status))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(cx.listener(|client, _, _, cx| client.toggle_adapter(cx))),
            )
            .when(!detail.is_empty() && detail != status, |row| {
                row.child(
                    div()
                        .id("chat-detail")
                        .spoken(detail)
                        .min_w_0()
                        .truncate()
                        .tooltip(crate::tabs::tip(detail.to_owned()))
                        .text_size(crate::theme::ui_text(cx))
                        .text_color(rgb(theme.chat.ink(if alert { 0xffce98 } else { 0xc3daf4 })))
                        .child(detail),
                )
            })
            .child(div().flex_1())
            .when(
                !self.conversation.blocks.is_empty() && !self.conversation.rows.is_following_tail(),
                |row| {
                    row.child(
                        button(cx, "Latest")
                            .gap_1()
                            .child(crate::icon!("arrow-down", 14.))
                            .when(!compact, |b| b.child(tr("Latest")))
                            .when(self.conversation.unread.count > 0, |b| {
                                b.child(self.conversation.unread.count.to_string())
                            })
                            .when(compact, |b| b.tooltip(crate::tabs::tip(tr("Latest"))))
                            .flex_none()
                            .bg(rgb(latest.0))
                            .text_color(rgb(latest.1))
                            .on_click(cx.listener(|client, _, _, cx| {
                                client.conversation.follow_chat();
                                cx.notify();
                            })),
                    )
                },
            )
            .when(running && !watching && self.frame.exit.is_none(), |row| {
                row.child(
                    symbol_with_keys(cx, "Stop", keys)
                        .text_color(rgb(stopping.1))
                        .bg(rgb(stopping.0))
                        .on_click(cx.listener(move |client, _, w, cx| {
                            if native {
                                return client.press_key(true, w, cx);
                            }
                            let command = match stop {
                                Some(view) => crate::worker::acp::Command::Stop { view },
                                None => crate::worker::acp::Command::Cancel { turn },
                            };
                            client.acp_command(command, w, cx);
                        })),
                )
            })
            .when(
                self.frame.inline.is_some() && h.is_acp() && !watching && s.idle && !chat.sending,
                |row| {
                    row.child(
                        action(cx, "Exit ACP")
                            .text_color(rgb(theme.chat.ink(0xb6c9df)))
                            .on_click(cx.listener(move |client, _, w, cx| {
                                if client.conversation.has_draft(cx) || client.composing(cx) {
                                    return client.status(
                                        "Save or clear your draft before leaving Chat.",
                                        cx,
                                    );
                                }
                                client.acp_command(
                                    crate::worker::acp::Command::Exit { turn },
                                    w,
                                    cx,
                                );
                            })),
                    )
                },
            )
            .when(preview, |row| {
                let label = if original {
                    "Show composer"
                } else {
                    "Original prompt"
                };
                let glyph = if original {
                    crate::icon!("pencil", 16.)
                } else {
                    crate::icon!("terminal", 16.)
                };
                row.child(
                    button(cx, label)
                        .flex_none()
                        .gap_1()
                        .text_color(rgb(theme.chat.ink(0xb6c9df)))
                        .child(glyph)
                        .when(px(pane.w) >= crate::theme::ui_width(cx, 780.), |b| {
                            b.child(tr(label))
                        })
                        .tooltip(crate::tabs::tip(tr(label)))
                        .on_click(cx.listener(move |client, _, w, cx| {
                            client.request(Handoff::OriginalPrompt(!original), w, cx);
                        })),
                )
            })
            .child(
                symbol_action(cx, "Find in conversation")
                    .text_color(rgb(theme.chat.ink(0xb6c9df)))
                    .on_click(cx.listener(|client, _, w, cx| client.find_messages(w, cx))),
            );
        let mut root = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(header);
        if chat.details_open {
            root = root.child(self.adapter_panel(blocker.as_ref(), cx));
        }
        if let Some(message) = chat.live.as_ref().and_then(|live| live.issue.as_ref()) {
            root = root.child(
                div()
                    .id("chat-issue")
                    .spoken(message.clone())
                    .announced(Live::Assertive)
                    .flex_none()
                    .px_5()
                    .py_2()
                    .text_size(crate::theme::ui_text(cx))
                    .bg(rgb(0x382629))
                    .text_color(rgb(0xffc4b8))
                    .child(message.clone()),
            );
        }
        let document_menu = menu == Some(self.conversation.focus());
        let messages = div()
            .id("messages")
            .when(self.conversation.blocks.is_empty() && !document_menu, |s| {
                s.role(gpui::Role::Group)
                    .aria_label(msg("Chat with {}", &[&h.title]))
                    .track_focus(self.conversation.focus())
            })
            .on_key_down(cx.listener(|client, event: &gpui::KeyDownEvent, _, cx| {
                let k = &event.keystroke;
                if k.key == "c" && crate::platform::input::is_command(event, cx) {
                    let text = client.selected_chat_text();
                    if !text.is_empty() {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                        client.status("Copied selected text.", cx);
                    }
                    cx.stop_propagation();
                }
            }))
            .px(pad)
            .flex()
            .flex_1()
            .min_h_0()
            .overflow_hidden();
        let loading = matches!(
            self.mode,
            Mode::Chat(Projection::Events { channel: None, .. })
        );
        root = root.child(if self.conversation.blocks.is_empty() && loading {
            // The log is read at once. A welcome in between would only flash.
            messages
        } else if self.conversation.blocks.is_empty() {
            let original = div()
                .max_w_full()
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .when(pane.h > 440., |s| s.child(h.mark(if compact { 34. } else { 46. })))
                .text_color(rgb(theme.chat.ink(0xe4efff)))
                .child(
                    div()
                        .text_color(rgb(theme.chat.ink(0xf2f5fc)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(crate::theme::ui_text(cx))
                        .line_height(px(32.))
                        .child(crate::speech::text(msg("Chat with {}", &[&h.title]))),
                )
                .child(div().px_4().text_center().text_color(rgb(theme.chat.ink(0x9bafc8))).text_size(crate::theme::ui_text(cx)).child(crate::speech::text(tr(if self.view.watching() {
                        "Watching only   ·   Select to copy   ·   Take control to type"
                    } else if h.is_acp() {
                        "Send a prompt here. Press F6 for the connection log."
                    } else if h.draft_only() {
                        "F6 opens Terminal for sign-in, permissions and sending. Replies appear here."
                    } else if blocker.is_some() {
                        "F6 opens the original terminal and keeps your draft."
                    } else {
                        "Write a message below to get started."
                    }))));
            // The message box and what is around it need the rest.
            let room = pane.h - 240.;
            let shown = if self.waits(cx) || room < 96. {
                original.into_any_element()
            } else {
                let id = cx.entity_id();
                crate::packages::part(
                    crate::packages::Place::ChatWelcome,
                    (pane.w - 2. * f32::from(pad), room),
                    cx.weak_entity().into(),
                    |cx| self.seen(id, cx),
                    original,
                    cx,
                )
            };
            messages.flex_col().justify_center().items_center().child(shown)
        } else {
            let corner = (!self.waits(cx)).then(|| {
                crate::packages::corner(cx.weak_entity().into(), || self.seen(cx.entity_id(), cx), cx)
            });
            let messages = self.reach_messages(messages.relative(), cx);
            messages
                .when(!cx.global::<Preferences>().chat_buttons, |s| {
                    s.child(self.conversation.pointer_watch(cx))
                })
                .child(self.conversation.scroller(
                    side,
                    px(pane.w) - (pad + side) * 2.,
                    self.speech.is_some(),
                    document_menu,
                    cx,
                ))
                .children(corner.flatten())
        });
        root = root.children(self.conversation.queued(pad + side, cx));
        let terminal_colors = cx.global::<Preferences>().terminal();
        let reader = &mut self.conversation;
        if let Some((selection, text)) = &mut reader.status_selection
            && !text.is_empty()
        {
            let rows: Vec<_> = h
                .footer(&self.frame)
                .map(|line| line.iter().map(|run| &*run.1).collect::<String>().into())
                .collect();
            if !selection.keep_status(&rows, text) {
                reader.status_selection = None;
            }
        }
        let mut spans = Vec::new();
        let mut rows = Vec::new();
        let hides_status = cx.global::<Preferences>().chat_hide_status;
        let info: Vec<_> = h
            .footer(&self.frame)
            .filter(|_| !hides_status)
            .enumerate()
            .map(|(row, line)| {
                let selected = reader
                    .status_selection
                    .as_ref()
                    .filter(|(_, text)| !text.is_empty())
                    .map_or(0..0, |(s, _)| {
                        s.within(row, 0..line.iter().map(|run| run.1.len()).sum())
                    });
                let highlight = super::selection_highlight(theme.status.is_light());
                let (line, layout, text) = crate::grid::line(line, selected, highlight, |run| {
                    let fg = Color(terminal_colors.resolve(run.2, run.6[0]));
                    let fg = if theme.status.is_light() && fg.is_light() {
                        fg.mix(Color(0x082439), 65).0
                    } else {
                        fg.0
                    };
                    if fg == 0xd9e2ef {
                        theme.status.ink(0xa6b9cf)
                    } else {
                        fg
                    }
                });
                spans.push((row, layout));
                rows.push(text);
                line
            })
            .collect();
        if preview || info.is_empty() {
            reader.status_selection = None;
        }
        if let Some(p) = self.permission_request() {
            root = root.child(
                div()
                    .flex_none()
                    .px(pad)
                    .child(self.permission_panel(p, cx)),
            );
        }
        if self.form_visible() {
            root = root.child(div().flex_none().px(pad).child(self.form_panel(cx)));
        } else if preview && chat.answered.is_none() {
            root = self.track_original(root.child(self.original_panel(cx)), cx);
        }
        if !watching && !original {
            if self.conversation.visible() {
                root = root.children(self.task_list(pad + side, cx));
            }
            root = root
                .children(self.plugin_row(pad + side, cx))
                .child(self.chat_composer(pad + side, blocker, cx));
        }
        if !hides_status {
            root = root.children(self.acp_status(cx));
        }
        if !preview && !info.is_empty() {
            let prefs = cx.global::<Preferences>();
            let font = f32::from(prefs.status_size);
            let status = div()
                .flex()
                .flex_col()
                .flex_none()
                .px(pad + side)
                .py_1()
                .bg(rgb(theme.status.0))
                .font(crate::fonts::Face::Status.font(prefs))
                .line_height(px(font + 6.))
                .text_size(px(font))
                .text_color(rgb(theme.status.ink(0xa6b9cf)))
                .on_mouse_down(MouseButton::Right, cx.listener(Client::document_menu))
                .children(info);
            root = root.child(self.conversation.selectable(
                super::Source::Status(rows.into()),
                status,
                spans,
                cx,
            ));
        }
        root
    }

    fn draft_conflict(&self, original: String, compact: bool, cx: &Context<Self>) -> Div {
        let included = self
            .conversation
            .editor
            .read(cx)
            .text()
            .lines()
            .any(|line| line == original);
        let title = if included {
            "Draft copied to Chat"
        } else {
            "There’s a draft in Terminal"
        };
        let guidance = if included {
            "Clear the original in Terminal, then press F6 to send from Chat."
        } else {
            "Add this draft to Chat and clear it in Terminal. Nothing will be sent."
        };
        let buttons = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .when(!included, |row| {
                row.child(
                    action(cx, "Add to Chat")
                        .text_color(rgb(accent_on_dark(Theme::get(cx).accent)))
                        .bg(rgb(0x1b3951))
                        .on_click(cx.listener({
                            let original = original.clone();
                            move |c, _, w, cx| c.import_original(&original, w, cx)
                        })),
                )
            })
            .child(
                action(cx, "Edit in Terminal")
                    .text_color(rgb(0xe4ecf7))
                    .bg(rgb(0x34445b))
                    .on_click(cx.listener(|c, _, w, cx| c.request(Handoff::Terminal, w, cx))),
            );
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap_1()
            .px_3()
            .py_2()
            .mb_2()
            .rounded_md()
            .bg(rgb(0x222c3b))
            .border_l_2()
            .border_color(rgb(0xffbc74))
            .child(
                div()
                    .flex()
                    .gap_1()
                    .when(compact, |d| d.flex_col())
                    .when(!compact, |d| d.items_center())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(crate::theme::ui_text(cx))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(0xffcf96))
                            .child(crate::speech::text(tr(title))),
                    )
                    .child(buttons),
            )
            .child(
                div()
                    .truncate()
                    .text_size(crate::theme::ui_text(cx))
                    .text_color(rgb(0xf1f5fb))
                    .child(original),
            )
            .child(
                div()
                    .text_size(crate::theme::ui_text(cx))
                    .text_color(rgb(0xafc2d7))
                    .child(crate::speech::text(tr(guidance))),
            )
    }

    fn accept_suggestion(&mut self, suggestion: &str, w: &mut Window, cx: &mut Context<Self>) {
        if self.conversation.editable_text(cx) == Ok("")
            && self.send_blocker().is_none()
            && self
                .chat
                .as_ref()
                .and_then(|c| c.harness.suggestion(&self.frame))
                .as_deref()
                == Some(suggestion)
        {
            self.conversation.add_to_draft(suggestion, w, cx);
        }
    }

    fn native_completion(&self, cx: &App) -> bool {
        let draft = self.conversation.editor.read(cx);
        draft.can_complete_at_end()
            && crate::chat::slash_token(draft.text())
            && self.chat.as_ref().is_some_and(|chat| {
                matches!(
                    chat.harness.detector,
                    crate::worker::profile::Detector::Native(_)
                ) && !chat.harness.is_opencode()
            })
    }

    fn task_list(&self, margin: Pixels, cx: &Context<Self>) -> Option<Div> {
        use crate::worker::tasks::{Status, progress};
        let chat = self.chat.as_ref()?;
        let (done, current) = progress(&chat.tasks)?;
        let open = chat.tasks_open;
        let theme = Theme::get(cx);
        let muted = rgb(theme.chat.ink(0xa9bbd1));
        let label = format!("{}  {done}/{}", tr("Tasks"), chat.tasks.len());
        let header = crate::button::button("chat-tasks", label.clone())
            .aria_expanded(open)
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .rounded_md()
            .hover(|s| s.bg(rgb(theme.message.0)))
            .child(if open {
                crate::icon!("chevron-down", 14.)
            } else {
                crate::icon!("chevron-right", 14.)
            })
            .child(div().flex_none().child(label))
            .when_some(current, |s, title| {
                s.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(rgb(theme.chat.ink(0xe4efff)))
                        .child(title.to_owned()),
                )
            })
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(|client, _, _, cx| {
                let chat = client.chat.as_mut().unwrap();
                chat.tasks_open = !chat.tasks_open;
                cx.notify();
            }));
        let mut panel = div()
            .flex_none()
            .mx(margin)
            .mb_1()
            .text_size(crate::theme::ui_text(cx))
            .text_color(muted)
            .child(header);
        if open {
            panel = panel.child(
                div()
                    .id("chat-task-list")
                    .role(gpui::Role::List)
                    .max_h(px((self.area?.h * 0.25).min(180.)))
                    .overflow_y_scroll()
                    .children(chat.tasks.iter().map(|task| {
                        let icon = match task.status {
                            Status::Done => crate::icon!("check", 14.),
                            Status::Current => crate::icon!("circle-fill", 8.),
                            Status::Pending => crate::icon!("clock", 14.),
                        };
                        div()
                            .flex()
                            .gap_2()
                            .px_2()
                            .py_1()
                            .when(task.status == Status::Current, |s| {
                                s.text_color(rgb(theme.chat.ink(0xe4efff)))
                                    .font_weight(FontWeight::SEMIBOLD)
                            })
                            .child(
                                div()
                                    .flex()
                                    .flex_none()
                                    .items_center()
                                    .justify_center()
                                    .size(px(14.))
                                    .mt(px(3.))
                                    .child(icon),
                            )
                            .child(div().min_w_0().flex_1().child(task.title.clone()))
                    })),
            );
        }
        Some(panel)
    }

    /// The plugins above the message box. They leave while anything waits for an
    /// answer, so that nothing they draw is next to it.
    fn plugin_row(&self, margin: Pixels, cx: &mut Context<Self>) -> Option<Div> {
        let pane = self.area.unwrap();
        if pane.h < 360.
            || !crate::packages::above_message(cx)
            || !self.conversation.visible()
            || self.waits(cx)
        {
            return None;
        }
        let (owner, id) = (cx.weak_entity().into(), cx.entity_id());
        let width = pane.w - 2. * f32::from(margin);
        let row = crate::packages::composer(width, owner, |cx| self.seen(id, cx), cx)?;
        Some(row.mx(margin).mb_1())
    }

    pub(crate) fn waits(&self, cx: &gpui::App) -> bool {
        let tabs = self.tabs.upgrade();
        self.asks() || tabs.is_some_and(|tabs| tabs.read(cx).waits(self))
    }

    /// Whether Chat itself shows a question. The service can report it later or,
    /// while Sessions shows another host, not at all.
    pub(crate) fn asks(&self) -> bool {
        self.chat.as_ref().is_some_and(|chat| {
            chat.asks(&self.frame) || chat.question.is_some() || chat.review.is_some()
        }) || self.form_visible()
            || self.original_visible()
    }

    fn chat_composer(
        &mut self,
        margin: Pixels,
        blocker: Option<Blocker>,
        cx: &mut Context<Self>,
    ) -> Div {
        let blocker = blocker.or_else(|| {
            self.conversation
                .composing(cx)
                .then_some(Blocker::Paused(crate::COMPOSING))
        });
        let can_send = blocker.is_none();
        let harness = &self.chat.as_ref().unwrap().harness;
        let copy_only = harness.draft_only();
        let hint = tr(match &blocker {
            Some(Blocker::OriginalDraft(_)) => "Sending paused until Terminal input is empty",
            Some(other) => other.message(),
            None => "Enter to send    ·    Shift Enter for a new line",
        });
        let pane = self.area.unwrap();
        let compact = px(pane.w) < crate::theme::ui_width(cx, 560.);
        if self.conversation.visible() {
            let theme = *Theme::get(cx);
            let width = px(pane.w) - margin * 2.;
            let draft = self.conversation.editor.read(cx);
            // While working, Claude uses the dim hint for queue controls.
            let suggestion = (can_send
                && self.chat.as_ref().unwrap().state.idle
                && draft.text().is_empty()
                && draft.can_complete_at_end())
            .then(|| harness.suggestion(&self.frame))
            .flatten();
            self.conversation.editor.update(cx, |editor, _| {
                if editor.text().is_empty()
                    && let Some(field) = &mut editor.composer
                {
                    field.placeholder = suggestion
                        .clone()
                        .unwrap_or_else(|| msg("Message {}…", &[&harness.title]));
                }
                editor.set_pane(size(width, px(pane.h)), true)
            });
            let muted = theme.composer.ink(0xa9bbd1);
            let warning = theme.composer.ink(0xffcc92);
            let mut compose = div()
                .flex_none()
                .mx(margin)
                .mb(px(if compact { 8. } else { 12. }))
                .p_2()
                .rounded_xl()
                .border_1()
                .border_color(rgb(if !can_send && !copy_only {
                    0x745637
                } else {
                    theme.composer.mix(theme.accent, 38).0
                }))
                .bg(rgb(theme.composer.0));
            let separate_hint = matches!(blocker, Some(Blocker::Paused(_))) && pane.w < 760.;
            if let Some(Blocker::OriginalDraft(original)) = blocker {
                compose = compose.child(self.draft_conflict(original, compact, cx));
            }
            if can_send {
                // Bubble after the editor so its own Tab completions keep priority.
                compose =
                    compose.on_key_down(cx.listener(|client, e: &gpui::KeyDownEvent, w, cx| {
                        if e.keystroke.key == "tab"
                            && e.keystroke.modifiers == gpui::Modifiers::default()
                            && !e.prefer_character_input
                            && client.enter_submits(w, cx)
                            && client.native_completion(cx)
                        {
                            cx.stop_propagation();
                            if !e.is_held {
                                client.send_slash_completion(w, cx);
                            }
                        }
                    }));
                if self.native_completion(cx) {
                    let ui = theme.ui();
                    compose = compose.child(
                        button(cx, "Terminal suggestions")
                            .mb_1()
                            .justify_between()
                            .gap_2()
                            .bg(rgb(ui.selected))
                            .text_color(rgb(ui.link))
                            .child(div().min_w_0().truncate().child(tr("Terminal suggestions")))
                            .when(!self.conversation.editor.read(cx).choosing_command(), |s| {
                                s.child("Tab")
                            })
                            .on_click(
                                cx.listener(|client, _, w, cx| client.send_slash_completion(w, cx)),
                            ),
                    );
                }
            }
            if let Some(text) = suggestion {
                let expected = text.clone();
                compose = compose
                    .capture_key_down(cx.listener(move |client, e: &gpui::KeyDownEvent, w, cx| {
                        if matches!(e.keystroke.key.as_str(), "tab" | "right")
                            && e.keystroke.modifiers == gpui::Modifiers::default()
                            && !e.prefer_character_input
                            && client.enter_submits(w, cx)
                            && client.conversation.editor.read(cx).text().is_empty()
                        {
                            cx.stop_propagation();
                            if !e.is_held {
                                client.accept_suggestion(&expected, w, cx);
                            }
                        }
                    }))
                    .child(
                        button(cx, "Terminal suggestions")
                            .mb_1()
                            .gap_2()
                            .child(crate::icon!("sparkles", 15.))
                            .child(tr("Terminal suggestions"))
                            .child("Tab")
                            .tooltip(crate::tabs::tip(text.clone()))
                            .on_click(cx.listener(move |client, _, w, cx| {
                                client.accept_suggestion(&text, w, cx)
                            })),
                    );
            }
            compose = compose.child(self.conversation.editor.clone());
            // Narrow panes must still explain why Enter won't send.
            if separate_hint {
                compose = compose.child(
                    div()
                        .mt_1()
                        .px_1()
                        .whitespace_normal()
                        .text_size(crate::theme::ui_text(cx))
                        .line_height(crate::theme::ui_text(cx) + px(4.))
                        .text_color(rgb(warning))
                        .child(hint),
                );
            }
            let control = |label| {
                symbol_action(cx, label)
                    .text_color(rgb(theme.tab.ink(0xc8d8ec)))
                    .bg(rgb(theme.tab.0))
            };
            let mut actions = div()
                .flex()
                .items_center()
                .gap_1()
                .mt_2()
                .child(control("Copy").on_click(cx.listener(|c, _, _, cx| c.copy_draft(cx))))
                // The last one, so that it moves no other button.
                .when(self.conversation.has_selection(), |s| {
                    s.child(control("Quote").on_click(cx.listener(|c, _, w, cx| {
                        if let Err(e) = c.conversation.quote(w, cx) {
                            c.status(e, cx)
                        }
                    })))
                })
                .child(div().flex_1());
            if !compact && !separate_hint {
                actions = actions.child(
                    div()
                        .id("send-hint")
                        .truncate()
                        .tooltip(crate::tabs::tip(hint))
                        .text_size(crate::theme::ui_text(cx))
                        .text_color(rgb(if can_send { muted } else { warning }))
                        .mr_2()
                        .child(hint),
                );
            }
            if !copy_only {
                let paused = if theme.composer.is_light() {
                    theme.composer.mix(Color(0x864703), 15).0
                } else {
                    0x423429
                };
                actions = actions.child(
                    div()
                        .id(if can_send { "send" } else { "send-paused" })
                        .role(gpui::Role::Button)
                        .aria_label(tr("Send"))
                        .when(!can_send, |s| {
                            s.aria_description(crate::platform::shortcuts::words(hint))
                        })
                        .rounded_lg()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .min_h(px(31.))
                        .px(px(if compact { 10. } else { 16. }))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(crate::theme::ui_text(cx))
                        .bg(rgb(if can_send { theme.accent.0 } else { paused }))
                        .text_color(rgb(if can_send {
                            theme.accent.ink(0xffffff)
                        } else {
                            warning
                        }))
                        // X11 unmarks before mouse-down. Stop the press before GPUI
                        // can pair it with a release on the redrawn Send button.
                        .capture_any_mouse_down(cx.listener(
                            |client, e: &gpui::MouseDownEvent, w, cx| {
                                if e.button == MouseButton::Left {
                                    w.prevent_default();
                                    client.conversation.refilled = false;
                                    if client.conversation.editor.read(cx).canceling_composition() {
                                        cx.stop_propagation();
                                    }
                                }
                            },
                        ))
                        .when(can_send, |s| {
                            s.cursor_pointer()
                                .hover(|s| {
                                    s.bg(rgb(if theme.accent.is_light() {
                                        theme.accent.mix(Color(0xffffff), 12).0
                                    } else {
                                        theme.ui().accent_hover
                                    }))
                                })
                                .on_click(cx.listener(|client, e, window, cx| {
                                    // The button was pressed for another text.
                                    if matches!(e, gpui::ClickEvent::Mouse(_))
                                        && client.conversation.refilled
                                    {
                                        return client.status(crate::chat::PROMPT_CHANGED, cx);
                                    }
                                    client.send_message(window, cx)
                                }))
                        })
                        .child(tr("Send"))
                        .when(can_send, |s| s.gap_1().child(crate::icon!("arrow-up", 15.))),
                );
            }
            compose.child(actions)
        } else {
            div().px_5().pb_2().child(
                action(cx, "Show composer")
                    .text_color(rgb(Theme::get(cx).chat.ink(0x9caec6)))
                    .on_click(cx.listener(|c, _, w, cx| c.request(Handoff::EventDraft, w, cx))),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_queued_prompts_each_mark_their_own_card() {
        let blocks = ["continue", "Working", "continue"].map(|text| Block {
            text: text.into(),
            style: "body".into(),
            links: vec![],
        });
        let sections = ["user-0", "message-1", "user-1"];
        let sections: Vec<_> = sections
            .into_iter()
            .enumerate()
            .map(|(start, id)| Section {
                id: id.into(),
                title: "You".into(),
                kind: SectionKind::Card,
                start,
                count: 1,
            })
            .collect();
        let queue = ["continue", "continue", "continue"].map(String::from);
        let (cards, rest) = split_queue(&queue[..2], &sections, &blocks);
        assert_eq!(cards, [2, 0]);
        assert!(rest.is_empty());
        // Only a prompt without a card of its own needs a separate row.
        let (cards, rest) = split_queue(&queue, &sections, &blocks);
        assert_eq!(cards, [2, 0]);
        assert_eq!(rest, ["continue"]);
        // Claude leaves out empty lines at the ends of a message.
        let blocks = ["", "Go on", " "].map(|text| Block {
            text: text.into(),
            style: "body".into(),
            links: vec![],
        });
        let sections = [Section {
            count: 3,
            ..sections[0].clone()
        }];
        let queue = ["Go on".to_owned()];
        assert_eq!(split_queue(&queue, &sections, &blocks).0, [0]);
        // The card has the same line ends as any prompt.
        let queue = ["\rGo on\r\n".to_owned()];
        assert_eq!(split_queue(&queue, &sections, &blocks).0, [0]);
    }
}
