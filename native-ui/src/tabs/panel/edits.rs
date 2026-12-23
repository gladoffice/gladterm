//! Hold the requested operation until the editor is safe to leave.
use super::{Panel, Tabs, msg, tr};
use crate::{theme::Theme, views::Views};
use gpui::{
    Context, Div, Entity, FontWeight, KeyDownEvent, Modifiers, Subscription, Window, div,
    prelude::*, rgb,
};

type Run = Box<dyn FnOnce(&mut Tabs, &mut Window, &mut Context<Tabs>)>;

struct Continue {
    run: Run,
    // Unsaved buffers close with the view. Ending sessions keeps them open.
    discards: bool,
}

pub(in crate::tabs) struct Unsaved {
    next: Continue,
    pending: Vec<(Entity<Views>, gpui::FocusHandle)>,
    views: Entity<Views>,
    focus: usize,
    saving: Option<Subscription>,
}

impl Unsaved {
    fn busy(&self, cx: &gpui::App) -> bool {
        self.saving.is_some() && self.views.read(cx).current_saving()
    }
}

const ACTIONS: [&str; 3] = ["Cancel", "Don’t save", "Save"];

fn unsaved_documents(
    editors: &[Entity<Views>],
    cx: &gpui::App,
) -> Vec<(Entity<Views>, gpui::FocusHandle)> {
    let mut pending = Vec::new();
    for v in editors {
        pending.extend(
            v.read(cx)
                .documents_to_confirm(editors, cx)
                .into_iter()
                .map(|focus| (v.clone(), focus)),
        );
    }
    pending.reverse();
    pending
}

impl Tabs {
    pub(in crate::tabs) fn unsaved_editor(&self, cx: &gpui::App) -> bool {
        self.needs_save(&self.editors(), cx)
    }

    pub(in crate::tabs) fn needs_save(&self, closing: &[Entity<Views>], cx: &gpui::App) -> bool {
        closing
            .iter()
            .any(|v| !v.read(cx).documents_to_confirm(closing, cx).is_empty())
    }

    /// Offer to save before ending sessions. The editors stay open either way.
    pub(super) fn ask_save_and_keep(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
        next: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let next = Continue {
            run: Box::new(next),
            discards: false,
        };
        self.prompt_document(unsaved_documents(&self.editors(), cx), next, w, cx);
    }

    pub(in crate::tabs) fn ask_save_views(
        &mut self,
        closing: Vec<Entity<Views>>,
        w: &mut Window,
        cx: &mut Context<Self>,
        next: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let next = Continue {
            run: Box::new(next),
            discards: true,
        };
        self.prompt_document(unsaved_documents(&closing, cx), next, w, cx);
    }

    pub(in crate::tabs) fn ask_save_document(
        &mut self,
        view: &Entity<Views>,
        w: &mut Window,
        cx: &mut Context<Self>,
        next: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let document = view.read(cx).editor_focus().unwrap();
        let next = Continue {
            run: Box::new(next),
            discards: true,
        };
        self.prompt_document(vec![(view.clone(), document)], next, w, cx);
    }

    fn prompt_document(
        &mut self,
        mut pending: Vec<(Entity<Views>, gpui::FocusHandle)>,
        next: Continue,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Keep discarded buffers intact until any later session prompt is
        // accepted. Esc at any point returns to the editor without losing them.
        while let Some((views, document)) = pending.pop() {
            if views.read(cx).editor_composing(cx) {
                if let Some(item) = self.editor_item(&views) {
                    self.open_tool(item, w, cx);
                }
                return;
            }
            views.update(cx, |v, cx| v.select_buffer(&document, cx));
            if !views.read(cx).current_protected(cx) {
                continue;
            }
            let saving = views.read(cx).current_saving();
            self.present(
                Panel::Unsaved(Unsaved {
                    pending,
                    next,
                    views,
                    focus: 2,
                    saving: None,
                }),
                w,
                cx,
            );
            if saving {
                self.resolve_edits(2, w, cx);
            }
            return;
        }
        (next.run)(self, w, cx);
    }

