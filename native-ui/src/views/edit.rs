use super::{Kind, Load, Page, Views, button, data::Source, filename, hex::HexEditor};
use crate::{i18n::tr, reader::Draft, theme::UiColors};
use gpui::{
    App, Context, Div, Entity, FocusHandle, KeyDownEvent, Subscription, Task, div, prelude::*, rgb,
};

enum Buffer {
    Code(Entity<Draft>),
    Hex(Entity<HexEditor>),
}

pub(super) struct Edit {
    buffer: Buffer,
    original: Source,
    _updates: Subscription,
    saving: Option<Task<()>>,
    confirm: bool,
    error: Option<String>,
}

impl Edit {
    fn composing(&self, cx: &App) -> bool {
        matches!(&self.buffer, Buffer::Code(e) if e.read(cx).composing() || e.read(cx).canceling_composition())
    }

    fn bytes<'a>(&'a self, cx: &'a App) -> &'a [u8] {
        match &self.buffer {
            Buffer::Code(e) => e.read(cx).text().as_bytes(),
            Buffer::Hex(e) => e.read(cx).bytes(),
        }
    }

    fn dirty(&self, cx: &App) -> bool {
        self.composing(cx) || self.bytes(cx) != self.original.bytes
    }

    pub(super) fn protected(&self, cx: &App) -> bool {
        self.saving.is_some() || self.dirty(cx)
    }

    pub(super) fn toolbar(&self, kind: Kind, bar: Div, ui: UiColors, cx: &Context<Views>) -> Div {
        if self.saving.is_some() {
            return bar.child(tr("Saving…"));
        }
        if self.confirm {
            return bar
                .child(
                    button(ui, "Discard edits", false)
                        .on_click(cx.listener(move |v, _, _, cx| v.refresh(kind, cx))),
                )
                .child(
                    button(ui, "Cancel", false).on_click(cx.listener(move |v, _, _, cx| {
                        v.editor_mut(kind).confirm = false;
                        cx.notify();
                    })),
                );
        }
        bar.child(
            button(ui, "Save", true).on_click(cx.listener(move |v, _, _, cx| v.save(kind, cx))),
        )
        .child(
            button(ui, "Discard", false).on_click(cx.listener(move |v, _, _, cx| {
                v.editor_mut(kind).confirm = true;
                cx.notify();
            })),
        )
    }

    pub(super) fn body(&self, kind: Kind, pane: Div, ui: UiColors, cx: &Context<Views>) -> Div {
        let pane = pane.overflow_hidden().capture_key_down(cx.listener(
            move |v, e: &KeyDownEvent, _, cx| {
                if e.keystroke.modifiers.control && e.keystroke.key == "s" {
                    cx.stop_propagation();
                    v.save(kind, cx);
                }
            },
        ));
        let pane = match &self.buffer {
            Buffer::Code(e) => pane.child(e.clone()),
            Buffer::Hex(e) => pane.child(e.clone()),
        };
        if let Some(message) = &self.error {
            return pane.child(
                div()
                    .flex_none()
                    .px_2()
                    .py_1()
                    .text_color(rgb(ui.error))
                    .child(message.clone()),
            );
        }
        pane
    }
}

impl Views {
    // A selected file pane owns focus during loading. Reuse its handle in the
    // editor so a late disk read cannot steal focus back from the terminal.
    pub(crate) fn editor_focus(&self, kind: Kind) -> Option<FocusHandle> {
        self.file.as_ref()?;
        match kind {
            Kind::Text => Some(self.code_focus.clone()),
            Kind::Hex => Some(self.hex_focus.clone()),
            _ => None,
        }
    }

    fn editor_mut(&mut self, kind: Kind) -> &mut Edit {
        let Load::Ready(Page::Editor(edit)) = self.pages.get_mut(&kind).unwrap() else {
            unreachable!()
        };
        edit
    }

    pub(crate) fn guard_edit(&mut self, cx: &mut Context<Self>) -> Option<Kind> {
        let kind = [Kind::Text, Kind::Hex]
            .into_iter()
            .find(|kind| self.pages.get(kind).is_some_and(|page| page.protected(cx)))?;
        let edit = self.editor_mut(kind);
        if edit.error.is_none() && edit.saving.is_none() {
            edit.error = Some(tr("Save or discard your edits first.").into());
        }
        cx.notify();
        Some(kind)
    }

    pub(super) fn new_editor(&self, kind: Kind, original: Source, cx: &mut Context<Self>) -> Edit {
        let (buffer, updates) = if kind == Kind::Text {
            let name = filename(self.file.as_ref().unwrap());
            let text = String::from_utf8(original.bytes.clone()).unwrap();
            let e = cx.new(|cx| Draft::code(text, name, self.code_focus.clone(), cx));
            let updates = cx.observe(&e, |_, _, cx| cx.notify());
            (Buffer::Code(e), updates)
        } else {
            let e = cx.new(|_| HexEditor::new(original.bytes.clone(), self.hex_focus.clone()));
            let updates = cx.observe(&e, |_, _, cx| cx.notify());
            (Buffer::Hex(e), updates)
        };
        Edit {
            buffer,
            original,
            _updates: updates,
            saving: None,
            error: None,
            confirm: false,
        }
    }

    fn save(&mut self, kind: Kind, cx: &mut Context<Self>) {
        let root = self.root.clone();
        let path = self.file.clone().unwrap();
        let edit = self.editor_mut(kind);
        if edit.saving.is_some() || edit.composing(cx) || !edit.dirty(cx) {
            return;
        }
        edit.confirm = false;
        edit.error = None;
        let original = edit.original.clone();
        let bytes = edit.bytes(cx).to_vec();
        let job =
            cx.background_spawn(async move { super::data::save(&root, &path, &original, &bytes) });
        edit.saving = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |views, cx| {
                let edit = views.editor_mut(kind);
                edit.saving = None;
                match result {
                    Ok(source) => {
                        edit.original = source;
                        views
                            .pages
                            .retain(|key, page| *key == kind || page.protected(cx));
                        views.load_visible(cx);
                    }
                    Err(error) => edit.error = Some(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}
