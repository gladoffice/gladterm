//! Docks belong to a window. A view has one owner even if the user moves
//! it between edges.
mod follow;

use super::{
    Action, Close, Panel, Tabs,
    layout::{Axis, GAP, Group, Rect, STRIP, Tile},
    tip,
};
use crate::{
    dock_plugin::PluginView,
    i18n::tr,
    views::{Cd, CloseDocument, Kind, ReturnFocus, Views},
};
use gpui::{Context, Div, Entity, MouseButton, Window, div, prelude::*, px, rgb};
use std::{collections::HashMap, path::PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Side {
    Left,
    Right,
    Bottom,
}
pub const EDGES: [Side; 3] = [Side::Left, Side::Right, Side::Bottom];

enum Change {
    Select(Side, usize),
    Close(Side, usize),
}

impl Side {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Left => "Move view to left dock",
            Self::Right => "Move view to right dock",
            Self::Bottom => "Move view to bottom dock",
        }
    }

    pub fn axis(self) -> Axis {
        if self == Side::Bottom {
            Axis::Down
        } else {
            Axis::Across
        }
    }
    pub(super) fn default_size(self, active: Option<&Item>) -> f32 {
        match (self, active) {
            (Self::Left, Some(Item::Sessions)) => 380.,
            (Self::Left | Self::Right, Some(Item::Builtin(Kind::Editor | Kind::Git))) => 460.,
            (Self::Left, Some(Item::Inbox)) => 304.,
            (Self::Right, _) => 360.,
            (Self::Left, _) => 252.,
            (Self::Bottom, _) => 260.,
        }
    }
}
#[derive(Clone, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub(super) enum Item {
    Sessions,
    Inbox,
    Builtin(Kind),
    #[serde(skip)]
    Plugin(String),
}
impl Item {
    pub(super) fn title(&self) -> &str {
        match self {
            Self::Builtin(Kind::Files) => tr("Files"),
            Self::Builtin(Kind::Editor) => tr("Editor"),
            Self::Builtin(Kind::Git) => tr("Git"),
            Self::Sessions => tr("Sessions"),
            Self::Inbox => tr("Inbox"),
            Self::Plugin(name) => name,
        }
    }
    fn edge(&self) -> Side {
        match self {
            Self::Inbox | Self::Sessions | Self::Builtin(Kind::Files) => Side::Left,
            Self::Builtin(Kind::Git) => Side::Bottom,
            _ => Side::Right,
        }
    }
}
pub(super) struct Dock {
    pub size: f32,
    items: Vec<Item>,
    pub(super) group: Option<Group>,
}
impl Dock {
    fn new(size: f32) -> Self {
        Self {
            size,
            items: vec![],
            group: None,
        }
    }

    pub fn active(&self) -> Option<&Item> {
        self.group
            .as_ref()
            .map(|g| &self.items[g.selected as usize])
    }

    pub(super) fn visible(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().enumerate().filter_map(|(i, item)| {
            self.group
                .as_ref()
                .filter(|g| g.tree.visible(i as u64))
                .map(|_| item)
        })
    }

    fn index(&self, item: &Item) -> u64 {
        self.items.iter().position(|v| v == item).unwrap() as u64
    }

    fn members(&self, key: u64) -> Vec<&Item> {
        self.group
            .as_ref()
            .unwrap()
            .tree
            .members(key)
            .iter()
            .map(|&i| &self.items[i as usize])
            .collect()
    }

    // Dock keys index the local item list. Compact both together after a
    // close or when omitting plugins from the saved layout.
    fn retain(&mut self, keep: impl Fn(&Item) -> bool) {
        let mut ids = HashMap::new();
        let mut old = 0;
        self.items.retain(|v| {
            let yes = keep(v);
            if yes {
                ids.insert(old, ids.len() as u64);
            }
            old += 1;
            yes
        });
        self.group = self
            .group
            .take()
            .and_then(|g| g.retain(&mut ids.keys().copied().collect()));
        if let Some(g) = &mut self.group {
            g.remap(&ids);
        }
    }

