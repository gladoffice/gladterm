//! Shared chat surface. Transcript rows keep the Reader's selection and copy
//! coordinates; neither the composer nor the live footer is part of that list.
use super::{Client, Gutter, Rc, Reader};
use crate::{
    Handoff,
    chat::{Harness, status_lines},
};
use gladterm_plugin::SectionKind;
use gpui::{
    App, ClipboardItem, Context, Div, FontWeight, MouseButton, Window, div, prelude::*, px, rgb,
    size,
};

fn action(label: &'static str) -> gpui::Stateful<Div> {
    div()
        .id(label)
        .px_2()
        .h(px(27.))
        .flex()
        .items_center()
        .rounded_md()
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(0x9caec6))
        .hover(|s| s.bg(rgb(0x28374a)).text_color(rgb(0xe6edf7)))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        .child(label)
}
fn accent(h: Harness) -> u32 {
    match h {
        Harness::Claude => 0xf2a17d,
        Harness::Codex => 0x80e0cf,
    }
}
fn mark(h: Harness) -> Div {
    div()
        .flex_none()
        .text_color(rgb(accent(h)))
        .text_size(px(24.))
        .line_height(px(28.))
        .child(if h == Harness::Claude { "✳" } else { "◇" })
}
impl Reader {
    pub(crate) fn editing(&self, window: &Window, cx: &App) -> bool {
        let d = self.editor.read(cx);
        self.visible() && d.focus.is_focused(window) && !d.searching()
    }

    pub(crate) fn follow_chat(&self) {
        self.rows.set_follow_mode(gpui::FollowMode::Tail);
    }

