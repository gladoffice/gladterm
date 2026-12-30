//! A large document shares one editable range across all its views. Keep the
//! old range live until a successful read and recheck edits before swapping.
use super::{
    Buffer, Draft, Edit, UiColors, Views,
    data::{self, Segment},
    shared::Update,
    strip,
};
use crate::{
    i18n::{msg, tr},
    platform::{process, shortcuts as keys},
    views::{browser::tool_icon, editor_views, filename, tip},
};
use gpui::{
    Context, Div, HitboxBehavior, KeyDownEvent, ListOffset, Modifiers, MouseButton, MouseDownEvent,
    canvas, div, prelude::*, px, relative, rgb,
};
use std::{path::Path, sync::Arc};

#[derive(Clone, Copy)]
pub(super) enum Target {
    Page(Segment),
    Location(usize, data::Column),
}

impl Edit {
    pub(super) fn segment_bar(&self, pane: Div, ui: UiColors, cx: &Context<Views>) -> Div {
        let Some(page) = self.document.original.borrow().page else {
            return pane;
        };
        let total = page.total;
        let targets = [
            (
                "First page",
                "Home",
                (page.start > 0).then_some(Segment::At(0)),
            ),
            (
                "Previous page",
                "PageUp",
                (page.start > 0).then_some(Segment::Previous),
            ),
            (
                "Next page",
                "PageDown",
                (page.end < total).then_some(Segment::Next),
            ),
            (
                "Last page",
                "End",
                (page.end < total).then_some(Segment::At(total.saturating_sub(1))),
            ),
        ];
        let turn = |index: usize, icon| {
            let (label, key, target) = targets[index];
            tool_icon(label, icon, ui)
                .tooltip(tip(format!(
                    "{}    {}",
                    tr(label),
                    keys::label(&format!("Alt+{key}"))
                )))
                .when(target.is_none(), |b| {
                    crate::button::disabled(b).opacity(0.35)
                })
                .when_some(target, |b, target| {
                    b.on_click(cx.listener(move |v, _, w, cx| {
                        w.focus(&v.editor_focus, cx);
                        v.request_segment(Target::Page(target), cx)
                    }))
                })
        };
        let pane = pane.capture_key_down(cx.listener(move |v, e: &KeyDownEvent, w, cx| {
            if e.keystroke.modifiers != Modifiers::alt()
                || !v.editor_focus.is_focused(w)
                || e.prefer_character_input
            {
                return;
            }
            if let Some((_, _, Some(target))) = targets
                .iter()
                .find(|(_, key, _)| e.keystroke.key.eq_ignore_ascii_case(key))
            {
                w.prevent_default();
                cx.stop_propagation();
                if !e.is_held {
                    v.request_segment(Target::Page(*target), cx);
                }
            }
        }));
        let range = msg(
            "Bytes {}–{} of {}",
            &[
                &(page.start + u64::from(page.end > page.start)),
                &page.end,
                &total,
            ],
        );
        let label = if self.paging.is_some() {
            tr("Loading…").to_owned()
        } else {
            range.clone()
        };
        let controls = strip(ui, cx)
            .child(turn(0, crate::icon!("chevrons-left", 15.)))
            .child(turn(1, crate::icon!("chevron-left", 15.)))
            .child(
                div()
                    .id("byte-range")
                    .flex_1()
                    .min_w_0()
                    .text_center()
                    .truncate()
                    .child(label)
                    .tooltip(tip(range)),
            )
            .child(turn(2, crate::icon!("chevron-right", 15.)))
            .child(turn(3, crate::icon!("chevrons-right", 15.)));

        let seek = cx.listener(move |v, &offset: &u64, w, cx| {
            w.focus(&v.editor_focus, cx);
            v.request_segment(Target::Page(Segment::At(offset)), cx)
        });
        let hit = canvas(
            |bounds, w, _| w.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, w, _| {
                let id = hitbox.id;
                w.on_mouse_event(move |e: &MouseDownEvent, phase, w, cx| {
                    if total > 0
                        && phase.bubble()
                        && e.button == MouseButton::Left
                        && id.is_hovered(w)
                    {
                        let fraction =
                            ((e.position.x - bounds.left()) / bounds.size.width).clamp(0., 1.);
                        let offset = (fraction as f64 * total.saturating_sub(1) as f64) as u64;
                        w.prevent_default();
                        cx.stop_propagation();
                        seek(&offset, w, cx);
                    }
                });
            },
        );
        let extent = total.max(1) as f32;
        let track = div()
            .relative()
            .mx_2()
            .h(px(10.))
            .cursor_pointer()
            .child(
                div()
                    .absolute()
                    .top(px(3.))
                    .w_full()
                    .h(px(4.))
                    .rounded_sm()
                    .bg(rgb(ui.control)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(3.))
                    .left(relative(page.start as f32 / extent))
                    .h(px(4.))
                    .min_w(px(3.))
                    .w(relative((page.end - page.start) as f32 / extent))
                    .rounded_sm()
                    .bg(rgb(ui.link)),
            )
            .child(hit.size_full());
        let banner = div()
            .flex_none()
            .bg(rgb(ui.panel))
            .border_b_1()
            .border_color(rgb(ui.border))
            .child(controls)
            .child(track)
            .child(
                div()
                    .px_2()
                    .pb_1()
                    .text_center()
                    .text_color(rgb(ui.muted))
                    .child(crate::speech::text(tr(
                        "Line numbers, search and edits apply to this page only.",
                    ))),
            );
        pane.child(cx.global::<crate::theme::Preferences>().status_bar(banner))
    }

