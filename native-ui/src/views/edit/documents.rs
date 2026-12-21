//! Keep the current document in Views for the existing editor and preview
//! renderers. Only the inactive tabs park their GPUI buffers here.
use super::{Buffer, Edit, Kind, Load, Page, Views};
use crate::{
    i18n::tr,
    theme::UiColors,
    views::{CloseDocument, display_path, filename, icons, image, tip},
};
use gpui::{App, Context, Div, FocusHandle, MouseButton, ScrollHandle, div, prelude::*, px, rgb};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(in crate::views) struct Documents {
    pub(in crate::views) root: PathBuf,
    others: Vec<Parked>,
    active: usize,
    preview: Option<PathBuf>,
    scroll: ScrollHandle,
    location: Option<(usize, usize)>,
    check: Option<gpui::Task<()>>,
    closed: Vec<(PathBuf, PathBuf)>,
}

struct Parked {
    path: PathBuf,
    root: PathBuf,
    page: Option<Page>,
    focus: FocusHandle,
    viewport: image::Viewport,
    show_preview: bool,
}

impl Parked {
    fn edit(&self) -> Option<&Edit> {
        match &self.page {
            Some(Page::Editor(edit)) => Some(edit),
            _ => None,
        }
    }

    fn protected(&self, cx: &App) -> bool {
        self.edit().is_some_and(|e| e.protected(cx))
    }
}

impl Edit {
    fn dismiss_popups(&mut self) {
        self.menu = None;
        self.language_filter = None;
        self.encoding_open = false;
        self.navigation = Default::default();
    }

    fn rebind(&mut self, cx: &mut Context<Views>) {
        self.dismiss_popups();
        self._updates = match &self.buffer {
            Buffer::Code(e) => cx.observe(e, |v, _, cx| v.document_updated(cx)),
            Buffer::Hex(e) => cx.observe(e, |v, _, cx| v.document_updated(cx)),
        };
    }
}

impl Views {
    pub(super) fn document_updated(&mut self, cx: &mut Context<Self>) {
        // Keep a preview from its first edit, even if the user later undoes it.
        if self.documents.preview == self.file && self.current_protected(cx) {
            self.documents.preview = None;
        }
        cx.notify();
    }

    pub(crate) fn unsaved_documents(&self, cx: &App) -> HashMap<PathBuf, crop::Rope> {
        let mut files = HashMap::new();
        let mut add = |path: &Path, edit: &Edit| {
            if let Buffer::Code(code) = &edit.buffer
                && edit.dirty(cx)
            {
                files.insert(path.to_owned(), code.read(cx).file().clone());
            }
        };
        if let Some(path) = &self.file
            && let Some(Load::Ready(Page::Editor(edit))) = self.pages.get(&Kind::Editor)
        {
            add(path, edit);
        }
        for parked in &self.documents.others {
            if let Some(edit) = parked.edit() {
                add(&parked.path, edit);
            }
        }
        files
    }

