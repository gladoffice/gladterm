//! Edit a picture as one more kind of document.
use super::{
    Buffer, Edit, Load, Page, Views,
    data::{self, Source},
};
use crate::{
    i18n::tr,
    theme::Preferences,
    views::{
        View, editor_views,
        image::{Opened, Typefaces},
    },
};
use gpui::{AppContext, Context, Window};
use std::{path::Path, sync::Arc};

impl Edit {
    pub(super) fn is_picture(&self) -> bool {
        matches!(self.buffer, Buffer::Image(_))
    }
}

/// Saving ends the editing of a picture in every view. Another one can have a
/// stroke, a composition or a panel that this view does not know about.
pub(super) fn peers_idle(path: &Path, cx: &Context<Views>) -> Result<(), String> {
    let busy = editor_views(cx)
        .into_iter()
        .filter(|v| v.entity_id() != cx.entity_id())
        .any(|v| {
            let edit = v.read(cx).document_at(path);
            edit.is_some_and(|edit| match &edit.buffer {
                Buffer::Image(e) => {
                    let e = e.read(cx);
                    e.held() || e.composing(cx) || e.unapplied(cx)
                }
                _ => false,
            })
        });
    if busy {
        return Err(tr("Another Editor is changing this picture. Finish there first.").into());
    }
    Ok(())
}

impl Views {
    pub(in crate::views) fn editing_picture(&self) -> bool {
        self.current_edit().is_some_and(Edit::is_picture)
    }

    /// The picture stays visible while its editor gets ready.
    pub(in crate::views) fn edit_picture(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.file.clone() else {
            return;
        };
        // A Live Photo is a still photo again.
        self.close_player(cx);
        let root = self.documents.root.clone();
        let families = cx.global::<Preferences>().picture_families();
        let job = cx.background_spawn(async move {
            let (source, picture) = data::load_picture(&root, &path)?;
            let image = picture.editable()?;
            Ok::<_, String>((source, image, Arc::new(Typefaces::load(&families))))
        });
        // Parking or closing the document drops this task.
        self.documents.check = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |v, cx| {
                match result {
                    Ok((source, image, typefaces)) => {
                        // It could play again since then.
                        v.close_player(cx);
                        let viewport = std::mem::take(&mut v.viewport);
                        let opened = Opened {
                            image,
                            typefaces,
                            viewport,
                        };
                        v.open_picture_editor(source, opened, cx);
                    }
                    // Bytes edited while this loaded stay open.
                    Err(_) if v.current_protected(cx) => {}
                    Err(error) => v.page = Some(Load::Message(error)),
                }
                v.finish_check(cx);
                cx.notify();
            });
        }));
    }

    fn open_picture_editor(&mut self, source: Source, opened: Opened, cx: &mut Context<Self>) {
        // Someone may have started to edit the bytes instead.
        if self.current_protected(cx) {
            return;
        }
        let peers = editor_views(cx);
        let peer = (peers.iter())
            .filter(|v| v.entity_id() != cx.entity_id())
            .find_map(|v| v.read(cx).document_at(self.file.as_deref()?));
        if let Some(peer) = peer {
            if !peer.is_picture() && peer.protected(cx) {
                return self.load_page(View::Code, cx);
            }
            if peer.document.original.borrow().bytes != source.bytes {
                let changed = tr("The file changed. Refresh to reopen it.");
                self.page = Some(Load::Message(changed.into()));
                return;
            }
        }
        // The previous view of this document has to leave it first.
        self.page = None;
        self.show_preview = false;
        let edit = self.new_editor(source, None, Some(opened), cx);
        self.page = Some(Load::Ready(Page::Editor(Box::new(edit))));
    }

    pub(in crate::views) fn leave_picture(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.editor_focus, cx);
        if self.guard_edit(cx).is_none() {
            self.reload_document(View::Code, cx);
        }
    }
}
