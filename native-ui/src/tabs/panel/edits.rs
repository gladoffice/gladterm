//! Hold the requested operation until the editor is safe to leave.
use super::{Panel, Tabs, msg, tr};
use crate::{
    button::ring,
    tabs::unsaved::{Going, Work},
    theme::Theme,
    views::{
        Views,
        host::{self, HostView},
    },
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

/// What the question is about.
#[derive(Clone)]
enum Document {
    /// A command can show another document in the same Editor meanwhile.
    Editor(Entity<Views>, FocusHandle),
    Host(Entity<HostView>),
}

impl Document {
    fn composing(&self, cx: &gpui::App) -> bool {
        match self {
            Self::Editor(views, _) => views.read(cx).editor_composing(cx),
            Self::Host(view) => view.read(cx).composing(cx),
        }
    }

    fn select(&self, cx: &mut gpui::App) {
        if let Self::Editor(views, document) = self {
            views.update(cx, |v, cx| v.select_buffer(document, cx));
        }
    }

    /// What is unsaved in it now.
    fn work(&self, cx: &gpui::App) -> Option<Work> {
        match self {
            Self::Editor(views, document) => views.read(cx).stamp(document, cx).map(Work::Document),
            Self::Host(view) => view.read(cx).stamp(cx).map(Work::HostText),
        }
    }

    fn protected(&self, cx: &gpui::App) -> bool {
        match self {
            Self::Editor(views, document) => views.read(cx).document_protected(document, cx),
            Self::Host(view) => view.read(cx).protected(cx),
        }
    }

    fn saving(&self, cx: &gpui::App) -> bool {
        match self {
            Self::Editor(views, document) => views.read(cx).document_saving(document),
            Self::Host(view) => view.read(cx).saving(),
        }
    }

    fn save(&self, w: &Window, cx: &mut gpui::App) {
        match self {
            Self::Editor(views, _) => views.update(cx, |v, cx| v.save(w, cx)),
            Self::Host(view) => view.update(cx, |v, cx| v.save(cx)),
        }
    }

    fn error(&self, cx: &gpui::App) -> Option<String> {
        match self {
            Self::Editor(views, document) => {
                views.read(cx).document_error(document).map(str::to_owned)
            }
            Self::Host(view) => view.read(cx).save_error(),
        }
    }

    /// Its name, and where it is if it is a file.
    fn names(&self, cx: &gpui::App) -> (String, Option<String>) {
        match self {
            Self::Editor(views, document) => {
                let path = views.read(cx).document_path(document);
                let name = crate::views::document_name(path.as_deref()).to_string();
                (name, path.as_deref().map(crate::views::display_path))
            }
            Self::Host(view) => {
                let (name, path) = view.read(cx).document().unwrap_or_default();
                (name, Some(path))
            }
        }
    }

    /// Call the window after each change.
    fn watch(
        &self,
        w: &mut Window,
        cx: &mut Context<Tabs>,
        mut changed: impl FnMut(&mut Tabs, &mut Window, &mut Context<Tabs>) + 'static,
    ) -> Subscription {
        match self {
            Self::Editor(views, _) => {
                cx.observe_in(views, w, move |tabs, _, w, cx| changed(tabs, w, cx))
            }
            Self::Host(view) => cx.observe_in(view, w, move |tabs, _, w, cx| changed(tabs, w, cx)),
        }
    }
}

pub(in crate::tabs) struct Unsaved {
    next: Continue,
    pending: Vec<Document>,
    document: Document,
    seen: Option<Work>,
    focus: usize,
    saving: Option<Subscription>,
}

impl Unsaved {
    fn busy(&self, cx: &gpui::App) -> bool {
        self.saving.is_some() && self.document.saving(cx)
    }

    /// Go on right after this answer. What follows asks about the others.
    #[cfg(any(target_os = "macos", windows))]
    pub(in crate::tabs) fn ask_only_this(&mut self) {
        self.pending.clear();
    }
}

const ACTIONS: [&str; 3] = ["Cancel", "Don’t save", "Save"];

impl Tabs {
    pub(in crate::tabs) fn unsaved_editor(&self, cx: &gpui::App) -> bool {
        self.needs_save(&self.editors(), cx) || !self.unsaved_hosts(self.items(), cx).is_empty()
    }

    fn unsaved_documents(&self, going: &Going, cx: &gpui::App) -> Vec<Document> {
        let editors = self.going_editors(going);
        let mut pending = Vec::new();
        for v in &editors {
            let documents = v.read(cx).documents_to_confirm(&editors, cx).into_iter();
            pending.extend(documents.map(|focus| Document::Editor(v.clone(), focus)));
        }
        let hosts = self.unsaved_hosts(self.going_items(going), cx).into_iter();
        pending.extend(hosts.map(Document::Host));
        pending.reverse();
        pending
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
        self.prompt_document(self.unsaved_documents(&Going::Window, cx), next, w, cx);
    }

    pub(in crate::tabs) fn ask_save_views(
        &mut self,
        going: &Going,
        w: &mut Window,
        cx: &mut Context<Self>,
        next: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let next = Continue {
            run: Box::new(next),
            discards: true,
        };
        self.prompt_document(self.unsaved_documents(going, cx), next, w, cx);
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
        let document = Document::Editor(view.clone(), document);
        self.prompt_document(vec![document], next, w, cx);
    }

    /// The same for a file of a host. `next` gets what the user has given up.
    pub(crate) fn ask_save_host(
        &mut self,
        view: Entity<HostView>,
        w: &mut Window,
        cx: &mut Context<Self>,
        next: impl FnOnce(&mut HostView, Option<host::Stamp>, &mut Context<HostView>) + 'static,
    ) {
        if self.panel.is_some() {
            return;
        }
        self.agreed.clear();
        let document = Document::Host(view.clone());
        let run = move |tabs: &mut Self, w: &mut Window, cx: &mut Context<Self>| {
            if let Some(item) = tabs.host_item(&view) {
                tabs.open_tool(item, w, cx);
            }
            view.update(cx, |view, cx| {
                let given_up = view.stamp(cx);
                next(view, given_up, cx);
            });
        };
        let next = Continue {
            run: Box::new(run),
            discards: true,
        };
        self.prompt_document(vec![document], next, w, cx);
    }

    fn show_document(&mut self, document: &Document, w: &mut Window, cx: &mut Context<Self>) {
        let item = match document {
            Document::Editor(views, _) => self.editor_item(views),
            Document::Host(view) => self.host_item(view),
        };
        if let Some(item) = item {
            self.open_tool(item, w, cx);
        }
    }

    fn prompt_document(
        &mut self,
        mut pending: Vec<Document>,
        next: Continue,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Keep discarded buffers intact until any later session prompt is
        // accepted. Esc at any point returns to the editor without losing them.
        while let Some(document) = pending.pop() {
            if document.composing(cx) {
                return self.show_document(&document, w, cx);
            }
            document.select(cx);
            let seen = document.work(cx);
            if !document.protected(cx)
                || next.discards && seen.as_ref().is_some_and(|work| self.agreed.contains(work))
            {
                continue;
            }
            let saving = document.saving(cx);
            self.present(
                Panel::Unsaved(Unsaved {
                    pending,
                    next,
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
        let document = prompt.document.clone();
        document.select(cx);
        if action == 0 {
            return self.show_document(&document, w, cx);
        }
        if action == 2 {
            // A command can have closed or saved it. Another one is in front then.
            if !document.protected(cx) {
                return self.continue_close(w, cx);
            }
            let watched = document.clone();
            prompt.saving = Some(document.watch(w, cx, move |tabs, w, cx| {
                if watched.saving(cx) {
                    return;
                }
                if matches!(tabs.panel, Some(Panel::Unsaved(_))) {
                    if watched.protected(cx) {
                        cx.notify();
                    } else {
                        tabs.continue_close(w, cx);
                    }
                }
            }));
            document.save(w, cx);
            cx.notify();
            return;
        }
        if prompt.next.discards {
            // It comes up again if it is not what the user saw.
            self.agreed.extend(prompt.seen.take());
            prompt.pending.push(document);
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
        let (name, path) = prompt.document.names(cx);
        let heading = msg("Save changes to {}?", &[&name]);
        let busy = prompt.busy(cx);
        let mut detail = div()
            .id("save-detail")
            .min_h_0()
            .overflow_y_scroll()
            .children(path.map(|path| {
                div()
                    .text_color(rgb(ui.muted))
                    .child(crate::speech::text(path))
            }));
        if busy {
            detail = detail.child(div().mt_2().child(crate::speech::news(tr("Saving…"))));
        } else {
            detail = detail.when_some(prompt.document.error(cx), |div, error| {
                div.child(
                    gpui::div()
                        .mt_2()
                        .text_color(rgb(ui.error))
                        .child(crate::speech::news(error)),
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
