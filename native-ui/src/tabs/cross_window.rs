//! A compositor gesture carries no session IDs or paths. Resolve the source
//! inside this process and check the destination before moving any views.
use super::{
    Tabs,
    docks::{Item, Side},
    layout::{Axis, Rect, STRIP},
    pane_drag::{Source, target},
    toolbar,
};
use gpui::{
    App, Context, Div, ExternalDragPayload, ExternalPaths, Window, WindowHandle, prelude::*, rgba,
};

/// The whole window, so that a highlight need not be under the pointer.
const GROUP: &str = "cross-window";

#[derive(Clone)]
struct Transfer {
    owner: WindowHandle<Tabs>,
    source: Source,
    whole: bool,
    /// More than one pane moves.
    multiple: bool,
    tool: Option<Item>,
}
impl gpui::Global for Transfer {}

pub(super) fn clear_on_release<T: 'static>(cx: &Context<T>) {
    cx.on_release(|_, cx| {
        if cx.has_global::<Transfer>() {
            cx.remove_global::<Transfer>();
            cx.refresh_windows();
        }
    })
    .detach();
}

pub(super) fn start(
    source: Source,
    whole: bool,
    w: &Window,
    cx: &mut App,
) -> Option<ExternalDragPayload> {
    let owner = w.window_handle().downcast::<Tabs>()?;
    if !cx
        .windows()
        .iter()
        .any(|h| h.window_id() != owner.window_id() && h.downcast::<Tabs>().is_some())
    {
        return None;
    }
    let root = w.root::<Tabs>().flatten()?;
    let tabs = root.read(cx);
    let multiple = tabs.moves_several(&source, whole);
    let tool = match &source {
        Source::View(id) => tabs.tools.get(id).cloned(),
        Source::Pinned(item) => Some(item.clone()),
    };
    cx.set_global(Transfer {
        owner,
        source,
        whole,
        multiple,
        tool,
    });
    // The Linux backend reserves the empty payload for in-process drags.
    Some(ExternalDragPayload::Files(Default::default()))
}

type Split = Option<(Axis, bool)>;
/// Where a view from elsewhere goes.
pub(super) enum Landing {
    Tab(usize),
    Pane(u64, Split),
    Dock(Side, Item, Split),
}

fn highlight(area: Rect, split: Split) -> Rect {
    if let Some((axis, before)) = split {
        area.cut(axis, area.length(axis) / 2.)[if before { 0 } else { 2 }]
    } else {
        area
    }
}

impl Tabs {
    fn moves_several(&self, source: &Source, whole: bool) -> bool {
        matches!(source, Source::View(id) if whole && !self.single_tab(*id))
    }

    /// Highlights use this while drawing, so it must not read the other window.
    /// GPUI would then run the callbacks of that window in this one.
    fn transfer_landing(&self, drag: &Transfer, w: &Window, cx: &App) -> Option<(Landing, Rect)> {
        if drag.owner.window_id() == w.window_handle().window_id() {
            return None;
        }
        self.landing(drag.tool.as_ref(), drag.multiple, w, cx)
    }

