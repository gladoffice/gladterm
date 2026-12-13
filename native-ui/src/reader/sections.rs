use super::{Client, EditorMode, Reader};
use gladterm_plugin::SectionKind;
use gpui::{ClipboardItem, Context, Div, FontWeight, MouseButton, div, prelude::*, px, rgb};
use std::rc::Rc;

impl Reader {
    pub(super) fn section_header(&self, index: usize, cx: &Context<Client>) -> gpui::AnyElement {
        let section = &self.layout.sections[index];
        let folded = self.layout.folded(index);
        let (badge, ink, tint) = match section.kind {
            SectionKind::Code => ("CODE", 0xa3ceff, 0x243b56),
            SectionKind::Diff => ("DIFF", 0x91ead2, 0x1b403e),
            SectionKind::Card => ("CARD", 0xd0bfff, 0x3a3055),
        };
        let source = self.layout.clone();
        let toggle = div()
            .id("fold")
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap_3()
            .h(px(42.))
            .cursor_pointer()
            .text_color(rgb(0xe4efff))
            .hover(|s| s.text_color(rgb(0x84e6ce)))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(move |client, _, _, cx| {
                let reader = &mut client.reader;
                if Rc::ptr_eq(&source, &reader.layout) {
                    Rc::make_mut(&mut reader.layout).toggle(index, reader.blocks.len());
                    reader.selection = None;
                    reader.reflow(reader.layout.len(reader.blocks.len()));
                    cx.notify();
                }
            }))
            .child(div().w(px(12.)).child(if folded { "▸" } else { "▾" }))
            .child(
                div()
                    .text_size(px(11.))
                    .font_weight(FontWeight::BOLD)
                    .rounded_sm()
                    .text_color(rgb(ink))
                    .bg(rgb(tint))
                    .px_2()
                    .child(badge),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(section.title.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(12.))
                    .text_color(rgb(0x9eb3ce))
                    .child(format!(
                        "{} {}",
                        section.count,
                        if section.count == 1 { "line" } else { "lines" }
                    )),
            );
        let mut bar = div()
            .id(("section", index))
            .flex()
            .items_center()
            .gap_2()
            .bg(rgb(0x1c2a3c))
            .px_3()
            .rounded_t_md()
            .when(folded, |s| s.rounded_b_md())
            .child(toggle);
        if !folded {
            let button = |id: &'static str| {
                div()
                    .id(id)
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .flex_none()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(0xb9d8fa))
                    .bg(rgb(0x294059))
                    .hover(|s| s.bg(rgb(0x355372)))
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            };
            let source = self.layout.clone();
            let body = move |reader: &Reader| {
                if !Rc::ptr_eq(&source, &reader.layout) {
                    return None;
                }
                let s = &source.sections[index];
                Some(
                    reader.blocks[s.start..s.start + s.count]
                        .iter()
                        .map(|block| block.text.as_str())
                        .collect::<Vec<_>>()
                        .join("\n"),
                )
            };
            if self.mode == EditorMode::Plugin
                && let Some(action) = &section.action
            {
                let body = body.clone();
                let id = action.id.clone();
                bar = bar.child(
                    button("custom")
                        .child(action.label.clone())
                        .max_w(px(144.))
                        .truncate()
                        .text_color(rgb(0xd6c6ff))
                        .bg(rgb(0x302b49))
                        .hover(|s| s.bg(rgb(0x443765)))
                        .on_click(cx.listener(move |client, _, w, cx| {
                            if let Some(text) = body(&client.reader) {
                                client.section_action(id.clone(), text, w, cx);
                            }
                        })),
                );
            }
            let copy = body.clone();
            bar = bar.child(button("copy").child("Copy").on_click(cx.listener(
                move |client, _, _, cx| {
                    if let Some(text) = copy(&client.reader) {
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                        client.status("Copied section without controls or line numbers.", cx);
                    }
                },
            )));
            if self.mode != EditorMode::Hidden {
                bar = bar.child(button("quote").child("Quote").on_click(cx.listener(
                    move |client, _, w, cx| {
                        if let Some(text) = body(&client.reader) {
                            let message = match client.reader.insert_quote(&text, w, cx) {
                                Ok(()) => "Section quoted in the local draft.",
                                Err(e) => e,
                            };
                            client.status(message, cx);
                        }
                    },
                )));
            }
        }
        div().pt_2().child(bar).into_any()
    }

    pub(super) fn section_line(&self, line: Div, index: usize, block: usize) -> Div {
        let section = &self.layout.sections[index];
        let pos = block - section.start;
        let code = section.kind == SectionKind::Code;
        let bg = match self.blocks[block].style.as_str() {
            "added" => 0x153630,
            "removed" => 0x38232e,
            "accent" => 0x193831,
            _ => 0x151f2c,
        };
        div()
            .flex()
            .w_full()
            .items_start()
            .bg(rgb(bg))
            .when(pos + 1 == section.count, |s| s.rounded_b_md().pb_1())
            .when(code, |s| {
                s.child(
                    div()
                        .flex_none()
                        .w(px(42.))
                        .text_right()
                        .text_color(rgb(0x8597ae))
                        .font_family(crate::MONO)
                        .text_size(px(12.))
                        .line_height(px(25.))
                        .child((pos + 1).to_string()),
                )
            })
            .child(
                line.flex_1()
                    .min_w_0()
                    .when(section.kind != SectionKind::Card, |s| {
                        s.font_family(crate::MONO)
                            .text_size(px(15.))
                            .py_0()
                            .line_height(px(25.))
                    }),
            )
    }
}
