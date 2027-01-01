//! Docks belong to a window. A view has one owner even if the user moves
//! it between edges.
mod arrange;
mod follow;
mod host;
mod incoming;
mod instances;
mod opening;

pub(super) use arrange::Spot;
pub(super) use incoming::Incoming;

use super::{
    Action, Close, Panel, Tabs,
    dialog::{Dialog, Outcome, Prompt},
    layout::{Axis, GAP, Group, Rect, STRIP, Tile},
    tip,
    unsaved::{Going, Work},
};
use crate::{
    dock_plugin::PluginView,
    i18n::{msg, tr},
    platform::files,
    views::{Cd, CloseDocument, Kind, ReturnFocus, Views, host::HostView, relocated},
};
use gpui::{Context, Div, Entity, MouseButton, Window, div, prelude::*, px, rgb};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Side {
    Left,
    Right,
    Bottom,
}
pub const EDGES: [Side; 3] = [Side::Left, Side::Right, Side::Bottom];

enum Change {
    Select(Side, Item),
    Close(Side, Item),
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
            (Self::Left | Self::Right, Some(Item::Builtin(Kind::Editor | Kind::Git, _))) => 460.,
            (Self::Right, _) => 360.,
            (Self::Left, _) => 220.,
            (Self::Bottom, _) => 260.,
        }
    }
}
#[derive(Clone, PartialEq, Eq, Hash, Debug, serde::Serialize)]
pub(super) enum Item {
    #[serde(rename = "SessionPane")]
    Sessions(u64),
    #[serde(rename = "Tool")]
    Builtin(Kind, u64),
    #[serde(skip)]
    Plugin(String),
    /// Files on the host of an SSH session, with the destination.
    #[serde(skip)]
    Host(u64, std::sync::Arc<str>),
    /// A saved agent pane before its program starts again.
    #[serde(skip)]
    Agent(u64, std::sync::Arc<super::resume::Sleeping>),
}
// The published dev.6 layout identifies the same tool in the tab list and
// the selected slot by name. Give both references the same instance ID.
#[derive(serde::Deserialize)]
enum StoredItem {
    Sessions,
    Builtin(Kind),
    /// A pane until 1.0.0-alpha.1. A layout opens without it.
    Inbox,
    SessionPane(u64),
    Tool(Kind, u64),
}

impl StoredItem {
    fn item(self) -> Option<Item> {
        Some(match self {
            Self::Sessions => Item::Sessions(0),
            Self::Builtin(k) => Item::Builtin(k, k as u64 + 1),
            Self::Inbox => return None,
            Self::SessionPane(id) => Item::Sessions(id),
            Self::Tool(k, id) => Item::Builtin(k, id),
        })
    }
}

/// Read the tools in tabs of a saved layout.
pub(super) fn stored_tools<'de, D: serde::Deserializer<'de>>(
    from: D,
) -> Result<Vec<(u64, Item)>, D::Error> {
    let tools: Vec<(u64, StoredItem)> = serde::Deserialize::deserialize(from)?;
    let tools = tools.into_iter();
    Ok(tools
        .filter_map(|(id, item)| Some((id, item.item()?)))
        .collect())
}

impl Item {
    pub(super) fn title(&self) -> String {
        match self {
            Self::Builtin(Kind::Files, _) => tr("Files").into(),
            Self::Builtin(Kind::Editor, _) => tr("Editor").into(),
            Self::Builtin(Kind::Git, _) => tr("Git").into(),
            Self::Sessions(_) => tr("Sessions").into(),
            Self::Plugin(name) => name.clone(),
            Self::Host(_, host) => msg("Files on {}", &[host]),
            Self::Agent(_, saved) => saved.title.to_string(),
        }
    }

    /// Whether a saved layout or a tab that opens again can have it. That never
    /// runs a plugin or connects to a host.
    pub(super) fn returns(&self) -> bool {
        !matches!(self, Self::Plugin(_) | Self::Host(..))
    }

    fn edge(&self) -> Side {
        match self {
            Self::Sessions(_) | Self::Builtin(Kind::Files | Kind::Editor, _) | Self::Host(..) => {
                Side::Left
            }
            Self::Builtin(Kind::Git, _) => Side::Bottom,
            _ => Side::Right,
        }
    }

    fn is_editor(&self) -> bool {
        matches!(self, Self::Builtin(Kind::Editor, _))
    }
}
#[derive(Clone)]
pub(super) struct Dock {
    side: Side,
    pub size: f32,
    /// The width without the Editor that opened beside the other tools. The
    /// dock returns to it when the Editor leaves.
    tools: Option<f32>,
    /// The width of the last Editor in the left dock, for the next one.
    editor: Option<f32>,
    items: Vec<Item>,
    pub(super) group: Option<Group>,
}
impl Dock {
    fn new(side: Side) -> Self {
        Self {
            side,
            size: side.default_size(None),
            tools: None,
            editor: None,
            items: vec![],
            group: None,
        }
    }

    pub(super) fn side(&self) -> Side {
        self.side
    }