    pub(crate) fn dirty_documents<'a>(
        &'a self,
        cx: &'a App,
    ) -> impl Iterator<Item = (&'a Path, &'a FocusHandle)> {
        self.file
            .iter()
            .filter(move |_| self.current_protected(cx))
            .map(move |path| (path.as_path(), &self.editor_focus))
            .chain(
                self.documents
                    .others
                    .iter()
                    .filter(move |p| p.protected(cx))
                    .map(|p| (p.path.as_path(), &p.focus)),
            )
    }

    pub(crate) fn editor_protected(&self, cx: &App) -> bool {
        self.dirty_documents(cx).next().is_some()
    }

    pub(crate) fn editor_saving(&self) -> bool {
        self.current_saving()
            || self
                .documents
                .others
                .iter()
                .any(|p| p.edit().is_some_and(|e| e.saving.is_some()))
    }

    pub(super) fn saving_document(&mut self, focus: &FocusHandle) -> Option<&mut Edit> {
        if self.editor_focus == *focus {
            return self.editor_mut();
        }
        let parked = self
            .documents
            .others
            .iter_mut()
            .find(|p| p.focus == *focus)?;
        match &mut parked.page {
            Some(Page::Editor(edit)) => Some(edit),
            _ => None,
        }
    }

    pub(crate) fn open_location(
        &mut self,
        root: PathBuf,
        path: PathBuf,
        line: Option<usize>,
        column: usize,
        cx: &mut Context<Self>,
    ) {
        self.preview_document(root, path, line.map(|n| (n, column)), cx);
        cx.emit(Kind::Editor);
    }

    pub(in crate::views) fn jump_to_location(&mut self, cx: &mut Context<Self>) {
        if let Some((line, col)) = self.documents.location.take()
            && let Some(Edit {
                buffer: Buffer::Code(code),
                ..
            }) = self.editor_mut()
        {
            code.update(cx, |draft, cx| draft.jump_to_location(line, col, cx));
            self.show_preview = false;
        }
    }

    pub(in crate::views) fn keep_document(&mut self, cx: &mut Context<Self>) {
        if self.documents.preview == self.file {
            self.documents.preview = None;
            cx.notify();
        }
    }

    /// Check only a file being shown again or reported by the Files watcher.
    /// No synchronous file access on the UI thread, even for mounted paths.
    pub(in crate::views) fn check_document_change(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.file.clone() else {
            return;
        };
        let root = self.documents.root.clone();
        let Some(edit) = self.editor_mut() else {
            return;
        };
        if edit.saving.is_some() {
            return;
        }
        let source = edit.original.clone();
        let job = cx.background_spawn(async move {
            let changed = source.changed_on_disk(&root, &path);
            (source, changed)
        });
        self.documents.check = Some(cx.spawn(async move |this, cx| {
            let (source, changed) = job.await;
            if changed {
                let _ = this.update(cx, |v, cx| {
                    let Some(edit) = v.editor_mut() else { return };
                    if !std::sync::Arc::ptr_eq(&edit.original, &source) || edit.saving.is_some() {
                        return;
                    }
                    if edit.dirty(cx) {
                        edit.error = Some(
                            tr("File changed on disk. Copy your edits before reloading.").into(),
                        );
                        cx.notify();
                    } else {
                        v.refresh(Kind::Editor, cx);
                    }
                });
            }
        }));
    }

    fn park(&mut self, cx: &mut Context<Self>) {
        self.documents.check = None;
        if self.current_protected(cx) {
            self.keep_document(cx);
        }
        let Some(path) = self.file.take() else { return };
        // A pending load belongs to the active editor. It restarts on demand.
        let page = match self.pages.remove(&Kind::Editor) {
            Some(Load::Ready(mut page)) => {
                if let Page::Editor(edit) = &mut page {
                    edit.dismiss_popups();
                }
                Some(page)
            }
            _ => None,
        };
        self.documents.others.insert(
            self.documents.active,
            Parked {
                path,
                root: std::mem::take(&mut self.documents.root),
                page,
                focus: std::mem::replace(&mut self.editor_focus, cx.focus_handle()),
                viewport: std::mem::take(&mut self.viewport),
                show_preview: std::mem::take(&mut self.show_preview),
            },
        );
    }

    fn activate_parked(&mut self, index: usize) {
        let tab = self.documents.others.remove(index);
        self.documents.active = index;
        self.file = Some(tab.path);
        self.documents.root = tab.root;
        self.editor_focus = tab.focus;
        self.show_preview = tab.show_preview;
        self.viewport = tab.viewport;
        if let Some(page) = tab.page {
            self.pages.insert(Kind::Editor, Load::Ready(page));
        }
    }

    fn switched(&mut self, cx: &mut Context<Self>) {
        self.restore_file_address(cx);
        self.documents.scroll.scroll_to_item(self.documents.active);
        if self.file_scope {
            self.file_scope = self
                .file
                .as_ref()
                .is_some_and(|p| p.starts_with(&self.root));
            self.reset_git();
        }
        self.load_visible(cx);
    }

    fn select_document(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.file.as_deref() != Some(path)
            && let Some(i) = self.documents.others.iter().position(|p| p.path == path)
        {
            self.select_parked(i, cx);
        }
    }

    // A folder may be renamed while the user is answering the first of
    // several save prompts. The focus handle stays with its document.
    pub(crate) fn select_buffer(&mut self, focus: &FocusHandle, cx: &mut Context<Self>) {
        if let Some(i) = self.documents.others.iter().position(|p| p.focus == *focus) {
            self.select_parked(i, cx);
        }
    }

    fn select_parked(&mut self, i: usize, cx: &mut Context<Self>) {
        self.cancel_navigation();
        self.documents.location = None;
        let index = i + usize::from(i >= self.documents.active);
        self.park(cx);
        self.activate_parked(index);
        self.switched(cx);
        self.check_document_change(cx);
    }

    pub(in crate::views) fn preview_document(
        &mut self,
        root: PathBuf,
        path: PathBuf,
        location: Option<(usize, usize)>,
        cx: &mut Context<Self>,
    ) {
        self.cancel_navigation();
        self.documents.closed.retain(|(_, closed)| *closed != path);
        self.selection = Some(path.clone());
        self.multi.clear();
        self.select_document(&path, cx);
        if self.file.as_ref() != Some(&path) {
            self.park(cx);
            let docs = &mut self.documents;
            docs.active = if let Some(i) = docs
                .others
                .iter()
                .position(|p| Some(&p.path) == docs.preview.as_ref())
            {
                docs.others.remove(i);
                i
            } else {
                docs.others.len()
            };
            docs.root = root;
            docs.preview = Some(path.clone());
            self.file = Some(path);
            self.switched(cx);
        } else {
            self.restore_file_address(cx);
        }
        self.documents.location = location;
        if matches!(self.pages.get(&Kind::Editor), Some(Load::Ready(_))) {
            self.jump_to_location(cx);
        }
    }

    pub(in crate::views) fn document_shortcut(
        &mut self,
        reopen: bool,
        w: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        if reopen {
            if let Some((root, path)) = self.documents.closed.pop() {
                self.keep_document(cx);
                self.preview_document(root, path, None, cx);
                self.keep_document(cx);
                w.focus(&self.editor_focus, cx);
            }
        } else if let Some(path) = self.file.clone() {
            self.request_document_close(&path, w, cx);
        }
    }

    fn remember_closed(&mut self, root: PathBuf, path: PathBuf) {
        let closed = &mut self.documents.closed;
        closed.retain(|(_, file)| *file != path);
        if closed.len() == 32 {
            closed.remove(0);
        }
        closed.push((root, path));
    }

    fn request_document_close(
        &mut self,
        path: &Path,
        w: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        if self.editor_composing(cx) {
            return;
        }
        if let Some(i) = self
            .documents
            .others
            .iter()
            .position(|p| p.path == path && !p.protected(cx))
        {
            let removed = self.documents.others.remove(i);
            self.remember_closed(removed.root, removed.path);
            self.documents.active -= usize::from(i < self.documents.active);
            if self.documents.preview.as_deref() == Some(path) {
                self.documents.preview = None;
            }
            cx.notify();
        } else {
            self.select_document(path, cx);
            if self.current_protected(cx) {
                cx.emit(CloseDocument);
                return;
            }
            self.close_document(cx);
        }
        w.focus(&self.editor_focus(Kind::Editor).unwrap(), cx);
    }

    pub(crate) fn close_document(&mut self, cx: &mut Context<Self>) {
        if self.documents.preview == self.file {
            self.documents.preview = None;
        }
        self.pages.remove(&Kind::Editor);
        if let Some(path) = self.file.take() {
            self.remember_closed(self.documents.root.clone(), path);
        }
        self.documents.location = None;
        if !self.documents.others.is_empty() {
            self.activate_parked(self.documents.active.min(self.documents.others.len() - 1));
        }
        self.switched(cx);
        self.check_document_change(cx);
    }

    pub(crate) fn take_editor(&mut self, source: &mut Views, cx: &mut Context<Self>) {
        self.documents = std::mem::take(&mut source.documents);
        self.documents.check = None;
        for parked in &mut self.documents.others {
            if let Some(Page::Editor(edit)) = &mut parked.page {
                edit.rebind(cx);
            }
        }
        self.file = source.file.take();
        self.restore_file_address(cx);
        self.show_preview = source.show_preview;
        self.viewport = std::mem::take(&mut source.viewport);
        std::mem::swap(&mut self.editor_focus, &mut source.editor_focus);
        if let Some(Load::Ready(mut page)) = source.pages.remove(&Kind::Editor) {
            if let Page::Editor(edit) = &mut page {
                edit.rebind(cx);
            }
            self.pages.insert(Kind::Editor, Load::Ready(page));
        }
    }

    pub(crate) fn discard_editor(&mut self, cx: &mut Context<Self>) {
        self.pages.remove(&Kind::Editor);
        self.documents.others.clear();
        self.documents.active = 0;
        self.documents.preview.clone_from(&self.file);
        self.documents.location = None;
        cx.notify();
    }

    pub(in crate::views) fn move_documents(
        &mut self,
        from: &Path,
        to: Option<&Path>,
        cx: &mut Context<Self>,
    ) {
        let relocate = |path: &mut PathBuf| {
            if let Some(to) = to
                && let Ok(suffix) = path.strip_prefix(from)
            {
                *path = if suffix.as_os_str().is_empty() {
                    to.to_owned()
                } else {
                    to.join(suffix)
                };
            }
        };
        self.documents.closed.retain_mut(|(root, path)| {
            if to.is_none() && path.starts_with(from) {
                return false;
            }
            relocate(root);
            relocate(path);
            true
        });
        let active = self.file.as_ref().is_some_and(|p| p.starts_with(from));
        if !active
            && !self
                .documents
                .others
                .iter()
                .any(|d| d.path.starts_with(from))
        {
            return;
        }
        let old_index = self.documents.active;
        if active {
            self.park(cx);
        }
        if let Some(preview) = &mut self.documents.preview {
            if to.is_none() && preview.starts_with(from) {
                self.documents.preview = None;
            } else {
                relocate(preview);
            }
        }
        let mut i = 0;
        self.documents.others.retain_mut(|tab| {
            let before = i < old_index;
            i += 1;
            if !tab.path.starts_with(from) {
                return true;
            }
            if to.is_none() {
                if tab.protected(cx) {
                    if let Some(Page::Editor(edit)) = &mut tab.page {
                        edit.error = Some(super::data::gone().into());
                    }
                    return true;
                }
                self.documents.active -= usize::from(before);
                return false;
            }
            relocate(&mut tab.path);
            relocate(&mut tab.root);
            if let Some(Edit {
                buffer: Buffer::Code(draft),
                ..
            }) = tab.edit()
            {
                let name = filename(&tab.path);
                draft.update(cx, |draft, cx| draft.rename_code(name, cx));
            }
            if !tab.path.starts_with(&tab.root) {
                tab.root = tab.path.parent().unwrap().to_owned();
            }
            true
        });
        if active {
            if !self.documents.others.is_empty() {
                self.activate_parked(self.documents.active.min(self.documents.others.len() - 1));
            } else {
                self.documents.active = 0;
            }
            self.switched(cx);
        } else {
            cx.notify();
        }
    }

    pub(in crate::views) fn document_tabs(
        &self,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Option<gpui::Stateful<Div>> {
        let docs = &self.documents;
        if docs.others.is_empty() {
            return None;
        }
        let file = self.file.as_ref()?;
        let (before, after) = docs.others.split_at(docs.active);
        let parked = |p: &Parked| (p.path.clone(), p.protected(cx));
        let tabs = before
            .iter()
            .map(parked)
            .chain(std::iter::once((file.clone(), self.current_protected(cx))))
            .chain(after.iter().map(parked));
        let light = crate::theme::Color(ui.panel).is_light();
        Some(
            div()
                .id("document-tabs")
                .flex()
                .flex_none()
                .w_full()
                .overflow_x_scroll()
                .track_scroll(&docs.scroll)
                .border_b_1()
                .border_color(rgb(ui.border))
                .bg(rgb(ui.panel))
                .children(tabs.enumerate().map(|(i, (path, dirty))| {
                    let active = i == docs.active;
                    let label = filename(&path);
                    let close = path.clone();
                    let middle = path.clone();
                    let preview = !dirty && docs.preview.as_ref() == Some(&path);
                    div()
                        .id(("document", i))
                        .role(gpui::Role::Tab)
                        .aria_selected(active)
                        .aria_label(label.clone())
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_1()
                        .px_2()
                        .h(crate::theme::pane_text(cx) + px(16.))
                        .max_w(px(184.))
                        .cursor_pointer()
                        .border_r_1()
                        .border_color(rgb(ui.border))
                        .text_color(rgb(if active { ui.link } else { ui.muted }))
                        .hover(move |tab| tab.bg(rgb(ui.hover)))
                        .when(active, |tab| tab.bg(rgb(ui.selected)))
                        .tooltip(tip(display_path(&path)))
                        .child(icons::entry(&path, false, false, light))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .when(preview, |s| s.italic())
                                .child(label),
                        )
                        .when(dirty, |tab| {
                            tab.child(crate::icon!("circle-fill", 7.).text_color(rgb(ui.accent)))
                        })
                        .child(
                            div()
                                .id(("close-document", i))
                                .size(px(18.))
                                .rounded_sm()
                                .role(gpui::Role::Button)
                                .aria_label(tr("Close"))
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_center()
                                .hover(move |s| s.bg(rgb(ui.hover)).text_color(rgb(ui.text)))
                                .child(crate::icon!("x", 13.))
                                .on_click(cx.listener(move |v, _, w, cx| {
                                    cx.stop_propagation();
                                    v.request_document_close(&close, w, cx);
                                })),
                        )
                        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                        .on_mouse_down(
                            MouseButton::Middle,
                            cx.listener(move |v, _, w, cx| {
                                cx.stop_propagation();
                                v.request_document_close(&middle, w, cx);
                            }),
                        )
                        .on_click(cx.listener(move |v, e: &gpui::ClickEvent, w, cx| {
                            if !v.editor_composing(cx) {
                                v.select_document(&path, cx);
                                if e.click_count() == 2 {
                                    v.keep_document(cx);
                                }
                                w.focus(&v.editor_focus, cx);
                            }
                        }))
                })),
        )
    }
}