    pub(super) fn remove(&mut self, item: &Item) {
        self.retain(|other| other != item);
    }

    fn activate(&mut self, key: u64) {
        let group = self.group.as_mut().unwrap();
        group.tree.activate(key);
        group.selected = key;
    }

    pub(super) fn select(&mut self, item: Item) {
        if self.items.contains(&item) {
            self.activate(self.index(&item));
        } else {
            self.insert(item, None);
        }
    }

    fn insert(&mut self, item: Item, split: Option<(Axis, bool)>) {
        let id = self.items.len() as u64;
        self.items.push(item);
        if let Some(g) = &mut self.group {
            if let Some((axis, before)) = split {
                g.tree.split(g.selected, id, axis, before);
            } else {
                g.tree.stack(g.selected, id);
            }
            g.selected = id;
        } else {
            self.group = Some(Group::new(id));
        }
    }
}
pub(super) struct Docks {
    pub project: PathBuf,
    pub slots: [Dock; 3],
    reopen: Option<PathBuf>,
    pub(super) views: Option<Entity<Views>>,
    files_focus: gpui::FocusHandle,
    following: Option<follow::Subscription>,
    pub(super) initial_folder: Option<crate::views::Follow>,
    pub(super) linked: Option<(u64, gpui::WeakEntity<crate::Client>)>,
    pub(super) plugins: HashMap<String, Entity<PluginView>>,
}

impl Docks {
    pub fn new(project: PathBuf, files_focus: gpui::FocusHandle) -> Self {
        Self {
            project,
            reopen: None,
            slots: EDGES.map(|side| Dock::new(side.default_size(None))),
            views: None,
            files_focus,
            following: None,
            initial_folder: None,
            linked: None,
            plugins: HashMap::new(),
        }
    }
    pub(super) fn check_reset(&self, cx: &gpui::App) -> anyhow::Result<()> {
        if let Some(views) = &self.views {
            let views = views.read(cx);
            anyhow::ensure!(
                !views.busy(),
                tr("Finish the current operation before resetting the layout.")
            );
            anyhow::ensure!(
                !views.editor_protected(cx),
                tr("Save or discard your edits first.")
            );
        }
        Ok(())
    }

    pub fn edge(&self, item: &Item) -> Option<Side> {
        EDGES
            .into_iter()
            .find(|&side| self.slots[side as usize].items.contains(item))
    }
    pub fn display(&mut self, item: Item) -> Side {
        let side = self.edge(&item).unwrap_or_else(|| {
            let side = item.edge();
            if matches!(item, Item::Sessions | Item::Inbox) {
                let slot = &mut self.slots[side as usize];
                slot.size = slot.size.max(side.default_size(Some(&item)));
            }
            side
        });
        self.slots[side as usize].select(item);
        side
    }
}

// Remember local views only. Reopening a window never runs a saved plugin.
#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Snapshot {
    slots: [SavedDock; 3],
    root: PathBuf,
    file: Option<PathBuf>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct SavedDock {
    size: f32,
    items: Vec<Item>,
    selected: Option<Item>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tree: Option<Tile>,
}

impl Docks {
    pub(super) fn snapshot(&self, cx: &gpui::App, editor_local: bool) -> Snapshot {
        let views = self.views.as_ref().map(|v| v.read(cx));

        Snapshot {
            slots: self.slots.each_ref().map(|dock| {
                let mut local = Dock {
                    size: dock.size,
                    items: dock.items.clone(),
                    group: dock.group.clone(),
                };
                local.retain(|v| !matches!(v, Item::Plugin(_)));
                SavedDock {
                    size: local.size,
                    selected: local.active().cloned(),
                    items: local.items,
                    tree: local.group.map(|g| g.tree),
                }
            }),
            root: views
                .map_or(self.project.as_path(), |v| v.root())
                .to_owned(),
            file: (editor_local || self.edge(&Item::Builtin(Kind::Editor)).is_some())
                .then(|| {
                    views
                        .and_then(|v| v.file().map(PathBuf::from))
                        .or_else(|| self.reopen.clone())
                })
                .flatten(),
        }
    }
}