    pub(super) fn len(&self) -> usize {
        self.items.len()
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

    /// The visible views, the active one last. Select them again to keep them
    /// in front of views that were added since.
    fn shown(&self) -> Vec<Item> {
        self.visible().chain(self.active()).cloned().collect()
    }

    /// The present key of a view. One from the last drawn frame can be gone.
    pub(super) fn key(&self, item: &Item) -> Option<u64> {
        let i = self.items.iter().position(|v| v == item)?;
        Some(i as u64)
    }

    fn index(&self, item: &Item) -> u64 {
        self.key(item).unwrap()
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
        let tools = self.tools_width();
        let rest = self.extent(Axis::Across, &keep);
        let editor = self
            .tools
            .map(|_| self.extent(Axis::Across, Item::is_editor));
        let had_editor = self.items.iter().any(Item::is_editor);
        let closes_tool = self.items.iter().any(|v| !v.is_editor() && !keep(v));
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
        let Some(tools) = tools else { return };
        if !self.items.iter().any(Item::is_editor) {
            if had_editor {
                self.size = tools;
                self.tools = None;
                self.editor = editor.or(self.editor);
            }
        } else if closes_tool && self.items.iter().all(Item::is_editor) {
            self.size = rest;
            self.tools = Some(tools);
        }
    }

    /// The width that the left dock has for its tools without an Editor. A
    /// layout of an older version knows only their present width.
    fn tools_width(&self) -> Option<f32> {
        let tool = |item: &Item| !item.is_editor();
        self.tools.or_else(|| {
            (self.side == Side::Left && self.items.iter().any(tool))
                .then(|| self.extent(Axis::Across, tool))
        })
    }

    /// The length of the stacks that hold one of these views.
    fn extent(&self, axis: Axis, of: impl Fn(&Item) -> bool) -> f32 {
        self.stacks_with(of)
            .map(|r| match axis {
                Axis::Across => (r.x, r.x + r.w),
                Axis::Down => (r.y, r.y + r.h),
            })
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
            .map_or(self.size, |(start, end)| end - start)
    }

    /// Whether the other tools stand side by side without the Editor.
    fn tool_columns(&self) -> bool {
        let tools = self.items.iter().enumerate();
        let tools = tools.filter(|(_, item)| !item.is_editor());
        let mut tools = tools.map(|(i, _)| i as u64).collect();
        let tree = self.group.as_ref().map(|group| group.tree.clone());
        tree.and_then(|tree| tree.retain(&mut tools))
            .is_some_and(|tree| tree.splits(Axis::Across))
    }

    /// The places of the stacks that hold one of these views.
    fn stacks_with(&self, of: impl Fn(&Item) -> bool) -> impl Iterator<Item = Rect> {
        let mut leaves = Vec::new();
        if let Some(group) = &self.group {
            let area = Rect {
                w: self.size,
                h: self.size,
                ..Rect::default()
            };
            group.tree.arrange(area, &mut leaves, &mut Vec::new());
        }
        leaves
            .into_iter()
            .filter(move |(key, _)| self.members(*key).into_iter().any(&of))
            .map(|(_, rect)| rect)
    }

    pub(super) fn remove(&mut self, item: &Item) {
        self.retain(|other| other != item);
    }

    fn activate(&mut self, key: u64) {
        let group = self.group.as_mut().unwrap();
        group.tree.activate(key);
        group.selected = key;
    }

    /// Select a view of the last drawn frame, unless it is gone.
    fn select_drawn(&mut self, item: &Item) -> bool {
        let key = self.key(item);
        if let Some(key) = key {
            self.activate(key);
        }
        key.is_some()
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

    /// Add a new view. In the left dock, the Editor and the other tools stay
    /// side by side, `Files | Editor`, and keep their widths.
    fn add(&mut self, item: Item) {
        let left = self.side == Side::Left;
        let editor = item.is_editor();
        let peer = |v: &&Item| v.is_editor() == editor;
        let shown = self.active().filter(peer);
        let shown = shown.or_else(|| self.visible().find(peer));
        let peer = shown.or_else(|| self.items.iter().find(peer)).cloned();
        let usual = self.editor.unwrap_or(self.side.default_size(Some(&item)));
        if !left || self.group.is_none() {
            if left && editor {
                self.tools = Some(self.size);
                self.size = usual;
            }
            self.insert(item, None);
        } else if let Some(peer) = peer {
            self.select(peer);
            self.insert(item, None);
        } else {
            let (tools, width) = if editor {
                (self.size, usual)
            } else {
                let tools = self.tools.unwrap_or(self.side.default_size(None));
                (tools, self.size)
            };
            // The tree draws whole pixels. The rest would move to the Editor each time.
            let tools = tools.round();
            self.tools = Some(tools);
            self.size = tools + GAP + width;
            let id = self.items.len() as u64;
            self.items.push(item);
            let group = self.group.as_mut().unwrap();
            group.tree.split_root(id, Axis::Across, !editor);
            group.tree.divide(tools / (tools + width));
            group.selected = id;
        }
    }

    /// Put a view into the stack of another one or split that stack.
    fn place(&mut self, item: Item, anchor: Item, split: Option<(Axis, bool)>) {
        let across = split.is_some_and(|(axis, _)| axis == Axis::Across);
        if across && item.is_editor() {
            self.tools = self.tools_width();
        }
        let columns = self.tool_columns();
        self.select(anchor);
        self.insert(item, split);
        if (across || !columns) && self.tool_columns() {
            // They need this room also without the Editor.
            self.tools = self.tools.map(|width| width.max(560.));
        }
        if split.is_some_and(|(axis, _)| axis == self.side.axis()) {
            self.size = self.size.max(if across { 560. } else { 360. });
        }
    }

    /// Put a closed view back where it was in `old`. The dock had this size
    /// after the view closed.
    pub(super) fn put_back(&mut self, item: Item, old: &Self, size: f32) {
        let peer = |dock: &Self| {
            let mut others = dock.items.iter().filter(|other| **other != item);
            others.any(|other| other.is_editor() == item.is_editor())
        };
        if self.items.is_empty() {
            (self.size, self.tools) = (old.size, old.tools);
            return self.insert(item, None);
        }
        // Another Editor, or another tool beside it, can have the room by now.
        let taken = self.side == Side::Left && peer(self) && !peer(old);
        // Views that are gone get keys that nothing has here.
        let key = |i: u64, view| {
            let now = self.items.iter().position(|other| other == view);
            now.map_or(u64::MAX - i, |now| now as u64)
        };
        let keys = (0..).zip(&old.items).map(|(i, view)| (i, key(i, view)));
        let keys: HashMap<_, _> = keys.collect();
        let (from, to) = (keys[&old.index(&item)], self.items.len() as u64);
        let mut tree = old.group.as_ref().unwrap().tree.clone();
        tree.remap(&keys);
        let group = self.group.as_mut().unwrap();
        if taken || !group.tree.put_back(from, &tree) {
            return self.add(item);
        }
        group.tree.swap(from, to);
        group.selected = to;
        self.items.push(item);
        self.tools = self.tools.or(old.tools.map(|_| self.size));
        self.size = if old.size < size {
            old.size
        } else {
            self.size + old.size - size
        };
    }

    /// The tool to the left of an Editor that has the other side of the left dock.
    fn beside_editor(&self) -> Option<&Item> {
        let Tile::Split { axis, panes, .. } = &self.group.as_ref()?.tree else {
            return None;
        };
        if self.side != Side::Left || *axis != Axis::Across {
            return None;
        }
        let editors = |tile: &Tile| {
            let mut all = true;
            tile.for_each_pane(&mut |id| all &= self.items[id as usize].is_editor());
            all
        };
        (!editors(&panes[0]) && editors(&panes[1])).then(|| &self.items[panes[0].first() as usize])
    }

    /// The size with which a dock opens.
    pub(super) fn usual_size(&self) -> f32 {
        // Git needs room for changes only where it is alone.
        let mut tools = self.items.iter().filter(|item| !item.is_editor());
        let shared = self.side == Side::Left && tools.nth(1).is_some();
        let usual = |item: Option<&Item>| {
            let item = item.filter(|item| !shared || item.is_editor());
            self.side.default_size(item)
        };
        if self.beside_editor().is_some() {
            let editor = Item::Builtin(Kind::Editor, 0);
            let tool = self.items.iter().find(|item| !item.is_editor());
            usual(tool) + GAP + usual(Some(&editor))
        } else {
            usual(self.active())
        }
    }
}
/// What a Files or Git pane showed when it closed. The next Files goes on from
/// there.
#[derive(Clone)]
struct ClosedFiles {
    root: PathBuf,
    expanded: Vec<PathBuf>,
    follow: crate::views::Follow,
    last_followed: Option<crate::views::Follow>,
}

pub(super) struct Docks {
    pub project: PathBuf,
    pub slots: [Dock; 3],
    pub(super) panes: HashMap<Item, Pane>,
    recent: Vec<Item>,
    /// The folder that the user chose while no Files pane was there to lead.
    chosen: Option<PathBuf>,
    /// The Files pane that leads in the current layout.
    lead: Option<Item>,
    closed: Option<ClosedFiles>,
    reopen: HashMap<u64, SavedPane>,
    pub(super) initial_folder: Option<crate::views::Follow>,
    pub(super) plugins: HashMap<String, Entity<PluginView>>,
    pub(super) hosts: HashMap<u64, Entity<HostView>>,
}

impl Docks {
    pub fn new(project: PathBuf) -> Self {
        Self {
            project,
            reopen: HashMap::new(),
            slots: EDGES.map(Dock::new),
            panes: HashMap::new(),
            recent: Vec::new(),
            chosen: None,
            lead: None,
            closed: None,
            initial_folder: None,
            plugins: HashMap::new(),
            hosts: HashMap::new(),
        }
    }

    /// End what a closed view runs.
    pub(super) fn forget(&mut self, item: &Item) {
        match item {
            Item::Plugin(name) => _ = self.plugins.remove(name),
            Item::Host(id, _) => _ = self.hosts.remove(id),
            _ => {}
        }
    }
    pub(super) fn check_reset(&self, cx: &gpui::App) -> anyhow::Result<()> {
        anyhow::ensure!(
            !self.hosts.values().any(|view| view.read(cx).protected(cx)),
            tr("Save or discard your edits first.")
        );
        for pane in self.panes.values() {
            let views = pane.view.read(cx);
            anyhow::ensure!(
                !views.busy(),
                tr("Finish the current operation before resetting the layout.")
            );
            anyhow::ensure!(
                !views.editor_protected(cx),
                tr("Save or discard your edits first.")
            );
            anyhow::ensure!(
                views.commit_message(cx).is_none(),
                "{} · {}",
                tr("Commit message"),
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
            let slot = &mut self.slots[side as usize];
            slot.add(item.clone());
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
    #[serde(default)]
    panes: Vec<(u64, SavedPane)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    chosen: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    recent: Vec<PathBuf>,
    #[serde(skip_serializing)]
    file: Option<PathBuf>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct SavedPane {
    pub(super) root: PathBuf,
    file: Option<PathBuf>,
    pub(super) editor: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    look: Option<crate::views::Look>,
    /// All files of an Editor. Only for a view that opens again.
    #[serde(skip)]
    pub(super) files: Vec<PathBuf>,
    /// The same for the folder of Files or Git, and what it followed.
    #[serde(skip)]
    closed: Option<ClosedFiles>,
}

pub(super) struct Pane {
    pub(super) view: Entity<Views>,
    focus: gpui::FocusHandle,
    following: Option<follow::Subscription>,
    /// The terminal that a pane with the active one had last.
    pub(super) last_followed: Option<crate::views::Follow>,
    _subscriptions: Vec<gpui::Subscription>,
}

impl Pane {
    fn closed(&self, cx: &gpui::App) -> ClosedFiles {
        let view = self.view.read(cx);
        ClosedFiles {
            root: view.root().to_owned(),
            expanded: view.expanded_folders(),
            follow: view.follow.clone(),
            last_followed: self.last_followed.clone(),
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(from = "StoredDock")]
struct SavedDock {
    size: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    tools: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    editor: Option<f32>,
    items: Vec<Item>,
    selected: Option<Item>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tree: Option<Tile>,
}

#[derive(serde::Deserialize)]
struct StoredDock {
    size: f32,
    #[serde(default)]
    tools: Option<f32>,
    #[serde(default)]
    editor: Option<f32>,
    items: Vec<StoredItem>,
    selected: Option<StoredItem>,
    tree: Option<Tile>,
}

impl From<StoredDock> for SavedDock {
    fn from(dock: StoredDock) -> Self {
        let mut items = Vec::new();
        // The tree names the views by their place in the list.
        let mut places = HashMap::new();
        for (old, item) in (0..).zip(dock.items) {
            if let Some(item) = item.item() {
                places.insert(old, items.len() as u64);
                items.push(item);
            }
        }
        let tree = dock.tree;
        let mut tree = tree.and_then(|tree| tree.retain(&mut places.keys().copied().collect()));
        if let Some(tree) = &mut tree {
            tree.remap(&places);
        }
        Self {
            size: dock.size,
            tools: dock.tools,
            editor: dock.editor,
            items,
            selected: dock.selected.and_then(StoredItem::item),
            tree,
        }
    }
}

/// Asking a server that is away would stop all windows.
fn real_place(folder: &Path) -> Option<PathBuf> {
    let near = !files::slow(folder);
    near.then(|| files::canonicalize(folder).ok()).flatten()
}

impl SavedPane {
    /// A copy stays in the folder.
    pub(super) fn stay(&mut self) {
        self.closed = None;
    }

    fn relocate(&mut self, from: &Path, to: &Path) {
        for path in std::iter::once(&mut self.root).chain(&mut self.file) {
            if let Some(now) = relocated(path, (from, Some(to))) {
                *path = now;
            }
        }
    }
}

impl Snapshot {
    pub(super) fn has_tools(&self) -> bool {
        self.slots.iter().any(|slot| !slot.items.is_empty())
    }
}

impl Snapshot {
    pub(super) fn items(&self) -> impl Iterator<Item = &Item> {
        self.slots.iter().flat_map(|slot| &slot.items)
    }

    /// Rename the views, because those of the saved window can still be open.
    pub(super) fn rename(&mut self, names: &HashMap<Item, Item>) {
        for slot in &mut self.slots {
            for item in slot.items.iter_mut().chain(&mut slot.selected) {
                if let Some(name) = names.get(item) {
                    item.clone_from(name);
                }
            }
        }
        let number = |kind, id| names.get(&Item::Builtin(kind, id)).map(Item::id);
        self.panes.retain_mut(|(id, pane)| {
            pane.editor = pane.editor.and_then(|id| number(Kind::Editor, id));
            let new = [Kind::Files, Kind::Editor, Kind::Git]
                .into_iter()
                .find_map(|kind| number(kind, *id));
            *id = new.unwrap_or(*id);
            new.is_some()
        });
    }

    /// A layout that the user can pass on names no other projects.
    pub(super) fn forget_recent(&mut self) {
        self.recent.clear();
    }

    /// The sizes come from a file that anybody can edit.
    pub(super) fn check(&mut self) {
        for slot in &mut self.slots {
            let sizes = std::iter::once(&mut slot.size).chain(&mut slot.tools);
            for size in sizes.chain(&mut slot.editor) {
                *size = if size.is_finite() {
                    size.clamp(100., 10_000.)
                } else {
                    Side::Left.default_size(None)
                };
            }
        }
    }

    /// The project folder can be a link by now, and file operations refuse one.
    /// Name it and everything in it by its real place. The same goes for the
    /// folder of a view, which can be a link of its own.
    fn follow_link(&mut self) {
        if let Some(real) = real_place(&self.root) {
            let saved = std::mem::replace(&mut self.root, real);
            for (_, pane) in &mut self.panes {
                pane.relocate(&saved, &self.root);
            }
        }
        for (_, pane) in &mut self.panes {
            if let Some(real) = real_place(&pane.root) {
                pane.relocate(&pane.root.clone(), &real);
            }
        }
    }
}

impl Docks {
    pub(super) fn snapshot(&self, cx: &gpui::App) -> Snapshot {
        // JSON cannot hold a name that is not UTF-8, and one must not stop the
        // save. A folder gives its place to the next one above it.
        let named = |path: &PathBuf| path.to_str().is_some();
        let folder = |path: &Path| {
            let named = path.ancestors().find(|path| path.to_str().is_some());
            named.unwrap_or(path).to_owned()
        };
        Snapshot {
            slots: self.slots.each_ref().map(|dock| {
                let mut local = dock.clone();
                local.retain(Item::returns);
                SavedDock {
                    size: local.size,
                    tools: local.tools,
                    editor: local.editor,
                    selected: local.active().cloned(),
                    items: local.items,
                    tree: local.group.map(|g| g.tree),
                }
            }),
            root: folder(&self.project),
            chosen: self.chosen.clone().filter(named),
            recent: crate::views::project::recent(cx)
                .into_iter()
                .filter(named)
                .collect(),
            file: None,
            panes: self
                .panes
                .iter()
                .filter_map(|(item, p)| {
                    let Item::Builtin(kind, id) = item else {
                        return None;
                    };
                    let mut pane = self.saved_pane(*kind, p.view.read(cx));
                    pane.root = folder(&pane.root);
                    pane.file = pane.file.filter(named);
                    Some((*id, pane))
                })
                .collect(),
        }
    }

    fn saved_pane(&self, kind: Kind, v: &Views) -> SavedPane {
        SavedPane {
            root: v.file_root().to_owned(),
            file: v.file().map(PathBuf::from),
            editor: (kind == Kind::Files)
                .then_some(v.editor_target)
                .flatten()
                .filter(|target| {
                    self.panes
                        .contains_key(&Item::Builtin(Kind::Editor, *target))
                }),
            look: (kind == Kind::Files).then(|| v.look.clone()),
            files: vec![],
            closed: None,
        }
    }

    /// What one view shows, or will show once it becomes visible.
    pub(super) fn saved_view(&self, item: &Item, cx: &gpui::App) -> Option<SavedPane> {
        let Item::Builtin(kind, id) = item else {
            return None;
        };
        match self.panes.get(item) {
            Some(pane) => {
                let view = pane.view.read(cx);
                let files = view.document_files();
                // A new document in front has nothing to show again.
                let file = view.file().map(PathBuf::from);
                Some(SavedPane {
                    file: file.or_else(|| files.last().cloned()),
                    files,
                    closed: (*kind != Kind::Editor).then(|| pane.closed(cx)),
                    ..self.saved_pane(*kind, view)
                })
            }
            None => self.reopen.get(id).cloned(),
        }
    }

    /// Show the same in a view that opens later.
    pub(super) fn reopen_view(&mut self, item: &Item, saved: SavedPane) {
        self.reopen.insert(item.id(), saved);
    }
}

impl Tabs {
    /// Remember what the views of a layout showed, but leave the docks alone.
    pub(super) fn remember_views(&mut self, mut snapshot: Snapshot) {
        snapshot.follow_link();
        self.docks.reopen.extend(snapshot.panes);
    }

    pub(super) fn restore_docks(&mut self, mut snapshot: Snapshot, cx: &mut Context<Self>) {
        if let Some(file) = snapshot.file.take() {
            let pane = SavedPane {
                root: snapshot.root.clone(),
                file: Some(file),
                editor: None,
                look: None,
                files: vec![],
                closed: None,
            };
            snapshot.panes.push((Kind::Editor as u64 + 1, pane));
        }
        snapshot.follow_link();
        crate::views::project::restore_recent(snapshot.recent, cx);
        self.docks.chosen = snapshot.chosen;
        self.docks.project = snapshot.root;
        self.docks.reopen = snapshot.panes.into_iter().collect();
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
            slot.tools = saved.tools;
            slot.editor = saved.editor;
        }
    }

    pub(super) fn files_folder(&self, cx: &gpui::App) -> Option<crate::views::Follow> {
        match self.active_page().or_else(|| self.file_terminal()) {
            Some((_, p)) if self.launchers.is_some() && p.read(cx).route.host().is_none() => {
                Some(crate::views::Follow::session(&p.read(cx).view))
            }
            // An explicit socket can be forwarded. Never look up a remote PID locally.
            Some(_) => None,
            None => Some(crate::views::Follow::Fixed),
        }
    }

    pub(super) fn add_sidebar(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.close_launcher(w, cx);
        cx.notify();
        let files = self.add_files(Some(cx));
        let git = self.existing(Kind::Git).is_none();
        let sessions = self.session_ids().next().is_none();
        if files.is_none() && !git && !sessions {
            return;
        }
        let left = Side::Left as usize;
        let mut shown = self.docks.slots[left].shown();
        if files.is_none() && sessions {
            shown.push(self.session_item());
        }
        // Git opened on its own belongs at the bottom. The sidebar shortcut
        // stacks it with Files and Sessions without moving any existing tools.
        if git {
            let git = Item::Builtin(Kind::Git, 0).fresh();
            self.docks.slots[left].add(git);
        }
        if sessions {
            self.display_sessions();
        }
        let left = &mut self.docks.slots[left];
        shown.into_iter().for_each(|item| left.select(item));
        self.show_dock(Side::Left, w, cx);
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

    // A fixed destination accepts a new tool or an existing tab. Pinning moves the
    // entire tool stack, including the selected tab.
    pub(super) fn place_fixed(
        &mut self,
        item: Item,
        side: Side,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_launcher(w, cx);
        if !self.can_move_view(cx) || matches!(item, Item::Agent(..)) {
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
        // It becomes a terminal, which docks never hold.
        if matches!(item, Item::Agent(..)) {
            return None;
        }
        let slot = &self.docks.slots[side as usize];
        let shown = slot.items.get(key as usize)?;
        let members = slot.members(key);
        if members.contains(&item) {
            split?;
            return members.into_iter().find(|other| *other != item).cloned();
        }
        Some(shown.clone())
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
        self.docks.slots[side as usize].place(item, anchor, split);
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
        let dockable = |id| {
            self.tools
                .get(id)
                .is_some_and(|item| !matches!(item, Item::Agent(..)))
        };
        if !keys.iter().all(dockable) {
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
        let mut items = items.into_iter();
        if let Some(first) = items.next() {
            self.move_view(first, side);
        }
        let slot = &mut self.docks.slots[side as usize];
        for item in items {
            slot.insert(item, None);
        }
        slot.select(selected);
        self.show_dock(side, w, cx);
    }

    pub(super) fn unpin(&mut self, side: Side, w: &mut Window, cx: &mut Context<Self>) {
        let slot = &mut self.docks.slots[side as usize];
        let Some(g) = slot.group.as_ref() else { return };
        let members = g.tree.members(g.selected);
        let selected = members.iter().position(|&i| i == g.selected).unwrap();
        let items: Vec<_> = slot.members(g.selected).into_iter().cloned().collect();
        let size = slot.extent(side.axis(), |item| items.contains(item));
        slot.retain(|item| !items.contains(item));
        self.dock_changed(side);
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

    pub(super) fn local_visible(&self) -> impl Iterator<Item = &Item> {
        self.tools.iter().filter_map(|(&key, item)| {
            self.groups
                .get(self.group)
                .filter(|g| g.tree.visible(key) && self.zoomed.is_none_or(|z| z == key))
                .map(|_| item)
        })
    }

    pub(super) fn tool_composing(&self, cx: &gpui::App) -> bool {
        let mut panes = self.docks.panes.values();
        self.sessions.composing(cx)
            || panes.any(|p| p.view.read(cx).composing(cx))
            || (self.docks.hosts.values()).any(|view| view.read(cx).composing(cx))
    }

    pub(super) fn default_sidebar(&mut self) {
        let files = self.add_files(None);
        if self.session_ids().next().is_none() {
            self.display_sessions();
            if let Some(item) = files {
                self.docks.display(item);
            }
        }
    }

    /// Show Files if no view of it is open.
    fn add_files(&mut self, launcher: Option<&gpui::App>) -> Option<Item> {
        if self.existing(Kind::Files).is_some() {
            return None;
        }
        let item = Item::Builtin(Kind::Files, 0).fresh();
        self.docks.initial_folder = launcher.and_then(|cx| self.files_folder(cx));
        self.docks.display(item.clone());
        Some(item)
    }

    pub(super) fn display_sessions(&mut self) {
        self.docks.display(self.session_item());
    }
    pub(super) fn sessions_visible(&self) -> bool {
        !self.visible_sessions().is_empty()
    }
    pub(super) fn visible_sessions(&self) -> Vec<u64> {
        self.docks
            .slots
            .iter()
            .flat_map(Dock::visible)
            .chain(self.local_visible())
            .filter_map(|item| match item {
                Item::Sessions(id) => Some(*id),
                _ => None,
            })
            .collect()
    }
    pub(super) fn close_sessions_view(&mut self, cx: &gpui::App) {
        let item = self.session_item();
        if let Some(side) = self.docks.edge(&item) {
            self.remember_docked(side, &item, cx);
            self.docks.slots[side as usize].remove(&item);
        }
    }

    /// A view in one file has a path. The others belong to `packages`.
    pub(super) fn open_plugin_view(
        &mut self,
        name: String,
        path: Option<PathBuf>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(path) = path {
            let project = &self.docks.project;
            self.docks
                .plugins
                .entry(name.clone())
                .or_insert_with(|| cx.new(|cx| PluginView::new(path, project.clone(), cx)));
        }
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
        let usual = to.default_size(Some(&item));
        if slot.items.is_empty() && !(to == Side::Left && item.is_editor()) {
            slot.size = slot.size.max(usual);
        }
        if slot.items.contains(&item) {
            slot.select(item);
        } else {
            slot.add(item);
        }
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
            Change::Select(side, view) => {
                if !self.docks.slots[side as usize].select_drawn(&view) {
                    return;
                }
                side
            }
            Change::Close(side, view) => {
                self.agreed.clear();
                return self.close_docked(side, view, w, cx);
            }
        };
        self.show_dock(side, w, cx);
    }

    /// Bring a view of the last drawn frame to the front. What is drawn must
    /// follow at once, as a click on a hidden view does nothing.
    fn select_docked(
        &mut self,
        side: Side,
        view: &Item,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let found = self.docks.slots[side as usize].select_drawn(view);
        if found {
            self.refresh_layout(w, cx);
        }
        found
    }

    fn close_docked(&mut self, side: Side, view: Item, w: &mut Window, cx: &mut Context<Self>) {
        // It can also have closed while a question was open.
        if self.docks.slots[side as usize].key(&view).is_none() {
            return;
        }
        let again = view.clone();
        if !self.answered(&Going::View(view.clone()), w, cx, move |tabs, w, cx| {
            tabs.close_docked(side, again.clone(), w, cx)
        }) {
            return;
        }
        self.remember_docked(side, &view, cx);
        self.remove_docked(side, &view, w, cx);
    }

    fn remove_docked(&mut self, side: Side, view: &Item, w: &mut Window, cx: &mut Context<Self>) {
        self.docks.forget(view);
        self.docks.slots[side as usize].remove(view);
        self.show_dock(side, w, cx);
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
        let header = {
            let scroll = scroll.read(cx).clone();
            self.tool_header(Some(side), items, selected, &scroll, w, cx)
        };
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
        let root = self.pane_bar(root, Some(item), None);
        root.child(self.render_tool(item, rect, w, cx))
            .when(cx.has_active_drag(), |root| {
                root.child(self.dock_drop_area(side, item, rect, cx))
            })
    }

    /// The unused commit messages in these views as one text.
    pub(super) fn commit_messages<'a>(
        &self,
        items: impl IntoIterator<Item = &'a Item>,
        cx: &gpui::App,
    ) -> Option<String> {
        let panes = items.into_iter().filter_map(|i| self.docks.panes.get(i));
        let messages: Vec<_> = panes
            .filter_map(|pane| pane.view.read(cx).commit_message(cx))
            .collect();
        (!messages.is_empty()).then(|| messages.join("\n\n"))
    }

    /// Only `answered` asks.
    pub(super) fn ask_discard_messages(
        &mut self,
        messages: Vec<Work>,
        w: &mut Window,
        cx: &mut Context<Self>,
        next: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.panel.is_some() || self.panel_focus.is_focused(w) {
            // The question about files is over. Canceling this one leaves no panel.
            self.show(w, cx);
        }
        let texts = messages.iter().filter_map(|work| match work {
            Work::Message(_, text) => Some(text.as_str()),
            _ => None,
        });
        let message = texts.collect::<Vec<_>>().join("\n\n");
        let tabs = cx.weak_entity();
        let next = Rc::new((next, messages));
        Dialog::open(
            tr("Commit message"),
            message,
            Prompt::Confirm {
                action: tr("Discard"),
                warning: Some(tr("Changes you haven’t saved will be discarded.").into()),
            },
            w,
            cx,
            move |_, _, w, cx| {
                let (tabs, next) = (tabs.clone(), next.clone());
                // The dialog first returns the keyboard.
                w.defer(cx, move |w, cx| {
                    let _ = tabs.update(cx, |tabs, cx| {
                        tabs.agreed.extend_from_slice(&next.1);
                        next.0(tabs, w, cx)
                    });
                });
                Ok(Outcome::Done)
            },
        );
    }

    /// Close a tool wherever it is, and ask about unsaved text first.
    pub(super) fn close_item(&mut self, item: &Item, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(side) = self.docks.edge(item) {
            self.change_dock(Change::Close(side, item.clone()), w, cx);
        } else if let Some(key) = self.tool_id(item) {
            self.request_close(Close::Pane(key), w, cx);
        }
    }

    fn close_tool(
        &mut self,
        side: Option<Side>,
        key: Option<u64>,
        item: &Item,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(side) = side {
            self.change_dock(Change::Close(side, item.clone()), w, cx);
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
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let ui = crate::theme::Theme::get(cx).ui();
        let mut tabs = div()
            .id(("dock-tabs", side.map_or(3, |s| s as usize)))
            .role(gpui::Role::TabList)
            .aria_label(tr(match side {
                Some(Side::Left) => "Fixed left dock",
                Some(Side::Right) => "Fixed right dock",
                Some(Side::Bottom) => "Fixed bottom dock",
                None => "Tabs",
            }))
            .aria_size_of_set(items.len())
            .flex()
            .flex_1()
            .min_w_0()
            .overflow_x_scroll()
            .track_scroll(scroll)
            .font(crate::fonts::Face::Pane.current(cx))
            .text_size(crate::theme::pane_text(cx));
        let index = |i| side.map_or(i, |s| self.docks.slots[s as usize].index(items[i]) as usize);
        for (pos, v) in items.iter().copied().enumerate() {
            let i = index(pos);
            let key = self.tool_id(v);
            let source = key.map_or_else(
                || super::pane_drag::Source::Pinned(v.clone()),
                super::pane_drag::Source::View,
            );
            let title = gpui::SharedString::from(v.caption(cx));
            let (closed, clicked) = (v.clone(), v.clone());
            let tab = super::pane_drag::draggable(
                div()
                    .id(("view", i))
                    .role(gpui::Role::Tab)
                    .aria_label(title.clone())
                    .aria_selected(selected == pos)
                    .aria_position_in_set(pos)
                    .px_2()
                    .flex_none()
                    .h(px(STRIP))
                    .min_w(px(STRIP))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .max_w(px(152.))
                    .text_color(rgb(if items.len() == 1 { ui.text } else { ui.muted }))
                    .cursor_pointer()
                    .tooltip(tip(super::pane_drag::drag_hint(&title)))
                    .child(v.icon(18.))
                    .children(v.tab_text(cx).map(|t| div().min_w_0().truncate().child(t)))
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
                            tabs.close_tool(side, key, &closed, w, cx)
                        }),
                    )
                    .on_click(cx.listener(move |tabs, _, w, cx| {
                        if let Some(side) = side {
                            tabs.change_dock(Change::Select(side, clicked.clone()), w, cx);
                        } else if let Some(id) = key {
                            tabs.choose_action(Action::Select(id), w, cx);
                        }
                    })),
                source,
                v.title(),
            );
            let stop = ("dock-stop", side.map_or(3, |s| s as u64) << 32 | i as u64);
            tabs = tabs.child(super::bars::reach_tab(tab, stop, pos, scroll, w, cx));
        }
        let button = |icon: gpui::Div, label: &'static str| {
            crate::button::button(label, tr(label))
                .flex_none()
                .size(px(24.))
                .flex()
                .items_center()
                .justify_center()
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
        let item = items[selected];
        let (menu, pinned, closed) = (item.clone(), item.clone(), item.clone());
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
                        if t.select_docked(s, &menu, w, cx) {
                            t.dock_menu(s, ev.position, w, cx);
                        }
                    }),
                )
            })
            .child(tabs);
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
            Action::Pin(id, self.pin_side(id, item))
        };
        header
            .when(!matches!(item, Item::Agent(..)), |header| {
                header.child(
                    button(crate::icon!("pin", 15.), pin)
                        .aria_toggled(side.is_some().into())
                        .text_color(rgb(if side.is_some() { ui.link } else { ui.muted }))
                        .on_click(cx.listener(move |t, _, w, cx| {
                            if let Some(s) = side
                                && !t.select_docked(s, &pinned, w, cx)
                            {
                                return;
                            }
                            t.choose_action(action.clone(), w, cx);
                        })),
                )
            })
            .child(
                button(crate::icon!("x", 16.), "Close view").on_click(
                    cx.listener(move |t, _, w, cx| t.close_tool(side, key, &closed, w, cx)),
                ),
            )
    }

    pub(super) fn render_tool(
        &self,
        item: &Item,
        rect: Rect,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let prefs = cx.global::<crate::theme::Preferences>();
        let theme = prefs.colors();
        let background = match item {
            Item::Sessions(_) => Some(theme.status),
            Item::Builtin(..) | Item::Host(..) => None,
            Item::Plugin(_) | Item::Agent(..) => Some(theme.background),
        };
        let root = div()
            .id(("tool-body", item.id()))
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
        // A restored dock has its views only after the first terminal opened. A
        // new size, as of a maximized window, can draw it before that.
        if matches!(item, Item::Builtin(..)) && !self.docks.panes.contains_key(item) {
            return root;
        }
        let body = div().flex_1().min_h_0().min_w_0().overflow_hidden();
        let body = match item {
            Item::Sessions(id) => body.child(self.render_sessions(*id, rect, cx)),
            // A view in one file goes first if a folder has the same name.
            Item::Plugin(name) => body.child(match self.docks.plugins.get(name) {
                Some(view) => view.clone().into_any_element(),
                None => {
                    let owner = cx.weak_entity().into();
                    let seen = self.seen_beside(cx);
                    crate::packages::dock(name, rect.w, rect.h - STRIP, owner, seen, cx)
                }
            }),
            Item::Agent(id, saved) => body.child(self.render_sleeping(*id, saved, cx)),
            Item::Host(id, _) => body.children(self.docks.hosts.get(id).cloned()),
            Item::Builtin(..) => body.child(
                self.docks.panes[item]
                    .view
                    .update(cx, |v, cx| v.render_view(w, cx)),
            ),
        };
        let clicked = item.clone();
        let mut context = gpui::KeyContext::default();
        context.add(item.name());
        root.key_context(context)
            .when(
                matches!(item, Item::Builtin(Kind::Files | Kind::Git, _)),
                // A reader hears the selected row only below a node with the focus.
                |root| {
                    root.track_focus(&self.docks.panes[item].focus)
                        .role(gpui::Role::Group)
                        .aria_label(item.title())
                },
            )
            .capture_any_mouse_down(cx.listener(move |tabs, _, w, cx| {
                // It can be hidden or gone since the frame that the click hits.
                if !tabs.tool_visible(&clicked) {
                    w.prevent_default();
                    return cx.stop_propagation();
                }
                tabs.activate_tool(&clicked, cx);
                if let Item::Builtin(Kind::Files, _) = clicked
                    && let Some(pane) = tabs.docks.panes.get(&clicked)
                {
                    w.focus(&pane.focus, cx);
                }
            }))
            .when(matches!(item, Item::Host(..)), |root| {
                root.on_key_down(cx.listener(|tabs, e: &gpui::KeyDownEvent, w, cx| {
                    if e.keystroke.key == "escape" && tabs.panel.is_none() {
                        tabs.show(w, cx);
                        // Its repeats are not for the terminal.
                        tabs.swallow_held = true;
                        cx.stop_propagation();
                    }
                }))
            })
            .child(body)
    }

    pub(super) fn show_dock(&mut self, side: Side, w: &mut Window, cx: &mut Context<Self>) {
        self.show(w, cx);
        self.dock_changed(side);
        if let Some(item) = self.docks.slots[side as usize].active().cloned() {
            self.focus_tool(&item, w, cx);
        }
    }

    pub(super) fn focus_tool(&mut self, item: &Item, w: &mut Window, cx: &mut Context<Self>) {
        self.activate_tool(item, cx);
        match item {
            Item::Sessions(_) => self.focus_sessions(w, cx),
            Item::Builtin(Kind::Files | Kind::Git, _) => {
                // A restored dock has its views only after the first terminal.
                if let Some(pane) = self.docks.panes.get(item) {
                    w.focus(&pane.focus, cx);
                }
            }
            Item::Builtin(Kind::Editor, _) => {
                // A held Enter that opened a file must not type into it.
                self.swallow_held = true;
                let pane = self.docks.panes.get(item);
                if let Some(focus) = pane.and_then(|pane| pane.view.read(cx).editor_focus()) {
                    w.focus(&focus, cx);
                }
            }
            Item::Host(id, _) => {
                if let Some(view) = self.docks.hosts.get(id) {
                    w.focus(&view.read(cx).focus.clone(), cx);
                }
            }
            _ if self.tool_id(item).is_some() => w.focus(&self.panel_focus, cx),
            // A docked Lua view has only buttons.
            _ => {}
        }
    }

    /// Give a canceled copy time to remove its partial files. A hung network
    /// filesystem must not keep the window open.
    pub(super) fn stop_transfer(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let views: Vec<_> = self
            .docks
            .panes
            .values()
            .filter(|p| p.view.read(cx).busy())
            .map(|p| p.view.clone())
            .collect();
        if views.is_empty() {
            return false;
        };
        for view in &views {
            view.update(cx, |v, cx| v.cancel_transfer(cx));
        }
        let panes = self.panes(cx);
        self.present(Panel::Closing, w, cx);
        cx.spawn_in(w, async move |this, cx| {
            for _ in 0..60 {
                if !this
                    .update(cx, |_, cx| views.iter().any(|v| v.read(cx).busy()))
                    .unwrap_or(false)
                {
                    break;
                }
                async_io::Timer::after(std::time::Duration::from_millis(50)).await;
            }
            let _ = this.update_in(cx, |tabs, w, cx| {
                // The saved layout does not have what a command opened.
                if tabs.may_go(&panes, w, cx) {
                    w.remove_window();
                }
            });
        })
        .detach();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILES: Item = Item::Builtin(Kind::Files, 1);
    const EDITOR: Item = Item::Builtin(Kind::Editor, 2);

    fn docks(items: &[Item]) -> Docks {
        let mut docks = Docks::new(PathBuf::new());
        for item in items {
            docks.display(item.clone());
        }
        docks
    }

    /// The width of the left dock and the visible views in it.
    fn left(docks: &Docks) -> (f32, Vec<(&'static str, f32)>) {
        let dock = &docks.slots[0];
        let views = dock.visible();
        let views = views.map(|item| (item.kind(), dock.extent(Axis::Across, |v| v == item)));
        (dock.size, views.collect())
    }

    #[test]
    fn a_new_editor_opens_beside_files_which_keeps_its_width() {
        let mut docks = docks(&[FILES, EDITOR]);
        assert_eq!(
            left(&docks),
            (686., vec![("files", 220.), ("editor", 460.)])
        );
        assert_eq!(docks.slots[0].stacks(), [["files:1"], ["editor:2"]]);
        // Another Editor joins the first one, also while Files is active.
        docks.display(FILES);
        docks.display(EDITOR.fresh());
        assert_eq!(docks.slots[0].stacks()[1].len(), 2);
        assert_eq!(docks.slots[0].size, 686.);
        // Sessions joins Files without a change of the width.
        docks.display(Item::Sessions(3));
        assert_eq!(docks.slots[0].stacks()[0], ["files:1", "sessions:3"]);
        assert_eq!(left(&docks).0, 686.);
        assert_eq!(docks.slots[0].usual_size(), 686.);
        docks.slots[0].retain(|item| !item.is_editor());
        assert_eq!(left(&docks), (220., vec![("sessions", 220.)]));
    }

    #[test]
    fn a_closed_view_returns_to_its_place_and_the_dock_to_its_size() {
        let git = Item::Builtin(Kind::Git, 4);
        let mut docks = docks(&[FILES, EDITOR, Item::Sessions(3)]);
        let look = |dock: &Dock| {
            let tree = dock.group.as_ref().unwrap().tree.clone();
            (
                dock.stacks(),
                dock.size,
                dock.tools,
                tree.splits(Axis::Across),
            )
        };
        let dock = &mut docks.slots[0];
        dock.size = 700.;
        dock.place(git.clone(), EDITOR, Some((Axis::Down, false)));
        // One after the other, the last one first.
        let mut steps = Vec::new();
        for item in [FILES, EDITOR, Item::Sessions(3), git] {
            let before = dock.clone();
            dock.remove(&item);
            steps.push((item, before, dock.size));
        }
        assert!(dock.items.is_empty());
        for (item, before, after) in steps.into_iter().rev() {
            dock.put_back(item.clone(), &before, after);
            assert_eq!(dock.active(), Some(&item));
            assert_eq!(look(dock), look(&before), "{item:?}");
        }
        // The next Editor already has the room.
        let before = dock.clone();
        dock.remove(&EDITOR);
        let after = dock.size;
        let next = Item::Builtin(Kind::Editor, 9);
        dock.select(FILES);
        dock.add(next.clone());
        let size = dock.size;
        dock.put_back(EDITOR, &before, after);
        assert_eq!(dock.size, size);
        assert_eq!(dock.members(dock.index(&next)), [&next, &EDITOR]);
        // Files was wider than both together, and then the user made it smaller.
        let mut docks = self::docks(&[FILES]);
        let dock = &mut docks.slots[0];
        dock.size = 800.;
        dock.add(EDITOR);
        dock.size = 400.;
        let before = dock.clone();
        dock.remove(&EDITOR);
        assert_eq!(dock.size, 800.);
        dock.size = 400.;
        dock.put_back(EDITOR, &before, 800.);
        assert_eq!(dock.size, 400.);
    }

    #[test]
    fn two_clicks_on_one_drawn_frame_reach_only_their_own_view() {
        let other = Item::Sessions(3);
        let sessions = Item::Sessions(4);
        for closed in [&FILES, &sessions] {
            let mut docks = docks(&[FILES, other.clone(), sessions.clone()]);
            let dock = &mut docks.slots[0];
            let drawn = dock.items.clone();
            let tab = drawn.iter().find(|item| *item == closed).unwrap();
            assert!(dock.select_drawn(tab));
            dock.remove(tab);
            let active = dock.active().cloned();
            assert_eq!(dock.key(tab), None);
            assert!(!dock.select_drawn(tab));
            assert_eq!(dock.active(), active.as_ref());
            // The others have moved, and their tabs still mean them.
            assert!(dock.select_drawn(&other));
            assert_eq!(dock.active(), Some(&other));
        }
    }

    #[test]
    fn an_editor_stands_beside_other_tools_and_alone() {
        let docks_of = |items: &[Item]| left(&docks(items));
        let sessions = Item::Sessions(3);
        assert_eq!(
            docks_of(&[sessions, EDITOR]),
            (686., vec![("sessions", 220.), ("editor", 460.)])
        );
        assert_eq!(docks_of(&[EDITOR]), (460., vec![("editor", 460.)]));
        let mut docks = docks(&[EDITOR, FILES]);
        assert_eq!(docks.slots[0].stacks(), [["files:1"], ["editor:2"]]);
        assert_eq!(left(&docks).0, 686.);
        docks.slots[0].remove(&FILES);
        assert_eq!(left(&docks), (460., vec![("editor", 460.)]));
        docks.slots[0].remove(&EDITOR);
        assert_eq!(docks.slots[0].size, 220.);
    }

    #[test]
    fn the_left_dock_gets_its_width_back_after_a_resize_and_a_restart() {
        let mut docks = docks(&[FILES]);
        docks.slots[0].size = 250.;
        docks.display(EDITOR);
        assert_eq!(
            left(&docks),
            (716., vec![("files", 250.), ("editor", 460.)])
        );
        let dock = &mut docks.slots[0];
        dock.size = 900.;
        dock.group.as_mut().unwrap().tree.divide(0.5);
        let saved = serde_json::to_value(SavedDock {
            size: dock.size,
            tools: dock.tools,
            editor: dock.editor,
            items: dock.items.clone(),
            selected: dock.active().cloned(),
            tree: dock.group.clone().map(|group| group.tree),
        });
        let saved: SavedDock = serde_json::from_value(saved.unwrap()).unwrap();
        dock.size = saved.size;
        dock.tools = saved.tools;
        dock.group.as_mut().unwrap().tree = saved.tree.unwrap();
        dock.remove(&EDITOR);
        assert_eq!(left(&docks), (250., vec![("files", 250.)]));
    }

    #[test]
    fn a_saved_or_chosen_place_of_an_editor_stays() {
        let old = serde_json::json!({"size":360.0,"items":[{"Tool":["Editor",2]}],
            "selected":{"Tool":["Editor",2]},"tree":{"Pane":0}});
        let saved: SavedDock = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(serde_json::to_value(saved).unwrap(), old);
        let mut docks = docks(&[FILES]);
        docks.slots[Side::Right as usize].select(EDITOR);
        assert_eq!(docks.display(EDITOR), Side::Right);
        assert_eq!(left(&docks), (220., vec![("files", 220.)]));
        // A tab in the stack of Files stays there and leaves the width alone.
        docks.slots[Side::Right as usize].remove(&EDITOR);
        docks.slots[0].insert(EDITOR, None);
        docks.display(FILES);
        docks.display(EDITOR);
        assert_eq!(docks.slots[0].stacks(), [["files:1", "editor:2"]]);
        docks.slots[0].remove(&EDITOR);
        assert_eq!(docks.slots[0].size, 220.);
    }

    #[test]
    fn an_editor_dropped_beside_files_gives_the_width_back() {
        let mut docks = docks(&[FILES]);
        let dock = &mut docks.slots[0];
        dock.size = 250.;
        dock.place(EDITOR, FILES, Some((Axis::Across, false)));
        assert_eq!((dock.size, dock.tools), (560., Some(250.)));
        // The same at the left edge of Files.
        dock.remove(&EDITOR);
        assert_eq!((dock.size, dock.tools), (250., None));
        dock.place(EDITOR, FILES, Some((Axis::Across, true)));
        dock.remove(&EDITOR);
        assert_eq!(dock.size, 250.);
        // Below Files or as a tab, the Editor has the width of Files.
        for split in [Some((Axis::Down, false)), None] {
            dock.place(EDITOR, FILES, split);
            dock.size = 270.;
            dock.remove(&EDITOR);
            assert_eq!(dock.size, 270.);
            dock.size = 250.;
        }
    }

    #[test]
    fn only_git_alone_opens_a_wide_left_dock() {
        let git = Item::Builtin(Kind::Git, 4);
        let mut docks = docks(&[FILES, Item::Sessions(3)]);
        let dock = &mut docks.slots[0];
        dock.place(git.clone(), FILES, None);
        assert_eq!(dock.active(), Some(&git));
        assert_eq!((dock.size, dock.usual_size()), (220., 220.));
        dock.remove(&FILES);
        dock.remove(&Item::Sessions(3));
        assert_eq!(dock.usual_size(), 460.);
    }

    #[test]
    fn widths_stay_after_many_editors_and_more_tools() {
        let mut docks = docks(&[FILES]);
        docks.slots[0].size = 250.4;
        for _ in 0..4 {
            docks.display(EDITOR);
            assert_eq!(
                left(&docks),
                (716., vec![("files", 250.), ("editor", 460.)])
            );
            docks.slots[0].remove(&EDITOR);
        }
        // Two columns of tools keep their room when the Editor closes.
        docks.display(EDITOR);
        let dock = &mut docks.slots[0];
        dock.place(Item::Sessions(3), FILES, Some((Axis::Across, false)));
        dock.remove(&EDITOR);
        assert_eq!(dock.size, 560.);
    }

    #[test]
    fn files_on_the_other_side_of_the_editor_keep_their_width() {
        let mut docks = docks(&[FILES, EDITOR]);
        let dock = &mut docks.slots[0];
        dock.remove(&FILES);
        dock.place(FILES, EDITOR, Some((Axis::Across, false)));
        assert_eq!(dock.stacks(), [["editor:2"], ["files:1"]]);
        dock.remove(&EDITOR);
        assert_eq!(left(&docks), (220., vec![("files", 220.)]));
    }

    #[test]
    fn tools_that_the_editor_leaves_side_by_side_get_room() {
        let git = Item::Builtin(Kind::Git, 4);
        let without_editor = |anchor| {
            let mut docks = docks(&[FILES, EDITOR]);
            let dock = &mut docks.slots[0];
            dock.place(git.clone(), anchor, Some((Axis::Down, false)));
            dock.remove(&EDITOR);
            dock.size
        };
        assert_eq!(without_editor(EDITOR), 560.);
        // One above the other, they need no more.
        assert_eq!(without_editor(FILES), 220.);
    }

    #[test]
    fn closing_one_of_two_editors_leaves_the_whole_dock_to_the_other() {
        let mut docks = docks(&[EDITOR]);
        let dock = &mut docks.slots[0];
        let second = Item::Builtin(Kind::Editor, 3);
        dock.place(second.clone(), EDITOR, Some((Axis::Across, false)));
        assert_eq!(dock.size, 560.);
        dock.remove(&second);
        assert_eq!((dock.size, dock.tools), (560., Some(220.)));
        // The next Editor opens as wide as the last one.
        dock.remove(&EDITOR);
        assert_eq!(dock.size, 220.);
        docks.display(FILES);
        docks.display(EDITOR);
        assert_eq!(
            left(&docks),
            (786., vec![("files", 220.), ("editor", 560.)])
        );
    }

    #[test]
    fn a_layout_of_an_older_version_keeps_the_width_of_files() {
        let old = || {
            let mut docks = docks(&[FILES, EDITOR]);
            let dock = &mut docks.slots[0];
            dock.size = 706.;
            dock.group.as_mut().unwrap().tree.divide(300. / 700.);
            dock.tools = None;
            docks
        };
        let mut docks = old();
        docks.slots[0].remove(&FILES);
        assert_eq!(left(&docks), (400., vec![("editor", 400.)]));
        docks.display(FILES);
        assert_eq!(
            left(&docks),
            (706., vec![("editor", 400.), ("files", 300.)])
        );
        docks = old();
        docks.slots[0].remove(&EDITOR);
        assert_eq!(left(&docks), (300., vec![("files", 300.)]));
    }

    #[test]
    fn a_split_editor_and_the_right_dock_keep_their_own_rules() {
        // Files beside an Editor that is split in turn.
        let mut docks = docks(&[FILES, EDITOR]);
        let dock = &mut docks.slots[0];
        let git = Item::Builtin(Kind::Git, 4);
        dock.place(git, EDITOR, Some((Axis::Down, false)));
        assert!(dock.beside_editor().is_none());
        let size = dock.size;
        docks.display(Item::Sessions(3));
        let dock = &docks.slots[0];
        // Files and Git stand side by side once the Editor is gone.
        assert_eq!((dock.size, dock.tools), (size, Some(560.)));
        let right = &mut docks.slots[Side::Right as usize];
        right.select(FILES);
        right.place(EDITOR, FILES, Some((Axis::Across, false)));
        assert_eq!((right.size, right.usual_size()), (560., 460.));
        right.remove(&FILES);
        assert_eq!((right.size, right.tools), (560., None));
    }

    #[cfg(unix)]
    #[test]
    fn views_of_a_project_that_became_a_link_open_in_its_real_folder() {
        let dir = tempfile::tempdir().unwrap();
        let home = files::canonicalize(dir.path()).unwrap();
        let (saved, real) = (home.join("project"), home.join("moved"));
        std::fs::create_dir(&real).unwrap();
        std::os::unix::fs::symlink(&real, &saved).unwrap();
        let slot = serde_json::json!({"size":252,"items":[],"selected":null});
        let pane =
            |root: &Path, file: &Path| serde_json::json!({"root":root,"file":file,"editor":null});
        let elsewhere = home.join("other");
        // A folder below the project moved on its own.
        let (app, moved_app) = (real.join("app"), home.join("moved-app"));
        std::fs::create_dir(&moved_app).unwrap();
        std::os::unix::fs::symlink(&moved_app, &app).unwrap();
        let mut snapshot: Snapshot = serde_json::from_value(serde_json::json!({
            "slots":[slot,slot,slot],"root":saved,"file":null,"panes":[
                [5, pane(&saved, &saved.join("src/a.rs"))],
                [6, pane(&saved.join("src"), &saved.join("src/b.rs"))],
                [7, pane(&elsewhere, &elsewhere.join("c.rs"))],
                [8, pane(&saved.join("app"), &saved.join("app/src/d.rs"))]
            ]
        }))
        .unwrap();
        snapshot.follow_link();
        assert_eq!(snapshot.root, real);
        let panes = snapshot.panes.iter();
        let places: Vec<_> = panes
            .map(|(_, pane)| (pane.root.clone(), pane.file.clone().unwrap()))
            .collect();
        let expected = [
            (real.clone(), real.join("src/a.rs")),
            (real.join("src"), real.join("src/b.rs")),
            (elsewhere.clone(), elsewhere.join("c.rs")),
            (moved_app.clone(), moved_app.join("src/d.rs")),
        ];
        assert_eq!(places, expected);
    }
}
