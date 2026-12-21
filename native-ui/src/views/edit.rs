mod changes;
mod context;
mod documents;
pub(super) use documents::Documents;
mod encoding;
mod find_replace;
mod language;
mod navigate;
mod segment;
mod shared;

use super::{
    Kind, Load, Page, Views,
    browser::tool,
    button,
    data::{self, Source},
    hex::HexEditor,
    inspection::Inspection,
    strip,
};
use crate::context_menu::Actions as Menu;
use crate::tabs::dialog::{Dialog, Outcome, Prompt};
use crate::{chat_view::Draft, i18n::tr, theme::UiColors};
use gpui::{
    App, Context, Div, Entity, FocusHandle, KeyDownEvent, MouseButton, Subscription, Window, div,
    prelude::*, px, rgb,
};
use std::{rc::Rc, sync::Arc};

#[derive(Clone)]
enum Buffer {
    Code(Entity<Draft>),
    Hex(Entity<HexEditor>),
}

pub(super) struct Edit {
    buffer: Buffer,
    document: Rc<shared::Document>,
    owner: gpui::EntityId,
    revision: u64,
    inspection: Option<Arc<Inspection>>,
    encoding_open: bool,
    reopen_encoding: bool,
    language_filter: Option<language::Filter>,
    navigation: navigate::Navigation,
    menu: Option<Menu<context::Command>>,
    paging: Option<gpui::Task<()>>,
    _updates: Subscription,
    _sync: Subscription,
    pub(super) error: Option<String>,
}