    pub(super) fn message_header(
        &self,
        index: usize,
        h: Harness,
        cx: &Context<Client>,
    ) -> gpui::AnyElement {
        let section = &self.layout.sections[index];
        let source = self.layout.clone();
        let folded = self.layout.folded(index);
        let user = section.id.starts_with("user-");
        let tool = matches!(section.kind, SectionKind::Activity { .. });
        let title = if tool || user {
            section.title.clone()
        } else {
            h.title().to_string()
        };
        let mut bar = div()
            .id(("message", index))
            .w_full()
            .flex()
            .items_center()
            .gap_1()
            .px_3()
            .pt(px(if tool { 8. } else { 18. }))
            .pb_1()
            .min_w_0();
        let heading = div()
            .id("fold-message")
            .cursor_pointer()
            .flex()
            .min_w_0()
            .items_center()
            .gap_2()
            .when(!user && !tool, |s| s.child(mark(h)))
            .when(user, |s| {
                s.child(div().rounded_full().bg(rgb(0x82bafe)).size(px(9.)))
            })
            .when(tool, |s| {
                s.child(div().text_color(rgb(0x92adcd)).child("⌘"))
            })
            .text_size(px(if tool { 13. } else { 15. }))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(if tool { 0xa3b4ca } else { 0xeff4fc }))
            .child(div().truncate().child(title))
            .when(folded, |s| s.child("▸"))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(move |client, _, _, cx| {
                client
                    .reader
                    .change_view(&source, cx, |layout, len| layout.toggle(index, len));
            }));
        bar = bar.child(heading).child(div().flex_1());
        if !folded && !tool {
            for label in ["Copy", "Quote"] {
                let source = self.layout.clone();
                bar = bar.child(action(label).on_click(cx.listener(
                    move |client, _, window, cx| {
                        if !Rc::ptr_eq(&source, &client.reader.layout) {
                            return;
                        }
                        let s = &source.sections[index];
                        let text = client.reader.blocks[s.start..s.start + s.count]
                            .iter()
                            .map(|b| b.text.as_str())
                            .collect::<Vec<_>>()
                            .join("\n");
                        if label == "Copy" {
                            cx.write_to_clipboard(ClipboardItem::new_string(text));
                            client.status("Message copied.", cx);
                        } else if let Err(e) = client.reader.insert_quote(&text, window, cx) {
                            client.status(e, cx);
                        }
                    },
                )));
            }
        }
        bar.into_any()
    }
    pub(super) fn code_header(&self, index: usize, line: Div, cx: &Context<Client>) -> Div {
        let source = self.layout.clone();
        line.child(div().flex_1()).child(
            action("Copy code")
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |client, _, _, cx| {
                    if !Rc::ptr_eq(&source, &client.reader.layout) {
                        return;
                    }
                    let text = client.reader.blocks[index + 1..]
                        .iter()
                        .take_while(|b| b.text != "```")
                        .map(|b| b.text.as_str())
                        .collect::<Vec<_>>()
                        .join("\n");
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    client.status("Code copied.", cx);
                })),
        )
    }

    pub(super) fn table_row(
        &self,
        row: usize,
        b: &super::Block,
        marks: &[(std::ops::Range<usize>, crate::worker::rich::Ink)],
        cx: &Context<Client>,
    ) -> gpui::AnyElement {
        let mut cells = div()
            .flex()
            .w_full()
            .bg(rgb(0x151f2c))
            .when(b.style == "table-head", |s| {
                s.bg(rgb(0x22334b)).font_weight(FontWeight::SEMIBOLD)
            })
            .text_size(px(14.))
            .line_height(px(22.))
            .border_b_1()
            .border_color(rgb(0x293950));
        let mut spans = vec![];
        let mut start = 0;
        for text in b.text.split('\t') {
            let range = start..start + text.len();
            let selected = self
                .selection
                .as_ref()
                .map_or(0..0, |s| s.within(row, range.clone()));
            let shaped = super::paint::fragment(&b.text, range, marks, selected);
            spans.push((start, shaped.layout().clone()));
            cells = cells.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_normal()
                    .px_3()
                    .py_1()
                    .child(shaped),
            );
            start += text.len() + 1;
        }
        self.selectable(row, cells, spans, cx)
            .id(("table-row", row))
            .into_any()
    }
    pub(super) fn message_line(
        &self,
        index: usize,
        section: usize,
        style: &str,
        gutter: Option<Gutter>,
    ) -> Div {
        let s = &self.layout.sections[section];
        let row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .w_full()
            .flex_none()
            .px_3()
            .py(px(2.))
            .line_height(px(25.))
            .text_size(px(16.))
            .text_color(rgb(0xdce3ee));
        if s.id.starts_with("user-") {
            return row
                .bg(rgb(0x213149))
                .text_color(rgb(0xe4efff))
                .rounded_lg()
                .py_3()
                .px_4();
        }
        if matches!(s.kind, SectionKind::Activity { .. }) {
            return row
                .bg(rgb(0x182433))
                .rounded_md()
                .font_family(crate::MONO)
                .text_size(px(13.))
                .text_color(rgb(0xb4c7df));
        }
        if let Some(Gutter::Code(_)) = gutter {
            return row
                .bg(rgb(0x0b1018))
                .text_size(px(14.))
                .line_height(px(21.))
                .font_family(crate::MONO)
                .min_h(px(24.));
        }
        match style {
            "label" if self.blocks[index].text.starts_with("```") => row
                .mt_2()
                .rounded_t_md()
                .bg(rgb(0x202c3c))
                .text_color(rgb(0xb3c8e4))
                .text_size(px(13.)),
            "title" | "label" => row
                .pt_3()
                .pb_1()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(0xf4f7fc))
                .line_height(px(30.))
                .text_size(px(if style == "title" { 24. } else { 20. })),
            "accent" => row.bg(rgb(0x182333)).text_color(rgb(0xb0c3db)),
            "added" | "removed" | "code" => super::paragraph(style),
            "separator" => row.h(px(1.)).bg(rgb(0x364459)),
            _ if self.blocks[index].text == "```" => row.bg(rgb(0x0b1018)).rounded_b_md().h(px(8.)),
            _ if self.blocks[index].text.is_empty() => row.h(px(8.)),
            _ => row,
        }
    }
}

