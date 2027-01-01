mod changes;
mod context;
mod documents;
pub(super) use documents::Documents;
pub(crate) use documents::{Matches, Query, Spot};
pub(super) mod encoding;
mod find_replace;
mod language;
mod navigate;
mod picture;
mod segment;
mod shared;
pub(crate) use shared::Stamp;

use super::{
    Kind, Load, Page, Views,
    browser::tool,
    button,
    data::{self, Source},
    hex::HexEditor,
    image::ImageEditor,
    inspection::Inspection,
    strip,
};
use crate::context_menu::Actions as Menu;
use crate::tabs::dialog::{Dialog, Outcome, Prompt};
use crate::{
    chat_view::{Draft, lasting_folder},
    i18n::{msg, tr},
    platform::input::is_command,
    theme::UiColors,
};
use gpui::{
    App, Context, Div, Entity, FocusHandle, KeyDownEvent, MouseButton, Stateful, Subscription,
    Window, div, prelude::*, px, rgb,
};
use std::{path::Path, rc::Rc, sync::Arc};

#[derive(Clone)]
enum Buffer {
    Code(Entity<Draft>),
    Hex(Entity<HexEditor>),
    Image(Entity<ImageEditor>),
}

pub(super) struct Edit {
    buffer: Buffer,
    document: Rc<shared::Document>,
    owner: gpui::EntityId,
    revision: u64,
    inspection: Option<Arc<Inspection>>,
    encodings: Option<encoding::Encodings>,
    reopen_encoding: bool,
    language_filter: Option<language::Filter>,
    navigation: navigate::Navigation,
    menu: Option<Menu<context::Command>>,
    paging: Option<gpui::Task<()>>,
    _updates: Subscription,
    _sync: Subscription,
    pub(super) error: Option<String>,
}

/// Who waits for a file that `create_file` writes.
enum Waiting {
    Dialog(gpui::WeakEntity<Dialog>),
    Command(async_channel::Sender<Result<(), String>>),
}

impl Waiting {
    fn finish(self, result: Result<(), String>, cx: &mut App) {
        match self {
            Self::Dialog(dialog) => Dialog::finish(dialog, result, cx),
            Self::Command(reply) => {
                let _ = reply.try_send(result);
            }
        }
    }
}

