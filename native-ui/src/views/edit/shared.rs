//! A document has one disk baseline and at most one write in flight. Its GPUI
//! views retain their own focus, viewport, selection, find bar and composition.
use super::{
    Buffer, Draft, Edit, HexEditor, Inspection, Source, Views, data, navigate, picture::peers_idle,
};
use crate::views::{
    View, editor_views, filename,
    image::{ImageEditor, Opened},
    instances::has_window,
};
use gpui::{App, Context, Entity, EntityId, EventEmitter, FocusHandle, Subscription, prelude::*};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

pub(super) struct Document {
    pub(super) original: RefCell<Arc<Source>>,
    pub(super) saved_revision: Cell<u64>,
    pub(super) encoding: Cell<data::Encoding>,
    /// The user saw the warning and lets the next save change other bytes.
    pub(super) rewrite: Cell<bool>,
    pub(super) saving: Cell<bool>,
    pub(super) changes: RefCell<super::changes::Changes>,
    owners: RefCell<Vec<EntityId>>,
    events: Entity<Events>,
}

pub(super) enum Update {
    Edited(Buffer),
    Changes(super::changes::GutterChanges),
    Saving,
    Saved(Option<Arc<Inspection>>),
    Failed(String),
    Encoding,
    Segment(String, EntityId, Option<(usize, usize)>),
    /// Another program changed the text on disk.
    Reread(String, Option<Arc<Inspection>>),
    Reload(View),
}

/// One state of a document. Any edit makes another one.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stamp {
    document: EntityId,
    version: Version,
    /// The Editor with text of an input method, or a crop or resize that is not
    /// applied, and what that is now. Only this Editor has it.
    unfinished: Option<(EntityId, String)>,
}

impl Stamp {
    #[cfg(test)]
    pub(crate) fn test(document: EntityId, revision: u64) -> Self {
        thread_local! {
            static PAGE: Arc<Source> = Arc::new(Source::blank());
        }
        let source = PAGE.with(Arc::clone);
        Self {
            document,
            version: Version {
                encoding: source.encoding,
                source,
                revision,
            },
            unfinished: None,
        }
    }

    /// The same document and revision on another page of a large file.
    #[cfg(test)]
    pub(crate) fn on_another_page(mut self) -> Self {
        self.version.source = Arc::new(Source::blank());
        self
    }
}

/// The Editor that asks about a document, if none stays that shows it.
fn asker(
    owners: &[EntityId],
    closing: &[EntityId],
    stays: impl Fn(EntityId) -> bool,
) -> Option<EntityId> {
    if owners.iter().any(|v| !closing.contains(v) && stays(*v)) {
        return None;
    }
    closing.iter().copied().find(|v| owners.contains(v))
}

/// The text that a search or a question is about. Another page of a large file
/// starts at the same revision again.
#[derive(Clone)]
pub(super) struct Version {
    source: Arc<Source>,
    revision: u64,
    encoding: data::Encoding,
}

impl std::fmt::Debug for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Version")
            .field("source", &Arc::as_ptr(&self.source))
            .field("revision", &self.revision)
            .finish_non_exhaustive()
    }
}

impl PartialEq for Version {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.source, &other.source)
            && self.revision == other.revision
            && self.encoding == other.encoding
    }
}

struct Events;
impl EventEmitter<Update> for Events {}

impl Document {
    fn new(source: Source, cx: &mut App) -> Self {
        Self {
            encoding: Cell::new(source.encoding),
            original: RefCell::new(Arc::new(source)),
            rewrite: Cell::new(false),
            saved_revision: Cell::new(0),
            saving: Cell::new(false),
            changes: RefCell::default(),
            owners: RefCell::default(),
            events: cx.new(|_| Events),
        }
    }

    pub(super) fn emit(&self, event: Update, cx: &mut App) {
        self.events.update(cx, |_, cx| cx.emit(event));
    }
}

impl Drop for Edit {
    fn drop(&mut self) {
        self.document
            .owners
            .borrow_mut()
            .retain(|v| *v != self.owner);
    }
}

