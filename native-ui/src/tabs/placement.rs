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
}

impl Tabs {
    pub(super) fn launch_tool(
        &mut self,
        item: Item,
        target: Option<(Axis, bool)>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.launcher = Default::default();
        let dest = target.and_then(|_| self.groups.get(self.group).map(|g| g.selected));
        let source = Source::Pinned(item);
        self.place_view(source, dest, target, w, cx);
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
            if let Some((axis, _)) = target
                && !self.room_for_split(key, axis, w)
            {
                return self.present(
                    Panel::ViewError(
                        "Enlarge this pane or close another view before splitting it again.".into(),
                    ),
                    w,
                    cx,
                );
            }
            if !self.groups.iter().any(|g| g.tree.contains(key)) {
                return;
            }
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
                let Some(i) = self.groups.iter().position(|g| g.tree.contains(key)) else {
                    return;
                };
                let group = &mut self.groups[i];
                if dest == Some(key)
                    || target.is_none()
                        && dest.is_some_and(|to| group.tree.members(to).contains(&key))
                    || (dest.is_none() && matches!(group.tree, super::layout::Tile::Pane(_)))
                {
                    return self.select_view(key, w, cx);
                }
                if !group.tree.remove(key) {
                    self.groups.remove(i);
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
        self.select_view(key, w, cx);
    }
}
