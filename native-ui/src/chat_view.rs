//! A read-only projection of a validated plugin document. Text positions refer
//! to this document only. Neither wrapping nor inline controls create PTY cells.
mod adapter;
mod chat;
#[path = "editor.rs"]
mod editor;
mod layout;
mod original;
pub(crate) use original::OriginalPrompt;
mod paint;
mod sections;
use gladterm_plugin::{Composer, Section};
use layout::{Layout, Row};

use crate::i18n::tr;
use crate::{
    Client,
    worker::{
        Block,
        rich::{Gutter, Ink, Line, Marker},
    },
};
pub(crate) use editor::{Draft, TextEdit};
use gpui::{
    App, ClipboardItem, Context, Div, Entity, FocusHandle, FontWeight, HighlightStyle,
    KeyDownEvent, ListAlignment, ListState, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels,
    Point, StyledText, TextLayout, Window, div, list, prelude::*, px, rgb,
};
use std::{ops::Range, rc::Rc};
use unicode_general_category::{GeneralCategory, get_general_category};

pub fn check_paste(text: &str, multiline: bool) -> Result<(), &'static str> {
    use GeneralCategory::*;
    if text.len() > 8192 {
        return Err("Shorten the draft to 8 KiB before pasting.");
    }
    // Only checked multiline prompts get interior LF. Never add a
    // terminator or pass an embedded bracketed-paste terminator.
    if multiline && text.ends_with('\n') {
        return Err("Remove the trailing newline before reviewing your prompt.");
    }
    if text.is_empty()
        || text.chars().any(|ch| {
            ch != ' '
                && !(multiline && ch == '\n')
                && matches!(
                    get_general_category(ch),
                    Control
                        | Format
                        | PrivateUse
                        | Unassigned
                        | LineSeparator
                        | ParagraphSeparator
                        | SpaceSeparator
                )
        })
    {
        return Err(if multiline {
            "Remove controls and invisible separators before pasting."
        } else {
            "Use one printable line. Remove newlines, controls and invisible separators."
        });
    }
    Ok(())
}

fn selection_highlight(light: bool) -> HighlightStyle {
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
    Link(usize),
    Marker(Marker),
}