    /// Where the pointer would drop something, and what to highlight. Only a
    /// single `tool` can go to a dock. `multiple` panes cannot join a stack.
    pub(super) fn landing(
        &self,
        tool: Option<&Item>,
        multiple: bool,
        w: &Window,
        cx: &App,
    ) -> Option<(Landing, Rect)> {
        if self.dialog.is_some() || !self.can_move_view(cx) {
            return None;
        }
        let pos = w.mouse_position();
        if f32::from(pos.y) < crate::BAR {
            let (slot, mark) =
                toolbar::insertion(&self.scroll, pos).unwrap_or((self.groups.len(), pos.x));
            return Some((
                Landing::Tab(slot.min(self.groups.len())),
                Rect {
                    x: mark.into(),
                    y: 5.,
                    w: 4.,
                    h: crate::BAR - 8.,
                },
            ));
        }
        if let Some(area) = self.geometry.empty_center.filter(|area| area.contains(pos)) {
            return Some((Landing::Tab(self.groups.len()), area));
        }
        for &(key, area) in &self.geometry.panes {
            if area.contains(pos) {
                let split = target(self.content_area(key, area), pos);
                if let Some((axis, _)) = split
                    && !self.room_for_split(key, axis, w)
                {
                    return None;
                }
                if multiple && split.is_none() {
                    return Some((
                        Landing::Tab(self.groups.len()),
                        Rect {
                            x: 0.,
                            y: 0.,
                            w: w.viewport_size().width.into(),
                            h: crate::BAR,
                        },
                    ));
                }
                return Some((Landing::Pane(key, split), highlight(area, split)));
            }
        }
        if !multiple && let Some(item) = tool {
            for &(side, key, area) in &self.geometry.docks {
                if area.contains(pos) {
                    let split = target(
                        Rect {
                            y: area.y + STRIP,
                            h: area.h - STRIP,
                            ..area
                        },
                        pos,
                    );
                    let anchor = self.dock_target(side, key, item, split)?;
                    return Some((Landing::Dock(side, anchor, split), highlight(area, split)));
                }
            }
        }
        None
    }

    /// Lies above notices, which would keep the pointer and the drop from the
    /// rest of the window, and takes the drop itself.
    pub(super) fn cross_highlight(&self, w: &Window, cx: &Context<Self>) -> Option<Div> {
        if !cx.has_active_drag() {
            return None;
        }
        let drag = cx.try_global::<Transfer>()?;
        let (_, area) = self.transfer_landing(drag, w, cx)?;
        let accent = crate::theme::Theme::get(cx).accent.0;
        // The mark between two tabs is narrow and seldom under the pointer.
        // Show every highlight while the pointer is anywhere in this window.
        Some(
            gpui::div()
                .absolute()
                .inset_0()
                .group(GROUP)
                .on_drop(cx.listener(|tabs, _: &ExternalPaths, w, cx| tabs.drop_from_window(w, cx)))
                .child(
                    area.element()
                        // GPUI applies the group style only to elements with a hitbox,
                        // and a group style alone does not create one.
                        .drag_over::<ExternalPaths>(|s, _, _, _| s)
                        .group_drag_over::<ExternalPaths>(GROUP, move |s| {
                            s.bg(rgba((accent << 8) | 0x48))
                                .border_2()
                                .border_color(gpui::rgb(accent))
                        }),
                ),
        )
    }

    pub(super) fn drop_from_window(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(mut drag) = cx.try_global::<Transfer>().cloned() else {
            return;
        };
        // A command can have added a pane to the tab since the drag began. All of
        // them move, but only a single one fits into a stack or a dock.
        let Ok(from) = drag.owner.read(cx) else {
            return;
        };
        drag.multiple = from.moves_several(&drag.source, drag.whole);
        let Some((landing, _)) = self.transfer_landing(&drag, w, cx) else {
            return;
        };
        let Some(id) = self.receive_group(drag.owner, drag.source, drag.whole, w, cx) else {
            return;
        };
        let group = self.groups.pop().unwrap();
        match landing {
            Landing::Tab(slot) => {
                // Keep pointing at the active tab, which becomes the last one.
                if !self.groups.is_empty() && slot <= self.group {
                    self.group += 1;
                }
                self.groups.insert(slot, group);
            }
            Landing::Pane(key, Some((axis, before))) => self.groups[self.group]
                .tree
                .split_with(key, group.tree, axis, before),
            Landing::Pane(key, None) => self.groups[self.group].tree.stack(key, id),
            Landing::Dock(side, anchor, split) => {
                let item = self.tools.remove(&id).unwrap();
                self.drop_tool(side, item, anchor, split, w, cx);
                w.activate_window();
                return;
            }
        }
        self.select_view(id, w, cx);
        w.activate_window();
    }
}