impl Tabs {
    pub(super) fn restore_docks(&mut self, snapshot: Snapshot) {
        // Previews and transfers refuse paths through symlinks.
        let root = snapshot
            .root
            .canonicalize()
            .unwrap_or_else(|_| snapshot.root.clone());
        self.docks.reopen = snapshot
            .file
            .map(|file| match file.strip_prefix(&snapshot.root) {
                Ok(rest) => root.join(rest),
                Err(_) => file,
            });
        self.docks.project = root;
        for (side, saved) in EDGES.into_iter().zip(snapshot.slots) {
            for item in saved.items {
                if self.docks.edge(&item).is_none() {
                    self.docks.slots[side as usize].select(item);
                }
            }
            let slot = &mut self.docks.slots[side as usize];
            if !slot.items.is_empty() {
                let selected = slot
                    .items
                    .iter()
                    .position(|v| Some(v) == saved.selected.as_ref())
                    .unwrap_or(0) as u64;
                let mut keys = (0..slot.items.len() as u64).collect();
                if let Some(tree) = saved.tree.and_then(|tree| tree.retain(&mut keys))
                    && keys.is_empty()
                {
                    slot.group.as_mut().unwrap().tree = tree;
                }
                slot.activate(selected);
            }
            slot.size = saved.size;
        }
    }

    pub(super) fn prepare_files(&mut self, item: &Item, cx: &gpui::App) {
        if item == &Item::Builtin(Kind::Files)
            && self.docks.edge(item).is_none()
            && self.tool_id(item).is_none()
        {
            self.docks.initial_folder = match self.active_page() {
                Some((key, p)) if self.launchers.is_some() && p.read(cx).route.host().is_none() => {
                    Some(crate::views::Follow::Session(*key))
                }
                // An explicit socket can be forwarded. Keep its local project
                // directory and never look up a remote PID on this machine.
                Some(_) => None,
                None => Some(crate::views::Follow::Fixed),
            };
        }
    }

    pub(super) fn add_sidebar(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.launcher = Default::default();
        cx.notify();
        self.prepare_files(&Item::Builtin(Kind::Files), cx);
        if self.default_sidebar() {
            self.show_dock(Side::Left, w, cx);
        }
    }

    pub(super) fn open_tool(&mut self, item: Item, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(key) = self.tool_id(&item) {
            self.panel = None;
            self.select_view(key, w, cx);
        } else {
            let side = self.docks.display(item);
            self.show_dock(side, w, cx);
        }
    }

    // The launcher moves one requested tool. A pin on a pane moves its
    // entire tool stack, including the selected tab.
    pub(super) fn place_fixed(
        &mut self,
        item: Item,
        side: Side,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.launcher = Default::default();
        if !self.can_move_view(cx) {
            return;
        }
        if let Some(key) = self.tool_id(&item) {
            self.tools.remove(&key);
            self.remove_pages(&std::collections::HashSet::from([key]), w, cx);
        }
        self.move_view(item, side);
        self.show_dock(side, w, cx);
    }

    pub(super) fn dock_target(
        &self,
        side: Side,
        key: u64,
        item: &Item,
        split: Option<(Axis, bool)>,
    ) -> Option<Item> {
        let slot = &self.docks.slots[side as usize];
        let members = slot.members(key);
        if members.contains(&item) {
            split?;
            return members.into_iter().find(|other| *other != item).cloned();
        }
        Some(slot.items[key as usize].clone())
    }

