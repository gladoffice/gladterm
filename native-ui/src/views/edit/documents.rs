//! Keep the current document in Views for the existing editor and preview
//! renderers. Only the inactive tabs park their GPUI buffers here.
mod control;
use super::{
    Buffer, Edit, Kind, Load, Page, Views,
    data::{self, Reread},
    segment::peer_editing,
    shared::Update,
};
use crate::{
    i18n::tr,
    platform::{files::watch::Changes, process},
    theme::UiColors,
    views::{
        CloseDocument, View, display_path, document_name, filename,
        follow::{Follower, LONG_PAUSE, PAUSE, Step, project},
        icons, image, media, tip,
        transfer::relocated,
    },
};
pub(crate) use control::{Matches, Query, Spot};
use gpui::{App, Context, Div, FocusHandle, MouseButton, ScrollHandle, div, prelude::*, px, rgb};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

/// The folders from the project down to the file. Switching branches can take away
/// several of them.
fn folders(top: &Path, file: &Path) -> HashSet<PathBuf> {
    let Some(folder) = file.parent() else {
        return HashSet::new();
    };
    let inside = !top.as_os_str().is_empty() && folder.starts_with(top);
    let top = if inside { top } else { folder };
    let mut folders = project(top);
    let between = folder.ancestors().take_while(|dir| *dir != top);
    folders.extend(between.map(Path::to_owned));
    folders
}

#[test]
fn a_file_is_followed_from_the_top_of_its_project() {
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path();
    let [a, b] = ["a", "a/b"].map(|name| top.join(name));
    let file = b.join("text");
    // The folders need not exist.
    let all = HashSet::from([top.to_owned(), a, b.clone()]);
    assert_eq!(folders(top, &file), all);
    std::fs::create_dir_all(&b).unwrap();
    for other in ["", "/elsewhere"] {
        assert_eq!(folders(Path::new(other), &file), HashSet::from([b.clone()]));
    }
}

/// The answer to changes that need no check, or not yet. A page that still loads can
/// be the version before the change, and only after that a check can tell.
fn without_check(changes: &Changes, file: &Path, loading: bool) -> Option<Step> {
    let folder = file.parent();
    let folder = folder.is_some_and(|dir| changes.directories.contains(dir));
    if !folder && !changes.metadata.contains(file) {
        return Some(Step::Done);
    }
    loading.then_some(Step::Later)
}

#[test]
fn a_save_during_a_load_is_checked_after_it() {
    let file = Path::new("/project/report.docx");
    let (mut saved, mut replaced) = (Changes::default(), Changes::default());
    saved.metadata.insert(file.to_owned());
    replaced.directories.insert("/project".into());
    for changes in [saved, replaced] {
        assert!(matches!(
            without_check(&changes, file, true),
            Some(Step::Later)
        ));
        assert!(without_check(&changes, file, false).is_none());
        // Nothing waits for another file.
        let other = Path::new("/elsewhere/a.txt");
        assert!(matches!(
            without_check(&changes, other, true),
            Some(Step::Done)
        ));
    }
}

#[derive(Default)]
pub(in crate::views) struct Documents {
    pub(in crate::views) root: PathBuf,
    others: Vec<Parked>,
    active: usize,
    preview: Option<PathBuf>,
    scroll: ScrollHandle,
    location: Option<(usize, data::Column)>,
    pub(in crate::views) check: Option<gpui::Task<()>>,
    follower: Option<Follower>,
    // The file changed again while `check` was running or the document was saved.
    pub(super) recheck: bool,
    /// The user pressed play in Chat, and the video still loads. Going elsewhere
    /// before it is there ends this, so nothing sounds later.
    pub(in crate::views) plays: bool,
    closed: Vec<(PathBuf, PathBuf)>,
}