impl Edit {
    pub(super) fn version(&self, cx: &App) -> Version {
        Version {
            source: self.document.original.borrow().clone(),
            revision: self.buffer.revision(cx),
            encoding: self.document.encoding.get(),
        }
    }

    /// Without edits there is nothing to save, so later ones ask again.
    fn end_consent(&mut self, cx: &App) {
        if self.dirty(cx) {
            return;
        }
        self.document.rewrite.set(false);
        let warning = data::rewrite_warning(self.document.encoding.get());
        if self.error.as_ref() == Some(&warning) {
            self.error = None;
        }
    }
}

impl Buffer {
    fn revision(&self, cx: &App) -> u64 {
        match self {
            Self::Code(e) => e.read(cx).revision(),
            Self::Hex(e) => e.read(cx).revision(),
            Self::Image(e) => e.read(cx).revision(),
        }
    }

    /// An editor for a file that is not text. An edited picture of a `peer`
    /// opens as a picture too.
    fn binary(
        source: &Source,
        picture: Option<Opened>,
        peer: Option<&Self>,
        focus: &FocusHandle,
        cx: &mut Context<Views>,
    ) -> (Self, Subscription) {
        let views = cx.weak_entity();
        let image = match (peer, picture) {
            (Some(Self::Image(peer)), picture)
                if picture.is_some() || peer.read(cx).revision() != 0 =>
            {
                Some(ImageEditor::twin(peer, focus.clone(), views, cx))
            }
            (_, picture) => picture
                .map(|opened| cx.new(|cx| ImageEditor::new(opened, focus.clone(), views, cx))),
        };
        let changed = focus.clone();
        if let Some(image) = image {
            let updates = cx.observe(&image, move |v, _, cx| v.document_updated(&changed, cx));
            return (Self::Image(image), updates);
        }
        let hex = cx.new(|_| HexEditor::new(source.bytes.clone(), focus.clone()));
        let updates = cx.observe(&hex, move |v, _, cx| v.document_updated(&changed, cx));
        (Self::Hex(hex), updates)
    }

    fn follow(&self, other: &Self, cx: &mut App) {
        match (self, other) {
            (Self::Code(target), Self::Code(source)) if target != source => {
                target.update(cx, |draft, cx| draft.follow_file(source, cx));
            }
            (Self::Hex(target), Self::Hex(source)) if target != source => {
                target.update(cx, |hex, cx| hex.follow_file(source, cx));
            }
            (Self::Image(target), Self::Image(source)) if target != source => {
                target.update(cx, |image, cx| image.follow(source, cx));
            }
            _ => {}
        }
    }
}

impl Views {
    pub(in crate::views) fn new_editor(
        &mut self,
        original: Source,
        inspection: Option<Inspection>,
        picture: Option<Opened>,
        cx: &mut Context<Self>,
    ) -> Edit {
        let path = self.file.as_deref();
        // A new document belongs to this Editor alone.
        let other = path.and_then(|path| {
            editor_views(cx)
                .into_iter()
                .filter(|v| v.entity_id() != cx.entity_id())
                .find_map(|v| {
                    let edit = v.read(cx).document_at(path)?;
                    Some((edit.document.clone(), edit.buffer.clone()))
                })
        });
        let (document, peer) = match other {
            Some((document, peer)) => (document, Some(peer)),
            None => (Rc::new(Document::new(original, cx)), None),
        };
        let focus = self.editor_focus.clone();
        let source = document.original.borrow();
        let (buffer, updates) = if let Some(text) = &source.text {
            let name = path.map(filename).unwrap_or_default();
            let code = cx.new(|cx| Draft::code(text.clone(), name, focus.clone(), cx));
            let updates = cx.observe(&code, move |v, _, cx| v.document_updated(&focus, cx));
            (Buffer::Code(code), updates)
        } else {
            Buffer::binary(&source, picture, peer.as_ref(), &focus, cx)
        };
        drop(source);
        if let Some(peer) = peer {
            buffer.follow(&peer, cx);
        }
        let focus = self.editor_focus.clone();
        let sync = cx.subscribe(&document.events, move |v, _, update, cx| {
            v.sync_document(&focus, update, cx)
        });
        document.owners.borrow_mut().push(cx.entity_id());
        if let Some(path) = path {
            document.schedule_changes(path, &buffer, false, cx);
        }
        let edit = Edit {
            document,
            owner: cx.entity_id(),
            revision: buffer.revision(cx),
            buffer,
            // A PDF preview includes its own page number and raster.
            inspection: inspection.map(Arc::new),
            encoding_open: false,
            reopen_encoding: false,
            language_filter: None,
            navigation: navigate::Navigation::default(),
            menu: None,
            paging: None,
            _updates: updates,
            _sync: sync,
            error: None,
        };
        if self.show_preview && !self.markdown_file() && edit.protected(cx) {
            self.show_preview = false;
        }
        edit
    }