    pub(super) fn drop_tool(
        &mut self,
        side: Side,
        item: Item,
        anchor: Item,
        split: Option<(Axis, bool)>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_move_view(cx) {
            return;
        }
        if let Some(from) = self.docks.edge(&item) {
            self.docks.slots[from as usize].remove(&item);
        } else if let Some(key) = self.tool_id(&item) {
            self.tools.remove(&key);
            self.remove_pages(&std::collections::HashSet::from([key]), w, cx);
        }
        let dock = &mut self.docks.slots[side as usize];
        dock.select(anchor);
        dock.insert(item, split);
        if let Some((axis, _)) = split
            && axis == side.axis()
        {
            dock.size = dock
                .size
                .max(if axis == Axis::Across { 560. } else { 360. });
        }
        self.show_dock(side, w, cx);
    }

    pub(super) fn pin_tool(
        &mut self,
        key: u64,
        side: Side,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(group) = self.groups.iter().find(|g| g.tree.contains(key)) else {
            return;
        };
        let keys = group.tree.members(key);
        if !keys.iter().all(|id| self.tools.contains_key(id)) {
            if let Some(item) = self.tools.get(&key).cloned() {
                self.place_fixed(item, side, w, cx);
            }
            return;
        }
        let Some(selected) = self.tools.get(&key).cloned() else {
            return;
        };
        let remove = keys.iter().copied().collect();
        let items: Vec<_> = keys.iter().filter_map(|k| self.tools.remove(k)).collect();
        self.remove_pages(&remove, w, cx);
        for item in items {
            self.move_view(item, side);
        }
        self.docks.slots[side as usize].select(selected);
        self.show_dock(side, w, cx);
    }

    pub(super) fn unpin(&mut self, side: Side, w: &mut Window, cx: &mut Context<Self>) {
        let slot = &mut self.docks.slots[side as usize];
        let Some(g) = slot.group.as_ref() else { return };
        let size = slot.size;
        let members = g.tree.members(g.selected);
        let selected = members.iter().position(|&i| i == g.selected).unwrap();
        let items: Vec<_> = slot.members(g.selected).into_iter().cloned().collect();
        slot.retain(|item| !items.contains(item));
        let mut keys = Vec::new();
        for item in items {
            self.next_key += 1;
            self.tools.insert(self.next_key, item);
            keys.push(self.next_key);
        }
        let key = keys[selected];
        let pane = if keys.len() == 1 {
            Tile::Pane(key)
        } else {
            Tile::Stack {
                tabs: keys,
                selected: key,
            }
        };
        if let Some(group) = self.groups.get_mut(self.group) {
            let axis = side.axis();
            let span = (Rect::from_window(w.viewport_size()).length(axis) - GAP).max(1.);
            let fraction = (size / span).clamp(0.1, 0.9);
            let rest = std::mem::replace(&mut group.tree, Tile::Pane(key));
            let (fraction, panes) = if side == Side::Left {
                (fraction, [pane, rest])
            } else {
                (1. - fraction, [rest, pane])
            };
            group.tree = Tile::Split {
                axis,
                fraction,
                panes: Box::new(panes),
            };
        } else {
            self.groups.push(Group {
                tree: pane,
                ..Group::new(key)
            });
        }
        self.zoomed = None;
        self.select_view(key, w, cx);
    }

    pub(super) fn tool_id(&self, item: &Item) -> Option<u64> {
        self.tools
            .iter()
            .find_map(|(&k, v)| (v == item).then_some(k))
    }

    pub(super) fn tool_visible(&self, item: &Item) -> bool {
        self.docks
            .slots
            .iter()
            .any(|slot| slot.visible().any(|v| v == item))
            || self.local_visible().any(|v| v == item)
    }

    fn local_visible(&self) -> impl Iterator<Item = &Item> {
        self.tools.iter().filter_map(|(&key, item)| {
            self.groups
                .get(self.group)
                .filter(|g| g.tree.visible(key) && self.zoomed.is_none_or(|z| z == key))
                .map(|_| item)
        })
    }

    pub(super) fn tool_composing(&self, cx: &gpui::App) -> bool {
        self.sessions_composing(cx)
            || self.docks.views.as_ref().is_some_and(|v| {
                v.read(cx).address_composing(cx) || v.read(cx).editor_composing(cx)
            })
    }