struct Parked {
    /// None for a new document.
    path: Option<PathBuf>,
    root: PathBuf,
    page: Option<Page>,
    focus: FocusHandle,
    viewport: image::Viewport,
    show_preview: bool,
    /// Where the cursor goes when this document loads.
    location: Option<(usize, data::Column)>,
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
    pub(super) fn dismiss_popups(&mut self) {
        self.paging = None;
        self.menu = None;
        self.language_filter = None;
        self.encodings = None;
        self.navigation = Default::default();
    }
}

/// Tabs behind the current one whose file gave its place to another open file.
/// Those with edits stay.
fn replaced<'a>(
    current: Option<&'a Path>,
    tabs: impl Iterator<Item = (Option<&'a Path>, bool)> + Clone,
) -> Vec<usize> {
    let edited = tabs.clone().filter(|(_, edited)| *edited);
    let mut paths: HashSet<_> = edited.filter_map(|(path, _)| path).chain(current).collect();
    tabs.enumerate()
        .filter(|(_, (path, edited))| !edited && path.is_some_and(|path| !paths.insert(path)))
        .map(|(i, _)| i)
        .collect()
}

#[test]
fn a_file_that_replaces_another_closes_its_tab_only_without_edits() {
    let [a, b, c] = ["/a", "/b", "/c"].map(|path| Some(Path::new(path)));
    let find = |current, tabs: &[_]| replaced(current, tabs.iter().copied());
    assert_eq!(find(b, &[(b, false), (c, false)]), [0]);
    assert!(find(b, &[(b, true), (c, false)]).is_empty());
    assert_eq!(find(a, &[(b, false), (c, false), (b, false)]), [2]);
    assert_eq!(find(a, &[(b, false), (b, true)]), [0]);
    assert!(find(None, &[(None, true), (a, false)]).is_empty());
}

impl Views {
    pub(crate) fn unsaved_documents(&self, cx: &App) -> HashMap<PathBuf, crop::Rope> {
        let mut files = HashMap::new();
        let mut add = |path: &Path, edit: &Edit| {
            if let Buffer::Code(code) = &edit.buffer
                && edit.dirty(cx)
                && edit.document.original.borrow().page.is_none()
            {
                files.insert(path.to_owned(), code.read(cx).file().clone());
            }
        };
        for (path, edit, _) in self.dirty_edits(cx) {
            if let Some(path) = path {
                add(path, edit);
            }
        }
        files
    }

    pub(super) fn current_edit(&self) -> Option<&Edit> {
        match self.page.as_ref() {
            Some(Load::Ready(Page::Editor(edit))) => Some(edit),
            _ => None,
        }
    }