// Plugin offsets count Unicode scalar values. Convert monotonically, only
// splitting around visible controls. No per-word or per-character elements.
fn fragments(
    block: &Block,
    interactive: bool,
    marks: &[(Range<usize>, Ink)],
) -> Vec<(Range<usize>, Fragment)> {
    let mut result = Vec::new();
    let mut chars = block.text.char_indices();
    let mut scalar = 0;
    let mut at = |target| {
        while scalar < target {
            chars.next();
            scalar += 1;
        }
        chars.offset()
    };
    let mut end = 0;
    // Markdown markers precede all prose and links in a paragraph.
    for (range, ink) in marks {
        let Ink::Marker(marker) = ink else { break };
        if end < range.start {
            result.push((end..range.start, Fragment::Text));
        }
        result.push((range.clone(), Fragment::Marker(*marker)));
        end = range.end;
    }
    for (i, link) in block.links.iter().enumerate() {
        if !interactive && !link.copies() {
            continue;
        }
        let (a, b) = link.bounds();
        let start = at(a);
        if end < start {
            result.push((end..start, Fragment::Text));
        }
        end = at(b);
        result.push((start..end, Fragment::Link(i)));
    }
    if end < block.text.len() {
        result.push((end..block.text.len(), Fragment::Text));
    }
    result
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
struct Selection {
    anchor: Position,
    head: Position,
}

impl Selection {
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

    fn text(&self, blocks: &[Block], layout: &Layout) -> String {
        if self.anchor == self.head {
            return String::new();
        }
        let start = self.anchor.0.min(self.head.0);
        let end = self.anchor.0.max(self.head.0);
        (start..=end)
            .filter_map(|row| {
                let block = layout.visible(blocks, row)?;
                if block.style == "separator" {
                    return None;
                }
                let text = &block.text;
                Some(&text[self.within(row, 0..text.len())])
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[derive(Clone, Copy, PartialEq)]
enum EditorMode {
    Hidden,
    Local,
}

pub struct ChatView {
    blocks: Vec<Block>,
    layout: Rc<Layout>,
    rows: ListState,
    mode: EditorMode,
    selection: Option<Selection>,
    focus: FocusHandle,
    pub(crate) editor: Entity<Draft>,
}

impl ChatView {
    pub fn new(cx: &mut App) -> Self {
        Self {
            blocks: vec![],
            layout: Rc::default(),
            rows: ListState::new(0, ListAlignment::Top, px(100.)),
            mode: EditorMode::Hidden,
            selection: None,
            focus: cx.focus_handle(),
            editor: cx.new(|cx| Draft::new(cx)),
        }
    }

    pub fn document(&mut self, blocks: Vec<Block>, sections: Vec<Section>, lines: Vec<Line>) {
        if blocks == self.blocks {
            if sections == self.layout.sections {
                return;
            }
            if self.layout.only_progress_changed(&sections) {
                // Header-only updates must not interrupt a drag or invalidate
                // a selection. The progress track can change the header height.
                Rc::make_mut(&mut self.layout).sections = sections;
                self.rows.remeasure_items(0..self.layout.len(blocks.len()));
                return;
            }
        }
        let layout = self.layout.project(&self.blocks, &blocks, sections, lines);
        let count = layout.len(blocks.len());
        if count != self.layout.len(self.blocks.len()) {
            self.reflow(count);
        } else {
            self.rows.remeasure_items(0..count);
        }
        self.layout = Rc::new(layout);
        self.blocks = blocks;
        self.selection = None;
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
        self.blocks = Vec::new();
        self.layout = Rc::default();
        if self.editor.read(cx).composer.is_some() {
            self.editor
                .update(cx, |draft, cx| draft.configure(None, cx));
        }
        self.rows.set_follow_mode(gpui::FollowMode::Normal);
        self.rows.reset(0);
        self.selection = None;
        self.mode = EditorMode::Hidden;
        self.editor.update(cx, |draft, cx| {
            draft.set_commands(&[]);
            draft.reset(cx);
        });
    }

    pub fn remember(&self, cx: &mut App) -> Result<(), &'static str> {
        self.editor.update(cx, |draft, _| draft.remember())
    }

    pub fn transformed(&mut self, before: &str, text: String, cx: &mut App) -> bool {
        self.editor.update(cx, |draft, cx| {
            if draft.composing() || draft.searching() || draft.text() != before {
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
        if draft.text() == sent && !draft.searching() && !self.composing(cx) {
            self.editor.update(cx, |draft, cx| {
                let _ = draft.remember();
                draft.set_text(String::new(), cx);
            });
        }
    }

    pub fn editable_text<'a>(&self, cx: &'a App) -> Result<&'a str, &'static str> {
        let text = self.editor.read(cx).text();
        if self.mode == EditorMode::Hidden {
            Err("Use Terminal to interact with this screen.")
        } else if self.editor.read(cx).searching() {
            Err("Choose a draft or press Esc to close history first.")
        } else if self.composing(cx) {
            Err("Finish composing or press Escape first.")
        } else {
            Ok(text)
        }
    }

    pub(crate) fn selection_text(&self) -> String {
        self.selection
            .as_ref()
            .map(|s| s.text(&self.blocks, &self.layout))
            .unwrap_or_default()
    }

    fn quote(&self, window: &mut Window, cx: &mut App) -> Result<(), &'static str> {
        if self.composing(cx) {
            return Err("Finish composing or press Escape first.");
        }
        let text = self.selection_text();
        if text.is_empty() {
            return Err("Write a prompt or quote text above. Enter adds a line.");
        }
        self.insert_quote(&text, window, cx)
    }

    pub(crate) fn insert_quote(
        &self,
        text: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), &'static str> {
        self.editable_text(cx)?;
        let quote = format!("> {}\n", text.replace('\n', "\n> "));
        self.editor.update(cx, |draft, cx| {
            draft.reset(cx);
            window.focus(&draft.focus, cx);
            draft.insert(&quote, cx);
            window.notify_text_input_changed(&draft.focus);
        });
        Ok(())
    }

    fn selectable(
        &self,
        row: usize,
        line: Div,
        spans: Vec<(usize, TextLayout)>,
        cx: &Context<Client>,
    ) -> Div {
        // A projection may be replaced between painting and event dispatch.
        let source = self.layout.clone();
        let spans = Rc::new(spans);
        let hit = move |reader: &ChatView, p: Point<Pixels>| {
            if !Rc::ptr_eq(&source, &reader.layout) {
                return None;
            }
            // The empty margin to the right selects through the final letter.
            // Copy controls occupy space but never contribute text.
            let (start, layout) = spans.iter().min_by_key(|(_, layout)| {
                let b = layout.bounds();
                let dy = (b.top() - p.y).max(p.y - b.bottom()).max(px(0.));
                let dx = (b.left() - p.x).max(p.x - b.right()).max(px(0.));
                (dy, dx)
            })?;
            let index = layout.index_for_position(p).unwrap_or_else(|i| i);
            Some((row, start + index))
        };
        let drag = hit.clone();
        line.cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |client, event: &MouseDownEvent, window, cx| {
                    let reader = &mut client.conversation;
                    if !reader.composing(cx)
                        && let Some(pos) = hit(reader, event.position)
                    {
                        // Selecting in the document ends the old selection
                        // in the draft. Quoting must not overwrite it later.
                        reader.editor.update(cx, Draft::reset);
                        window.focus(&reader.focus, cx);
                        reader.selection = Some(Selection {
                            anchor: pos,
                            head: pos,
                        });
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(
                cx.listener(move |client, event: &MouseMoveEvent, window, cx| {
                    let reader = &mut client.conversation;
                    if event.dragging()
                        && reader.focus.is_focused(window)
                        && let Some(pos) = drag(reader, event.position)
                        && let Some(selection) = &mut reader.selection
                    {
                        selection.head = pos;
                        cx.notify();
                    }
                }),
            )
    }

    fn link(
        &self,
        row: usize,
        line: Div,
        text: Div,
        range: Range<usize>,
        light: bool,
        cx: &Context<Client>,
    ) -> Div {
        use gpui::ClickEvent;
        let visible = &self.layout.visible(&self.blocks, row).unwrap().text[range.clone()];
        let url = crate::grid::web_url(visible);
        let path = crate::worker::chat_path(visible);
        let line = if url.is_some() || path.is_some() {
            let source = self.layout.clone();
            let path = path.map(|(p, line, column)| (std::path::PathBuf::from(p), line, column));
            line.child(text
                .id(("open-link", range.start))
                .role(gpui::Role::Link)
                .aria_label(visible.to_owned())
                .cursor_pointer()
                .text_color(rgb(if light { 0x07598c } else { 0x82baff }))
                .underline()
                .on_click(cx.listener(move |client, event: &ClickEvent, _, cx| {
                    let dragged = matches!(event, ClickEvent::Mouse(e) if
                        (e.down.position.x - e.up.position.x).abs() > px(3.) ||
                        (e.down.position.y - e.up.position.y).abs() > px(3.));
                    if dragged || event.click_count() != 1 || !Rc::ptr_eq(&source, &client.conversation.layout) {
                        return;
                    }
                    if let Some(url) = &url {
                        cx.open_url(url.as_str());
                    } else if let Some((path, line, column)) = &path {
                        if client.in_chat() && client.local_terminal(cx) && !client.view.watching() {
                            client.open_chat_path(path.clone(), *line, *column, cx);
                        } else {
                            client.status("Cannot read the working folder. Choose a running local terminal.", cx);
                        }
                    }
                })))
        } else {
            line.child(text)
        };
        let source = self.layout.clone();
        line.child(
            chat::copy_icon("Copy", range.start, light)
                .mx(px(2.))
                .on_click(cx.listener(move |client, _, _, cx| {
                    if Rc::ptr_eq(&source, &client.conversation.layout) {
                        let block = source.visible(&client.conversation.blocks, row).unwrap();
                        cx.write_to_clipboard(ClipboardItem::new_string(
                            block.text[range.clone()].to_owned(),
                        ));
                        client.status("Copied visible text to clipboard.", cx);
                    }
                })),
        )
    }

    fn render_row(
        &self,
        row: usize,
        chat: Option<&crate::chat::Profile>,
        cx: &Context<Client>,
    ) -> gpui::AnyElement {
        let (index, section) = match self.layout.row(row) {
            Row::Header(i) => return self.message_header(i, chat.unwrap(), cx),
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
            return self.table_row(row, block, marks, columns, widths, cx);
        }
        let theme = crate::theme::Theme::get(cx);
        // ChatView sections and fenced code paint their own dark backgrounds.
        let light = gutter.is_none()
            && !matches!(style, "added" | "removed")
            && if chat.is_some() {
                theme.chat.is_light() && !self.layout.alternate(section.unwrap())
            } else {
                section.is_none() && style != "accent" && theme.background.is_light()
            };
        let mut line = if chat.is_some() {
            self.message_line(index, section.unwrap(), style, gutter, cx)
        } else {
            paragraph(style, cx.global())
                .when(light, |s| s.text_color(rgb(theme.background.ink(0xd0dbe9))))
        };
        let mut spans = Vec::new();
        let interactive = false;
        for (range, part) in fragments(block, interactive, marks) {
            let selected = self
                .selection
                .as_ref()
                .map_or(0..0, |s| s.within(row, range.clone()));
            if let Fragment::Marker(marker) = part {
                let ui = theme.ui();
                let slot = div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(22.))
                    .h(px(20.))
                    .when(!selected.is_empty(), |s| s.bg(rgb(0x346490)));
                line = line.child(match marker {
                    Marker::Bullet => {
                        slot.child(crate::icon!("circle-fill", 5.).text_color(rgb(ui.muted)))
                    }
                    Marker::Task(done) => slot.child(crate::icons::checkbox(done, ui)),
                    Marker::Quote => slot.child(div().w(px(3.)).h_full().bg(rgb(ui.accent))),
                });
                continue;
            }
            let styled = paint::fragment(&block.text, range.clone(), marks, selected, light);
            spans.push((range.start, styled.layout().clone()));
            let text = div()
                .flex_none()
                .max_w_full()
                .whitespace_normal()
                .child(styled);
            line = if matches!(part, Fragment::Link(_)) {
                self.link(row, line, text, range, light, cx)
            } else {
                line.child(text)
            };
        }
        if chat.is_some() && style == "label" && self.layout.code_below(index) > 0 {
            // List rows measure their own box, excluding any outer margin.
            line = div()
                .w_full()
                .pt_2()
                .child(self.code_header(index, line, cx));
        }
        let line = self.selectable(row, line, spans, cx);
        line.id(("row", row)).into_any()
    }

    fn scroller(&self, margin: Pixels, cx: &Context<Client>) -> gpui::Stateful<Div> {
        div()
            // GPUI retains a press by element ID until release. A replacement
            // document can reuse every row and button index.
            .id(("document", Rc::as_ptr(&self.layout) as usize))
            .on_mouse_down(MouseButton::Right, cx.listener(Client::document_menu))
            .line_height(px(20.))
            .track_focus(&self.focus)
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .overflow_hidden()
            .child(
                list(
                    self.rows.clone(),
                    cx.processor(|client, row, _, cx| {
                        client.conversation.render_row(
                            row,
                            client
                                .in_chat()
                                .then(|| &client.chat.as_ref().unwrap().harness),
                            cx,
                        )
                    }),
                )
                .flex_1()
                .px(margin)
                .py_4(),
            )
            .children(crate::scrollbar::vertical(&self.rows, cx))
            .on_key_down(cx.listener(|client, event: &KeyDownEvent, _, cx| {
                let k = &event.keystroke;
                if k.key == "c" && k.modifiers.secondary(cx) {
                    let text = client.conversation.selection_text();
                    if !text.is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                        client.status("Copied selected text.", cx);
                    }
                    cx.stop_propagation();
                }
            }))
    }
}
impl Client {
    pub(super) fn toggle_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.composing(cx) {
            return self.status(crate::COMPOSING, cx);
        }
        if self.handoff.is_none() {
            self.conversation
                .editor
                .update(cx, |draft, cx| draft.toggle_history(window, cx));
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            &"a".repeat(8193),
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
            ("PTY\t已连接", "table"),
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
            selected.text(&blocks, &layout),
            "名称\t状态\nPTY\t已连接\n\n备注"
        );
        assert_eq!(
            selected.text(&blocks, &Layout::default()),
            "名称 | 状态\n--- | ---\nPTY | 已连接\n\n备注"
        );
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
        let pieces = fragments(&blocks[0], true, &[]);
        assert_eq!(
            pieces,
            vec![
                (0..7, Fragment::Text),
                (7..9, Fragment::Link(0)),
                (9..11, Fragment::Link(1))
            ]
        );
        let selected = Selection {
            head: (0, 3),
            anchor: (1, 3),
        };
        assert_eq!(selected.text(&blocks, &Layout::default()), "🙂abcd\n后");
    }
}
