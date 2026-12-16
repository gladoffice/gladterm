//! A read-only projection of a validated plugin document. Text positions refer
//! to this document only. Neither wrapping nor inline controls create PTY cells.
mod adapter;
mod chat;
#[path = "editor.rs"]
mod editor;
mod form;
mod layout;
mod paint;
mod sections;
use gladterm_plugin::{Composer, Screen, Section};
use layout::{Layout, Row};

use crate::i18n::tr;
use crate::{
    Client,
    worker::{
        AdapterInput, Block, DraftAction, Template,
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

fn paragraph(style: &str) -> Div {
    let row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .w_full()
        .flex_none()
        .min_h(px(24.))
        .line_height(px(25.))
        .text_size(px(16.))
        .text_color(rgb(0xd0dbe9))
        .px_3()
        .py_1()
        .rounded_md();
    match style {
        "title" => row
            .pb_3()
            .text_size(px(28.))
            .line_height(px(36.))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(0xf2f6ff)),
        "label" => row
            .pt_4()
            .text_size(px(13.))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(0x92a8c7)),
        "accent" => row
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(crate::SKY))
            .bg(rgb(0x113551)),
        "added" => row
            .font_family(crate::MONO)
            .text_color(rgb(0x94e9c2))
            .bg(rgb(0x153630)),
        "removed" => row
            .font_family(crate::MONO)
            .text_color(rgb(0xffacb3))
            .bg(rgb(0x38232e)),
        "code" => row
            .font_family(crate::MONO)
            .text_size(px(15.))
            .text_color(rgb(0xb6c8e3)),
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
    Plugin,
}

#[derive(Clone, PartialEq)]
enum Edit {
    Transform(DraftAction),
    Insert(Template),
}

pub struct Reader {
    blocks: Vec<Block>,
    layout: Rc<Layout>,
    actions: Vec<Edit>,
    rows: ListState,
    mode: EditorMode,
    selection: Option<Selection>,
    focus: FocusHandle,
    pub(crate) editor: Entity<Draft>,
    form: Option<Box<form::Form>>,
}

impl Reader {
    pub fn new(cx: &mut App) -> Self {
        Self {
            blocks: vec![],
            layout: Rc::default(),
            actions: vec![],
            rows: ListState::new(0, ListAlignment::Top, px(100.)),
            mode: EditorMode::Hidden,
            selection: None,
            focus: cx.focus_handle(),
            editor: cx.new(|cx| Draft::new(cx)),
            form: None,
        }
    }

    pub fn project(
        &mut self,
        screen: Screen,
        lines: Vec<Line>,
        readonly: bool,
        window: Option<&mut Window>,
        cx: &mut Context<Client>,
    ) {
        self.document(screen.blocks, screen.sections, lines);
        self.actions = if readonly {
            Vec::new()
        } else {
            screen.actions.into_iter().map(Edit::Transform).collect()
        };
        let mode = if readonly {
            EditorMode::Hidden
        } else {
            EditorMode::Plugin
        };
        self.configure(mode, screen.composer, window, cx);
    }

