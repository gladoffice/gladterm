use super::{Kind, Views, button, data::Source, filename, hex::HexEditor};
use crate::{i18n::tr, reader::Draft, theme::UiColors};
use gpui::{
    App, Context, Div, Entity, FocusHandle, Focusable, KeyDownEvent, Subscription, Task, Window,
    div, prelude::*, rgb,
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
    pub(super) fn kind(&self) -> Kind {
        match self.buffer {
            Buffer::Code(_) => Kind::Text,
            Buffer::Hex(_) => Kind::Hex,
        }
    }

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

    pub(super) fn toolbar(&self, bar: Div, ui: UiColors, cx: &Context<Views>) -> Div {
        if self.saving.is_some() {
            return bar.child(tr("Saving…"));
        }
        let dirty = self.dirty(cx);
        if self.confirm && dirty {
            return bar
                .child(
                    button(ui, "Discard edits", false)
                        .on_click(cx.listener(|v, _, _, cx| v.finish_edit(cx))),
                )
                .child(
                    button(ui, "Cancel", false).on_click(cx.listener(|v, _, _, cx| {
                        v.edit.as_mut().unwrap().confirm = false;
                        cx.notify();
                    })),
                );
        }
        bar.child(button(ui, "Save", dirty).on_click(cx.listener(|v, _, _, cx| v.save(cx))))
            .child(
                button(ui, if dirty { "Discard" } else { "Done" }, false).on_click(cx.listener(
                    |v, _, _, cx| {
                        let edit = v.edit.as_mut().unwrap();
                        if edit.dirty(cx) {
                            edit.confirm = true;
                            cx.notify();
                        } else {
                            v.finish_edit(cx);
                        }
                    },
                )),
            )
    }

    pub(super) fn body(&self, pane: Div, ui: UiColors, cx: &Context<Views>) -> Div {
        let pane =
            pane.overflow_hidden()
                .capture_key_down(cx.listener(|v, e: &KeyDownEvent, _, cx| {
                    if e.keystroke.modifiers.control && e.keystroke.key == "s" {
                        cx.stop_propagation();
                        v.save(cx);
                    }
                }));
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
    pub(crate) fn editor_focus(&self, kind: Kind, cx: &App) -> Option<FocusHandle> {
        let edit = self.edit.as_ref().filter(|e| e.kind() == kind)?;
        Some(match &edit.buffer {
            Buffer::Code(e) => e.read(cx).focus.clone(),
            Buffer::Hex(e) => e.read(cx).focus_handle(cx),
        })
    }

    pub(crate) fn guard_edit(&mut self, cx: &mut Context<Self>) -> Option<Kind> {
        let edit = self.edit.as_mut()?;
        if edit.saving.is_none() && !edit.dirty(cx) {
            return None;
        }
        if edit.error.is_none() && edit.saving.is_none() {
            edit.error = Some(tr("Save or discard your edits first.").into());
        }
        cx.notify();
        Some(edit.kind())
    }

    pub(super) fn begin_edit(&mut self, kind: Kind, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(active) = self.guard_edit(cx) {
            return cx.emit(active);
        }
        let Some(super::Load::Ready(page)) = self.pages.get(&kind) else {
            return;
        };
        let original = page.doc.source.clone().unwrap();
        let (buffer, updates) = if kind == Kind::Text {
            let name = filename(self.file.as_ref().unwrap());
            let text = String::from_utf8(original.bytes.clone()).unwrap();
            let e = cx.new(|cx| Draft::code(text, name, cx));
            let updates = cx.observe(&e, |_, _, cx| cx.notify());
            (Buffer::Code(e), updates)
        } else {
            let e = cx.new(|cx| HexEditor::new(original.bytes.clone(), cx));
            let updates = cx.observe(&e, |_, _, cx| cx.notify());
            (Buffer::Hex(e), updates)
        };
        self.edit = Some(Edit {
            buffer,
            original,
            _updates: updates,
            saving: None,
            error: None,
            confirm: false,
        });
        w.focus(&self.editor_focus(kind, cx).unwrap(), cx);
        cx.notify();
    }

    fn finish_edit(&mut self, cx: &mut Context<Self>) {
        let kind = self.edit.take().unwrap().kind();
        self.refresh(kind, cx);
        cx.emit(kind);
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = &mut self.edit else { return };
        if edit.saving.is_some() || edit.composing(cx) || !edit.dirty(cx) {
            return;
        }
        edit.confirm = false;
        edit.error = None;
        let root = self.root.clone();
        let path = self.file.clone().unwrap();
        let original = edit.original.clone();
        let bytes = edit.bytes(cx).to_vec();
        let job =
            cx.background_spawn(async move { super::data::save(&root, &path, &original, &bytes) });
        edit.saving = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |views, cx| {
                let edit = views.edit.as_mut().unwrap();
                edit.saving = None;
                match result {
                    Ok(source) => {
                        edit.original = source;
                        views.pages.clear();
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