    fn document_updated(&mut self, focus: &FocusHandle, cx: &mut Context<Self>) {
        let active = *focus == self.editor_focus;
        let Some(edit) = self.edit_for_focus(focus) else {
            return;
        };
        if edit.error.as_deref() == Some(super::apply_first()) && !edit.unapplied(cx) {
            edit.error = None;
        }
        let revision = edit.buffer.revision(cx);
        if edit.revision != revision {
            edit.revision = revision;
            edit.end_consent(cx);
            if edit.document.owners.borrow().len() > 1 {
                edit.document.emit(Update::Edited(edit.buffer.clone()), cx);
            }
            if active
                && let Some(path) = self.file.as_deref()
                && let Some(edit) = self.document_at(path)
            {
                edit.document
                    .schedule_changes(path, &edit.buffer, false, cx);
            }
        }
        if *focus == self.editor_focus && self.current_protected(cx) {
            self.keep_document(cx);
        }
        cx.notify();
    }

    fn sync_document(&mut self, focus: &FocusHandle, update: &Update, cx: &mut Context<Self>) {
        let active = self.editor_focus == *focus;
        let Some(edit) = self.edit_for_focus(focus) else {
            return;
        };
        match update {
            Update::Edited(other) => {
                let kind = std::mem::discriminant::<Buffer>;
                if kind(&edit.buffer) != kind(other) {
                    // Bytes and pixels need different editors.
                    let source = edit.document.original.borrow().clone();
                    let (buffer, updates) = Buffer::binary(&source, None, Some(other), focus, cx);
                    edit.buffer = buffer;
                    edit.inspection = None;
                    edit._updates = updates;
                } else if edit.revision == other.revision(cx) {
                    return;
                }
                edit.buffer.follow(other, cx);
                edit.revision = other.revision(cx);
                edit.end_consent(cx);
                if edit.dirty(cx) && active {
                    self.show_preview &= self.markdown_file();
                    self.keep_document(cx);
                }
            }
            Update::Changes(marks) => {
                if let Buffer::Code(draft) = &edit.buffer {
                    draft.update(cx, |draft, cx| draft.set_git_changes(marks.clone(), cx));
                }
            }
            Update::Saving => {
                edit.error = None;
                match &edit.buffer {
                    Buffer::Code(draft) => draft.update(cx, |draft, _| draft.finish_typing()),
                    Buffer::Image(editor) => editor.update(cx, ImageEditor::finish),
                    Buffer::Hex(_) => {}
                }
            }
            Update::Segment(name, owner, location) => {
                let position = if *owner == edit.owner {
                    *location
                } else {
                    None
                };
                edit.replace_segment(name, position.map(|(l, c)| (l, c, None)), cx);
            }
            Update::Reread(name, inspection) => {
                let Buffer::Code(draft) = &edit.buffer else {
                    return;
                };
                let place = draft.read(cx).place();
                edit.replace_segment(name, Some(place), cx);
                edit.inspection.clone_from(inspection);
                if active {
                    self.refresh_git_changes(cx);
                }
            }
            Update::Encoding => edit.error = None,
            Update::Saved(inspection) => {
                edit.inspection.clone_from(inspection);
                edit.error = None;
                // The player still has the sound or pictures of the old bytes.
                if matches!(edit.buffer, Buffer::Hex(_))
                    && let Some(viewport) = self.viewport_of(focus)
                {
                    viewport.live = None;
                    viewport.search = None;
                    std::mem::take(&mut viewport.player).drop_picture(cx);
                    self.follow_live(cx);
                }
                if active {
                    self.refresh_git_changes(cx);
                }
            }
            Update::Failed(message) => edit.error = Some(message.clone()),
            Update::Reload(view) => {
                if active {
                    self.load_page(view.clone(), cx);
                } else {
                    self.invalidate_parked(focus);
                }
            }
        }
        // Another program can write the file before our save of it ends.
        if active && self.documents.recheck {
            self.check_document_change(cx);
        }
        cx.notify();
    }