    pub(super) fn replace_segment(
        &mut self,
        name: &str,
        place: Option<(usize, usize, Option<ListOffset>)>,
        cx: &mut Context<Views>,
    ) {
        self.dismiss_popups();
        self.error = None;
        let Buffer::Code(code) = &self.buffer else {
            unreachable!()
        };
        let text = self.document.original.borrow().text.clone().unwrap();
        code.update(cx, |draft, cx| {
            let language = draft.code_language().0;
            let new = Draft::code(text, name.to_owned(), draft.focus.clone(), cx);
            let old = std::mem::replace(draft, new);
            draft.keep_folds(&old);
            if language.is_some() {
                draft.set_code_language(language, cx);
            }
            if let Some((line, column, top)) = place {
                draft.jump_to_location(line, data::Column::Bytes(column), cx);
                draft.restore_top(top);
            }
        });
        self.revision = 0;
    }
}

/// A peer can hold a private composition that this view does not know about.
pub(super) fn peer_editing(path: &Path, cx: &Context<Views>) -> bool {
    editor_views(cx)
        .into_iter()
        .filter(|v| v.entity_id() != cx.entity_id())
        .any(|v| {
            v.read(cx)
                .document_at(path)
                .is_some_and(|e| e.protected(cx))
        })
}

impl Views {
    pub(super) fn request_segment(&mut self, target: Target, cx: &mut Context<Self>) {
        if self.guard_edit(cx).is_some() {
            return;
        }
        let Some(path) = self.file.clone() else {
            return;
        };
        let root = self.documents.root.clone();
        let Some(edit) = self.editor_mut() else {
            return;
        };
        let original = edit.document.original.borrow().clone();
        if original.page.is_none() {
            return;
        }
        edit.error = None;
        let source = original.clone();
        let cancel = process::CancelOnDrop::default();
        let flag = cancel.flag();
        let job = cx.background_spawn(async move {
            process::cancelable(flag, || match target {
                Target::Page(page) => {
                    data::load_segment(&root, &path, &source, page).map(|s| (s, None))
                }
                Target::Location(line, col) => {
                    data::segment_location(&root, &path, &source, line, col)
                        .map(|(s, l, c)| (s, Some((l, c))))
                }
            })
        });
        edit.paging = Some(cx.spawn(async move |this, cx| {
            let _cancel = cancel;
            let result = job.await;
            let _ = this.update(cx, |v, cx| {
                let Some(path) = v.file.clone() else { return };
                let Some(edit) = v.editor_mut() else { return };
                edit.paging = None;
                cx.notify();
                if !Arc::ptr_eq(&edit.document.original.borrow(), &original) {
                    return;
                }
                if edit.protected(cx) || peer_editing(&path, cx) {
                    edit.error = Some(tr("Save or discard your edits first.").into());
                    return;
                }
                match result {
                    Err(error) => edit.error = Some(error),
                    Ok((source, location)) => {
                        edit.document.original.replace(Arc::new(source));
                        edit.document.saved_revision.set(0);
                        edit.document.emit(
                            Update::Segment(filename(&path), cx.entity_id(), location),
                            cx,
                        );
                    }
                }
            });
        }));
        cx.notify();
    }
}
