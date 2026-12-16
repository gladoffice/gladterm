use super::{Client, EditorMode, Layout, Reader};
use crate::i18n::{msg, tr};
use crate::worker::rich::Gutter;
use gladterm_plugin::{ActivityState, SectionKind};
use gpui::{
    ClipboardItem, Context, Div, FontWeight, MouseButton, div, prelude::*, px, relative, rgb,
};
use std::rc::Rc;

pub(super) fn activity_badge(state: ActivityState) -> (&'static str, u32, u32) {
    match state {
        ActivityState::Pending => ("PENDING", 0xffd08f, 0x453526),
        ActivityState::Started => ("STARTED", 0xa3ceff, 0x243b56),
        ActivityState::Running => ("RUNNING", 0x9dcfff, 0x204366),
        ActivityState::Finished => ("FINISHED", 0x7dd3fc, 0x123f5c),
        ActivityState::Failed => ("FAILED", 0xffacb3, 0x522837),
        ActivityState::Attention => ("CHECK", 0xffbf94, 0x583524),
        ActivityState::Unknown => ("UNKNOWN", 0xc3cfde, 0x344354),
    }
}

pub(super) fn diff_background(gutter: Gutter) -> Option<u32> {
    match gutter {
        Gutter::Hunk => Some(0x20324b),
        Gutter::Patch { added: true, .. }
        | Gutter::Diff {
            old: None,
            new: Some(_),
        } => Some(0x153630),
        Gutter::Patch { added: false, .. }
        | Gutter::Diff {
            old: Some(_),
            new: None,
        } => Some(0x38232e),
        _ => None,
    }
}

pub(super) fn chevron(folded: bool) -> gpui::Div {
    if folded {
        crate::icon!("chevron-right", 14.)
    } else {
        crate::icon!("chevron-down", 14.)
    }
}

impl Reader {
    pub(super) fn change_view(
        &mut self,
        source: &Rc<Layout>,
        cx: &mut Context<Client>,
        change: impl FnOnce(&mut Layout, usize),
    ) {
        // A live update can replace the rows between painting and clicking.
        if Rc::ptr_eq(source, &self.layout) {
            change(Rc::make_mut(&mut self.layout), self.blocks.len());
            self.selection = None;
            self.reflow(self.layout.len(self.blocks.len()));
            cx.notify();
        }
    }