/// Why a picture cannot be saved while a crop or resize waits.
fn apply_first() -> &'static str {
    tr("Apply or cancel the crop or resize first.")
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
        match &self.buffer {
            Buffer::Code(e) => e.read(cx).canceling_composition(),
            Buffer::Image(e) => e.read(cx).composing(cx),
            Buffer::Hex(_) => false,
        }
    }

    /// Whether something would be lost without this document. Closing, resetting
    /// the layout and reloading all ask this. In a picture, a crop or size that
    /// differs from the picture counts before it is applied. The open tool alone
    /// does not.
    fn dirty(&self, cx: &App) -> bool {
        match &self.buffer {
            Buffer::Code(e) if self.document.original.borrow().is_new() => {
                self.composing(cx) || !e.read(cx).file().is_empty()
            }
            Buffer::Code(e) => {
                self.composing(cx)
                    || self.document.encoding.get() != self.document.original.borrow().encoding
                    || e.read(cx).revision() != self.document.saved_revision.get()
            }
            Buffer::Hex(e) => e.read(cx).bytes() != self.document.original.borrow().bytes,
            Buffer::Image(e) => {
                self.composing(cx)
                    || e.read(cx).held()
                    || self.unapplied(cx)
                    || e.read(cx).revision() != self.document.saved_revision.get()
            }
        }
    }

    /// Saving ends the editing of a picture, so it takes a stroke that is still held.
    fn end_drag(&self, cx: &mut App) {
        if let Buffer::Image(editor) = &self.buffer {
            editor.update(cx, ImageEditor::release);
        }
    }

    fn unapplied(&self, cx: &App) -> bool {
        matches!(&self.buffer, Buffer::Image(e) if e.read(cx).unapplied(cx))
    }

    pub(super) fn protected(&self, cx: &App) -> bool {
        self.document.saving.get() || self.dirty(cx)
    }

    /// The text of a file that is not loaded in parts.
    pub(super) fn whole_text(&self) -> Option<(&Entity<Draft>, Arc<Source>)> {
        let original = self.document.original.borrow();
        match &self.buffer {
            Buffer::Code(code) if original.page.is_none() => Some((code, original.clone())),
            _ => None,
        }
    }

    pub(super) fn toolbar(
        &self,
        bar: Stateful<Div>,
        ui: UiColors,
        cx: &Context<Views>,
    ) -> Stateful<Div> {
        if self.document.saving.get() {
            return bar.child(crate::speech::news(tr("Saving…")));
        }
        bar.child(button(ui, "Save", true).on_click(cx.listener(|v, _, w, cx| v.save(w, cx))))
            .child(
                button(ui, "Discard", false).on_click(cx.listener(move |v, _, w, cx| {
                    let path = v.file.clone();
                    let Some(edit) = v.editor_mut() else { return };
                    let seen = edit.version(cx);
                    let parent = cx.weak_entity();
                    Dialog::open(
                        tr("Discard edits"),
                        path.as_deref().map_or_else(
                            || tr("Untitled").to_owned(),
                            |path| path.display().to_string(),
                        ),
                        Prompt::Confirm {
                            action: tr("Discard"),
                            warning: Some(
                                tr("Changes you haven’t saved will be discarded.").into(),
                            ),
                        },
                        w,
                        cx,
                        move |_, _, _, cx| {
                            // Another window can switch, replace or edit the
                            // document while this prompt is open.
                            parent.update(cx, |v, cx| {
                                let named = v.file == path
                                    && v.editor_mut().is_some_and(|edit| {
                                        !edit.document.saving.get() && edit.version(cx) == seen
                                    });
                                anyhow::ensure!(
                                    named,
                                    tr("The open file changed. Nothing was discarded.")
                                );
                                v.reload_document(super::View::Code, cx);
                                Ok(Outcome::Done)
                            })?
                        },
                    );
                })),
            )
    }

    pub(super) fn body(&self, pane: Div, ui: UiColors, cx: &Context<Views>) -> Div {
        let pane =
            pane.overflow_hidden()
                .capture_key_down(cx.listener(|v, e: &KeyDownEvent, w, cx| {
                    if v.editing_picture() && v.current_saving() {
                        // The file will not have what changes now.
                        cx.stop_propagation();
                        return;
                    }
                    if v.encoding_key(e, w, cx) {
                        cx.stop_propagation();
                        cx.notify();
                    } else if e.keystroke.key == "escape" {
                        let Some(edit) = v.editor_mut() else { return };
                        if edit.language_filter.is_some()
                            && !edit
                                .language_filter
                                .as_ref()
                                .is_some_and(|f| f.draft.read(cx).canceling_composition())
                        {
                            edit.language_filter = None;
                            w.focus(&v.editor_focus, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }
                    } else if e.keystroke.key == "s" && is_command(e, cx) {
                        cx.stop_propagation();
                        v.save(w, cx);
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
            Buffer::Image(e) => pane
                .relative()
                .child(e.clone())
                .when(self.document.saving.get(), |pane| {
                    pane.child(div().absolute().inset_0().occlude())
                }),
        };
        pane.children(self.error_line(ui))
    }

    /// Why the file was not saved.
    pub(super) fn error_line(&self, ui: UiColors) -> Option<Div> {
        let message = self.error.clone()?;
        Some(
            div()
                .flex_none()
                .px_2()
                .py_1()
                .text_color(rgb(ui.error))
                .child(crate::speech::news(message)),
        )
    }
}

impl Page {
    pub(super) fn inspection(&self) -> Option<&Inspection> {
        match self {
            Self::Editor(edit) => edit.inspection.as_deref(),
            Self::Preview(page) => page.doc.inspection.as_ref(),
        }
    }

    pub(super) fn can_be_live(&self) -> bool {
        matches!(self.inspection(), Some(Inspection::Image(photo)) if photo.can_be_live())
    }

    /// Whether it shows bytes when it does not show the preview.
    pub(super) fn binary(&self) -> bool {
        match self {
            Self::Editor(edit) => matches!(edit.buffer, Buffer::Hex(_)),
            Self::Preview(page) => page.doc.binary,
        }
    }

    /// The size of the file when it was read.
    pub(super) fn bytes(&self) -> Option<u64> {
        match self {
            Self::Editor(edit) => {
                let source = edit.document.original.borrow();
                (!source.is_new()).then(|| source.details().bytes)?
            }
            Self::Preview(page) => data::Details::new(page.doc.metadata.as_ref()?).bytes,
        }
    }

    /// The ways to view this file: a name, an icon and whether it is the preview.
    /// A switch appears only when there is a choice.
    fn modes(&self) -> Vec<(&'static str, Div, bool)> {
        // A picture being edited has no inspection, so it has no choice either.
        let Some(preview) = self.inspection().and_then(Inspection::mode) else {
            return vec![];
        };
        let (name, icon) = if self.binary() {
            ("Hex", crate::icon!("binary", 16.))
        } else {
            ("Text", crate::icon!("file-text", 16.))
        };
        let (label, picture) = preview;
        vec![(name, icon, false), (label, picture, true)]
    }
}

impl Views {
    pub(super) fn editing_text(&self) -> bool {
        matches!(self.page.as_ref(), Some(Load::Ready(Page::Editor(edit)))
            if matches!(edit.buffer, Buffer::Code(_)) && self.markdown.is_none() && !(self.show_preview && edit.inspection.is_some()))
    }

    // Reuse the pending page's focus so a late disk read cannot steal focus back.
    pub(crate) fn editor_focus(&self) -> Option<FocusHandle> {
        (self.kind == Kind::Editor).then(|| self.editor_focus.clone())
    }

    pub(super) fn editor_bar(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        // Stay at the right edge while a file loads, fails or has edits.
        let bar = self.file_actions(ui, cx);
        if self.file.is_some() {
            self.menu_button(bar, ui, cx)
        } else {
            bar
        }
    }

    fn file_actions(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let mut bar = strip(ui, cx)
            .min_h(px(50.))
            .border_b_1()
            .child(self.with_bookmark(self.file_address(cx), cx));
        let Some(state) = self.page.as_ref() else {
            return bar;
        };
        if let Load::Ready(page) = state {
            let protected = state.protected(cx);
            let modes = if self.markdown_text(cx).is_some() {
                // The preview follows unsaved edits.
                vec![
                    ("Code", crate::icon!("code-xml", 16.), false),
                    ("Preview", crate::icon!("book-open", 16.), true),
                ]
            } else if protected {
                vec![]
            } else {
                page.modes()
            };
            if !modes.is_empty() {
                let mut switch = crate::button::switch(2., cx);
                for (label, icon, preview) in modes {
                    let selected = self.show_preview == preview;
                    switch = switch.child(
                        crate::button::mode(label, icon, 24., selected, cx)
                            .aria_toggled(selected.into())
                            .on_click(cx.listener(move |v, _, w, cx| {
                                v.show_preview = preview;
                                v.documents.plays = None;
                                w.focus(&v.editor_focus, cx);
                                cx.notify();
                            })),
                    );
                }
                bar = bar.child(switch);
            }
            if let Page::Editor(edit) = page
                && protected
            {
                // A press ends with the document that it began with.
                let edits = div().id(&self.editor_focus).flex().items_center();
                return bar.child(edit.toolbar(edits.min_w_0().gap_1(), ui, cx));
            }
        }
        if self.file.is_none() {
            return bar;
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

    pub(super) fn current_saving(&self) -> bool {
        matches!(self.page.as_ref(), Some(Load::Ready(Page::Editor(edit))) if edit.document.saving.get())
    }

    pub(crate) fn editor_error(&self) -> Option<&str> {
        match self.page.as_ref() {
            Some(Load::Ready(Page::Editor(edit))) => edit.error.as_deref(),
            _ => None,
        }
    }

    /// The preview has no search of its own. Continue in the source.
    pub(super) fn find_in_code(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.show_preview = false;
        w.focus(&self.editor_focus, cx);
        self.edit_command(Some(context::Command::Prompt(navigate::Mode::Find)), w, cx);
    }

    pub(crate) fn save(&mut self, w: &Window, cx: &mut Context<Self>) {
        self.keep_document(cx);
        if (self.file.as_deref()).is_none_or(|file| lasting_folder(file, cx).is_some()) {
            return self.save_as(w, cx);
        }
        let focus = self.editor_focus.clone();
        self.save_buffer(&focus, cx);
    }

    /// Save the document with this focus, which can be in a tab behind.
    fn save_buffer(&mut self, focus: &FocusHandle, cx: &mut Context<Self>) {
        let Some((root, path)) = self.location_of(focus) else {
            return;
        };
        let moving = Self::moving(&path, cx);
        let idle = picture::peers_idle(&path, cx);
        let Some(edit) = self.edit_for_focus(focus) else {
            return;
        };
        if edit.document.saving.get() || edit.composing(cx) {
            return;
        }
        if let Err(message) = idle {
            edit.error = Some(message);
            cx.notify();
            return;
        }
        edit.end_drag(cx);
        if edit.unapplied(cx) {
            edit.error = Some(apply_first().into());
            cx.notify();
            return;
        }
        if !edit.dirty(cx) {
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
                let rewrite = edit.document.rewrite.get();
                cx.background_spawn(async move {
                    data::convert_text(&root, &path, &original, text, encoding, rewrite).map(saved)
                })
            }
            Buffer::Hex(e) => {
                let bytes = e.read(cx).bytes().to_vec();
                cx.background_spawn(async move { data::save_hex(&root, &path, &original, &bytes) })
            }
            Buffer::Image(e) => {
                let editor = e.read(cx);
                revision = editor.revision();
                let snapshot = editor.snapshot();
                cx.background_spawn(async move {
                    let bytes = snapshot.encode(&original.bytes, None)?;
                    let source = data::save(&root, &path, &original, &bytes)?;
                    Ok::<_, String>((source, None))
                })
            }
        };
        let picture = edit.is_picture();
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
                        document.rewrite.set(false);
                        document.saved_revision.set(revision);
                        // The objects of a saved picture are pixels now.
                        let update = if picture {
                            shared::Update::Reload(super::View::Code)
                        } else {
                            shared::Update::Saved(inspection)
                        };
                        document.emit(update, cx);
                        // A preview of a large file is no view of this document.
                        for views in super::editor_views(cx) {
                            views.update(cx, |v, cx| {
                                if v.file() == Some(&*saved_path)
                                    && v.document_at(&saved_path).is_none()
                                {
                                    v.check_document_change(cx);
                                }
                            });
                        }
                        Views::update_saved_entry(&saved_path, old_inode, inode, details, cx);
                    }
                    Err(error) => document.emit(shared::Update::Failed(error), cx),
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Ask where to save a new document or a copy of an edited picture.
    pub(super) fn save_as(&mut self, w: &Window, cx: &mut Context<Self>) {
        let file = self.file.clone();
        let lasting = file.as_deref().and_then(|file| lasting_folder(file, cx));
        let Some(edit) = self.editor_mut() else {
            return;
        };
        if edit.composing(cx) || !(edit.is_picture() || edit.dirty(cx)) {
            return;
        }
        if edit.unapplied(cx) {
            edit.error = Some(apply_first().into());
            cx.notify();
            return;
        }
        let (mut root, mut value, mut select) = (self.root.clone(), String::new(), 0);
        if let Some(file) = &file
            && let (Some(folder), Some(stem)) = (file.parent(), file.file_stem())
        {
            root = lasting.unwrap_or_else(|| folder.to_owned());
            value = format!("{}-edited", stem.to_string_lossy());
            select = value.len();
            if let Some(extension) = file.extension() {
                value = format!("{value}.{}", extension.to_string_lossy());
            }
        }
        let focus = self.editor_focus.clone();
        let views = cx.weak_entity();
        Dialog::open(
            tr("Save as"),
            super::display_path(&root),
            Prompt::Input {
                action: tr("Save"),
                label: tr("File path"),
                value,
                select,
            },
            w,
            cx,
            move |input, dialog, _, cx| {
                views.update(cx, |v, cx| {
                    v.create_file(&focus, &root, &input.unwrap(), Waiting::Dialog(dialog), cx)
                        .map_err(anyhow::Error::msg)
                })?
            },
        );
    }

    fn create_file(
        &mut self,
        focus: &FocusHandle,
        root: &Path,
        input: &str,
        waiting: Waiting,
        cx: &mut Context<Self>,
    ) -> Result<Outcome, String> {
        if input.is_empty() {
            return Err(tr("Enter a file path.").into());
        }
        let path = super::navigation::resolve(root, Path::new(input))?;
        let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(tr("Enter a file path.").into());
        };
        let (folder, name) = (folder.to_owned(), name.to_owned());
        if let Some((_, path)) = self.location_of(focus) {
            picture::peers_idle(&path, cx)?;
        }
        let Some(edit) = self.edit_for_focus(focus) else {
            return Ok(Outcome::Done);
        };
        edit.end_drag(cx);
        let Edit {
            buffer, document, ..
        } = edit;
        let original = document.original.borrow().clone();
        let mut revision = 0;
        let copy = !matches!(buffer, Buffer::Code(_));
        type Write = Box<dyn FnOnce(&Path, &Path) -> Result<Source, String> + Send>;
        let write: Write = match buffer {
            Buffer::Code(code) => {
                let draft = code.read(cx);
                let text = draft.file().clone();
                revision = draft.revision();
                let encoding = document.encoding.get();
                let rewrite = document.rewrite.get();
                Box::new(move |folder: &Path, path: &Path| {
                    data::convert_text(folder, path, &original, text, encoding, rewrite)
                })
            }
            Buffer::Image(editor) => {
                let snapshot = editor.read(cx).snapshot();
                Box::new(move |folder: &Path, path: &Path| {
                    let bytes = snapshot.encode(&original.bytes, Some(path))?;
                    data::save(folder, path, &Source::blank(), &bytes)
                })
            }
            Buffer::Hex(editor) => {
                let bytes = editor.read(cx).bytes().to_vec();
                Box::new(move |folder: &Path, path: &Path| {
                    data::save(folder, path, &Source::blank(), &bytes)
                })
            }
        };
        if document.saving.replace(true) {
            return Ok(Outcome::Done);
        }
        document.emit(shared::Update::Saving, cx);
        let document = document.clone();
        let job = cx.background_spawn(async move {
            let folder = crate::platform::files::canonicalize(&folder)
                .map_err(|e| msg("Cannot save {}. {}", &[&path.display(), &e]))?;
            let path = folder.join(name);
            let source = write(&folder, &path)?;
            // The copy of a picture or binary file opens as a file of its own.
            let inspection = (!copy).then(|| data::inspection(&source)).flatten();
            Ok::<_, String>((folder, path, source, inspection.map(Arc::new)))
        });
        let focus = focus.clone();
        cx.spawn(async move |this, cx| {
            let result = job.await;
            // This view can be closed by now while another one has the document.
            document.saving.set(false);
            // The encoding menu needs this warning after the dialog closes.
            let warning = data::rewrite_warning(document.encoding.get());
            let warned = result.as_ref().is_err_and(|error| *error == warning);
            let _ = this.update(cx, |v, cx| {
                let result = result.map(|(root, path, source, inspection)| {
                    let (inode, details) = (source.inode(), source.details());
                    let saved = path.clone();
                    // Other views borrow this one while they refresh.
                    cx.defer(move |cx| Self::update_saved_entry(&saved, inode, inode, details, cx));
                    let picture = v.edit_for_focus(&focus).filter(|_| copy);
                    if let Some(document) = picture.map(|edit| edit.document.clone()) {
                        // The copy has the edits now, so its original drops them.
                        document.emit(shared::Update::Reload(super::View::Code), cx);
                        v.preview_document(root, path, None, cx);
                        if matches!(waiting, Waiting::Dialog(_)) {
                            cx.emit(Kind::Editor);
                        }
                    } else {
                        v.name_document(&focus, root, path, (source, inspection), revision, cx);
                    }
                });
                // Close the dialog before anything that waits for this save.
                waiting.finish(result, cx);
                cx.notify();
            });
            // Other views of the document can be edited again.
            cx.update(|cx| {
                let update = if warned {
                    shared::Update::Failed(warning)
                } else {
                    shared::Update::Encoding
                };
                document.emit(update, cx);
            });
        })
        .detach();
        Ok(Outcome::Pending)
    }
}