    pub(super) fn default_sidebar(&mut self) -> bool {
        let missing = |item: &Item| self.docks.edge(item).is_none() && self.tool_id(item).is_none();
        let files = Item::Builtin(Kind::Files);
        let add_sessions = missing(&Item::Sessions);
        let add_files = missing(&files);
        if add_files {
            self.docks.display(files.clone());
        }
        if add_sessions {
            self.display_sessions();
        }
        if add_files && add_sessions {
            self.docks.display(files);
        }
        add_sessions || add_files
    }

    pub(super) fn display_sessions(&mut self) {
        self.docks.display(Item::Sessions);
    }

    pub(super) fn sessions_visible(&self) -> bool {
        self.tool_visible(&Item::Sessions)
    }

    pub(super) fn remove_sessions_view(&mut self) {
        if let Some(side) = self.docks.edge(&Item::Sessions) {
            self.docks.slots[side as usize].remove(&Item::Sessions);
        }
    }

    pub(super) fn open_plugin_view(
        &mut self,
        name: String,
        path: PathBuf,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.docks
            .plugins
            .entry(name.clone())
            .or_insert_with(|| cx.new(|cx| PluginView::new(path, self.docks.project.clone(), cx)));
        self.open_tool(Item::Plugin(name), w, cx);
    }
    pub(super) fn move_dock(
        &mut self,
        from: Side,
        to: Side,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(item) = self.docks.slots[from as usize].active().cloned() {
            self.place_fixed(item, to, w, cx);
        }
    }