    pub(super) fn reload_document(&mut self, view: View, cx: &mut Context<Self>) {
        // It would end a crop or size that waits in another Editor.
        let idle = self.file.as_deref().map(|path| peers_idle(path, cx));
        let Some(edit) = self.editor_mut() else {
            return self.load_page(view, cx);
        };
        if let Some(Err(message)) = idle {
            edit.error = Some(message);
            return cx.notify();
        }
        edit.document.emit(Update::Reload(view), cx);
    }

    /// Whether no other view keeps all of the edits. Each has its own crop or size.
    pub(super) fn last_document_view(&self, cx: &App) -> bool {
        self.current_edit()
            .is_none_or(|edit| edit.unapplied(cx) || edit.document.owners.borrow().len() == 1)
    }

    /// Ask once per document, and only if every view of it is closing. A crop or
    /// size that is not applied is in one view alone.
    pub(crate) fn documents_to_confirm(
        &self,
        closing: &[Entity<Views>],
        cx: &App,
    ) -> Vec<FocusHandle> {
        let closing: Vec<_> = closing.iter().map(Entity::entity_id).collect();
        self.dirty_edits(cx)
            .filter_map(|(_, edit, focus)| {
                if edit.unapplied(cx) {
                    return Some(focus.clone());
                }
                let owners = edit.document.owners.borrow();
                let asker = asker(&owners, &closing, |v| has_window(v, cx))?;
                (asker == edit.owner).then(|| focus.clone())
            })
            .collect()
    }

    /// Every unsaved document, also if another window shows it.
    #[cfg(any(target_os = "macos", windows))]
    pub(crate) fn unsaved_stamps(&self, cx: &App) -> Vec<Stamp> {
        self.dirty_edits(cx)
            .filter_map(|(_, _, focus)| self.stamp(focus, cx))
            .collect()
    }

    pub(crate) fn stamp(&self, document: &FocusHandle, cx: &App) -> Option<Stamp> {
        let edit = self.edit_of(document)?;
        Some(Stamp {
            document: edit.document.events.entity_id(),
            version: edit.version(cx),
            unfinished: (edit.composing(cx) || edit.unapplied(cx)).then(|| {
                let plan = match &edit.buffer {
                    Buffer::Image(editor) => editor.read(cx).plan(cx),
                    _ => String::new(),
                };
                (edit.owner, plan)
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_editor_of_a_document_asks_about_it() {
        let [a, b, c] = [1, 2, 3].map(EntityId::from);
        assert_eq!(asker(&[a, b], &[a], |_| true), None);
        assert_eq!(asker(&[a, b], &[c, b, a], |_| true), Some(b));
        // The window of b was removed in the same update, so it keeps nothing.
        assert_eq!(asker(&[a, b], &[a], |v| v != b), Some(a));
        assert_eq!(asker(&[a], &[c], |_| false), None);
    }
}

#[test]
fn another_page_is_another_version_at_the_same_revision() {
    let version = |source: &Arc<Source>, revision, encoding| Version {
        source: source.clone(),
        revision,
        encoding,
    };
    let (page, next) = (Arc::new(Source::blank()), Arc::new(Source::blank()));
    let utf8 = page.encoding;
    let seen = version(&page, 0, utf8);
    assert!(seen == version(&page, 0, utf8));
    assert!(seen != version(&next, 0, utf8));
    assert!(seen != version(&page, 1, utf8));
    assert!(seen != version(&page, 0, data::Encoding::ALL[1]));
}