impl Edit {
    /// A popup or button from the last paint can outlive its page.
    fn listener<E: ?Sized>(
        cx: &Context<Views>,
        f: impl Fn(&mut Self, &E, &mut Window, &mut Context<Views>) + 'static,
    ) -> impl Fn(&E, &mut Window, &mut App) + 'static {
        cx.listener(move |v, e, w, cx| {
            if let Some(edit) = v.editor_mut() {
                f(edit, e, w, cx);
            }
        })
    }

    pub(super) fn composing(&self, cx: &App) -> bool {
        matches!(&self.buffer, Buffer::Code(e) if e.read(cx).canceling_composition())
    }

    fn dirty(&self, cx: &App) -> bool {
        match &self.buffer {
            Buffer::Code(e) => {
                self.composing(cx)
                    || self.document.encoding.get() != self.document.original.borrow().encoding
                    || e.read(cx).revision() != self.document.saved_revision.get()
            }
            Buffer::Hex(e) => e.read(cx).bytes() != self.document.original.borrow().bytes,
        }
    }

    pub(super) fn protected(&self, cx: &App) -> bool {
        self.document.saving.get() || self.dirty(cx)
    }

    pub(super) fn toolbar(&self, bar: Div, ui: UiColors, cx: &Context<Views>) -> Div {
        if self.document.saving.get() {
            return bar.child(tr("Saving…"));
        }
        bar.child(button(ui, "Save", true).on_click(cx.listener(|v, _, _, cx| v.save(cx))))
            .child(
                button(ui, "Discard", false).on_click(cx.listener(move |v, _, w, cx| {
                    let Some(path) = &v.file else {
                        return;
                    };
                    let parent = cx.weak_entity();
                    Dialog::open(
                        tr("Discard edits"),
                        path.display().to_string(),
                        Prompt::Confirm {
                            action: tr("Discard"),
                            warning: Some(
                                tr("Changes you haven’t saved will be discarded.").into(),
                            ),
                        },
                        w,
                        cx,
                        move |_, _, _, cx| {
                            parent.update(cx, |v, cx| v.reload_document(super::View::Code, cx))?;
                            Ok(Outcome::Done)
                        },
                    );
                })),
            )
    }

    pub(super) fn body(&self, pane: Div, ui: UiColors, cx: &Context<Views>) -> Div {
        let pane =
            pane.overflow_hidden()
                .capture_key_down(cx.listener(|v, e: &KeyDownEvent, w, cx| {
                    if e.keystroke.key == "escape" {
                        let Some(edit) = v.editor_mut() else { return };
                        if (edit.language_filter.is_some() || edit.encoding_open)
                            && !edit
                                .language_filter
                                .as_ref()
                                .is_some_and(|f| f.draft.read(cx).canceling_composition())
                        {
                            edit.language_filter = None;
                            edit.encoding_open = false;
                            w.focus(&v.editor_focus, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }
                    } else if e.keystroke.modifiers.secondary(cx) && e.keystroke.key == "s" {
                        cx.stop_propagation();
                        v.save(cx);
                    }
                }));
        let pane = match &self.buffer {
            Buffer::Code(e) => {
                let status = super::status_bar(ui, cx);
                let wrapping = cx.global::<crate::theme::Preferences>().editor_wrap;
                let status = self
                    .navigation_buttons(status, ui, cx)
                    .child(
                        tool("Wrap lines", crate::icon!("text-wrap", 16.), ui)
                            .aria_selected(wrapping)
                            .when(wrapping, |s| {
                                s.bg(rgb(ui.selected)).text_color(rgb(ui.link))
                            })
                            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                            .on_click(cx.listener(|v, _, w, cx| {
                                v.edit_command(Some(context::Command::Wrap), w, cx)
                            })),
                    )
                    .child(div().flex_1());
                let status = self.encoding_button(status, ui, cx);
                let status = self.language_button(status, ui, cx);
                let pane = self.segment_bar(pane, ui, cx);
                let pane = self
                    .navigation_body(pane, ui, cx)
                    .child(self.code_area(e, cx))
                    .child(status);
                let pane = self.language_picker(pane, ui, cx);
                self.encoding_picker(pane, ui, cx)
            }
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

impl Page {
    pub(super) fn inspection(&self) -> Option<&Inspection> {
        match self {
            Self::Editor(edit) => edit.inspection.as_deref(),
            Self::Preview(page) => page.doc.inspection.as_ref(),
        }
    }

    fn source_label(&self) -> &'static str {
        let binary = match self {
            Self::Editor(edit) => matches!(edit.buffer, Buffer::Hex(_)),
            Self::Preview(page) => page.doc.binary,
        };
        if binary { "Hex" } else { "Text" }
    }
}

impl Views {
    pub(super) fn editing_text(&self) -> bool {
        matches!(self.page.as_ref(), Some(Load::Ready(Page::Editor(edit)))
            if matches!(edit.buffer, Buffer::Code(_)) && !(self.show_preview && edit.inspection.is_some()))
    }

    // Reuse the pending page's focus so a late disk read cannot steal focus back.
    pub(crate) fn editor_focus(&self) -> Option<FocusHandle> {
        if self.kind != Kind::Editor {
            return None;
        }
        Some(if self.file.is_some() {
            self.editor_focus.clone()
        } else {
            self.nav.file_focus.clone()
        })
    }

    pub(super) fn editor_bar(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let mut bar = strip(ui, cx)
            .min_h(px(50.))
            .border_b_1()
            .child(self.file_address(cx));
        let Some(state) = self.page.as_ref() else {
            return bar;
        };
        if let Load::Ready(page) = state {
            if let Page::Editor(edit) = page
                && edit.protected(cx)
            {
                return edit.toolbar(bar, ui, cx);
            }
            if let Some(preview) = page.inspection()
                && !matches!(preview, Inspection::Description(_))
            {
                for (label, image) in [(page.source_label(), false), (preview.label(), true)] {
                    bar = bar.child(button(ui, label, self.show_preview == image).on_click(
                        cx.listener(move |v, _, w, cx| {
                            v.show_preview = image;
                            w.focus(&v.editor_focus, cx);
                            cx.notify();
                        }),
                    ));
                }
            } else {
                bar = bar.child(
                    div()
                        .px_1()
                        .text_color(rgb(ui.muted))
                        .child(tr(page.source_label())),
                );
            }
        }
        bar.child(
            tool("Refresh", crate::icon!("rotate-cw", 16.), ui).on_click(cx.listener(
                |v, _, w, cx| {
                    v.restore_file_address(cx);
                    v.reload_document(super::View::Code, cx);
                    w.focus(&v.editor_focus, cx);
                },
            )),
        )
    }

    // Navigation and file changes can clear the page at any time.
    pub(super) fn editor_mut(&mut self) -> Option<&mut Edit> {
        match self.page.as_mut() {
            Some(Load::Ready(Page::Editor(edit))) => Some(edit),
            _ => None,
        }
    }

    pub(crate) fn current_protected(&self, cx: &App) -> bool {
        self.page.as_ref().is_some_and(|page| page.protected(cx))
    }

    pub(crate) fn guard_edit(&mut self, cx: &mut Context<Self>) -> Option<Kind> {
        let kind = Kind::Editor;
        if !self.current_protected(cx) {
            return None;
        }
        self.restore_file_address(cx);
        let edit = self.editor_mut()?;
        if edit.error.is_none() && !edit.document.saving.get() {
            edit.error = Some(tr("Save or discard your edits first.").into());
        }
        cx.notify();
        Some(kind)
    }

    pub(crate) fn current_saving(&self) -> bool {
        matches!(self.page.as_ref(), Some(Load::Ready(Page::Editor(edit))) if edit.document.saving.get())
    }

    pub(crate) fn editor_error(&self) -> Option<&str> {
        match self.page.as_ref() {
            Some(Load::Ready(Page::Editor(edit))) => edit.error.as_deref(),
            _ => None,
        }
    }

    pub(crate) fn save(&mut self, cx: &mut Context<Self>) {
        self.keep_document(cx);
        let root = self.documents.root.clone();
        let Some(path) = self.file.clone() else {
            return;
        };
        let moving = Self::moving(&path, cx);
        let Some(edit) = self.editor_mut() else {
            return;
        };
        if edit.document.saving.get() || edit.composing(cx) || !edit.dirty(cx) {
            return;
        }
        if moving {
            edit.error = Some(tr(data::WAIT).into());
            cx.notify();
            return;
        }
        edit.error = None;
        let original = edit.document.original.borrow().clone();
        let saved_path = path.clone();
        let saved = |source| {
            let inspection = data::inspection(&source).map(Arc::new);
            (source, inspection)
        };
        let mut revision = 0;
        let job = match &edit.buffer {
            Buffer::Code(e) => {
                let draft = e.read(cx);
                let text = draft.file().clone();
                revision = draft.revision();
                let encoding = edit.document.encoding.get();
                cx.background_spawn(async move {
                    data::save_text(&root, &path, &original, text, encoding).map(saved)
                })
            }
            Buffer::Hex(e) => {
                let bytes = e.read(cx).bytes().to_vec();
                cx.background_spawn(async move {
                    data::save(&root, &path, &original, &bytes).map(saved)
                })
            }
        };
        let document = Rc::downgrade(&edit.document);
        edit.document.saving.set(true);
        edit.document.emit(shared::Update::Saving, cx);
        cx.spawn(async move |_, cx| {
            let result = job.await;
            let Some(document) = document.upgrade() else {
                return;
            };
            cx.update(|cx| {
                document.saving.set(false);
                match result {
                    Ok((source, inspection)) => {
                        let old_inode = document.original.borrow().inode();
                        let inode = source.inode();
                        let details = source.details();
                        document.original.replace(Arc::new(source));
                        document.saved_revision.set(revision);
                        document.emit(shared::Update::Saved(inspection), cx);
                        Views::update_saved_entry(&saved_path, old_inode, inode, details, cx);
                    }
                    Err(error) => document.emit(shared::Update::Failed(error), cx),
                }
            });
        })
        .detach();
        cx.notify();
    }
}