    fn move_view(&mut self, item: Item, to: Side) {
        if let Some(from) = self.docks.edge(&item)
            && from != to
        {
            self.docks.slots[from as usize].remove(&item);
        }
        let slot = &mut self.docks.slots[to as usize];
        if slot.items.is_empty() || item == Item::Sessions {
            slot.size = slot.size.max(to.default_size(Some(&item)));
        }
        slot.select(item);
    }
    fn change_dock(&mut self, change: Change, w: &mut Window, cx: &mut Context<Self>) {
        // Keep the dock tabs in place until the pending click is confirmed or canceled.
        if self
            .active_page()
            .is_some_and(|(_, page)| page.read(cx).handoff.is_some())
        {
            return;
        }
        let side = match change {
            Change::Select(side, i) => {
                let dock = &mut self.docks.slots[side as usize];
                dock.activate(i as u64);
                side
            }
            Change::Close(side, i) => {
                let view = self.docks.slots[side as usize].items[i].clone();
                if view == Item::Builtin(Kind::Editor) && self.unsaved_editor(cx) {
                    return self.ask_save(w, cx, move |tabs, w, cx| {
                        tabs.discard_editor(cx);
                        tabs.change_dock(Change::Close(side, i), w, cx);
                    });
                }
                let dock = &mut self.docks.slots[side as usize];
                if let Item::Plugin(name) = &view {
                    self.docks.plugins.remove(name);
                }
                dock.remove(&view);
                side
            }
        };
        self.show_dock(side, w, cx);
    }
    pub(super) fn ensure_views(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Entity<Views> {
        if self.docks.views.is_none() {
            let views = cx.new(|cx| Views::new(self.docks.project.clone(), cx));
            cx.observe(&views, |tabs, views, cx| {
                tabs.sync_follow(&views, cx);
                cx.notify();
            })
            .detach();
            cx.subscribe_in(&views, w, |tabs, _, _: &ReturnFocus, w, cx| {
                if tabs.panel.is_none() {
                    tabs.show(w, cx);
                }
            })
            .detach();
            cx.subscribe_in(&views, w, |tabs, _, cd: &Cd, w, cx| {
                tabs.change_terminal_directory(&cd.0, w, cx)
            })
            .detach();
            cx.subscribe_in(&views, w, |tabs, views, _: &CloseDocument, w, cx| {
                if tabs.panel.is_none() {
                    let views = views.clone();
                    tabs.ask_save_document(w, cx, move |tabs, w, cx| {
                        views.update(cx, |v, cx| v.close_document(cx));
                        tabs.open_tool(Item::Builtin(Kind::Editor), w, cx);
                    });
                }
            })
            .detach();
            cx.subscribe_in(&views, w, |tabs, _, file: &crate::views::Related, w, cx| {
                if tabs.panel.is_none() {
                    tabs.open_project(Some(file.0.clone()), w, cx);
                }
            })
            .detach();
            cx.subscribe_in(&views, w, |tabs, _, kind: &Kind, w, cx| {
                if tabs.panel.is_some() {
                    return;
                }
                tabs.open_tool(Item::Builtin(*kind), w, cx);
            })
            .detach();
            if let Some(file) = self.docks.reopen.take() {
                views.update(cx, |v, cx| v.restore_file(file, cx));
            }
            self.docks.views = Some(views);
        }
        self.docks.views.clone().unwrap()
    }

    pub(super) fn visible_views(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.sync_board(cx);
        let visible: Vec<_> = self
            .docks
            .slots
            .iter()
            .flat_map(Dock::visible)
            .chain(self.local_visible())
            .filter_map(|s| match s {
                Item::Builtin(k) => Some(*k),
                _ => None,
            })
            .collect();
        if !visible.is_empty() {
            self.ensure_views(w, cx);
        }
        if let Some(views) = &self.docks.views {
            views.update(cx, |v, cx| {
                if visible.contains(&Kind::Files)
                    && let Some(mode) = self.docks.initial_folder.take()
                {
                    v.follow = mode;
                    if mode == crate::views::Follow::Fixed {
                        v.follow_directory(Ok(PathBuf::from("/")), cx);
                    }
                }
                v.terminals = self
                    .pages
                    .iter()
                    .filter_map(|(key, page)| {
                        let page = page.read(cx);
                        (self.launchers.is_some() && page.route.host().is_none())
                            .then_some((*key, page.view.id))
                    })
                    .collect();
                if let Some((id, page)) = &self.docks.linked
                    && let Some(page) = page.upgrade()
                {
                    v.terminals.push((*id, page.read(cx).view.id));
                }
                v.set_visible(&visible, cx);
            });
        }
    }

    pub(super) fn render_dock(
        &self,
        side: Side,
        key: u64,
        rect: Rect,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let dock = &self.docks.slots[side as usize];
        let item = &dock.items[key as usize];
        let ui = crate::theme::Theme::get(cx).ui();
        let items = dock.members(key);
        let selected = items.iter().position(|v| *v == item).unwrap();
        let id = (side as u64) << 32 | key;
        let scroll = w.use_keyed_state(("dock-scroll", id), cx, |_, _| {
            let scroll = gpui::ScrollHandle::new();
            scroll.scroll_to_item(selected);
            scroll
        });
        let header = self.tool_header(Some(side), items, selected, scroll.read(cx), cx);
        let root = rect
            .element()
            .id(("dock", id))
            .flex()
            .flex_col()
            .text_color(rgb(ui.text))
            .text_size(crate::theme::pane_text(cx))
            .line_height(px(22.))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .child(header);
        root.child(self.render_tool(item, rect, cx))
            .when(cx.has_active_drag(), |root| {
                root.child(self.dock_drop_area(side, key, rect, cx))
            })
    }

    fn close_tool(
        &mut self,
        side: Option<Side>,
        key: Option<u64>,
        i: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(side) = side {
            self.change_dock(Change::Close(side, i), w, cx);
        } else if let Some(id) = key {
            self.choose_action(Action::Close(Close::Pane(id)), w, cx);
        }
    }

    pub(super) fn tool_header(
        &self,
        side: Option<Side>,
        items: Vec<&Item>,
        selected: usize,
        scroll: &gpui::ScrollHandle,
        cx: &Context<Self>,
    ) -> Div {
        let ui = crate::theme::Theme::get(cx).ui();
        let mut tabs = div()
            .id(("dock-tabs", side.map_or(3, |s| s as usize)))
            .flex()
            .flex_1()
            .min_w_0()
            .overflow_x_scroll()
            .track_scroll(scroll)
            .font(crate::fonts::Face::Pane.current(cx))
            .text_size(crate::theme::pane_text(cx));
        let index = |i| side.map_or(i, |s| self.docks.slots[s as usize].index(items[i]) as usize);
        let active = index(selected);
        for (pos, v) in items.iter().copied().enumerate() {
            let i = index(pos);
            let key = self.tool_id(v);
            let source = key.map_or_else(
                || super::pane_drag::Source::Pinned(v.clone()),
                super::pane_drag::Source::View,
            );
            let title = gpui::SharedString::from(v.title().to_owned());
            tabs = tabs.child(super::pane_drag::draggable(
                div()
                    .id(("view", i))
                    .px_2()
                    .flex_none()
                    .h(px(STRIP))
                    .flex()
                    .items_center()
                    .max_w(px(130.))
                    .text_color(rgb(if items.len() == 1 { ui.text } else { ui.muted }))
                    .cursor_grab()
                    .tooltip(tip(super::pane_drag::drag_hint(&title)))
                    .child(div().min_w_0().truncate().child(title))
                    .when(items.len() > 1 && selected == pos, |s| {
                        s.bg(rgb(ui.selected))
                            .border_b_2()
                            .border_color(rgb(ui.accent))
                            .text_color(rgb(ui.text))
                    })
                    .hover(move |s| s.bg(rgb(ui.hover)).text_color(rgb(ui.text)))
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |tabs, _, w, cx| {
                            w.prevent_default();
                            tabs.close_tool(side, key, i, w, cx)
                        }),
                    )
                    .on_click(cx.listener(move |tabs, _, w, cx| {
                        if let Some(side) = side {
                            tabs.change_dock(Change::Select(side, i), w, cx);
                        } else if let Some(id) = key {
                            tabs.choose_action(Action::Select(id), w, cx);
                        }
                    })),
                source,
                v.title().to_string(),
            ));
        }
        let button = |icon: gpui::Div, label: &'static str| {
            div()
                .id(label)
                .role(gpui::Role::Button)
                .aria_label(tr(label))
                .flex_none()
                .size(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .rounded_md()
                .tooltip(tip(tr(label)))
                .child(icon)
                .hover(move |s| {
                    if label == "Close view" {
                        s.bg(rgb(0x803945)).text_color(rgb(0xffffff))
                    } else {
                        s.bg(rgb(ui.hover))
                    }
                })
        };
        let header = div()
            .h(px(STRIP))
            .flex_none()
            .px_1()
            .flex()
            .items_center()
            .bg(rgb(ui.panel))
            .when_some(side, |h, s| {
                h.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |t, ev: &gpui::MouseDownEvent, w, cx| {
                        w.prevent_default();
                        cx.stop_propagation();
                        t.docks.slots[s as usize].activate(active as u64);
                        t.dock_menu(s, ev.position, w, cx);
                    }),
                )
            })
            .child(tabs);
        let item = items[selected];
        let key = self.tool_id(item);
        let pin = if side.is_some() {
            "Unpin pane"
        } else {
            "Pin pane to window"
        };
        let action = if let Some(side) = side {
            Action::Unpin(side)
        } else {
            let id = key.unwrap();
            let side = match &self.groups[self.group].tree {
                Tile::Split {
                    axis: Axis::Across,
                    panes,
                    ..
                } => {
                    if panes[0].visible(id) {
                        Side::Left
                    } else {
                        Side::Right
                    }
                }
                Tile::Split {
                    axis: Axis::Down,
                    panes,
                    ..
                } if panes[1].visible(id) => Side::Bottom,
                _ => item.edge(),
            };
            Action::Pin(id, side)
        };
        header
            .child(
                button(crate::icon!("pin", 15.), pin)
                    .aria_toggled(side.is_some().into())
                    .text_color(rgb(if side.is_some() { ui.link } else { ui.muted }))
                    .on_click(cx.listener(move |t, _, w, cx| {
                        if let Some(s) = side {
                            t.docks.slots[s as usize].activate(active as u64);
                        }
                        t.choose_action(action.clone(), w, cx);
                    })),
            )
            .child(
                button(crate::icon!("x", 16.), "Close view").on_click(
                    cx.listener(move |t, _, w, cx| t.close_tool(side, key, active, w, cx)),
                ),
            )
    }

    pub(super) fn render_tool(
        &self,
        item: &Item,
        rect: Rect,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let prefs = cx.global::<crate::theme::Preferences>();
        let theme = prefs.colors();
        let background = match item {
            Item::Sessions => Some(theme.status),
            Item::Builtin(_) => None,
            Item::Inbox | Item::Plugin(_) => Some(theme.background),
        };
        let root = div()
            .id("tool-body")
            .font(crate::fonts::Face::Pane.font(prefs))
            .text_size(crate::theme::pane_text(cx))
            .line_height(crate::theme::pane_text(cx) + px(4.))
            .when_some(background, |d, color| d.bg(prefs.pane_background(color.0)))
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden();
        let body = div().flex_1().min_h_0().min_w_0().overflow_hidden();
        let body = match item {
            Item::Inbox => body.child(self.render_inbox(cx)),
            Item::Sessions => body.child(self.render_sessions(rect, cx)),
            Item::Plugin(name) => body.child(self.docks.plugins[name].clone()),
            Item::Builtin(kind) => body.child(
                self.docks
                    .views
                    .as_ref()
                    .unwrap()
                    .update(cx, |v, cx| v.render_view(*kind, cx)),
            ),
        };
        root.when(matches!(item, Item::Builtin(Kind::Files)), |root| {
            root.track_focus(&self.docks.files_focus)
                .capture_any_mouse_down(cx.listener(|tabs, _, w, cx| {
                    w.focus(&tabs.docks.files_focus, cx);
                }))
        })
        .child(body)
    }

    pub(super) fn show_dock(&mut self, side: Side, w: &mut Window, cx: &mut Context<Self>) {
        self.show(w, cx);
        if let Some(item) = self.docks.slots[side as usize].active() {
            self.focus_tool(item, w, cx);
        }
    }

    pub(super) fn focus_tool(&self, item: &Item, w: &mut Window, cx: &mut Context<Self>) {
        match item {
            Item::Sessions => self.focus_sessions(w, cx),
            Item::Builtin(Kind::Files) => w.focus(&self.docks.files_focus, cx),
            Item::Builtin(kind @ Kind::Editor) => {
                if let Some(focus) = self
                    .docks
                    .views
                    .as_ref()
                    .and_then(|v| v.read(cx).editor_focus(*kind))
                {
                    w.focus(&focus, cx);
                }
            }
            _ if self.tool_id(item).is_some() => w.focus(&self.panel_focus, cx),
            _ => {}
        }
    }

    pub(super) fn discard_editor(&self, cx: &mut Context<Self>) {
        if let Some(views) = &self.docks.views {
            views.update(cx, |v, cx| v.discard_editor(cx));
        }
    }

    /// Give a canceled copy time to remove its partial files. A hung network
    /// filesystem must not keep the window open.
    pub(super) fn stop_transfer(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(views) = self.docks.views.clone().filter(|v| v.read(cx).busy()) else {
            return false;
        };
        views.update(cx, |v, cx| v.cancel_transfer(cx));
        self.present(Panel::Closing, w, cx);
        cx.spawn_in(w, async move |this, cx| {
            for _ in 0..60 {
                if !this
                    .update(cx, |_, cx| views.read(cx).busy())
                    .unwrap_or(false)
                {
                    break;
                }
                async_io::Timer::after(std::time::Duration::from_millis(50)).await;
            }
            let _ = this.update_in(cx, |_, w, _| w.remove_window());
        })
        .detach();
        true
    }
}