    pub(super) fn resolve_edits(&mut self, action: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Unsaved(prompt)) = &mut self.panel else {
            return;
        };
        if prompt.busy(cx) {
            return;
        }
        if action == 0 {
            let views = prompt.views.clone();
            if let Some(item) = self.editor_item(&views) {
                self.open_tool(item, w, cx);
            }
            return;
        }
        if action == 2 {
            prompt.saving = Some(cx.observe_in(&prompt.views, w, |tabs, views, w, cx| {
                if views.read(cx).current_saving() {
                    return;
                }
                if matches!(tabs.panel, Some(Panel::Unsaved(_))) {
                    if views.read(cx).current_protected(cx) {
                        cx.notify();
                    } else {
                        tabs.continue_close(w, cx);
                    }
                }
            }));
            prompt.views.update(cx, |v, cx| v.save(w, cx));
            cx.notify();
            return;
        }
        self.continue_close(w, cx);
    }

    fn continue_close(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(Panel::Unsaved(prompt)) = self.panel.take() {
            self.prompt_document(prompt.pending, prompt.next, w, cx);
        }
    }

    pub(super) fn edits_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        w.prevent_default();
        let Some(Panel::Unsaved(prompt)) = &mut self.panel else {
            return;
        };
        if !w.is_window_active() || event.is_held || prompt.busy(cx) {
            return;
        }
        let key = &event.keystroke;
        if key.key == "s" && key.modifiers == Modifiers::secondary_key(cx) {
            return self.resolve_edits(2, w, cx);
        }
        if key.modifiers != Modifiers::none()
            && !(key.key == "tab" && key.modifiers == Modifiers::shift())
        {
            return;
        }
        match key.key.as_str() {
            "escape" => self.resolve_edits(0, w, cx),
            "tab" | "left" | "right" => {
                let step = if key.modifiers.shift || key.key == "left" {
                    ACTIONS.len() - 1
                } else {
                    1
                };
                prompt.focus = (prompt.focus + step) % ACTIONS.len();
                cx.notify();
            }
            "enter" | "space" => {
                let action = prompt.focus;
                self.resolve_edits(action, w, cx);
            }
            _ => {}
        }
    }

    pub(super) fn render_unsaved(&self, prompt: &Unsaved, card: Div, cx: &Context<Self>) -> Div {
        let ui = Theme::get(cx).ui();
        let views = prompt.views.read(cx);
        let path = views.file();
        let heading = msg("Save changes to {}?", &[&crate::views::document_name(path)]);
        let busy = prompt.busy(cx);
        let mut detail = div()
            .id("save-detail")
            .min_h_0()
            .overflow_y_scroll()
            .children(path.map(|path| {
                div()
                    .text_color(rgb(ui.muted))
                    .child(crate::views::display_path(path))
            }));
        if busy {
            detail = detail.child(div().mt_2().child(tr("Saving…")));
        } else {
            detail = detail
                .when(prompt.next.discards, |detail| {
                    detail.child(
                        div()
                            .mt_2()
                            .child(tr("Changes you haven’t saved will be discarded.")),
                    )
                })
                .when_some(views.editor_error(), |div, error| {
                    div.child(
                        gpui::div()
                            .mt_2()
                            .text_color(rgb(ui.error))
                            .child(error.to_owned()),
                    )
                });
        }
        card.child(
            div()
                .flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(heading),
                )
                .when(!busy, |row| row.child(Self::panel_close(cx))),
        )
        .child(detail)
        .when(!busy, |card| {
            card.child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .items_center()
                    .gap_2()
                    .children(ACTIONS.into_iter().enumerate().map(|(i, label)| {
                        super::super::picker::button(ui, label)
                            .border_2()
                            .border_color(if prompt.focus == i {
                                rgb(ui.link)
                            } else {
                                gpui::rgba(0)
                            })
                            .when(i == 1, |b| b.text_color(rgb(ui.error)))
                            .when(i == 2, |b| {
                                b.bg(rgb(ui.accent))
                                    .text_color(rgb(ui.on_accent))
                                    .hover(|s| s.bg(rgb(ui.accent_hover)))
                            })
                            .on_click(
                                cx.listener(move |tabs, _, w, cx| tabs.resolve_edits(i, w, cx)),
                            )
                    })),
            )
        })
    }
}