impl Client {
    pub(crate) fn render_chat(&mut self, cx: &mut Context<Self>) -> Div {
        let chat = self.chat.as_ref().unwrap();
        let h = chat.harness;
        let s = chat.state;
        let pane = self.area.unwrap();

        let pad = px(((pane.w - 840.) / 2.).max(0.));
        let can_send = self.can_send();
        let status = if self.frame.exit.is_some() {
            "Exited"
        } else if s.permission {
            "Check permissions in Terminal"
        } else if chat.sending {
            "Sending…"
        } else if s.status.is_empty() {
            "Connecting…"
        } else if s.status == "Session started" || s.status == "Stopped" {
            "Ready"
        } else {
            s.status
        };
        let header = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .px_5()
            .h(px(48.))
            .border_b_1()
            .border_color(rgb(0x263244))
            .child(mark(h))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(h.title()))
            .child(div().ml_2().flex_none().rounded_full().size(px(7.)).bg(rgb(
                if self.frame.exit.is_some() {
                    0x8997a9
                } else if s.permission {
                    0xffbc74
                } else if s.idle {
                    0x70d5b1
                } else {
                    0x92b7ff
                },
            )))
            .child(
                div()
                    .truncate()
                    .text_size(px(13.))
                    .text_color(rgb(0xa6b8d0))
                    .child(status),
            )
            .child(div().flex_1())
            .child(
                action("Terminal   F6")
                    .on_click(cx.listener(|this, _, w, cx| this.request(Handoff::Terminal, w, cx))),
            );
        let mut root = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .bg(rgb(0x111823))
            .child(header);
        let messages = div().px(pad).flex().flex_1().min_h_0();
        root = root.child(if self.reader.blocks.is_empty() {
            messages
                .flex_col()
                .justify_center()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .text_color(rgb(accent(h)))
                        .text_size(px(46.))
                        .line_height(px(54.))
                        .child(if h == Harness::Claude { "✳" } else { "◇" }),
                )
                .child(
                    div()
                        .text_color(rgb(0xf2f5fc))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(24.))
                        .line_height(px(32.))
                        .child(format!("Chat with {}", h.title())),
                )
                .child(
                    div()
                        .text_color(rgb(0x90a4bf))
                        .text_size(px(14.))
                        .child(if can_send {
                            "Write a message below to get started."
                        } else {
                            "F6 opens the original terminal."
                        }),
                )
        } else {
            messages.child(self.reader.scroller(cx))
        });
        root = root.child(self.chat_composer(h, pad, can_send, cx));
        let info: Vec<_> = status_lines(&self.frame, h)
            .map(|line| {
                let mut text = String::new();
                let mut colors = Vec::new();
                for run in line {
                    let start = text.len();
                    text.push_str(&run.1);
                    if run.2 != 0xd9e2ef {
                        colors.push((
                            start..text.len(),
                            gpui::HighlightStyle {
                                color: Some(rgb(run.2).into()),
                                ..Default::default()
                            },
                        ));
                    }
                }
                gpui::StyledText::new(text).with_highlights(colors)
            })
            .collect();
        if !info.is_empty() {
            root = root.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .px(pad + px(24.))
                    .pb_2()
                    .line_height(px(19.))
                    .text_size(px(13.))
                    .text_color(rgb(0x9aafca))
                    .children(info.into_iter().map(|s| div().truncate().child(s))),
            );
        }
        root
    }

    fn chat_composer(
        &mut self,
        h: Harness,
        pad: gpui::Pixels,
        can_send: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let pane = self.area.unwrap();
        let compact = pane.w < 560.;
        if self.reader.visible() {
            let width = (pane.w - 48.).min(792.);
            self.reader
                .editor
                .update(cx, |editor, _| editor.set_pane(size(px(width), px(pane.h))));
            let mut compose = div()
                .on_mouse_down(MouseButton::Right, cx.listener(Client::draft_menu))
                .flex_none()
                .mx(pad + px(if compact { 8. } else { 24. }))
                .mb_3()
                .p_2()
                .rounded_xl()
                .border_1()
                .border_color(rgb(0x3c506b))
                .bg(rgb(0x182333))
                .child(self.reader.editor.clone());
            if !self.reader.editor.read(cx).searching() {
                let claude = h == Harness::Claude;
                let send = if claude {
                    can_send
                } else {
                    self.can_review(&self.frame)
                };
                let mut actions = div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .mt_2()
                    .child(action("Quote").on_click(cx.listener(|c, _, w, cx| {
                        if let Err(e) = c.reader.quote(w, cx) {
                            c.status(e, cx)
                        }
                    })))
                    .child(action("Copy").on_click(cx.listener(|c, _, _, cx| c.copy_draft(cx))))
                    .when(!compact, |row| {
                        row.child(
                            action("History")
                                .on_click(cx.listener(|c, _, w, cx| c.toggle_history(w, cx))),
                        )
                    })
                    .child(div().flex_1());
                if !compact {
                    actions = actions.child(
                        div()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(rgb(0x9dadc3))
                            .mr_2()
                            .child(if claude && can_send {
                                "Enter to send    ·    Shift Enter for a new line"
                            } else if send {
                                "Confirm in the original terminal"
                            } else {
                                "F6 to check the original prompt"
                            }),
                    );
                }
                actions = actions.child(
                    div()
                        .id("send")
                        .rounded_md()
                        .flex()
                        .items_center()
                        .justify_center()
                        .h(px(31.))
                        .px_4()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(14.))
                        .bg(rgb(if send { accent(h) } else { 0x2a394f }))
                        .text_color(rgb(if send { 0x171d24 } else { 0xb3c5db }))
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                        .on_click(cx.listener(move |client, _, window, cx| {
                            if claude {
                                client.send_message(window, cx)
                            } else {
                                client.request(Handoff::Review, window, cx)
                            }
                        }))
                        .child(if claude { "Send   ↑" } else { "Review paste" }),
                );
                compose = compose.child(actions);
            }
            compose
        } else {
            div().px_5().pb_2().child(
                action("Show composer")
                    .on_click(cx.listener(|c, _, w, cx| c.request(Handoff::EventDraft, w, cx))),
            )
        }
    }
}
