//! Move the existing view, including its draft, without touching its session.
use super::{
    Panel, Tabs,
    docks::Item,
    layout::{Axis, Group},
    pane_drag::Source,
};
use gpui::{Context, Window};
use std::cmp::Ordering;

impl crate::Client {
    // The reply belongs to the window that sent the message.
    pub(super) fn sending(&self) -> bool {
        self.chat.as_ref().is_some_and(|chat| chat.awaiting_reply())
    }

    /// Another window reads the log from the start. There a message without a
    /// report would come back as a draft.
    pub(super) fn unconfirmed(&self) -> bool {
        self.sending() || self.chat.as_ref().is_some_and(|chat| chat.unreported())
    }
}

impl Tabs {
    pub(super) fn launch_tool(
        &mut self,
        item: Item,
        target: Option<(Axis, bool)>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_launcher(w, cx);
        let dest = target.and_then(|_| self.groups.get(self.group).map(|g| g.selected));
        self.place_view(Source::Pinned(item), dest, target, w, cx);
    }

    /// Add a tab for a command. Only `focus` selects it and raises the window,
    /// unless a person types there by now or has a dialog or menu open. The first
    /// tab of a window is always selected, but does not take the keyboard from
    /// another view.
    pub(super) fn add_tab_quietly(
        &mut self,
        group: Group,
        position: Option<usize>,
        focus: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = group.selected;
        let first = self.groups.is_empty();
        let end = self.groups.len();
        let at = position.map_or(end, |n| n.saturating_sub(1).min(end));
        self.groups.insert(at, group);
        if !first && at <= self.group {
            self.group += 1;
        }
        let focus = focus
            && self.dialog.is_none()
            && self.view_menu.is_none()
            && self.input_menu.is_none()
            && self.can_move_view(cx);
        if focus || first {
            let before = w
                .focused(cx)
                .filter(|before| !focus && (self.panel.is_some() || *before != self.panel_focus));
            self.select_view(key, w, cx);
            if let Some(before) = before {
                w.focus(&before, cx);
            }
            if focus {
                w.activate_window();
            }
        } else {
            self.refresh_layout(w, cx);
            self.update_window_events(w, cx);
        }
    }

    pub(super) fn can_move_view(&self, cx: &gpui::App) -> bool {
        self.panel.is_none()
            && !self.tool_composing(cx)
            && !self.active_page().is_some_and(|(_, p)| {
                let client = p.read(cx);
                client.handoff.is_some()
                    || client.composing(cx)
                    || client.sending()
                    || matches!(
                        client.mode,
                        super::Mode::Review { .. } | super::Mode::Sending { .. }
                    )
            })
    }

    pub(super) fn place_view(
        &mut self,
        source: Source,
        dest: Option<u64>,
        target: Option<(Axis, bool)>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        if !self.can_move_view(cx) {
            return;
        }
        if let Some(key) = dest {
            let room = |axis| match source {
                Source::View(pane) => self.room_after_move(pane, key, axis),
                Source::Pinned(_) => self.room_for_split(key, axis, w),
            };
            if let Some((axis, _)) = target
                && !room(axis)
            {
                return self.present(
                    Panel::ViewError(
                        "Enlarge this pane or close another view before splitting it again.".into(),
                    ),
                    w,
                    cx,
                );
            }
        }
        if let Some(key) = self.relocate(source, dest, target) {
            self.select_view(key, w, cx);
        }
    }

    /// Move what was dragged, unless it has left its dock or tab meanwhile.
    pub(super) fn drop_view(
        &mut self,
        source: &Source,
        dest: Option<u64>,
        target: Option<(Axis, bool)>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(source, Source::Pinned(item) if self.docks.edge(item).is_none()) {
            return;
        }
        self.place_view(source.clone(), dest, target, w, cx);
    }

    /// Change the tabs only. The caller selects a pane or refreshes the layout.
    /// Nothing changes if the source or the destination is gone.
    pub(super) fn relocate(
        &mut self,
        source: Source,
        dest: Option<u64>,
        target: Option<(Axis, bool)>,
    ) -> Option<u64> {
        if let Some(to) = dest {
            self.tab_with(to)?;
        }
        let key = match source {
            Source::Pinned(item) => {
                if let Some(side) = self.docks.edge(&item) {
                    self.docks.slots[side as usize].remove(&item);
                }
                self.next_key += 1;
                self.tools.insert(self.next_key, item);
                self.next_key
            }
            Source::View(key) => {
                let i = self.tab_with(key)?;
                let group = &mut self.groups[i];
                if dest == Some(key)
                    || target.is_none()
                        && dest.is_some_and(|to| group.tree.members(to).contains(&key))
                    || (dest.is_none() && matches!(group.tree, super::layout::Tile::Pane(_)))
                {
                    return Some(key);
                }
                if !group.tree.remove(key) {
                    self.groups.remove(i);
                    self.changed("tab.merged", || serde_json::json!({"pane": key}));
                    match i.cmp(&self.group) {
                        Ordering::Less => self.group -= 1,
                        // The active tab is gone, so there is no last tab to
                        // record. select_view sets the new index below.
                        Ordering::Equal => self.group = self.groups.len(),
                        Ordering::Greater => {}
                    }
                } else if group.selected == key {
                    group.selected = group.tree.first();
                }
                key
            }
        };
        if let Some(to) = dest {
            let group = self
                .groups
                .iter_mut()
                .find(|g| g.tree.contains(to))
                .unwrap();
            if let Some((axis, before)) = target {
                group.tree.split(to, key, axis, before);
            } else {
                group.tree.stack(to, key);
            }
        } else {
            self.groups.push(Group::new(key));
        }
        self.zoomed = None;
        Some(key)
    }
}