    pub(super) fn activity_bar(&self, cx: &Context<Client>) -> Div {
        let summary = self.layout.activities;
        let source = self.layout.clone();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .px_6()
            .h(px(42.))
            .bg(rgb(0x151f2c))
            .border_b_1()
            .border_color(rgb(0x273546))
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(0xb9cbe1))
            .child(msg("{} activities", &[&summary.total]))
            .child(
                div()
                    .text_color(rgb(0x7dd3fc))
                    .child(msg("{} finished", &[&summary.finished])),
            )
            .when(summary.issues > 0, |row| {
                row.child(
                    div()
                        .text_color(rgb(0xffbf94))
                        .child(msg("{} to check", &[&summary.issues])),
                )
            })
            .child(div().flex_1())
            .when(summary.finished > 0, |row| {
                row.child(
                    div()
                        .id("toggle-finished")
                        .rounded_md()
                        .py_1()
                        .px_2()
                        .bg(rgb(0x24374d))
                        .text_color(rgb(0xb9d8fa))
                        .hover(|s| s.bg(rgb(0x355372)))
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                        .on_click(cx.listener(move |client, _, _, cx| {
                            client
                                .reader
                                .change_view(&source, cx, Layout::toggle_finished);
                        }))
                        .child(tr(if summary.any_finished_open {
                            "Collapse finished"
                        } else {
                            "Expand finished"
                        })),
                )
            })
    }

    pub(super) fn section_header(&self, index: usize, cx: &Context<Client>) -> gpui::AnyElement {
        let section = &self.layout.sections[index];
        let folded = self.layout.folded(index);
        let alternate = self.layout.alternate(index);
        let lines = self.layout.section_lines(index);
        let mut added = 0;
        let mut removed = 0;
        let mut context = 0;
        for line in lines {
            if let Some(Gutter::Diff { old, new }) = line.gutter {
                match (old, new) {
                    (None, Some(_)) => added += 1,
                    (Some(_), None) => removed += 1,
                    (Some(_), Some(_)) => context += 1,
                    (None, None) => {}
                }
            }
        }
        let (badge, ink, tint) = match section.kind {
            SectionKind::Code => ("CODE", 0xa3ceff, 0x243b56),
            SectionKind::Diff => ("DIFF", 0x7dd3fc, 0x123f5c),
            SectionKind::Card => ("CARD", 0xd0bfff, 0x3a3055),
            SectionKind::Activity { state, .. } => activity_badge(state),
        };
        let progress = match section.kind {
            SectionKind::Activity { progress, .. } => progress,
            _ => None,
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
            .hover(|s| s.text_color(rgb(crate::SKY)))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(move |client, _, _, cx| {
                client
                    .reader
                    .change_view(&source, cx, |layout, len| layout.toggle(index, len));
            }))
            .child(chevron(folded))
            .child(
                div()
                    .text_size(px(11.))
                    .font_weight(FontWeight::BOLD)
                    .rounded_sm()
                    .text_color(rgb(ink))
                    .bg(rgb(tint))
                    .px_2()
                    .child(tr(badge)),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(section.title.clone()),
            )
            .when(added + removed > 0, |s| {
                s.child(
                    div()
                        .flex_none()
                        .text_color(rgb(0x94e9c2))
                        .child(format!("+{added}")),
                )
                .child(
                    div()
                        .flex_none()
                        .text_color(rgb(0xffacb3))
                        .child(format!("−{removed}")),
                )
            })
            .when_some(progress, |s, n| {
                s.child(
                    div()
                        .flex_none()
                        .text_size(px(13.))
                        .text_color(rgb(ink))
                        .child(format!("{n}%")),
                )
            })
            .when(
                added + removed == 0 && !matches!(section.kind, SectionKind::Activity { .. }),
                |s| {
                    s.child(
                        div()
                            .flex_none()
                            .text_size(px(12.))
                            .text_color(rgb(0x9eb3ce))
                            .child(msg(
                                if section.count == 1 {
                                    "{} line"
                                } else {
                                    "{} lines"
                                },
                                &[&section.count],
                            )),
                    )
                },
            );
        let mut bar = div()
            .id(("section", index))
            .flex()
            .items_center()
            .gap_2()
            .bg(rgb(0x1c2a3c))
            .px_3()
            .rounded_t_md()
            .when(folded && progress.is_none(), |s| s.rounded_b_md())
            .child(toggle);
        let mut group = None;
        if !folded {
            let button = || {
                div()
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
            let view = match section.kind {
                SectionKind::Diff if context > 0 && added + removed > 0 => Some(if alternate {
                    "Show context"
                } else {
                    "Changes only"
                }),
                SectionKind::Card | SectionKind::Activity { .. }
                    if lines.iter().any(|line| line.display.is_some()) =>
                {
                    Some(if alternate { "Preview" } else { "Source" })
                }
                _ => None,
            };
            if let Some(label) = view {
                let source = source.clone();
                bar = bar.child(
                    button()
                        .id("view")
                        .child(tr(label))
                        .when(alternate, |s| s.bg(rgb(0x184362)).text_color(rgb(0x7dd3fc)))
                        .on_click(cx.listener(move |client, _, _, cx| {
                            client.reader.change_view(&source, cx, |layout, len| {
                                layout.switch_view(index, len)
                            });
                        })),
                );
            }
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
            let custom = |i: usize, caption: String| {
                let body = body.clone();
                button()
                    .id(("custom", i))
                    .child(caption)
                    .text_color(rgb(0xd6c6ff))
                    .bg(rgb(0x302b49))
                    .hover(|s| s.bg(rgb(0x443765)))
                    .on_click(cx.listener(move |client, _, w, cx| {
                        if let Some(text) = body(&client.reader) {
                            client.section_action(index, i, text, w, cx);
                        }
                    }))
            };
            if self.form.is_none()
                && self.mode == EditorMode::Local
                && matches!(section.kind,
                    SectionKind::Activity { state, .. } if state != ActivityState::Attention
                )
            {
                bar = bar.child(custom(0, tr("Follow up…").into()));
            }
            if self.form.is_none() && self.mode == EditorMode::Plugin {
                let mut buttons = section.actions.iter().enumerate().map(|(i, action)| {
                    let mut caption = action.button.label.clone();
                    if !action.fields.is_empty() {
                        caption.push('…');
                    }
                    custom(i, caption)
                });
                if buttons.len() > 1 {
                    group = Some(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .px_3()
                            .py_2()
                            .bg(rgb(0x151f2c))
                            .children(buttons),
                    );
                } else if let Some(action) = buttons.next() {
                    bar = bar.child(action.max_w(px(144.)).truncate());
                }
            }
            let copy = body.clone();
            bar = bar.child(button().id("copy").child(tr("Copy")).on_click(cx.listener(
                move |client, _, _, cx| {
                    if let Some(text) = copy(&client.reader) {
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                        client.status(
                            "Copied full section source without controls or line numbers.",
                            cx,
                        );
                    }
                },
            )));
            if self.mode != EditorMode::Hidden && self.form.is_none() {
                bar = bar.child(
                    button()
                        .id("quote")
                        .child(tr("Quote"))
                        .on_click(cx.listener(move |client, _, w, cx| {
                            if let Some(text) = body(&client.reader) {
                                let message = match client.reader.insert_quote(&text, w, cx) {
                                    Ok(()) => "Section quoted in the local draft.",
                                    Err(e) => e,
                                };
                                client.status(message, cx);
                            }
                        })),
                );
            }
        }
        div()
            .id(("card", index))
            .pt_2()
            .child(bar)
            .when_some(progress, |row, n| {
                row.child(
                    div()
                        .h(px(3.))
                        .w_full()
                        .bg(rgb(0x30455c))
                        .child(div().h_full().w(relative(f32::from(n) / 100.)).bg(rgb(ink))),
                )
            })
            .when(!folded && !section.facts.is_empty(), |row| {
                row.child(self.facts(index, cx))
            })
            .children(group)
            .into_any()
    }

    fn facts(&self, index: usize, cx: &Context<Client>) -> Div {
        let cells = self.layout.sections[index]
            .facts
            .iter()
            .enumerate()
            .map(|(i, fact)| {
                let source = self.layout.clone();
                div()
                    .id(("fact", i))
                    .when(fact.wide, |cell| cell.w_full().flex_none())
                    .when(!fact.wide, |cell| cell.flex_1().min_w(px(184.)))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .rounded_md()
                    .px_3()
                    .py_2()
                    .bg(rgb(0x1b2a3c))
                    .hover(|s| s.bg(rgb(0x263c54)))
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(cx.listener(move |client, _, _, cx| {
                        if Rc::ptr_eq(&source, &client.reader.layout) {
                            let value = &source.sections[index].facts[i].value;
                            cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
                            client.status("Copied field value.", cx);
                        }
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_size(px(12.))
                            .text_color(rgb(0x9eb3ce))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(fact.label.clone()),
                            )
                            .child(div().text_color(rgb(0x82baff)).child(tr("Copy"))),
                    )
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(0xe4efff))
                            .whitespace_normal()
                            .child(fact.value.clone()),
                    )
            });
        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .px_3()
            .pt_2()
            .pb_1()
            .bg(rgb(0x151f2c))
            .children(cells)
    }

    pub(super) fn section_line(
        &self,
        line: Div,
        index: Option<usize>,
        block: usize,
        gutter: Option<Gutter>,
    ) -> Div {
        let section = index.map(|i| &self.layout.sections[i]);
        if section.is_none() && gutter.is_none() {
            return line;
        }
        let mono = gutter.is_some()
            || section.is_some_and(|s| matches!(s.kind, SectionKind::Code | SectionKind::Diff));
        let bg =
            gutter
                .and_then(diff_background)
                .unwrap_or(match self.blocks[block].style.as_str() {
                    "added" => 0x153630,
                    "removed" => 0x38232e,
                    "accent" => 0x113551,
                    _ => 0x151f2c,
                });
        let number = |value: Option<usize>| {
            div()
                .flex_none()
                .w(px(42.))
                .text_right()
                .text_color(rgb(0x8597ae))
                .font_family(crate::MONO)
                .text_size(px(12.))
                .line_height(px(25.))
                .child(value.map_or_else(String::new, |v| v.to_string()))
        };
        let row = div().flex().w_full().items_start().bg(rgb(bg)).when(
            section.is_some_and(|s| block + 1 == s.start + s.count),
            |s| s.rounded_b_md().pb_1(),
        );
        let row = match gutter {
            Some(Gutter::Diff { old, new }) => row.child(number(old)).child(number(new)),
            Some(Gutter::Code(n) | Gutter::Patch { line: n, .. }) => row.child(number(Some(n))),
            _ => match section {
                Some(s) if s.kind == SectionKind::Code => {
                    row.child(number(Some(block - s.start + 1)))
                }
                _ => row,
            },
        };
        row.child(line.flex_1().min_w_0().when(mono, |s| {
            s.font_family(crate::MONO)
                .text_size(px(15.))
                .py_0()
                .line_height(px(25.))
        }))
    }
}
