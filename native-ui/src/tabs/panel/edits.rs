//! Hold the requested operation until the editor is safe to leave.
use super::{Panel, Tabs, msg, tr};
use crate::{
    button::ring,
    tabs::unsaved::Work,
    theme::Theme,
    views::{Stamp, Views},
};
use gpui::{
    Context, Div, Entity, FocusHandle, FontWeight, KeyDownEvent, Modifiers, Subscription, Window,
    div, prelude::*, rgb,
};

type Run = Box<dyn FnOnce(&mut Tabs, &mut Window, &mut Context<Tabs>)>;

struct Continue {
    run: Run,
    // Unsaved buffers close with the view. Ending sessions keeps them open.
    discards: bool,
}

pub(in crate::tabs) struct Unsaved {
    next: Continue,
    pending: Vec<(Entity<Views>, FocusHandle)>,
    views: Entity<Views>,
    // A command can show another document in the same Editor meanwhile.
    document: FocusHandle,
    seen: Option<Stamp>,
    focus: usize,
    saving: Option<Subscription>,
}

impl Unsaved {
    fn busy(&self, cx: &gpui::App) -> bool {
        self.saving.is_some() && self.views.read(cx).document_saving(&self.document)
    }

    /// Go on right after this answer. What follows asks about the others.
    #[cfg(any(target_os = "macos", windows))]
    pub(in crate::tabs) fn ask_only_this(&mut self) {
        self.pending.clear();
    }
}

const ACTIONS: [&str; 3] = ["Cancel", "Don’t save", "Save"];

fn unsaved_documents(
    editors: &[Entity<Views>],
    cx: &gpui::App,
) -> Vec<(Entity<Views>, FocusHandle)> {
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
        self.agreed.clear();
        let document = view.read(cx).editor_focus().unwrap();
        let next = Continue {
            run: Box::new(next),
            discards: true,
        };
        self.prompt_document(vec![(view.clone(), document)], next, w, cx);
    }

    fn prompt_document(
        &mut self,
        mut pending: Vec<(Entity<Views>, FocusHandle)>,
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
            let view = views.read(cx);
            let seen = view.stamp(&document, cx);
            let agreed = seen.clone().map(Work::Document);
            if !view.document_protected(&document, cx)
                || next.discards && agreed.is_some_and(|work| self.agreed.contains(&work))
            {
                continue;
            }
            let saving = view.document_saving(&document);
            self.present(
                Panel::Unsaved(Unsaved {
                    pending,
                    next,
                    views,
                    document,
                    seen,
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
        let (views, document) = (prompt.views.clone(), prompt.document.clone());
        views.update(cx, |v, cx| v.select_buffer(&document, cx));
        if action == 0 {
            if let Some(item) = self.editor_item(&views) {
                self.open_tool(item, w, cx);
            }
            return;
        }
        if action == 2 {
            // A command can have closed or saved it. Another one is in front then.
            if !views.read(cx).document_protected(&document, cx) {
                return self.continue_close(w, cx);
            }
            prompt.saving = Some(cx.observe_in(&views, w, move |tabs, views, w, cx| {
                if views.read(cx).document_saving(&document) {
                    return;
                }
                if matches!(tabs.panel, Some(Panel::Unsaved(_))) {
                    if views.read(cx).document_protected(&document, cx) {
                        cx.notify();
                    } else {
                        tabs.continue_close(w, cx);
                    }
                }
            }));
            views.update(cx, |v, cx| v.save(w, cx));
            cx.notify();
            return;
        }
        if prompt.next.discards {
            // It comes up again if it is not what the user saw.
            self.agreed.extend(prompt.seen.take().map(Work::Document));
            prompt.pending.push((views, document));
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
        let path = views.document_path(&prompt.document);
        let path = path.as_deref();
        let heading = msg("Save changes to {}?", &[&crate::views::document_name(path)]);
        let busy = prompt.busy(cx);
        let mut detail = div()
            .id("save-detail")
            .min_h_0()
            .overflow_y_scroll()
            .children(path.map(|path| {
                div()
                    .text_color(rgb(ui.muted))
                    .child(crate::speech::text(crate::views::display_path(path)))
            }));
        if busy {
            detail = detail.child(div().mt_2().child(crate::speech::news(tr("Saving…"))));
        } else {
            detail = detail.when_some(views.document_error(&prompt.document), |div, error| {
                div.child(
                    gpui::div()
                        .mt_2()
                        .text_color(rgb(ui.error))
                        .child(crate::speech::news(error.to_owned())),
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
                        .child(crate::speech::text(heading)),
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
                        super::super::picker::action(ui, label, i == 2)
                            .when(prompt.focus == i, |b| ring(b, cx).aria_active_descendant())
                            .when(i == 1, |b| b.text_color(rgb(ui.error)))
                            .when(i == 1 && prompt.next.discards, |b| {
                                b.tooltip(crate::tabs::tip(tr(
                                    "Changes you haven’t saved will be discarded.",
                                )))
                            })
                            // A second press can still reach the card of the last document.
                            .on_click(crate::button::once(
                                cx.listener(move |tabs, _, w, cx| tabs.resolve_edits(i, w, cx)),
                            ))
                    })),
            )
        })
    }
}