    pub(super) fn dirty_edits<'a>(
        &'a self,
        cx: &'a App,
    ) -> impl Iterator<Item = (Option<&'a Path>, &'a Edit, &'a FocusHandle)> {
        let parked = self.documents.others.iter();
        self.current_edit()
            .map(|edit| (self.file.as_deref(), edit, &self.editor_focus))
            .into_iter()
            .chain(parked.filter_map(|p| Some((p.path.as_deref(), p.edit()?, &p.focus))))
            .filter(move |(_, edit, _)| edit.protected(cx))
    }

    /// Files with unsaved edits. A new document has no file.
    pub(crate) fn dirty_documents<'a>(
        &'a self,
        cx: &'a App,
    ) -> impl Iterator<Item = (&'a Path, &'a FocusHandle)> {
        self.dirty_edits(cx)
            .filter_map(|(path, _, focus)| Some((path?, focus)))
    }

    pub(crate) fn editor_protected(&self, cx: &App) -> bool {
        self.dirty_edits(cx).next().is_some()
    }

    pub(crate) fn editor_saving(&self) -> bool {
        self.current_saving()
            || self
                .documents
                .others
                .iter()
                .any(|p| p.edit().is_some_and(|e| e.document.saving.get()))
    }

    pub(super) fn edit_for_focus(&mut self, focus: &FocusHandle) -> Option<&mut Edit> {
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
        self.preview_document(
            root,
            path,
            line.map(|n| (n, data::Column::Bytes(column))),
            cx,
        );
        cx.emit(Kind::Editor);
    }

    /// Show a file in this Editor alone. Files panes keep their selection.
    pub(crate) fn open_picture(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if let Some(folder) = path.parent().map(ToOwned::to_owned) {
            self.open_location(folder, path, None, 0, cx);
        }
    }

    /// The same for a video on whose play symbol the user pressed.
    pub(crate) fn play_video(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.open_picture(path, cx);
        self.documents.plays = true;
        // A new version must not end what just started.
        self.check_document_change(cx);
        self.play_awaited(cx);
    }

    pub(in crate::views) fn jump_to_location(&mut self, cx: &mut Context<Self>) {
        if let Some((line, col)) = self.documents.location.take()
            && let Some(Edit {
                buffer: Buffer::Code(code),
                document,
                ..
            }) = self.editor_mut()
        {
            if document.original.borrow().page.is_some() {
                self.request_segment(super::segment::Target::Location(line, col), cx);
                return;
            }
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

    /// Check a file that is shown again or that somebody may have written.
    /// No synchronous file access on the UI thread, even for mounted paths.
    pub(crate) fn check_document_change(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.file.clone() else {
            return;
        };
        // Restarting would never finish a large file that keeps changing. After a
        // save, `sync_document` comes back to this.
        if self.documents.check.is_some() || self.current_saving() {
            self.documents.recheck = true;
            return;
        }
        self.documents.recheck = false;
        let root = self.documents.root.clone();
        let edit = match self.page.as_ref() {
            Some(Load::Ready(Page::Editor(edit))) => edit,
            Some(Load::Ready(Page::Preview(page))) => {
                if let Some(metadata) = page.doc.metadata.clone() {
                    self.reload_after(move || data::changed_on_disk(&metadata, &root, &path), cx);
                }
                return;
            }
            // A missing file can return, for example after switching branches.
            Some(Load::Message(_)) => {
                self.reload_after(
                    move || data::load_view(&root, Some(&path), View::Code).is_ok(),
                    cx,
                );
                return;
            }
            _ => return,
        };
        let edited = edit.dirty(cx);
        let source = edit.document.original.borrow().clone();
        let cancel = process::CancelOnDrop::default();
        let flag = cancel.flag();
        let target = path.clone();
        if let Some(preview) = &self.markdown {
            preview.update(cx, |preview, cx| preview.check_pictures(cx));
        }
        let job = cx.background_spawn(async move {
            let result =
                process::cancelable(flag, || data::reread(&source, &root, &target, edited));
            (source, result)
        });
        self.documents.check = Some(cx.spawn(async move |this, cx| {
            let _cancel = cancel;
            let (source, result) = job.await;
            let _ = this.update(cx, |v, cx| {
                if v.current_saving() {
                    v.documents.recheck = true;
                    return;
                }
                let Some(edit) = v.editor_mut() else { return };
                if !Arc::ptr_eq(&edit.document.original.borrow(), &source) {
                    return;
                }
                match result {
                    Reread::Same => {}
                    Reread::Touched(source) => {
                        edit.document.original.replace(source);
                    }
                    _ if edit.dirty(cx) || peer_editing(&path, cx) => {
                        edit.error = Some(
                            tr("File changed on disk. Copy your edits before reloading.").into(),
                        );
                        cx.notify();
                    }
                    Reread::Text(source, inspection) => {
                        edit.document.encoding.set(source.encoding);
                        edit.document.rewrite.set(false);
                        edit.document.original.replace(source);
                        edit.document.saved_revision.set(0);
                        edit.document
                            .emit(Update::Reread(filename(&path), inspection), cx);
                    }
                    Reread::Other => v.reload_document(View::Code, cx),
                }
            });
            let _ = this.update(cx, Self::finish_check);
        }));
    }

    /// The Editor watches its file itself. Files may be closed or show other folders.
    pub(in crate::views) fn follow_document(&mut self, cx: &mut Context<Self>) {
        let file = self.file.clone().filter(|_| self.visible);
        let place = file.map(|file| (self.documents.root.clone(), file));
        let follower = &mut self.documents.follower;
        Follower::set(follower, place, folders, Self::check_file, cx);
    }

    fn check_file(&mut self, changes: &Changes, cx: &mut Context<Self>) -> Step {
        let Some(file) = &self.file else {
            return Step::Done;
        };
        let loading = matches!(self.page, Some(Load::Pending { .. }));
        if let Some(step) = without_check(changes, file, loading) {
            return step;
        }
        self.check_document_change(cx);
        // The pause depends on the time that this takes, also with a new load.
        let busy = |v: &mut Self, _: &mut Context<Self>| {
            v.documents.check.is_some() || matches!(v.page, Some(Load::Pending { .. }))
        };
        let done = cx.spawn(async move |this, cx| {
            while this.update(cx, busy).unwrap_or(false) {
                async_io::Timer::after(PAUSE).await;
            }
        });
        Step::Check(done, LONG_PAUSE)
    }

    pub(super) fn finish_check(&mut self, cx: &mut Context<Self>) {
        self.documents.check = None;
        if self.documents.recheck {
            self.check_document_change(cx);
        }
        self.play_awaited(cx);
    }

    /// Load the active file again if `changed` finds a reason in the background.
    fn reload_after(
        &mut self,
        changed: impl FnOnce() -> bool + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let cancel = process::CancelOnDrop::default();
        let flag = cancel.flag();
        let job = cx.background_spawn(async move { process::cancelable(flag, changed) });
        // Parking or closing the document drops this task.
        self.documents.check = Some(cx.spawn(async move |this, cx| {
            let _cancel = cancel;
            if job.await {
                let _ = this.update(cx, |v, cx| {
                    if !matches!(
                        v.page.as_ref(),
                        None | Some(Load::Pending { .. } | Load::Ready(Page::Editor(_)))
                    ) {
                        v.reload_document(View::Code, cx);
                        cx.notify();
                    }
                });
            }
            let _ = this.update(cx, Self::finish_check);
        }));
    }

    pub(super) fn document_at(&self, path: &Path) -> Option<&Edit> {
        if self.file.as_deref() == Some(path) {
            self.current_edit()
        } else {
            self.documents
                .others
                .iter()
                .find(|p| p.path.as_deref() == Some(path))?
                .edit()
        }
    }

    /// The folder and path of the document with this focus.
    pub(super) fn location_of(&self, focus: &FocusHandle) -> Option<(PathBuf, PathBuf)> {
        if self.editor_focus == *focus {
            return Some((self.documents.root.clone(), self.file.clone()?));
        }
        let parked = self.documents.others.iter().find(|p| p.focus == *focus)?;
        Some((parked.root.clone(), parked.path.clone()?))
    }

    pub(in crate::views) fn viewport_of(
        &mut self,
        focus: &FocusHandle,
    ) -> Option<&mut image::Viewport> {
        if self.editor_focus == *focus {
            return Some(&mut self.viewport);
        }
        let mut others = self.documents.others.iter_mut();
        others.find(|p| p.focus == *focus).map(|p| &mut p.viewport)
    }

    pub(super) fn invalidate_parked(&mut self, focus: &FocusHandle) {
        if let Some(tab) = self.documents.others.iter_mut().find(|p| p.focus == *focus) {
            tab.page = None;
        }
    }

    fn park(&mut self, cx: &mut Context<Self>) {
        self.documents.check = None;
        self.viewport.player.pause();
        self.close_markdown(cx);
        if self.current_protected(cx) {
            self.keep_document(cx);
        }
        // An empty new document gives its place to the file being opened.
        if self.file.is_none() && self.documents.others.is_empty() && !self.current_protected(cx) {
            self.page = None;
            return;
        }
        // A pending load belongs to the active editor. It restarts on demand.
        let page = match self.page.take() {
            Some(Load::Ready(mut page)) => {
                if let Page::Editor(edit) = &mut page {
                    edit.dismiss_popups();
                    edit.mark_found(cx);
                }
                Some(page)
            }
            _ => None,
        };
        self.documents.others.insert(
            self.documents.active,
            Parked {
                path: self.file.take(),
                root: std::mem::take(&mut self.documents.root),
                page,
                focus: std::mem::replace(&mut self.editor_focus, cx.focus_handle()),
                viewport: std::mem::take(&mut self.viewport),
                show_preview: std::mem::take(&mut self.show_preview),
                location: None,
            },
        );
    }

    fn activate_parked(&mut self, index: usize) {
        let tab = self.documents.others.remove(index);
        self.documents.active = index;
        self.file = tab.path;
        self.documents.root = tab.root;
        self.editor_focus = tab.focus;
        self.show_preview = tab.show_preview;
        self.viewport = tab.viewport;
        self.documents.location = tab.location;
        if let Some(page) = tab.page {
            self.page = Some(Load::Ready(page));
        }
    }

    fn switched(&mut self, cx: &mut Context<Self>) {
        self.documents.plays = false;
        if self.show_preview && !self.markdown_file() && self.current_protected(cx) {
            self.show_preview = false;
        }
        self.restore_file_address(cx);
        self.documents.scroll.scroll_to_item(self.documents.active);
        self.follow_live(cx);
        self.load_visible(cx);
    }

    /// No path means the new document. An Editor has at most one.
    fn select_document(&mut self, path: Option<&Path>, cx: &mut Context<Self>) {
        if self.file.as_deref() != path
            && let Some(i) = self
                .documents
                .others
                .iter()
                .position(|p| p.path.as_deref() == path)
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
        // A command can leave a place for a page that is already loaded.
        if matches!(self.page, Some(Load::Ready(_))) {
            self.jump_to_location(cx);
        }
        self.check_document_change(cx);
        self.refresh_git_changes(cx);
    }

    pub(in crate::views) fn preview_document(
        &mut self,
        root: PathBuf,
        path: PathBuf,
        location: Option<(usize, data::Column)>,
        cx: &mut Context<Self>,
    ) {
        crate::views::recent_files::remember(&path);
        self.place_document(root, path, location, cx);
    }

    /// The same for a file that nobody opens now, as after a restart.
    pub(in crate::views) fn place_document(
        &mut self,
        root: PathBuf,
        path: PathBuf,
        location: Option<(usize, data::Column)>,
        cx: &mut Context<Self>,
    ) {
        self.cancel_navigation();
        self.documents.closed.retain(|(_, closed)| *closed != path);
        self.selection = Some(path.clone());
        self.multi.clear();
        self.select_document(Some(&path), cx);
        if self.file.as_ref() != Some(&path) {
            self.park(cx);
            let docs = &mut self.documents;
            docs.active = if let Some(i) = docs
                .others
                .iter()
                .position(|p| p.path.is_some() && p.path == docs.preview && !p.protected(cx))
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
        if matches!(self.page.as_ref(), Some(Load::Ready(_))) {
            self.jump_to_location(cx);
        }
    }

    /// The files of this Editor from left to right.
    pub(crate) fn document_files(&self) -> Vec<PathBuf> {
        let docs = &self.documents;
        let (left, right) = docs.others.split_at(docs.active.min(docs.others.len()));
        let path = |p: &Parked| p.path.clone();
        let left = left.iter().filter_map(path);
        left.chain(self.file.clone())
            .chain(right.iter().filter_map(path))
            .collect()
    }

    /// Put these files around the current one. They load when somebody selects them.
    pub(crate) fn restore_documents(&mut self, files: Vec<PathBuf>, cx: &mut Context<Self>) {
        let current = files
            .iter()
            .position(|path| Some(path) == self.file.as_ref());
        let Some(current) = current.filter(|_| files.len() > 1) else {
            return;
        };
        self.keep_document(cx);
        self.documents.active = current;
        self.documents.others = files
            .into_iter()
            .filter(|path| Some(path) != self.file.as_ref())
            .map(|path| Parked {
                root: path.parent().unwrap_or(&path).to_owned(),
                path: Some(path),
                page: None,
                focus: cx.focus_handle(),
                viewport: Default::default(),
                show_preview: false,
                location: None,
            })
            .collect();
    }

    /// Open the last closed document again.
    fn reopen_document(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((root, path)) = self.documents.closed.pop() else {
            return false;
        };
        self.keep_document(cx);
        self.preview_document(root, path, None, cx);
        self.keep_document(cx);
        true
    }

    pub(in crate::views) fn document_shortcut(
        &mut self,
        reopen: bool,
        w: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        if reopen {
            if self.reopen_document(cx) {
                w.focus(&self.editor_focus, cx);
            }
        } else {
            self.request_document_close(&self.editor_focus.clone(), w, cx);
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
        focus: &FocusHandle,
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
            .position(|p| p.focus == *focus && !p.protected(cx))
        {
            self.close_parked(i, cx);
        } else {
            self.select_buffer(focus, cx);
            if self.current_protected(cx) && self.last_document_view(cx) {
                cx.emit(CloseDocument);
                return;
            }
            self.close_document(cx);
        }
        w.focus(&self.editor_focus().unwrap(), cx);
    }

    fn close_parked(&mut self, i: usize, cx: &mut Context<Self>) {
        let removed = self.documents.others.remove(i);
        if self.documents.preview == removed.path {
            self.documents.preview = None;
        }
        if let Some(path) = removed.path {
            self.remember_closed(removed.root, path);
        }
        self.documents.active -= usize::from(i < self.documents.active);
        cx.notify();
    }

    pub(crate) fn close_document(&mut self, cx: &mut Context<Self>) {
        if self.documents.preview == self.file {
            self.documents.preview = None;
        }
        self.close_player(cx);
        // The next tab needs a preview with its own folder and focus.
        self.close_markdown(cx);
        self.page = None;
        self.show_preview = false;
        self.documents.check = None;
        if let Some(path) = self.file.take() {
            self.remember_closed(self.documents.root.clone(), path);
        }
        self.documents.location = None;
        if self.documents.others.is_empty() {
            // The blank document replacing the last tab has its own identity.
            self.editor_focus = cx.focus_handle();
        } else {
            self.activate_parked(self.documents.active.min(self.documents.others.len() - 1));
        }
        self.switched(cx);
        self.check_document_change(cx);
        self.refresh_git_changes(cx);
    }

    /// A new document was saved for the first time.
    pub(super) fn name_document(
        &mut self,
        focus: &FocusHandle,
        root: PathBuf,
        path: PathBuf,
        (source, inspection): (data::Source, Option<Arc<super::Inspection>>),
        revision: u64,
        cx: &mut Context<Self>,
    ) {
        let Some(edit) = self.edit_for_focus(focus) else {
            return;
        };
        let document = edit.document.clone();
        if let Buffer::Code(draft) = &edit.buffer {
            draft.update(cx, |draft, cx| draft.rename_code(filename(&path), cx));
        }
        if self.editor_focus == *focus {
            self.documents.root = root;
            self.file = Some(path.clone());
            crate::views::recent_files::remember(&path);
            self.restore_file_address(cx);
            self.follow_document(cx);
        } else if let Some(tab) = self.documents.others.iter_mut().find(|p| p.focus == *focus) {
            tab.root = root;
            tab.path = Some(path);
        }
        document.original.replace(Arc::new(source));
        document.rewrite.set(false);
        document.saved_revision.set(revision);
        document.saving.set(false);
        document.emit(Update::Saved(inspection), cx);
    }

    pub(in crate::views) fn move_documents(
        &mut self,
        from: &Path,
        to: Option<&Path>,
        cx: &mut Context<Self>,
    ) {
        let relocate = |path: &mut PathBuf| {
            if let Some(new) = relocated(path, (from, to)) {
                *path = new;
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
        // The video of a Live Photo has its name, so look for it again.
        let paired = |photo: Option<&Path>| {
            let pairs = |moved: &Path| photo.is_some_and(|photo| media::pairs(photo, moved));
            pairs(from) || to.is_some_and(pairs)
        };
        if paired(self.file.as_deref()) {
            self.viewport.forget_live(cx);
        }
        for tab in &mut self.documents.others {
            if paired(tab.path.as_deref()) {
                tab.viewport.forget_live(cx);
            }
        }
        let active = self.file.as_ref().is_some_and(|p| p.starts_with(from));
        if !active
            && !self
                .documents
                .others
                .iter()
                .any(|d| d.path.as_ref().is_some_and(|p| p.starts_with(from)))
        {
            self.follow_live(cx);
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
            let Some(path) = tab.path.as_mut().filter(|p| p.starts_with(from)) else {
                return true;
            };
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
            relocate(path);
            relocate(&mut tab.root);
            if !path.starts_with(&tab.root) {
                tab.root = path.parent().unwrap().to_owned();
            }
            let name = filename(path);
            if let Some(Edit {
                buffer: Buffer::Code(draft),
                ..
            }) = tab.edit()
            {
                draft.update(cx, |draft, cx| draft.rename_code(name, cx));
            }
            true
        });
        if active {
            if !self.documents.others.is_empty() {
                self.activate_parked(self.documents.active.min(self.documents.others.len() - 1));
            } else {
                self.documents.active = 0;
            }
        }
        if to.is_some() {
            let docs = &mut self.documents;
            let tabs = docs.others.iter();
            let tabs = tabs.map(|tab| (tab.path.as_deref(), tab.protected(cx)));
            for i in replaced(self.file.as_deref(), tabs).into_iter().rev() {
                docs.others.remove(i);
                docs.active -= usize::from(i < docs.active);
            }
        }
        if active {
            self.switched(cx);
            self.refresh_git_changes(cx);
        } else {
            self.follow_live(cx);
            cx.notify();
        }
    }

    /// Look for the video of a Live Photo, unless that was done.
    pub(super) fn follow_live(&mut self, cx: &mut Context<Self>) {
        if self.viewport.search.is_none() {
            self.find_live_video(cx);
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
        let (before, after) = docs.others.split_at(docs.active);
        let parked = |p: &Parked| (p.path.clone(), p.protected(cx), p.focus.clone());
        let tabs = before
            .iter()
            .map(parked)
            .chain(std::iter::once((
                self.file.clone(),
                self.current_protected(cx),
                self.editor_focus.clone(),
            )))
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
                .children(tabs.enumerate().map(|(i, (path, dirty, focus))| {
                    let active = i == docs.active;
                    let label = document_name(path.as_deref());
                    let close = focus.clone();
                    let middle = focus.clone();
                    let preview = !dirty && path.is_some() && docs.preview == path;
                    // A press ends with the document that it began with.
                    crate::button::reach(div().id(&focus))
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
                        .when_some(path.as_deref(), |tab, path| {
                            tab.tooltip(tip(display_path(path)))
                        })
                        .child(icons::entry(
                            path.as_deref().unwrap_or(Path::new("")),
                            false,
                            false,
                            light,
                            cx,
                        ))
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
                            crate::button::reach(div().id(("close-document", i)))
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
                                v.select_buffer(&focus, cx);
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