    // Events update the document only. The host owns the local editor and
    // never imports actions or shortcuts from the event response.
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
        input: Option<&AdapterInput>,
        window: Option<&mut Window>,
        cx: &mut Context<Client>,
    ) {
        self.actions.clear();
        let mode = if open {
            if let Some(input) = input {
                self.actions
                    .extend(input.templates.iter().cloned().map(Edit::Insert));
                self.editor
                    .update(cx, |draft, _| draft.set_commands(&input.commands));
            }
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
            // Inline actions affect wrapping even when the text is unchanged.
            if self.mode == EditorMode::Plugin || mode == EditorMode::Plugin {
                self.rows
                    .remeasure_items(0..self.layout.len(self.blocks.len()));
            }
            self.form = None;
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
        self.rows.reset(count);
        if !follow {
            self.rows.scroll_to(top);
        }
    }

    pub fn reset(&mut self, cx: &mut Context<Client>) {
        self.form = None;
        self.blocks = Vec::new();
        self.layout = Rc::default();
        if self.editor.read(cx).composer.is_some() {
            self.editor
                .update(cx, |draft, cx| draft.configure(None, cx));
        }
        self.actions.clear();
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

    pub fn visible(&self) -> bool {
        self.mode != EditorMode::Hidden
    }

    pub fn composing(&self, cx: &App) -> bool {
        self.editor.read(cx).composing() || self.form.as_ref().is_some_and(|f| f.composing(cx))
    }

    pub fn shortcut(&self, event: &KeyDownEvent) -> Option<usize> {
        let stroke = &event.keystroke;
        if event.prefer_character_input || stroke.modifiers != gpui::Modifiers::alt() {
            return None;
        }
        let index = match stroke.key.as_str() {
            "1" => 0,
            "2" => 1,
            "3" => 2,
            _ => return None,
        };
        (index < self.actions.len()).then_some(index)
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
        self.form = None;
        self.editor.update(cx, |draft, cx| {
            draft.append(text, cx);
            window.focus(&draft.focus, cx);
            window.notify_text_input_changed(&draft.focus);
        });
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
            return Err("Select text in Reader first.");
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
        let hit = move |reader: &Reader, p: Point<Pixels>| {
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
                    let reader = &mut client.reader;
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
                    let reader = &mut client.reader;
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

    fn render_row(
        &self,
        row: usize,
        chat: Option<&crate::chat::Profile>,
        cx: &Context<Client>,
    ) -> gpui::AnyElement {
        let (index, section) = match self.layout.row(row) {
            Row::Header(i) => {
                return match chat {
                    Some(h) => self.message_header(i, h, cx),
                    None => self.section_header(i, cx),
                };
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
            && let Some(Gutter::Table(columns)) = gutter
        {
            return self.table_row(row, block, marks, columns, cx);
        }
        let theme = crate::theme::Theme::get(cx);
        // Reader sections and fenced code paint their own dark backgrounds.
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
            paragraph(style).when(light, |s| s.text_color(rgb(theme.background.ink(0xd0dbe9))))
        };
        let mut spans = Vec::new();
        let interactive = self.mode == EditorMode::Plugin;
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
            line = line.child(
                div()
                    .flex_none()
                    .max_w_full()
                    .whitespace_normal()
                    .when(matches!(part, Fragment::Link(_)), |s| {
                        s.text_color(rgb(if light { 0x07598c } else { 0x82baff }))
                            .underline()
                    })
                    .child(styled),
            );
            let Fragment::Link(i) = part else { continue };
            let button = |name: &'static str| {
                div()
                    .id((name, i))
                    .mx_1()
                    .px_2()
                    .rounded_md()
                    .flex_none()
                    .cursor_pointer()
                    .font_family(cx.global::<crate::theme::Preferences>().ui_family.clone())
                    .text_size(crate::theme::ui_text(cx, 12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_height(px(23.))
                    .on_mouse_down(MouseButton::Left, |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                    })
            };
            let link = &block.links[i];
            if link.copies() {
                let source = self.layout.clone();
                let range = range.clone();
                let copy = button("copy")
                    .text_color(rgb(0x9fd2ff))
                    .bg(rgb(0x213753))
                    .hover(|s| s.bg(rgb(0x2d4d70)))
                    .child(tr("Copy"))
                    .on_click(cx.listener(move |client, _, _, cx| {
                        if Rc::ptr_eq(&source, &client.reader.layout) {
                            cx.write_to_clipboard(ClipboardItem::new_string(
                                source.visible(&client.reader.blocks, row).unwrap().text
                                    [range.clone()]
                                .to_owned(),
                            ));
                            client.status("Copied visible text to clipboard.", cx);
                        }
                    }));
                line = line.child(copy);
            }
            if interactive && let Some(action) = link.action() {
                let source = self.layout.clone();
                let mut label = action.button.label.clone();
                if !action.fields.is_empty() {
                    label.push('…');
                }
                line = line.child(
                    button("inline")
                        .text_color(rgb(0xd6c6ff))
                        .bg(rgb(0x302b49))
                        .hover(|s| s.bg(rgb(0x443765)))
                        .child(label)
                        .on_click(cx.listener(move |client, _, window, cx| {
                            if Rc::ptr_eq(&source, &client.reader.layout) {
                                let shown = source.visible(&client.reader.blocks, row).unwrap();
                                let action = shown.links[i].action().unwrap().clone();
                                client.inline_action(
                                    action,
                                    shown.text[range.clone()].to_owned(),
                                    window,
                                    cx,
                                );
                            }
                        })),
                );
            }
        }
        if chat.is_some() && style == "label" && self.blocks[index].text.starts_with("```") {
            line = self.code_header(index, line, cx);
        }
        let line = self.selectable(row, line, spans, cx);
        let line = if chat.is_some() {
            line
        } else {
            self.section_line(line, section, index, gutter)
        };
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
                        client.reader.render_row(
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
            .on_key_down(cx.listener(|client, event: &KeyDownEvent, _, cx| {
                let k = &event.keystroke;
                if k.key == "c" && k.modifiers.secondary(cx) {
                    let text = client.reader.selection_text();
                    if !text.is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                        client.status("Copied selected text.", cx);
                    }
                    cx.stop_propagation();
                }
            }))
    }

    pub fn render(
        &mut self,
        copy_only: bool,
        pane: gpui::Size<Pixels>,
        cx: &mut Context<Client>,
    ) -> impl IntoElement + use<> {
        let side = if self.form.is_some() {
            pane.width >= px(1040.)
        } else {
            self.mode != EditorMode::Hidden
                && self
                    .editor
                    .update(cx, |draft, _| draft.set_pane(pane, false))
        };
        let document = self.scroller(px(24.), cx);
        let document = if self.layout.activities.total >= 2 {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .child(self.activity_bar(cx))
                .child(document)
                .into_any()
        } else {
            document.into_any()
        };
        let reader = div()
            .flex()
            .when(!side, |s| s.flex_col())
            .flex_1()
            .min_h_0()
            .w_full()
            .child(document);
        if let Some(form) = &self.form {
            return reader.child(form.panel(side, pane.height, cx));
        }
        if self.mode == EditorMode::Hidden {
            return reader;
        }
        let narrow = !side && pane.width < px(550.);
        let button = |label: &'static str, width| {
            div()
                .id(label)
                .w(px(width))
                .flex()
                .justify_center()
                .items_center()
                .h(px(30.))
                .rounded_md()
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(0xe4efff))
                .bg(rgb(0x26374a))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(0x344c65)))
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .child(tr(label))
        };
        let label = div()
            .min_w_0()
            .truncate()
            .text_size(px(14.))
            .text_color(rgb(0xb8c9dd))
            .child(
                self.editor
                    .read(cx)
                    .composer
                    .as_ref()
                    .map(|c| c.label.clone())
                    .unwrap_or_else(|| tr("Local draft     ·     Review before pasting").into()),
            );
        let mut tools = div().flex().gap(px(8.)).items_center();
        let mut panel = div()
            .on_mouse_down(MouseButton::Right, cx.listener(Client::draft_menu))
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(8.))
            .px(px(24.))
            .py(px(12.))
            .border_color(rgb(0x273546))
            .bg(rgb(0x151f2c));
        if self.editor.read(cx).searching() {
            return reader.child(
                panel
                    .when(side, |p| p.w(px(480.)).h_full().border_l_1())
                    .when(!side, |p| p.border_t_1())
                    .child(self.editor.clone()),
            );
        }
        let compact = !side && pane.width < px(660.);
        let history = if compact {
            button("History", 76.)
        } else {
            button("History   Ctrl R", 130.)
        }
        .on_click(cx.listener(|client, _, window, cx| client.toggle_history(window, cx)));
        let heading = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap_2()
            .when(!compact, |s| s.child(label.flex_1()))
            .child(history);
        if side {
            panel = panel
                .w(px(480.))
                .h_full()
                .border_l_1()
                .child(heading.flex_none().mb_2());
            tools = tools.justify_between();
        } else {
            panel = panel.border_t_1();
            tools = tools.child(heading);
        }
        let copy = || {
            (if narrow {
                button("Copy", 54.)
            } else {
                button("Copy draft", 124.)
            })
            .on_click(cx.listener(|client, _, _, cx| client.copy_draft(cx)))
        };
        let review = || {
            (if narrow {
                button("Review", 68.)
            } else {
                button("Review paste", 124.)
            })
            .on_click(cx.listener(|client, _, window, cx| {
                client.request(crate::Handoff::Review, window, cx)
            }))
        };
        let ui = crate::theme::Theme::get(cx).ui();
        let primary = |s: gpui::Stateful<Div>| {
            s.bg(rgb(ui.accent))
                .text_color(rgb(ui.on_accent))
                .hover(|s| s.bg(rgb(ui.accent_hover)))
        };
        tools = tools.child(
            (if narrow {
                button("Quote", 60.)
            } else {
                button("Quote selection", 138.)
            })
            .on_click(cx.listener(|client, _, window, cx| {
                match client.reader.quote(window, cx) {
                    Ok(()) => client.status("Inserted quoted text into the local draft.", cx),
                    Err(message) => client.status(message, cx),
                }
            })),
        );
        // Keep Quote and Copy still while Review appears between them.
        if self.mode == EditorMode::Local {
            tools = if copy_only {
                tools
                    .when(!side && !narrow, |s| s.child(div().w(px(124.))))
                    .child(primary(copy()))
            } else {
                tools.child(primary(review())).child(copy())
            };
        } else {
            tools = tools
                .child(button("Transform", 106.).on_click(
                    cx.listener(|client, _, window, cx| client.transform(None, window, cx)),
                ))
                .child(primary(if copy_only { copy() } else { review() }));
        }
        reader.child(
            panel
                .when(!self.actions.is_empty(), |s| s.child(self.action_bar(cx)))
                .child(
                    div()
                        .id("draft-tools")
                        .overflow_x_scroll()
                        .child(tools.min_w(px(if narrow { 330. } else { 420. }))),
                )
                .child(self.editor.clone()),
        )
    }

    fn action_bar(&self, cx: &Context<Client>) -> Div {
        let mut row = div()
            .flex()
            .items_center()
            .gap_2()
            .text_size(px(13.))
            .child(
                div()
                    .flex_none()
                    .mr_2()
                    .text_color(rgb(0xa6b8cf))
                    .child(tr("Draft actions")),
            );
        for (i, action) in self.actions.iter().cloned().enumerate() {
            let label = match &action {
                Edit::Transform(action) => &action.label,
                Edit::Insert(template) => &template.label,
            };
            row = row.child(
                div()
                    .id(("draft-action", i))
                    .px_3()
                    .py_1()
                    .min_w_0()
                    .truncate()
                    .rounded_md()
                    .bg(rgb(0x302b49))
                    .text_color(rgb(0xd6c6ff))
                    .hover(|s| s.bg(rgb(0x443765)))
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .child(format!("Alt {}   {}", i + 1, label))
                    .on_click(cx.listener(move |client, _, w, cx| {
                        if client.reader.actions.get(i) == Some(&action) {
                            client.draft_action(i, w, cx);
                        }
                    })),
            );
        }
        row
    }
}

impl Client {
    pub(super) fn reader_chat_offer(&self, cx: &Context<Self>) -> Option<Div> {
        use crate::chat::Harness;
        use gladterm_control::Action as Cmd;

        // Only automatic screen Readers have a foreground target. A shell
        // alias resolves to the same program without inspecting terminal text.
        let crate::Mode::Reader(crate::Projection::Screen(screen)) = &self.mode else {
            return None;
        };
        let agent = Harness::lookup(&screen.target.as_ref()?.program)?;
        if self.chat.is_some()
            || self.observe
            || self.view.watching()
            || self.frame.exit.is_some()
            || self.route.host().is_some()
            || std::env::var_os("GLADTERM_LAUNCHERS").is_none()
        {
            return None;
        }

        let (cmd, label) = match agent {
            Harness::Claude => (Cmd::Claude, tr("New Claude Code Chat")),
            Harness::Codex => (Cmd::Codex, tr("New Codex Chat")),
        };
        let hint = tr(
            "Chat starts a new conversation in a new tab. Your current session and draft stay here.",
        );
        let ui = crate::theme::Theme::get(cx).ui();
        let pane = self.area?;
        let narrow = pane.w < 540.;
        let launch = div()
            .id(cmd.id())
            .flex_none()
            .max_w_full()
            .px_3()
            .py_1()
            .rounded_md()
            .bg(rgb(ui.accent))
            .text_color(rgb(ui.on_accent))
            .font_weight(FontWeight::SEMIBOLD)
            .text_center()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(ui.accent_hover)))
            .tooltip(crate::tabs::tip(hint))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(move |client, _, w, cx| {
                client.request(crate::Handoff::Tab(crate::tabs::Action::Run(cmd)), w, cx)
            }))
            .child(label);
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap_2()
                .px(px(if narrow { 10. } else { 24. }))
                .py_2()
                .bg(rgb(ui.panel))
                .border_b_1()
                .border_color(rgb(ui.border))
                .text_color(rgb(ui.text))
                .text_size(crate::theme::ui_text(cx, 13.))
                .line_height(crate::theme::ui_text(cx, 20.))
                .when(narrow, |s| s.flex_col())
                .when(!narrow, |s| s.child(agent.mark(22.)))
                .when(pane.h >= 340., |s| {
                    s.child(
                        div()
                            .min_w_0()
                            .when(narrow, |s| s.w_full().text_center())
                            .when(!narrow, |s| s.flex_1())
                            .whitespace_normal()
                            .child(hint),
                    )
                })
                .child(launch),
        )
    }

    pub(super) fn toggle_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.composing(cx) {
            return self.status(crate::COMPOSING, cx);
        }
        if self.handoff.is_none() {
            self.reader
                .editor
                .update(cx, |draft, cx| draft.toggle_history(window, cx));
            cx.notify();
        }
    }

    pub(super) fn draft_action(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.handoff.is_some() {
            return;
        }
        match &self.reader.actions[index] {
            Edit::Transform(action) => self.transform(Some(action.id.clone()), window, cx),
            Edit::Insert(template) => {
                if let Err(message) = self.reader.editable_text(cx) {
                    return self.status(message, cx);
                }
                self.reader.editor.update(cx, |draft, cx| {
                    draft.template(&template.text, cx);
                    window.focus(&draft.focus, cx);
                    window.notify_text_input_changed(&draft.focus);
                });
                self.status("Inserted into the local draft. Review before pasting.", cx);
            }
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
